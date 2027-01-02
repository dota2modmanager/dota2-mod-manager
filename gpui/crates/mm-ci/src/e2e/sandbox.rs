//! The place the end-to-end run plays in (`mm-ci e2e`): the least of a Steam library with Dota
//! in it, a Steam account, the app's settings with every first-run question answered, and a
//! catalog of one hero mod whose archive is already downloaded. All of it is made here, from no
//! real game and no network, so a run is the same on every machine.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use modkit::game::write_file;
use crate::sandbox::tree::{
    encode_uri_component, lang_gameinfo, remove_tree_retry, seed_steam_account, sha1_hex,
    sha256_hex, signatures_for, vpk_bytes, zip_of, APPMANIFEST, BOOT_VCFG, BRANCHSPECIFIC,
    FALLBACK_SCHEMA, GAMEINFO, SCHEMA_REL, STEAM_INF,
};

pub const MOD_CATEGORY_ID: &str = "heroes";
pub const MOD_HERO: &str = "Brewmaster";
pub const MOD_NAME: &str = "Brewmaster E2E Fixture";
pub const MOD_FILE: &str = "Brewmaster E2E Fixture.zip";
pub const MOD_PREVIEW: &str = "Brewmaster E2E Fixture.webp";

#[derive(Debug, Clone)]
pub struct Places {
    pub sandbox: PathBuf,
    pub game: PathBuf,
    pub dota: PathBuf,
    pub lang: PathBuf,
    pub user_data: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Seeded {
    pub places: Places,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Debug, Clone)]
pub struct HomePaths {
    pub env: Vec<(&'static str, PathBuf)>,
    pub cache: PathBuf,
}

/// Where everything of a sandbox lies.
pub fn places_in(sandbox: &Path) -> Places {
    let game = sandbox
        .join("steamapps")
        .join("common")
        .join("dota 2 beta")
        .join("game");
    Places {
        sandbox: sandbox.to_path_buf(),
        dota: game.join("dota"),
        lang: game.join("dota_russian"),
        game,
        user_data: sandbox.join("userdata"),
    }
}

/// The shape most catalog mods have: a zip with one pak01_dir.vpk, here with one small file in it.
pub fn fixture_archive() -> Vec<u8> {
    zip_of(
        "pak01_dir.vpk",
        &vpk_bytes(&[(
            "materials/e2e/fixture_marker.txt",
            b"dota2-mod-manager end-to-end fixture\n",
        )]),
    )
}

fn seed_game(places: &Places) -> Result<(), String> {
    write_file(&places.dota.join("gameinfo.gi"), GAMEINFO.as_bytes())?;
    write_file(
        &places.dota.join("gameinfo_branchspecific.gi"),
        BRANCHSPECIFIC.as_bytes(),
    )?;
    write_file(
        &places.dota.join("cfg").join("boot.vcfg"),
        BOOT_VCFG.as_bytes(),
    )?;
    write_file(&places.dota.join("steam.inf"), STEAM_INF.as_bytes())?;
    write_file(
        &places.dota.join("pak01_dir.vpk"),
        &vpk_bytes(&[(SCHEMA_REL, FALLBACK_SCHEMA.as_bytes())]),
    )?;
    // Valve's Linux build ships no dota.signatures at all, so a sandbox there has none either
    if !cfg!(target_os = "linux") {
        write_file(
            &places
                .game
                .join("bin")
                .join("win64")
                .join("dota.signatures"),
            signatures_for(BRANCHSPECIFIC).as_bytes(),
        )?;
    }
    for dir in [
        places.game.join("bin").join("linuxsteamrt64"),
        places.game.join("core"),
        places.dota.join("panorama").join("fonts"),
        places.dota.join("resource").join("cursor"),
    ] {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // the voice paks are what tells a language folder of Valve's from one of the app's
    write_file(
        &places.lang.join("gameinfo.gi"),
        lang_gameinfo("russian").as_bytes(),
    )?;
    write_file(
        &places.lang.join("pak01_dir.vpk"),
        &vpk_bytes(&[(
            "sounds/vo/announcer_placeholder.vsnd_c",
            b"sandbox voice-over stand-in",
        )]),
    )?;
    write_file(&places.lang.join("pak01_000.vpk"), &vec![0x5au8; 1024])?;
    write_file(
        &places.sandbox.join("steamapps").join("appmanifest_570.acf"),
        APPMANIFEST.as_bytes(),
    )?;
    Ok(())
}

/// Every window the app opens by itself is answered already: one left out stands over the catalog.
pub fn settings_for(game: &Path, version: &str) -> Value {
    json!({
        "dotaGamePath": game.to_string_lossy(),
        "langSuffix": "russian",
        "langSuffixAuto": true,
        "uiLang": "ru",
        "langPromptSeen": true,
        "toolsPromptSeen": true,
        "showAdult": false,
        "lastSeenVersion": version,
        "telemetryNoticeSeen": true,
        // an older version drops the edition and the window asks again after an update, from the third
        // start on: a run starts the app twice, so it counts from nothing
        "supportPrompt": { "launches": 0, "state": "done", "until": 0, "later": 0, "edition": mm_core::SUPPORT_EDITION },
        // a crash of a run is read off the disk, not sent anywhere
        "crashAutoSend": false,
        "discordPresence": false,
        "schemaPatch": false,
    })
}

/// Writes the fixture catalog and the fixture archive where the app looks for its caches.
pub fn seed_caches(
    user_data: &Path,
    fixtures: &Path,
    now_ms: u64,
) -> Result<(String, usize), String> {
    let cache = user_data.join("catalog-cache");
    for name in ["mods.json", "constants.json", "guides.json"] {
        let src = fixtures.join(name);
        let data = fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        write_file(&cache.join(name), &data)?;
    }
    let archive = fixture_archive();
    let sha256 = sha256_hex(&archive);
    let hashes = json!({ format!("{MOD_CATEGORY_ID}/{MOD_FILE}"): sha256 });
    write_file(
        &cache.join("mod-hashes.json"),
        hashes.to_string().as_bytes(),
    )?;
    // fresh, so the app does not go and replace the fixture with the live catalog
    let meta = json!({ "fetchedAt": now_ms });
    write_file(&cache.join("meta.json"), meta.to_string().as_bytes())?;
    write_file(
        &user_data
            .join("downloads")
            .join(MOD_CATEGORY_ID)
            .join(MOD_FILE),
        &archive,
    )?;
    Ok((sha256, archive.len()))
}

pub fn current_platform() -> &'static str {
    if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

/// The folders of the person playing, inside the sandbox, by the variables that name them here.
pub fn home_in(sandbox: &Path, platform: &str) -> HomePaths {
    let home = sandbox.join("home");
    match platform {
        "win32" => HomePaths {
            env: vec![
                ("APPDATA", home.join("Roaming")),
                ("LOCALAPPDATA", home.join("Local")),
            ],
            cache: home.join("Local"),
        },
        "darwin" => HomePaths {
            env: vec![("HOME", home.clone())],
            cache: home.join("Library").join("Caches"),
        },
        _ => HomePaths {
            env: vec![
                ("XDG_CONFIG_HOME", home.join("config")),
                ("XDG_CACHE_HOME", home.join("cache")),
            ],
            cache: home.join("cache"),
        },
    }
}

/* The fixture's preview is on no host, and finding that out takes the app as long as the slowest of
them. So the file the window keeps of it (mm-core's PreviewStore) is there already and is no
picture the window can draw: it fails at once, and with no network the same. */
fn seed_broken_picture(sandbox: &Path) -> Result<(), String> {
    let home = home_in(sandbox, current_platform());
    for (_, dir) in &home.env {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let rel = format!(
        "assets/previews/{MOD_CATEGORY_ID}/{}",
        encode_uri_component(MOD_PREVIEW)
    );
    write_file(
        &home
            .cache
            .join("dota2-mod-manager-gpui")
            .join("previews")
            .join(sha1_hex(rel.as_bytes())),
        &[0, 0, 1, 0],
    )?;
    Ok(())
}

/// A new sandbox in this folder, whatever was there gone.
pub fn seed(sandbox: &Path, fixtures: &Path, version: &str, now_ms: u64) -> Result<Seeded, String> {
    let places = places_in(sandbox);
    remove_tree_retry(sandbox, 5, Duration::from_millis(500))?;
    seed_game(&places)?;
    seed_steam_account(&places.sandbox, &places.user_data)?;
    seed_broken_picture(&places.sandbox)?;
    let pretty = serde_json::to_string_pretty(&settings_for(&places.game, version))
        .map_err(|e| e.to_string())?;
    write_file(
        &places.user_data.join("settings.json"),
        format!("{pretty}\n").as_bytes(),
    )?;
    let (sha256, bytes) = seed_caches(&places.user_data, fixtures, now_ms)?;
    Ok(Seeded {
        places,
        sha256,
        bytes,
    })
}
