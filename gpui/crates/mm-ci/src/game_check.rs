//! game-check: what Dota would see in a game folder, without Dota.
//!
//! The app's promises about the game folder are checked piecemeal by unit tests: the patcher writes
//! the right search path, the VPK writer writes a file its reader reads, the schema patch parses.
//! This checks the folder as the game meets it, all at once, after a real sequence of clicks, as a
//! model of the loader:
//!
//!   1. mounts: the search paths from gameinfo_branchspecific.gi (or gameinfo.gi), in order, with
//!      *LANGUAGE* resolved the way the app resolves it, keeping the folders that exist;
//!   2. packs: every pakNN_dir.vpk in every mounted folder opens, and in the ones that are ours
//!      (not Valve's pak01) every file's bytes match the CRC its index claims;
//!   3. winners: for each path, the first mounted folder that has it, and inside a folder the
//!      lowest pak number, which is the rule the installer places mods by;
//!   4. schema: the items_game.txt the game would read parses, and every model, particle and
//!      material a changed block points at exists somewhere the game can load it from;
//!   5. signatures: when the search paths are ours, dota.signatures carries a line for the branch
//!      file as it is now, which is what matchmaking checks.
//!
//! It is a model: where the real engine is found to disagree, the engine is right and this is wrong,
//! and the place to write that down is here. Nothing is written to the game folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mm_core::patcher_gameinfo::{search_path_lines, search_paths_block};
use mm_core::vpk::{self, Index};
use mm_core::{gamelang, js, patcher};
use serde_json::{json, Value};

use modkit::game::{latin1};
use crate::RUN;
use modkit::parts::parse_args;
use crate::Out;

const SCHEMA: &str = "scripts/items/items_game.txt";
const VALVE_PAK: &str = "pak01_dir.vpk";

fn block_in(file: &Path) -> Option<String> {
    let text = latin1(&std::fs::read(file).ok()?);
    text.contains("SearchPaths").then(|| search_paths_block(&text).ok()).flatten()
}

/// The search path lines, in order, as (key, folder). The branch file wins when it has a block.
pub fn search_paths(game: &Path) -> Vec<(String, String)> {
    let p = patcher::paths(game);
    let Some(block) = block_in(&p.branch).or_else(|| block_in(&p.gameinfo)) else { return vec![] };
    let mut out = Vec::new();
    for line in block.lines() {
        let line = line.split_once("//").map_or(line, |(l, _)| l);
        let mut words = line.split_whitespace();
        if let (Some(key), Some(value)) = (words.next(), words.next()) {
            out.push((key.to_string(), value.to_string()));
        }
    }
    out
}

/// The language the engine mounts, by the app's own reading of boot.vcfg and launch options.
pub fn mounted_language(game: &Path) -> String {
    let seen = gamelang::detect_lang_suffix(Some(game));
    let spoken = seen.audio.or(seen.suffix);
    gamelang::mod_folder_for(gamelang::launch_language(Some(game)).as_deref(), spoken.as_deref(), None).suffix
}

fn is_language_key(key: &str) -> bool {
    key.strip_prefix("Game_").is_some_and(|k| k.ends_with("Language") && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}

/// The search-path keys this build of the engine mounts a language folder by, read from Valve's own
/// gameinfo.gi rather than written down here. Build 6946 (2026-10-07) renamed Game_Language to
/// Game_AudioLanguage and the engine stopped reading the old name, so a branch file still carrying
/// it mounted no language folder at all. Valve's file is written for the engine it ships with.
pub fn language_keys(game: &Path) -> HashSet<String> {
    let lines = block_in(&patcher::paths(game).gameinfo).map(|b| search_path_lines(&b)).unwrap_or_default();
    let keys: HashSet<String> =
        lines.iter().filter_map(|l| l.split(' ').next()).filter(|k| is_language_key(k)).map(String::from).collect();
    if keys.is_empty() { HashSet::from(["Game_AudioLanguage".to_string()]) } else { keys }
}

/// Language path keys in the effective block that this engine does not read.
pub fn unknown_language_keys(game: &Path) -> Vec<String> {
    let known = language_keys(game);
    let mut out: Vec<String> = Vec::new();
    for (key, _) in search_paths(game) {
        if is_language_key(&key) && !known.contains(&key) && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Game folders in mount order, existing ones only. Low violence is never mounted by default.
pub fn mount_order(game: &Path) -> Vec<String> {
    let lang = mounted_language(game);
    let keys = language_keys(game);
    let mut out: Vec<String> = Vec::new();
    for (key, value) in search_paths(game) {
        let folder = value.replace("*LANGUAGE*", &lang);
        if (key == "Game" || keys.contains(&key)) && !out.contains(&folder) && game.join(&folder).exists() {
            out.push(folder);
        }
    }
    out
}

/// The pakNN_dir.vpk files in a folder, lowest number first.
fn paks_in(dir: &Path) -> Vec<String> {
    let number = |n: &str| -> Option<u64> {
        let low = n.to_lowercase();
        let digits = low.strip_prefix("pak")?.strip_suffix("_dir.vpk")?.to_string();
        digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
    };
    let mut names: Vec<(u64, String)> = js::dir_names(dir).into_iter().filter_map(|n| Some((number(&n)?, n))).collect();
    names.sort_by_key(|(n, _)| *n);
    names.into_iter().map(|(_, n)| n).collect()
}

/// One pack in a mounted folder.
pub struct Pak {
    pub folder: String,
    pub name: String,
    pub valve: bool,
    pub entries: usize,
    pub errors: Vec<String>,
    index: Option<Index>,
}

/// Whether a pack opens, and whether every file of one of ours matches its CRC. Valve's own pak01 is
/// opened for lookups but not read end to end: it is 25 GB behind a 22 MB index on a real install.
pub fn inspect_pak(file: &Path, verify: bool) -> (usize, Vec<String>, Option<Index>) {
    let index = match Index::open(file) {
        Ok(index) => index,
        Err(e) => return (0, vec![format!("does not open: {e}")], None),
    };
    let mut errors = Vec::new();
    if verify {
        for rel in index.paths() {
            match index.read(rel) {
                Ok(Some(data)) if Some(vpk::crc32(&data)) == index.crc(rel) => {}
                Ok(Some(_)) => errors.push(format!("{rel}: bytes do not match the CRC in the index")),
                Ok(None) => errors.push(format!("{rel}: listed, not readable")),
                Err(e) => errors.push(format!("{rel}: listed, not readable: {e}")),
            }
            if errors.len() > 20 {
                break;
            }
        }
    }
    (index.size(), errors, Some(index))
}

/// The loader over a whole game folder.
pub struct Loaded {
    game: PathBuf,
    pub mounts: Vec<String>,
    pub paks: Vec<Pak>,
}

pub fn load(game: &Path) -> Loaded {
    let mounts = mount_order(game);
    let mut paks = Vec::new();
    for folder in &mounts {
        for name in paks_in(&game.join(folder)) {
            let valve = name.eq_ignore_ascii_case(VALVE_PAK);
            let (entries, errors, index) = inspect_pak(&game.join(folder).join(&name), !valve);
            paks.push(Pak { folder: folder.clone(), name, valve, entries, errors, index });
        }
    }
    Loaded { game: game.to_path_buf(), mounts, paks }
}

impl Loaded {
    /// Where the game would load a file from: a mounted folder and its pack, or loose in the folder.
    pub fn resolve(&self, rel: &str) -> Option<(&str, Option<&str>)> {
        let want = rel.to_lowercase().replace('\\', "/");
        let packed = self.paks.iter().find(|p| p.index.as_ref().is_some_and(|i| i.has(&want)));
        packed.map(|p| (p.folder.as_str(), Some(p.name.as_str()))).or_else(|| {
            self.mounts.iter().find(|f| self.game.join(f).join(&want).exists()).map(|f| (f.as_str(), None))
        })
    }
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let want = rel.to_lowercase().replace('\\', "/");
        match self.paks.iter().filter_map(|p| p.index.as_ref()).find(|i| i.has(&want)) {
            Some(index) => index.read(&want).ok().flatten(),
            None => self.mounts.iter().find_map(|f| std::fs::read(self.game.join(f).join(&want)).ok()),
        }
    }
}

/// An item block per entry of "items", split on the line that opens one (two tabs, a quoted number);
/// the file ships with Windows line ends, which the first version of this missed and so saw the
/// whole schema as one block.
pub fn blocks_of(text: &str) -> Vec<String> {
    let mut out = vec![Vec::new()];
    for line in js::lines(text) {
        let id = line.strip_prefix("\t\t\"").and_then(|l| l.strip_suffix('"'));
        if id.is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())) {
            out.push(Vec::new());
        }
        if let Some(block) = out.last_mut() {
            block.push(line);
        }
    }
    out.into_iter().map(|b| b.join("\n")).collect()
}

/// Asset paths a block of items_game points at: models, particles, materials, by their compiled
/// names (a .vmdl is shipped as .vmdl_c).
pub fn asset_refs(block: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in block.split('"').skip(1).step_by(2) {
        let p = text.to_lowercase();
        let named = ["models/", "particles/", "materials/"].iter().any(|r| p.starts_with(r))
            && [".vmdl", ".vpcf", ".vmat", ".vtex"].iter().any(|e| p.ends_with(e));
        let p = format!("{}_c", p.replace('\\', "/"));
        if named && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Everything at once, as the game would meet it, as a JSON report. The blocks of the item table
/// worth checking are the ones the app changed: those not in Valve's own copy.
pub fn check(game: &Path) -> Result<Value, String> {
    let loaded = load(game);
    let mut problems: Vec<String> = Vec::new();
    for p in loaded.paks.iter().filter(|p| !p.errors.is_empty()) {
        problems.push(format!("{}/{}: {}", p.folder, p.name, p.errors[..p.errors.len().min(3)].join("; ")));
    }

    let mut table = Value::Null;
    if let (Some((folder, pak)), Some(data)) = (loaded.resolve(SCHEMA), loaded.read(SCHEMA)) {
        let text = String::from_utf8_lossy(&data);
        let from = format!("{folder}/{}", pak.unwrap_or("(loose)"));
        let (opens, closes) = (text.matches('{').count(), text.matches('}').count());
        if opens != closes {
            problems.push(format!("items_game from {from} has {opens} \"{{\" and {closes} \"}}\""));
        }
        let valve_wins = folder == "dota" && pak.is_some_and(|p| p.eq_ignore_ascii_case(VALVE_PAK));
        let valve = Index::open(&game.join("dota").join(VALVE_PAK)).ok().and_then(|i| i.read(SCHEMA).ok().flatten());
        let vanilla: Option<HashSet<String>> =
            valve.map(|v| blocks_of(&String::from_utf8_lossy(&v)).into_iter().collect());
        let mut checked = 0;
        let mut missing: Vec<String> = Vec::new();
        // Valve's own copy is the baseline: when the game reads it, nothing was changed
        for block in if valve_wins { vec![] } else { blocks_of(&text) } {
            if vanilla.as_ref().is_some_and(|v| v.contains(&block)) {
                continue;
            }
            checked += 1;
            for r in asset_refs(&block) {
                if !missing.contains(&r) && loaded.resolve(&r).is_none() {
                    missing.push(r);
                }
            }
        }
        if vanilla.is_some() && !missing.is_empty() {
            problems.push(format!(
                "{} asset(s) a changed item block points at are nowhere the game can load them: {}",
                missing.len(),
                missing[..missing.len().min(5)].join(", ")
            ));
        }
        table = json!({ "from": from, "bytes": data.len(), "checkedBlocks": checked, "missing": missing });
    }

    let st = patcher::state(game, None)?;
    if st.patched && st.signable && !st.signed {
        problems.push("the search paths are ours but dota.signatures has no line for the branch file: matchmaking would refuse".into());
    }
    if st.outdated {
        problems.push("the search paths are ours but were built from an older gameinfo.gi than the game has".into());
    }
    for key in unknown_language_keys(game) {
        problems.push(format!("the search paths use {key}, which this engine does not read: no language folder is mounted"));
    }
    let paks: Vec<Value> = loaded
        .paks
        .iter()
        .map(|p| {
            let file = game.join(&p.folder).join(&p.name);
            json!({ "folder": p.folder, "name": p.name, "valve": p.valve, "file": file.display().to_string(),
                "ok": p.errors.is_empty(), "entries": p.entries, "errors": p.errors })
        })
        .collect();
    Ok(json!({
        "gamePath": game.display().to_string(), "mounts": loaded.mounts, "paks": paks, "ok": problems.is_empty(),
        "problems": problems, "schema": table,
        "signatures": { "patched": st.patched, "signed": st.signed, "signable": st.signable, "outdated": st.outdated },
    }))
}

/// game-check <game folder> [--json]
pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &["json"]);
    let Some(game) = opts.word(0) else {
        return Err(format!("usage: {RUN} game-check \"<...>/dota 2 beta/game\" [--json]"));
    };
    let r = check(Path::new(game))?;
    let ok = r["ok"] == json!(true);
    if opts.has("json") {
        tell!(out, "{}", js::stringify(&r, " "));
        return Ok(u8::from(!ok));
    }
    let words = |v: &Value| v.as_array().into_iter().flatten().map(js::string).collect::<Vec<_>>();
    tell!(out, "mounts: {}", words(&r["mounts"]).join(" > "));
    for p in r["paks"].as_array().into_iter().flatten() {
        let mark = if p["ok"] == json!(true) { "ok  " } else { "BAD " };
        let valve = if p["valve"] == json!(true) { " (Valve, index only)" } else { "" };
        tell!(out, "  {mark} {}/{} {} files{valve}", js::string(&p["folder"]), js::string(&p["name"]), p["entries"]);
    }
    let table = &r["schema"];
    if !table.is_null() {
        let missing = words(&table["missing"]).len();
        tell!(out, "items_game from {}, {} block(s) checked, {missing} missing asset(s)", js::string(&table["from"]), table["checkedBlocks"]);
    }
    tell!(out, "search paths ours: {}, signed: {}", r["signatures"]["patched"], r["signatures"]["signed"]);
    if ok {
        tell!(out, "The game would load this folder.");
    } else {
        tell!(out, "Problems:\n  - {}", words(&r["problems"]).join("\n  - "));
    }
    Ok(u8::from(!ok))
}
