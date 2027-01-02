//! Sandbox: a throwaway copy of the parts of Dota the app writes to, plus a handful of real
//! catalog mods, so installs / toggles / load order / the schema patch can be exercised end
//! to end without ever touching the real game.
//!
//!   mm-ci sandbox seed [--no-mods]   build the tree, download real mods, seed userData
//!   mm-ci sandbox reset              restore the tree to pristine, wipe userData, keep mods
//!   mm-ci sandbox status             what is on disk right now
//!   mm-ci sandbox pin                point the settings at the sandbox game (start does it first)
//!   mm-ci sandbox start [app]        the app on the sandbox: the one built here, or the program named
//!   mm-ci sandbox item "<item>" [more] [--game <sandbox game>]
//!                                    an item's files from the real game into the sandbox's pak01

pub mod mods;
pub mod pin;
#[cfg(test)]
mod tests;
pub mod tree;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::json;

use crate::dota_watch::http::UreqHttp;
use modkit::game::{resolve, write_file};
use crate::Out;
use pin::{is_game, pin_game_path};
use tree::{
    copy_tree_no_follow, format_mb, lang_gameinfo, package_version, remove_tree_no_follow,
    repo_root, seed_steam_account, signatures_for, vpk_bytes, APPMANIFEST, BOOT_VCFG,
    BRANCHSPECIFIC, FALLBACK_SCHEMA, GAMEINFO, SCHEMA_REL, STEAM_INF,
};

pub struct SandboxPaths {
    pub root: PathBuf,
    pub sandbox: PathBuf,
    pub lib: PathBuf,
    pub game: PathBuf,
    pub pristine: PathBuf,
    pub mods: PathBuf,
    pub user_data: PathBuf,
    pub manifest: PathBuf,
}

impl SandboxPaths {
    pub fn in_root(root: PathBuf) -> Self {
        let sandbox = root.join("sandbox");
        let lib = sandbox.join("steamapps");
        let game = lib.join("common").join("dota 2 beta").join("game");
        let pristine = sandbox.join("pristine");
        let mods = sandbox.join("mods");
        let user_data = sandbox.join("userdata");
        let manifest = root.join("tools").join("sandbox-mods.json");
        Self {
            root,
            sandbox,
            lib,
            game,
            pristine,
            mods,
            user_data,
            manifest,
        }
    }
}

pub fn find_dota_game_path_sync() -> Option<PathBuf> {
    // a game this cannot guess, such as a Steam library on Linux: MM_DOTA_GAME=".../dota 2 beta/game"
    if let Ok(given) = std::env::var("MM_DOTA_GAME") {
        let p = PathBuf::from(&given);
        if !given.is_empty() && is_game(&p) {
            return Some(p);
        }
    }
    #[cfg(windows)]
    {
        for drive in ['C', 'D', 'E', 'F', 'G', 'H'] {
            for lib in [
                format!("{drive}:\\Program Files (x86)\\Steam"),
                format!("{drive}:\\Program Files\\Steam"),
                format!("{drive}:\\Steam"),
                format!("{drive}:\\SteamLibrary"),
            ] {
                let game = PathBuf::from(lib)
                    .join("steamapps")
                    .join("common")
                    .join("dota 2 beta")
                    .join("game");
                if is_game(&game) {
                    return Some(game);
                }
            }
        }
    }
    None
}

pub fn build_game_tree(paths: &SandboxPaths, real: Option<&Path>, out: Out) -> Result<(), String> {
    tell!(out, "game tree -> {}", paths.game.display());
    for dir in [
        paths.game.join("dota").join("cfg"),
        paths.game.join("dota").join("panorama").join("fonts"),
        paths.game.join("dota").join("resource").join("cursor"),
        paths.game.join("dota_russian"),
        paths.game.join("core"),
        paths.game.join("bin").join("win64"),
        // The signature file the patcher reads lives next to the game's executable, and that
        // folder has a different name on Linux. Both are made here so the same seeded tree works
        // whichever platform the app is run against it from.
        paths.game.join("bin").join("linuxsteamrt64"),
        paths.lib.clone(),
    ] {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }

    let mut copied: Vec<String> = Vec::new();
    // Prefer the real files where we can read them: the patcher hashes gameinfo byte for byte,
    // so a paraphrase would make the sandbox test a different file than production.
    let mut take = |rel: &[&str], fallback: &str| -> Result<(), String> {
        let mut dst = paths.game.clone();
        for part in rel {
            dst.push(part);
        }
        if let Some(real_dir) = real {
            let mut src = real_dir.to_path_buf();
            for part in rel {
                src.push(part);
            }
            if fs::copy(&src, &dst).is_ok() {
                copied.push(rel.join("/"));
                return Ok(());
            }
        }
        write_file(&dst, fallback.as_bytes())
    };

    take(&["dota", "gameinfo.gi"], GAMEINFO)?;
    take(&["dota", "gameinfo_branchspecific.gi"], BRANCHSPECIFIC)?;

    // The developer's own game may carry this app's search path (safe mode off there), and a copy
    // of it made a sandbox that started with our patch in place while its fresh settings said safe
    // mode was on: the simulation's game session found that on 2026-09-24. Valve ships the file
    // without it, so that is what the sandbox starts from.
    let branch_file = paths.game.join("dota").join("gameinfo_branchspecific.gi");
    if !copied.is_empty() {
        crate::scripts::strip_patch(&branch_file)?;
    }

    // The signature list, in the one place a real installation keeps one.
    // Valve's Linux build ships no dota.signatures at all, so the tree matches the platform.
    let branch_text =
        fs::read_to_string(&branch_file).map_err(|e| format!("{}: {e}", branch_file.display()))?;
    if !cfg!(target_os = "linux") {
        write_file(
            &paths.game.join("bin").join("win64").join("dota.signatures"),
            signatures_for(&branch_text).as_bytes(),
        )?;
    }
    write_file(
        &paths.game.join("dota").join("cfg").join("boot.vcfg"),
        BOOT_VCFG.as_bytes(),
    )?;
    write_file(
        &paths.game.join("dota").join("steam.inf"),
        STEAM_INF.as_bytes(),
    )?;
    write_file(
        &paths.lib.join("appmanifest_570.acf"),
        APPMANIFEST.as_bytes(),
    )?;

    // game/dota/pak01_dir.vpk carrying the schema. Out of the real game it is made with the app's
    // own code, so the sandbox also exercises the writer.
    let pak = paths.game.join("dota").join("pak01_dir.vpk");
    if let Some(real_dir) = real {
        let res = crate::scripts::sandbox_pak(real_dir, &pak)?;
        let table = res["table"].as_u64().unwrap_or(0);
        let files = res["files"].as_u64().unwrap_or(0);
        tell!(
            out,
            "  items_game.txt from real game ({} MB)",
            format_mb(table)
        );
        tell!(
            out,
            "  {files} files for the item builder, the anti-cheat notice and the arcana (portraits, sample wearables, effects, chat and text files, Terrorblade)"
        );
    } else {
        write_file(
            &pak,
            &vpk_bytes(&[(SCHEMA_REL, FALLBACK_SCHEMA.as_bytes())]),
        )?;
        tell!(out, "  items_game.txt from fallback stub");
    }

    // dota_russian: Valve's gameinfo plus stand-ins for the voice paks. langFolders() decides
    // "this folder holds Valve content" by the presence of pak01_*, and "Russian folder, English
    // voices" disables exactly pak01_dir.vpk - so both must exist.
    write_file(
        &paths.game.join("dota_russian").join("gameinfo.gi"),
        lang_gameinfo("russian").as_bytes(),
    )?;
    write_file(
        &paths.game.join("dota_russian").join("pak01_dir.vpk"),
        &vpk_bytes(&[(
            "sounds/vo/announcer_placeholder.vsnd_c",
            b"sandbox voice-over stand-in",
        )]),
    )?;
    write_file(
        &paths.game.join("dota_russian").join("pak01_000.vpk"),
        &vec![0x5au8; 1024],
    )?;

    if !copied.is_empty() {
        tell!(out, "  copied from the real install: {}", copied.join(", "));
    } else {
        tell!(out, "  real game not found, wrote faithful stubs");
    }
    Ok(())
}

pub fn snapshot_pristine(paths: &SandboxPaths, out: Out) -> Result<(), String> {
    remove_tree_no_follow(&paths.pristine)?;
    fs::create_dir_all(&paths.pristine)
        .map_err(|e| format!("{}: {e}", paths.pristine.display()))?;
    copy_tree_no_follow(&paths.lib, &paths.pristine.join("steamapps"))?;
    tell!(out, "pristine snapshot -> {}", paths.pristine.display());
    Ok(())
}

pub fn seed_user_data(paths: &SandboxPaths, version: &str, out: Out) -> Result<(), String> {
    fs::create_dir_all(&paths.user_data)
        .map_err(|e| format!("{}: {e}", paths.user_data.display()))?;
    seed_steam_account(&paths.sandbox, &paths.user_data)?;
    // Pre-answered first run: game path found, mod folder pinned to the sandbox's own language
    // folder, language picker and "what's new" already seen. Without this every sandbox launch
    // would open on the first-run dialogs instead of the screen under test.
    let settings = json!({
        "dotaGamePath": paths.game.to_string_lossy(),
        "langSuffix": "russian",
        "langSuffixAuto": true,
        "uiLang": "ru",
        "langPromptSeen": true,
        "toolsPromptSeen": true,
        "showAdult": false,
        "lastSeenVersion": version,
        "discordPresence": false,
        "schemaPatch": false,
    });
    let pretty = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    write_file(
        &paths.user_data.join("settings.json"),
        format!("{pretty}\n").as_bytes(),
    )?;
    tell!(out, "userData -> {}", paths.user_data.display());
    Ok(())
}

pub fn seed_in(
    paths: &SandboxPaths,
    version: &str,
    real: Option<&Path>,
    no_mods: bool,
    out: Out,
) -> Result<u8, String> {
    fs::create_dir_all(&paths.sandbox).map_err(|e| format!("{}: {e}", paths.sandbox.display()))?;
    build_game_tree(paths, real, out)?;
    snapshot_pristine(paths, out)?;
    seed_user_data(paths, version, out)?;
    if no_mods {
        tell!(out, "skipping the mod download (--no-mods)");
    } else {
        let http = UreqHttp::new();
        mods::download_mods(
            &paths.root,
            &paths.mods,
            &paths.user_data,
            &paths.manifest,
            &http,
            out,
        )?;
    }
    tell!(
        out,
        "\nseeded. run the app against it:  npm run start:sandbox"
    );
    Ok(0)
}

pub fn reset_in(paths: &SandboxPaths, version: &str, out: Out) -> Result<u8, String> {
    if !paths.pristine.exists() {
        tell!(out, "no pristine snapshot yet, run: npm run sandbox:seed");
        return Ok(1);
    }
    remove_tree_no_follow(&paths.lib)?;
    copy_tree_no_follow(&paths.pristine.join("steamapps"), &paths.lib)?;
    // Keep the downloaded mods (slow to refetch), drop everything the app wrote.
    remove_tree_no_follow(&paths.user_data)?;
    seed_user_data(paths, version, out)?;
    tell!(
        out,
        "reset: game tree restored, userData wiped, downloaded mods kept"
    );
    Ok(0)
}

pub fn pin_in(paths: &SandboxPaths, version: &str, out: Out) -> Result<u8, String> {
    let mut lines = Vec::new();
    let refused = pin_game_path(
        &paths.user_data,
        &paths.game,
        &mut |line| lines.push(line.to_string()),
        Some(version),
    );
    for line in lines {
        tell!(out, "{line}");
    }
    if let Some(reason) = refused {
        tell!(out, "refusing to start: {reason}");
        return Ok(1);
    }
    Ok(0)
}

fn start_in(
    paths: &SandboxPaths,
    version: &str,
    app: Option<&str>,
    out: Out,
) -> Result<u8, String> {
    if pin_in(paths, version, out)? != 0 {
        return Ok(1);
    }
    let jail = format!("--write-jail={}", paths.sandbox.display());
    let mut cmd = if let Some(prog) = app {
        let mut c = Command::new(resolve(prog));
        c.arg(&jail);
        c
    } else {
        let mut c = Command::new("cargo");
        c.args(["run", "--release", "-p", "mm-gpui", "--", &jail]);
        c
    };
    let status = cmd
        .current_dir(paths.root.join("gpui")) // rustup reads rust-toolchain.toml there
        .env("MM_GPUI_USER_DATA", &paths.user_data)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| e.to_string())?;
    Ok(status
        .code()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(1))
}

/// pakNN_dir.vpk(.off|.moff) excluding pak01_* (Valve's voice-over, same exclusion as gamelang.rs).
pub fn is_mod_pak_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("pak01_") {
        return false;
    }
    let stem = lower
        .strip_suffix(".off")
        .or_else(|| lower.strip_suffix(".moff"))
        .unwrap_or(&lower);
    let Some(rest) = stem.strip_prefix("pak") else {
        return false;
    };
    let Some(digits) = rest.strip_suffix("_dir.vpk") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn is_mod_archive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".vpk") || lower.ends_with(".zip")
}

pub fn status_in(paths: &SandboxPaths, out: Out) -> Result<u8, String> {
    let count = |dir: &Path, pred: fn(&str) -> bool| -> usize {
        fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| pred(&e.file_name().to_string_lossy()))
            .count()
    };
    let sandbox_label = if paths.sandbox.exists() {
        paths.sandbox.display().to_string()
    } else {
        "(not seeded)".into()
    };
    tell!(out, "sandbox    {sandbox_label}");
    if !paths.sandbox.exists() {
        return Ok(0);
    }
    let game_label = if paths.game.join("dota").exists() {
        paths.game.display().to_string()
    } else {
        "(missing)".into()
    };
    tell!(out, "game       {game_label}");
    tell!(
        out,
        "pristine   {}",
        if paths.pristine.exists() { "yes" } else { "no" }
    );
    tell!(
        out,
        "mods in dota_russian: {}",
        count(&paths.game.join("dota_russian"), is_mod_pak_name)
    );
    tell!(
        out,
        "downloaded mods:      {}",
        count(&paths.mods, is_mod_archive_name)
    );
    tell!(
        out,
        "userData settings:    {}",
        if paths.user_data.join("settings.json").exists() {
            "seeded"
        } else {
            "missing"
        }
    );
    Ok(0)
}

fn item_in(
    paths: &SandboxPaths,
    args: &[String],
    real: Option<&Path>,
    out: Out,
) -> Result<u8, String> {
    let mut game = paths.game.clone();
    let mut names: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--game" {
            let Some(val) = args.get(i + 1) else {
                tell!(
                    out,
                    "usage: mm-ci sandbox item \"<item name>\" [more] [--game <sandbox game>]"
                );
                return Ok(1);
            };
            game = PathBuf::from(resolve(val));
            i += 2;
        } else {
            names.push(&args[i]);
            i += 1;
        }
    }
    let Some(real_dir) = real else {
        tell!(out, "the real game was not found");
        return Ok(1);
    };
    if names.is_empty() {
        tell!(
            out,
            "usage: mm-ci sandbox item \"<item name>\" [more] [--game <sandbox game>]"
        );
        return Ok(1);
    }
    let pak = game.join("dota").join("pak01_dir.vpk");
    let res = crate::scripts::sandbox_item(&pak, real_dir, &names)?;
    let found: Vec<String> = res["found"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let files = res["files"].as_u64().unwrap_or(0);
    let missing: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| !found.iter().any(|f| f == n))
        .collect();
    if !missing.is_empty() {
        tell!(
            out,
            "  not an item the builder offers: {}",
            missing.join(", ")
        );
    }
    let found_text = if found.is_empty() {
        "nothing".into()
    } else {
        found.join(", ")
    };
    tell!(
        out,
        "  {files} files of {found_text} added to {}",
        pak.display()
    );
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("status");
    let rest = args.get(1..).unwrap_or_default();
    let paths = SandboxPaths::in_root(repo_root()?);
    match cmd {
        "seed" => {
            let version = package_version(&paths.root)?;
            let real = find_dota_game_path_sync();
            let no_mods = rest.iter().any(|a| a == "--no-mods");
            seed_in(&paths, &version, real.as_deref(), no_mods, out)
        }
        "reset" => {
            let version = package_version(&paths.root)?;
            reset_in(&paths, &version, out)
        }
        "status" => status_in(&paths, out),
        "pin" => {
            let version = package_version(&paths.root)?;
            pin_in(&paths, &version, out)
        }
        "start" => {
            let version = package_version(&paths.root)?;
            start_in(&paths, &version, rest.first().map(String::as_str), out)
        }
        "item" => {
            let real = find_dota_game_path_sync();
            item_in(&paths, rest, real.as_deref(), out)
        }
        _ => {
            tell!(
                out,
                "usage: mm-ci sandbox <seed|reset|status|pin|start|item>"
            );
            Ok(1)
        }
    }
}
