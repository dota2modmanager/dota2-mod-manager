//! Tests for `sandbox`, including every case from the former `test/sandbox-pin.test.js`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::mods::download_mods_with;
use super::pin::pin_game_path;
use super::tree::{encode_uri_component, remove_tree_no_follow, sha256_hex};
use super::{is_mod_pak_name, reset_in, seed_in, status_in, SandboxPaths};
use crate::dota_watch::http::{Http, Response};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for i in 0..1000u128 {
            let dir = base.join(format!("d2mm-{tag}-{pid}-{:x}", nanos.wrapping_add(i)));
            if fs::create_dir(&dir).is_ok() {
                return Self(dir);
            }
        }
        panic!("could not make temp dir");
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = remove_tree_no_follow(&self.0);
    }
}

fn make_pin_sandbox(
    root: &Path,
    has_game: bool,
    settings: Option<Value>,
) -> (PathBuf, PathBuf, PathBuf) {
    let game_dir = root
        .join("steamapps")
        .join("common")
        .join("dota 2 beta")
        .join("game");
    if has_game {
        fs::create_dir_all(game_dir.join("dota")).unwrap();
        fs::write(
            game_dir.join("dota").join("pak01_dir.vpk"),
            "the sandbox game",
        )
        .unwrap();
    }
    let user_data = root.join("userdata");
    fs::create_dir_all(&user_data).unwrap();
    let file = user_data.join("settings.json");
    if let Some(s) = settings {
        fs::write(&file, s.to_string()).unwrap();
    }
    (game_dir, user_data, file)
}

fn read_json(file: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn stale_sandbox_settings_are_pinned_back_to_its_own_game() {
    let tmp = TempDir::new("pin-stale");
    let gone = std::env::temp_dir()
        .join("dm-c")
        .join("sandbox")
        .join("steamapps")
        .join("common")
        .join("dota 2 beta")
        .join("game");
    let (game_dir, user_data, file) = make_pin_sandbox(
        tmp.path(),
        true,
        Some(json!({ "dotaGamePath": gone.to_string_lossy(), "uiLang": "ru" })),
    );
    let mut logged = Vec::new();
    let refused = pin_game_path(
        &user_data,
        &game_dir,
        &mut |l| logged.push(l.to_string()),
        None,
    );
    assert_eq!(refused, None);
    assert_eq!(
        read_json(&file)["dotaGamePath"],
        game_dir.to_string_lossy().as_ref()
    );
    assert_eq!(
        read_json(&file)["uiLang"],
        "ru",
        "the rest of the settings stay as they were"
    );
    assert_eq!(logged.len(), 1);
}

#[test]
fn settings_already_on_sandbox_game_are_left_alone() {
    let tmp = TempDir::new("pin-same");
    let (game_dir, user_data, file) = make_pin_sandbox(tmp.path(), true, Some(json!({})));
    fs::write(
        &file,
        json!({ "dotaGamePath": game_dir.to_string_lossy() }).to_string(),
    )
    .unwrap();
    let before = fs::metadata(&file).unwrap().modified().unwrap();
    let before_bytes = fs::read(&file).unwrap();
    assert_eq!(
        pin_game_path(&user_data, &game_dir, &mut |_| {}, None),
        None
    );
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        before,
        "not rewritten"
    );
    assert_eq!(fs::read(&file).unwrap(), before_bytes);
}

#[test]
fn sandbox_seeded_before_version_bump_does_not_open_whats_new() {
    let tmp = TempDir::new("pin-ver");
    let (game_dir, user_data, file) = make_pin_sandbox(tmp.path(), true, Some(json!({})));
    fs::write(
        &file,
        json!({ "dotaGamePath": game_dir.to_string_lossy(), "lastSeenVersion": "2.7.1" })
            .to_string(),
    )
    .unwrap();
    assert_eq!(
        pin_game_path(&user_data, &game_dir, &mut |_| {}, Some("2.8.0")),
        None
    );
    assert_eq!(read_json(&file)["lastSeenVersion"], "2.8.0");
    let before = fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(
        pin_game_path(&user_data, &game_dir, &mut |_| {}, Some("2.8.0")),
        None
    );
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        before,
        "already current, not rewritten"
    );
}

#[test]
fn sandbox_with_no_game_refuses_to_start() {
    let tmp = TempDir::new("pin-nogame");
    let (game_dir, user_data, file) = make_pin_sandbox(
        tmp.path(),
        false,
        Some(json!({ "dotaGamePath": Value::Null })),
    );
    let refused = pin_game_path(&user_data, &game_dir, &mut |_| {}, None).unwrap();
    assert!(refused.contains("sandbox:seed"), "{refused}");
    assert_eq!(
        read_json(&file)["dotaGamePath"],
        Value::Null,
        "nothing was written"
    );
}

#[test]
fn sandbox_with_no_settings_refuses_to_start() {
    let tmp = TempDir::new("pin-nosettings");
    let (game_dir, user_data, file) = make_pin_sandbox(tmp.path(), true, None);
    let refused = pin_game_path(&user_data, &game_dir, &mut |_| {}, None).unwrap();
    assert!(refused.contains("sandbox:seed"), "{refused}");
    assert!(!file.exists());
}

#[test]
fn seed_reset_and_status_leave_sibling_folders_untouched() {
    let tmp = TempDir::new("seed-reset");
    let paths = SandboxPaths::in_root(tmp.path().to_path_buf());
    // Hard-linked real-game siblings like sandbox/gpuinstall and sandbox/gpuigame must never be touched
    let sibling = paths.sandbox.join("gpuinstall");
    fs::create_dir_all(&sibling).unwrap();
    fs::write(sibling.join("keep.txt"), "precious").unwrap();

    let mut buf = Vec::new();
    assert_eq!(seed_in(&paths, "6.7.0", None, true, &mut buf).unwrap(), 0);
    assert!(paths.game.join("dota").join("pak01_dir.vpk").exists());
    assert!(paths.pristine.join("steamapps").exists());
    assert!(paths.user_data.join("settings.json").exists());
    assert_eq!(
        fs::read_to_string(sibling.join("keep.txt")).unwrap(),
        "precious"
    );

    // Simulate a mod installed into dota_russian and verify status + reset
    fs::write(
        paths.game.join("dota_russian").join("pak10_dir.vpk"),
        b"mod",
    )
    .unwrap();
    let mut status_out = Vec::new();
    assert_eq!(status_in(&paths, &mut status_out).unwrap(), 0);
    let status_text = String::from_utf8(status_out).unwrap();
    assert!(
        status_text.contains("mods in dota_russian: 1"),
        "{status_text}"
    );
    assert!(status_text.contains("pristine   yes"), "{status_text}");

    let mut reset_out = Vec::new();
    assert_eq!(reset_in(&paths, "6.7.0", &mut reset_out).unwrap(), 0);
    assert!(!paths
        .game
        .join("dota_russian")
        .join("pak10_dir.vpk")
        .exists());
    assert_eq!(
        fs::read_to_string(sibling.join("keep.txt")).unwrap(),
        "precious"
    );
}

#[test]
fn mod_pak_filter_excludes_valve_voice_pack() {
    assert!(!is_mod_pak_name("pak01_dir.vpk"));
    assert!(!is_mod_pak_name("pak01_dir.vpk.off"));
    assert!(is_mod_pak_name("pak10_dir.vpk"));
    assert!(is_mod_pak_name("pak10_dir.vpk.off"));
    assert!(is_mod_pak_name("pak10_dir.vpk.moff"));
    assert!(!is_mod_pak_name("pak10_000.vpk"));
}

#[test]
fn encode_uri_component_matches_javascript() {
    assert_eq!(
        encode_uri_component("Bare Brewmaster.zip"),
        "Bare%20Brewmaster.zip"
    );
    assert_eq!(
        encode_uri_component("A-Za-z0-9-_.!~*'()"),
        "A-Za-z0-9-_.!~*'()"
    );
}

struct MockHttp {
    files: HashMap<String, Response>,
}

impl Http for MockHttp {
    fn request(
        &self,
        what: &str,
        _method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        _body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.files
            .get(url)
            .cloned()
            .ok_or_else(|| format!("{what}: not found"))
    }
}

#[test]
fn download_mods_writes_manifest_and_detects_upstream_hash_change() {
    let tmp = TempDir::new("dl-mods");
    let mods_dir = tmp.path().join("sandbox").join("mods");
    let manifest = tmp.path().join("tools").join("sandbox-mods.json");
    let catalog = json!({
        "tools": [{ "name": "Tool", "file": "tool.zip" }],
        "heroes": [
            { "name": "One", "file": "One Mod.zip" },
            { "name": "Two", "file": "pak10_dir.vpk" },
            { "name": "Three", "file": "pak11_dir.vpk" }
        ],
        "shaders": [{ "name": "S", "file": "pak10_dir.vpk" }]
    });
    let base = "https://example.test";
    let mut files = HashMap::new();
    files.insert(
        format!("{base}/assets/files/heroes/One%20Mod.zip"),
        Response {
            status: 200,
            body: b"zip-bytes".to_vec(),
        },
    );
    files.insert(
        format!("{base}/assets/files/heroes/pak10_dir.vpk"),
        Response {
            status: 200,
            body: b"hero-vpk".to_vec(),
        },
    );
    files.insert(
        format!("{base}/assets/files/shaders/pak10_dir.vpk"),
        Response {
            status: 404,
            body: Vec::new(),
        },
    );
    let http = MockHttp { files };

    let mut out = Vec::new();
    download_mods_with(
        tmp.path(),
        &mods_dir,
        &manifest,
        base,
        &catalog,
        &http,
        &mut out,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("+ heroes/One Mod.zip"), "{text}");
    assert!(text.contains("+ heroes/pak10_dir.vpk"), "{text}");
    assert!(!text.contains("Three"), "capped at 2 per category");
    assert!(text.contains("x shaders/pak10_dir.vpk: HTTP 404"), "{text}");
    assert!(mods_dir.join("heroes__One Mod.zip").exists());
    assert!(mods_dir.join("heroes__pak10_dir.vpk").exists());

    let saved = read_json(&manifest);
    assert_eq!(saved["mods"].as_array().unwrap().len(), 2);
    assert_eq!(saved["mods"][0]["sha256"], sha256_hex(b"zip-bytes"));

    // Second run uses cache and notices if the file hash differs from manifest
    fs::write(mods_dir.join("heroes__One Mod.zip"), b"different").unwrap();
    let mut out2 = Vec::new();
    download_mods_with(
        tmp.path(),
        &mods_dir,
        &manifest,
        base,
        &catalog,
        &http,
        &mut out2,
    )
    .unwrap();
    let text2 = String::from_utf8(out2).unwrap();
    assert!(
        text2.contains("! heroes/One Mod.zip: sha256 changed upstream"),
        "{text2}"
    );
    assert!(text2.contains("= heroes/pak10_dir.vpk (cached)"), "{text2}");
}
