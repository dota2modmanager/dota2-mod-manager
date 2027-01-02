//! Every test from the former `test/gpui-e2e.test.js`, plus real child-process and process-tree
//! termination tests using `cmd /c` (Windows) or `sh -c` (Unix).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::launch::{beside, is_electron, launch, ChildGuard, LaunchOptions, LaunchOutcome};
use super::sandbox::{
    current_platform, fixture_archive, home_in, places_in, seed, settings_for, MOD_CATEGORY_ID,
    MOD_FILE, MOD_NAME,
};
use super::steps::{
    answering_steps, electron_seeding, install_steps, ordinary_window_steps, removal_window_steps,
    remove_steps, seeding_steps,
};
use super::{
    answer_removal, check_updated, difference, installed_at, log_problems, path_after, snapshot,
    untouched, Diff, RemovalEnv, EXIT_CANCELLED, EXIT_WIPE_DATA, SMALLEST_WINDOW,
};
use crate::sandbox::tree::{remove_tree_no_follow, sha1_hex, sha256_hex, vpk_bytes};

fn gpui_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/src")
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../test/fixtures/e2e")
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for i in 0..1000u128 {
            let dir = base.join(format!("gpui-e2e-{tag}-{pid}-{:x}", nanos.wrapping_add(i)));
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

fn all_steps() -> Vec<(&'static str, Vec<Value>)> {
    let as_vec = |v: Value| v.as_array().cloned().unwrap();
    vec![
        ("install", as_vec(install_steps())),
        ("remove", as_vec(remove_steps())),
        ("ordinary", as_vec(ordinary_window_steps())),
        ("removal", as_vec(removal_window_steps())),
        ("seeding", as_vec(seeding_steps(true, true))),
        ("cancel", as_vec(answering_steps(false, false, false, true))),
        (
            "everything",
            as_vec(answering_steps(true, true, true, false)),
        ),
    ]
}

fn read_u16_le(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}

fn read_u32_le(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

#[test]
fn fixture_archive_is_a_zip_of_one_vpk_same_bytes_every_time() {
    let zip = fixture_archive();
    assert_eq!(zip, fixture_archive());
    assert_eq!(&zip[0..4], b"PK\x03\x04");
    let name_len = read_u16_le(&zip, 26) as usize;
    let name = std::str::from_utf8(&zip[30..30 + name_len]).unwrap();
    assert_eq!(name, "pak01_dir.vpk");
    let size = read_u32_le(&zip, 22) as usize;
    let vpk = &zip[30 + name_len..30 + name_len + size];
    assert_eq!(read_u32_le(&zip, 14), crc32fast::hash(vpk));
    assert_eq!(
        read_u32_le(vpk, 0),
        0x55aa_1234,
        "the VPK starts with its signature"
    );
    let end = zip.len() - 22;
    let cd_offset = read_u32_le(&zip, end + 16) as usize;
    assert_eq!(&zip[cd_offset..cd_offset + 4], b"PK\x01\x02");
    assert_eq!(read_u32_le(&zip, cd_offset + 42), 0);
}

#[test]
fn vpk_holds_each_file_under_its_path_with_data_where_tree_says() {
    let buf = vpk_bytes(&[("a/b/one.txt", b"first"), ("two.vsnd_c", b"second")]);
    let mut at = 28usize;
    let word = |at: &mut usize| -> String {
        let end = buf[*at..].iter().position(|&b| b == 0).unwrap() + *at;
        let s = std::str::from_utf8(&buf[*at..end]).unwrap().to_string();
        *at = end + 1;
        s
    };
    let data = 28 + read_u32_le(&buf, 8) as usize;
    let mut found = BTreeMap::new();
    loop {
        let ext = word(&mut at);
        if ext.is_empty() {
            break;
        }
        loop {
            let dir = word(&mut at);
            if dir.is_empty() {
                break;
            }
            loop {
                let name = word(&mut at);
                if name.is_empty() {
                    break;
                }
                let offset = read_u32_le(&buf, at + 8) as usize;
                let length = read_u32_le(&buf, at + 12) as usize;
                let bytes = &buf[data + offset..data + offset + length];
                assert_eq!(read_u32_le(&buf, at), crc32fast::hash(bytes));
                found.insert(
                    format!("{dir}/{name}.{ext}"),
                    String::from_utf8(bytes.to_vec()).unwrap(),
                );
                at += 18;
            }
        }
    }
    assert_eq!(
        found,
        BTreeMap::from([
            ("a/b/one.txt".into(), "first".into()),
            (" /two.vsnd_c".into(), "second".into()),
        ])
    );
    assert_eq!(at, data);
}

#[test]
fn sandbox_has_game_account_answered_settings_and_cached_catalog() {
    let tmp = TempDir::new("seed");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let seeded = seed(&tmp.path().join("box"), &fixtures_dir(), "9.9.9", now).unwrap();
    let read = |p: PathBuf| fs::read_to_string(p).unwrap();
    let settings: Value =
        serde_json::from_str(&read(seeded.places.user_data.join("settings.json"))).unwrap();
    assert_eq!(
        settings["dotaGamePath"],
        seeded.places.game.to_string_lossy().as_ref()
    );
    assert_eq!(
        settings["lastSeenVersion"], "9.9.9",
        "or what is new in it opens over the catalog"
    );
    assert!(read(seeded.places.dota.join("gameinfo.gi"))
        .contains("Game_AudioLanguage\tdota_*LANGUAGE*"));
    assert!(
        read(seeded.places.sandbox.join("config").join("loginusers.vdf"))
            .contains("\"MostRecent\"\t\t\"1\"")
    );
    assert!(seeded.places.lang.join("pak01_dir.vpk").exists());
    let archive = fs::read(
        seeded
            .places
            .user_data
            .join("downloads")
            .join(MOD_CATEGORY_ID)
            .join(MOD_FILE),
    )
    .unwrap();
    assert_eq!(sha256_hex(&archive), seeded.sha256);
    let hashes: Value = serde_json::from_str(&read(
        seeded
            .places
            .user_data
            .join("catalog-cache")
            .join("mod-hashes.json"),
    ))
    .unwrap();
    assert_eq!(
        hashes[format!("{MOD_CATEGORY_ID}/{MOD_FILE}")],
        seeded.sha256
    );
    let meta: Value = serde_json::from_str(&read(
        seeded
            .places
            .user_data
            .join("catalog-cache")
            .join("meta.json"),
    ))
    .unwrap();
    assert!(now.saturating_sub(meta["fetchedAt"].as_u64().unwrap()) < 60_000);
}

#[test]
fn preview_that_cannot_be_drawn_is_kept_where_window_looks_on_every_system() {
    let tmp = TempDir::new("preview");
    let win = home_in(Path::new("box"), "win32");
    assert_eq!(
        win.cache,
        win.env
            .iter()
            .find(|(k, _)| *k == "LOCALAPPDATA")
            .unwrap()
            .1
    );
    let mac = home_in(Path::new("box"), "darwin");
    assert_eq!(
        mac.cache,
        mac.env
            .iter()
            .find(|(k, _)| *k == "HOME")
            .unwrap()
            .1
            .join("Library")
            .join("Caches")
    );
    let lin = home_in(Path::new("box"), "linux");
    assert_eq!(
        lin.cache,
        lin.env
            .iter()
            .find(|(k, _)| *k == "XDG_CACHE_HOME")
            .unwrap()
            .1
    );

    let folder = "dota2-mod-manager-gpui";
    let data_rs = fs::read_to_string(app_src().join("data.rs")).unwrap();
    assert!(
        data_rs.contains(&format!("base.join(\"{folder}\")")),
        "the window keeps its pictures elsewhere now"
    );
    let seeded = seed(&tmp.path().join("box"), &fixtures_dir(), "9.9.9", 1000).unwrap();
    let previews_dir = home_in(&seeded.places.sandbox, current_platform())
        .cache
        .join(folder)
        .join("previews");
    let kept: Vec<String> = fs::read_dir(previews_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        kept,
        vec![sha1_hex(
            b"assets/previews/heroes/Brewmaster%20E2E%20Fixture.webp"
        )]
    );
}

#[test]
fn sandbox_answers_every_question_app_asks_at_start() {
    let answers = settings_for(Path::new("game"), "1.0.0");
    let offers = fs::read_to_string(app_src().join("start_offers.rs")).unwrap();
    let mut asked = HashSet::new();
    let mut rest = offers.as_str();
    while let Some(pos) = rest.find("settings[\"") {
        rest = &rest[pos + "settings[\"".len()..];
        if let Some(end) = rest.find("\"]") {
            let key = &rest[..end];
            if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                asked.insert(key.to_string());
            }
        }
    }
    assert!(
        asked.len() >= 3,
        "start_offers.rs no longer reads its answers the way this test does"
    );
    for key in &asked {
        assert!(
            answers.get(key).is_some(),
            "e2e/sandbox.rs does not answer {key}"
        );
    }
    assert_eq!(
        answers["supportPrompt"]["state"], "done",
        "the third start asks for support"
    );
    assert_eq!(
        answers["supportPrompt"]["launches"], 0,
        "a run that updates an older version is over before the third start"
    );
}

fn collect_rs_except_hands(dir: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_except_hands(&path, out);
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.ends_with(".rs") && !name.starts_with("hands") {
                out.push(fs::read_to_string(&path).unwrap());
            }
        }
    }
}

fn extract_ident_after(text: &str, prefix: &str, allow_hyphen: bool) -> HashSet<String> {
    let mut found = HashSet::new();
    let mut rest = text;
    while let Some(pos) = rest.find(prefix) {
        rest = &rest[pos + prefix.len()..];
        let trimmed = rest.trim_start();
        let after_fmt = trimmed.strip_prefix("format!(").unwrap_or(trimmed);
        let Some(after_q) = after_fmt.strip_prefix('"') else {
            continue;
        };
        let len = after_q
            .bytes()
            .take_while(|&b| b.is_ascii_alphanumeric() || b == b'_' || (allow_hyphen && b == b'-'))
            .count();
        if len > 0 {
            found.insert(after_q[..len].to_string());
        }
    }
    found
}

#[test]
fn every_name_the_steps_use_is_one_the_window_gives() {
    let mut sources = Vec::new();
    collect_rs_except_hands(&app_src(), &mut sources);
    let text = sources.join("\n");
    let mut given = extract_ident_after(&text, "Mark::new(", true);
    for id in extract_ident_after(&text, "tab(", true) {
        if id.starts_with("t-") {
            given.insert(id);
        }
    }
    for id in extract_ident_after(&text, "=> ", false) {
        if id.starts_with("opt") {
            given.insert(id);
        }
    }
    for (list, steps) in all_steps() {
        for step in steps {
            let Some(what) = step.get("what").and_then(Value::as_str) else {
                continue;
            };
            if what.ends_with('*') {
                continue;
            }
            let head = what.split(':').next().unwrap();
            assert!(
                given.contains(head),
                "{list}: nothing in gpui/app/src is named {what}"
            );
        }
    }
}

#[test]
fn every_step_is_one_the_hands_know_and_says_what_it_is_for() {
    let rust = fs::read_to_string(app_src().join("hands_steps.rs")).unwrap();
    for (list, steps) in all_steps() {
        for s in steps {
            let act = s["do"].as_str().unwrap();
            let has_act = rust
                .lines()
                .any(|l| l.contains(&format!("\"{act}\"")) && l.contains("=> Act::"));
            assert!(has_act, "{list}: {act}");
            assert!(
                s.get("name").and_then(Value::as_str).is_some() || act == "picture",
                "{list}: a step without a name: {s}"
            );
            for key in s.as_object().unwrap().keys() {
                assert!(
                    key == "do" || key == "name" || rust.contains(&format!("\"{key}\"")),
                    "{list}: the hands do not read \"{key}\""
                );
            }
        }
    }
}

#[test]
fn my_mods_row_is_scrolled_for_and_install_is_pressed_in_smallest_window() {
    for (list, steps) in all_steps() {
        for step in steps {
            let what = step.get("what").and_then(Value::as_str).unwrap_or("");
            let act = step.get("do").and_then(Value::as_str).unwrap_or("");
            if what.starts_with("row") && matches!(act, "wait" | "set" | "click") {
                assert_eq!(
                    step.get("seek").and_then(Value::as_bool),
                    Some(true),
                    "{list}: \"{}\" fails on a small screen",
                    step["name"]
                );
            }
        }
    }
    let zoom = fs::read_to_string(app_src().join("zoom").join("mod.rs")).unwrap();
    let expected = format!(
        "const SMALLEST: (f32, f32) = ({}., {}.)",
        SMALLEST_WINDOW[0], SMALLEST_WINDOW[1]
    );
    assert!(
        zoom.contains(&expected),
        "the smallest window is another one now (expected {expected})"
    );
}

#[test]
fn install_is_clicked_and_only_installed_state_after_it_passes() {
    let steps = install_steps();
    let arr = steps.as_array().unwrap();
    let click = arr
        .iter()
        .position(|s| s["do"] == "click" && s["what"] == "mod-install")
        .unwrap();
    assert!(click > 0);
    let next = &arr[click + 1];
    assert_eq!(next["do"], "wait");
    assert_eq!(next["what"], "mod-remove");
    assert!(!next.get("soft").and_then(Value::as_bool).unwrap_or(false));
    assert!(!next
        .get("optional")
        .and_then(Value::as_bool)
        .unwrap_or(false));
}

#[test]
fn electron_seeding_script_names_the_fixture_and_its_channels() {
    let script = electron_seeding();
    assert!(script.contains("window.api.mods.install("));
    assert!(script.contains("window.api.mods.setEnabled(r.record.id, false)"));
    assert!(script.contains("window.api.settings.set('favorites'"));
    assert!(script.contains("window.api.update.version()"));
    assert!(script.contains(MOD_NAME));
    assert!(script.contains(MOD_FILE));
}

#[test]
fn folder_snapshot_notices_added_removed_changed_and_ignores_app_notes() {
    let tmp = TempDir::new("snap");
    let put = |name: &str, text: &str| fs::write(tmp.path().join(name), text).unwrap();
    put("pak01_dir.vpk", "valve");
    put("keep.txt", "same");
    let before = snapshot(tmp.path());
    assert!(untouched(&difference(&before, &snapshot(tmp.path()))));
    put("pak01_dir.vpk", "modded");
    put("pak10_dir.vpk.off", "mod");
    fs::remove_file(tmp.path().join("keep.txt")).unwrap();
    // the names mm-core gives its two notes (installer_files.rs)
    let rust = fs::read_to_string(
        gpui_root()
            .join("crates")
            .join("mm-core")
            .join("src")
            .join("install")
            .join("installer_files.rs"),
    )
    .unwrap();
    for key in ["OWNERSHIP_FILE", "README_FILE"] {
        let marker = format!("{key}: &str = \"");
        let after = rust.split(&marker).nth(1).unwrap();
        let name = after.split('"').next().unwrap();
        put(name, "note");
    }
    assert_eq!(
        difference(&before, &snapshot(tmp.path())),
        Diff {
            added: vec!["pak10_dir.vpk.off".into()],
            removed: vec!["keep.txt".into()],
            changed: vec!["pak01_dir.vpk".into()],
        }
    );
}

#[test]
fn run_fails_on_write_jail_panic_or_our_error_and_nothing_else() {
    let out = "mods:install: write jail: D:/Steam/x.json is outside d:\\box";
    let panic = "thread 'main' panicked at gpui/app/src/main.rs:1:2:";
    let ours = "[2026-12-22T10:00:00Z ERROR mm_gpui::hands] hands: no steps";
    let dead = "No handler registered for 'mods:instal'";
    let joined = [
        out,
        panic,
        ours,
        dead,
        "[2026-12-22T10:00:00Z ERROR gpui] vsync",
        "[x WARN  mm_gpui] catalog: offline",
    ]
    .join("\n");
    let found = log_problems(Some(&joined));
    assert_eq!(found.escaped, vec![out]);
    assert_eq!(found.panicked, vec![panic]);
    assert_eq!(found.errors, vec![ours, dead]);
    let empty = log_problems(None);
    assert!(empty.escaped.is_empty() && empty.panicked.is_empty() && empty.errors.is_empty());
}

#[test]
fn command_line_names_files_and_update_may_move_app() {
    let argv = |s: &[&str]| s.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    assert_eq!(
        path_after(&argv(&["--app", "x"]), "--app").unwrap(),
        Some(PathBuf::from(modkit::game::resolve("x")))
    );
    assert_eq!(
        path_after(&argv(&["--app", "x"]), "--upgrade").unwrap(),
        None
    );
    assert!(path_after(&argv(&["--app", "--keep"]), "--app").is_err());
    assert_eq!(
        installed_at(Path::new("old.exe"), "L", |_| true),
        PathBuf::from("old.exe")
    );
    assert_eq!(
        installed_at(Path::new("old.exe"), "L", |_| false),
        Path::new("L")
            .join("Programs")
            .join("dota2-mod-manager")
            .join("Dota 2 Mod Manager.exe")
    );
    // where installer.nsi puts a first install
    let nsi = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../installer/windows/installer.nsi"),
    )
    .unwrap();
    assert!(nsi.contains(r#"StrCpy $INSTDIR "$LOCALAPPDATA\Programs\dota2-mod-manager""#));
}

#[test]
fn electron_release_is_told_by_its_code_beside_it() {
    let has = |target: &str| {
        let want = PathBuf::from(target);
        move |p: &Path| p == want
    };
    assert!(is_electron(
        Path::new("/a/app"),
        has("/a/resources/app.asar")
    ));
    assert!(is_electron(
        Path::new("/A.app/Contents/MacOS/app"),
        has("/A.app/Contents/Resources/app.asar")
    ));
    assert!(!is_electron(Path::new("/a/app"), |_| false));
}

#[test]
fn exit_codes_match_removal_window_and_installer() {
    let rust = fs::read_to_string(
        gpui_root()
            .join("crates")
            .join("mm-core")
            .join("src")
            .join("install")
            .join("uninstall.rs"),
    )
    .unwrap();
    assert!(rust.contains(&format!("UNINSTALL_CANCELLED: i32 = {EXIT_CANCELLED};")));
    assert!(rust.contains(&format!("UNINSTALL_WIPE_DATA: i32 = {EXIT_WIPE_DATA};")));
}

struct FakeRemoval {
    exits: HashMap<&'static str, i32>,
    paks_after: HashMap<&'static str, Vec<String>>,
    lang: Diff,
    game: Diff,
    launched: Vec<(String, LaunchOptions)>,
    verdicts: HashMap<String, bool>,
    last: String,
}

impl FakeRemoval {
    fn new(exits: &[(&'static str, i32)], paks_after: &[(&'static str, Vec<&str>)]) -> Self {
        let empty = || Diff {
            added: vec![],
            removed: vec![],
            changed: vec![],
        };
        Self {
            exits: exits.iter().copied().collect(),
            paks_after: paks_after
                .iter()
                .map(|(k, v)| (*k, v.iter().map(|s| (*s).to_string()).collect()))
                .collect(),
            lang: empty(),
            game: empty(),
            launched: Vec::new(),
            verdicts: HashMap::new(),
            last: String::new(),
        }
    }
}

impl RemovalEnv for FakeRemoval {
    fn start(&mut self, label: &str, opts: LaunchOptions) -> Result<LaunchOutcome, String> {
        self.launched.push((label.to_string(), opts));
        self.last = label.to_string();
        Ok(LaunchOutcome {
            result: Some(json!({ "steps": [{ "name": "x", "ok": true }] })),
            exit_code: self.exits.get(label).copied(),
            error: None,
            timed_out: false,
            seconds: 0.1,
        })
    }
    fn check(&mut self, name: &str, ok: bool, _detail: &str) -> bool {
        self.verdicts.insert(name.to_string(), ok);
        ok
    }
    fn window_steps(&mut self, launched: &LaunchOutcome, _label: &str) -> bool {
        launched.result.is_some()
    }
    fn paks(&mut self) -> Vec<String> {
        self.paks_after
            .get(self.last.as_str())
            .cloned()
            .unwrap_or_else(|| vec!["pak30_dir.vpk".into()])
    }
    fn lang_changes(&mut self) -> Diff {
        self.lang.clone()
    }
    fn game_changes(&mut self) -> Diff {
        self.game.clone()
    }
}

const GOOD_EXITS: [(&str, i32); 3] = [
    ("6-uninstall-cancel", 3),
    ("7-uninstall-keep", 0),
    ("8-uninstall-everything", 4),
];

#[test]
fn removal_window_is_answered_three_ways_in_order() {
    let mut env = FakeRemoval::new(&GOOD_EXITS, &[("8-uninstall-everything", vec![])]);
    assert!(answer_removal(&mut env).unwrap());
    let labels: Vec<&str> = env.launched.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(
        labels,
        [
            "5-install-again",
            "6-uninstall-cancel",
            "7-uninstall-keep",
            "8-uninstall-everything"
        ]
    );
    let removal_flags: Vec<bool> = env
        .launched
        .iter()
        .map(|(_, o)| o.args.iter().any(|a| a == "--uninstall") && o.stays)
        .collect();
    assert_eq!(removal_flags, [false, true, true, true]);
    let last_buttons: Vec<&str> = env.launched[1..]
        .iter()
        .map(|(_, o)| {
            o.steps
                .as_ref()
                .unwrap()
                .as_array()
                .unwrap()
                .last()
                .unwrap()["what"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(
        last_buttons,
        ["uninstallNo", "uninstallYes", "uninstallYes"]
    );
    let ticked: Vec<Vec<bool>> = env.launched[1..]
        .iter()
        .map(|(_, o)| {
            o.steps
                .as_ref()
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s["do"] == "set")
                .map(|s| s["on"].as_bool().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(
        ticked,
        vec![
            vec![false, false, false],
            vec![false, false, false],
            vec![true, true, true]
        ]
    );
}

#[test]
fn every_wrong_answer_from_removal_window_fails_and_says_which() {
    let run_case = |mut env: FakeRemoval, failing: &str| {
        let ok = answer_removal(&mut env).unwrap();
        assert!(!ok, "{failing}");
        assert_eq!(env.verdicts.get(failing), Some(&false), "{failing}");
    };

    run_case(
        FakeRemoval::new(
            &[
                ("6-uninstall-cancel", 0),
                ("7-uninstall-keep", 0),
                ("8-uninstall-everything", 4),
            ],
            &[],
        ),
        "Cancel tells the uninstaller to stop (exit 3)",
    );
    run_case(
        FakeRemoval::new(&GOOD_EXITS, &[("6-uninstall-cancel", vec![])]),
        "and touches nothing",
    );
    run_case(
        FakeRemoval::new(
            &[
                ("6-uninstall-cancel", 3),
                ("7-uninstall-keep", 4),
                ("8-uninstall-everything", 4),
            ],
            &[],
        ),
        "nothing ticked: the uninstaller goes on and keeps the app data (exit 0)",
    );
    run_case(
        FakeRemoval::new(&GOOD_EXITS, &[("7-uninstall-keep", vec![])]),
        "and the mod stays in the game",
    );
    run_case(
        FakeRemoval::new(
            &[
                ("6-uninstall-cancel", 3),
                ("7-uninstall-keep", 0),
                ("8-uninstall-everything", 0),
            ],
            &[],
        ),
        "everything ticked: the uninstaller is told to take the app data too (exit 4)",
    );
    let mut lang_dirty = FakeRemoval::new(&GOOD_EXITS, &[]);
    lang_dirty.lang.added.push("pak30_dir.vpk".into());
    run_case(
        lang_dirty,
        "on disk: the language folder is exactly as it was before the first launch",
    );
    let mut game_dirty = FakeRemoval::new(&GOOD_EXITS, &[]);
    game_dirty.game.changed.push("gameinfo.gi".into());
    run_case(
        game_dirty,
        "and the game's own files are as the sandbox seeded them",
    );
    run_case(
        FakeRemoval::new(&GOOD_EXITS, &[("5-install-again", vec![])]),
        "on disk: the mod is back, switched on",
    );
}

#[test]
fn after_update_new_version_must_say_its_version_and_keep_favourite() {
    let fav = vec![format!("{MOD_CATEGORY_ID}|{MOD_NAME}")];
    let verdict = |reported: Option<&str>, favorites: &[String]| {
        let mut seen = Vec::new();
        let ok = check_updated(
            |n, p, _| {
                seen.push(n.to_string());
                p
            },
            reported,
            Some("5.9.0"),
            "6.0.0",
            favorites,
        );
        (ok, seen)
    };
    assert!(verdict(Some("6.0.0"), &fav).0);
    assert!(!verdict(Some("5.9.0"), &fav).0);
    let (ok, seen) = verdict(Some("6.0.0"), &[]);
    assert!(!ok);
    assert_eq!(seen.len(), 2, "both are reported even when the first fails");
}

#[test]
fn launch_runs_fake_program_captures_log_and_reads_answer() {
    let tmp = TempDir::new("fake-launch");
    let places = places_in(&tmp.path().join("box"));
    fs::create_dir_all(&places.user_data).unwrap();
    let out = tmp.path().join("out");
    fs::create_dir_all(&out).unwrap();

    #[cfg(windows)]
    let (prog, args) = (
        PathBuf::from("cmd"),
        vec!["/c".into(), "echo fake-log-line & exit /b 0".into()],
    );
    #[cfg(not(windows))]
    // sh would refuse the --write-jail that every launch puts first
    let (prog, args) = (PathBuf::from("echo"), vec!["fake-log-line".into()]);

    let hands_file = places.sandbox.join("hands").join("fake.json");
    fs::create_dir_all(hands_file.parent().unwrap()).unwrap();
    fs::write(
        beside(&hands_file, ".answer.json"),
        json!({ "done": true, "steps": [{ "name": "ok", "ok": true, "detail": "", "ms": 1 }] })
            .to_string(),
    )
    .unwrap();

    let res = launch(
        &prog,
        &places,
        &out,
        "fake",
        &LaunchOptions {
            args,
            timeout_ms: 10_000,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(res.exit_code, Some(0));
    assert!(!res.timed_out);
    assert!(res.result.is_some());
    let log = fs::read_to_string(out.join("fake.log")).unwrap();
    assert!(log.contains("fake-log-line"), "{log}");
}

#[test]
fn launch_missing_program_fails_immediately() {
    let tmp = TempDir::new("missing-launch");
    let places = places_in(&tmp.path().join("box"));
    fs::create_dir_all(&places.sandbox).unwrap();
    let out = tmp.path().join("out");
    fs::create_dir_all(&out).unwrap();

    let missing = tmp.path().join("does-not-exist-e2e-bin");
    let res = launch(
        &missing,
        &places,
        &out,
        "missing",
        &LaunchOptions {
            timeout_ms: 5000,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!res.timed_out);
    assert!(
        res.error
            .as_deref()
            .is_some_and(|e| e.starts_with("could not start ")),
        "{:?}",
        res.error
    );
}

#[test]
fn child_guard_stops_running_process_tree_on_drop() {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/c", "ping -n 30 127.0.0.1 >nul"]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 30"]).process_group(0);
        c
    };
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let guard = ChildGuard::new(child);
    std::thread::sleep(Duration::from_millis(150));
    drop(guard);
    // Once dropped, the process must be gone (not left hanging for 30s).
    #[cfg(windows)]
    {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            !text.contains(&pid.to_string()),
            "process {pid} survived: {text}"
        );
    }
    #[cfg(not(windows))]
    {
        let alive = Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success());
        assert!(!alive, "process {pid} survived");
    }
}

#[test]
fn a_log_that_is_not_all_utf8_still_shows_its_panic() {
    let file = std::env::temp_dir().join(format!("mm-ci-e2e-log-{}", std::process::id()));
    std::fs::write(&file, b"\xcf\xf0\xe8 driver says\nthread 'main' panicked at app.rs:1\n").unwrap();
    let text = super::launch::read_if_there(&file);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(super::checks::log_problems(text.as_deref()).panicked.len(), 1);
}
