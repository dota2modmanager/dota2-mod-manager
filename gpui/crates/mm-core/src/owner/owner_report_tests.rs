//! The report as it leaves, over an owner whose every source holds what PRIVACY.md says does not go:
//! the home folder in each spelling, Steam IDs, and who is signed in with Discord. No test touches
//! a real game or the network.

use std::sync::Arc;

use base64::Engine;
use serde_json::{json, Value};

use super::{pack, pack_crash};
use crate::owner::{Options, Owner, Shell};

const NAME: &str = "Vasya Pupkin";
const DISCORD_ID: &str = "123456789012345678";
const HANDLE: &str = "abc0123xyz";
const STEAM_IDS: [&str; 3] = ["76561198012345678", "[U:1:52079950]", "STEAM_0:1:26039975"];
const OWN_MOD: &str = "My Secret Pudge";

/// A line with all of it, as a log would hold it.
fn dirty() -> String {
    let home = crate::diagnostics::home_dir().unwrap();
    let slashes = home.replace('\\', "/");
    let escaped = home.replace('\\', "\\\\");
    let upper = home.to_uppercase();
    let short = std::path::Path::new(&home).parent().unwrap().join("CD06~1");
    format!(
        "open {home}/a, {slashes}/b, {escaped}/c, {upper}/d, {}/e by {NAME} {DISCORD_ID} {HANDLE} {}",
        short.display(),
        STEAM_IDS.join(" ")
    )
}

/// The window's answers, as full of it as the files.
struct Told;
impl Shell for Told {
    fn event(&self, _: &str, _: Vec<Value>) {}
    fn request(&self, method: &str, _: Vec<Value>) -> Result<Value, String> {
        Ok(match method {
            "win.report" => json!({
                "windows": [{ "title": dirty() }], "displays": [dirty()], "gpu": { "name": dirty() },
                "updater": { "available": true, "lastError": dirty() },
            }),
            _ => Value::Null,
        })
    }
}

struct Fixture {
    o: Arc<Owner>,
    root: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.o.settled();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!("mm-report-{}", uuid::Uuid::new_v4().simple()));
    let (ud, dota) = (root.join("ud"), root.join("game").join("dota"));
    for dir in [ud.join("logs"), dota.join("cfg"), root.join("game").join("dota_russian")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let dirty = dirty();
    let write = |file: std::path::PathBuf, text: String| std::fs::write(file, text).unwrap();
    std::fs::write(dota.join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
    write(dota.join("gameinfo.gi"), format!("// {dirty}\n"));
    write(dota.join("gameinfo_branchspecific.gi"), format!("// {dirty}\n"));
    write(dota.join("cfg").join("boot.vcfg"), format!("\"x\" \"{dirty}\"\n"));
    write(dota.join("console.log"), format!("{dirty}\n[ResourceSystem] missing models/x.vmdl_c\n"));
    write(root.join("game").join("dota_russian").join(format!("{NAME} {}.vpk", STEAM_IDS[0])), String::new());
    write(ud.join(format!("{NAME}.txt")), String::new());
    write(
        ud.join("settings.json"),
        json!({
            "dotaGamePath": root.join("game").to_string_lossy(), "resourceCompilerPath": dirty, "somethingNew": [dirty],
            "matchModeToken": "k3y-of-the-match", "downloadProxy": "http://proxy.example:8080",
            "account": {
                "id": DISCORD_ID, "username": NAME, "handle": HANDLE, "authors": [NAME],
                "avatar": "data:image/png;base64,QVZBVEFS",
            },
        })
        .to_string(),
    );
    write(
        ud.join("manifest.json"),
        json!({
            "installed": [{ "id": "1", "name": OWN_MOD, "categoryId": "heroes", "files": [], "sourceFile": dirty }],
            "presets": [{ "id": "p", "name": "p", "modIds": [], "source": { "author": NAME, "file": dirty } }],
        })
        .to_string(),
    );
    write(
        ud.join("crashes.json"),
        json!([{
            "at": "2026-12-23T10:00:00Z", "version": "9.9.9", "thread": "main",
            "text": format!("cannot open D:\\Hidden Games\\{OWN_MOD}.vpk: {OWN_MOD}; {dirty}\n  at crates/mm-core/src/x.rs:3\nnote: {dirty}"),
            "frames": "app.exe+0x10 D:\\Hidden Games\\foo.dll+0x20",
        }])
        .to_string(),
    );
    let o = Owner::start(
        Options {
            user_data: ud.clone(),
            app_version: "9.9.9".into(),
            app_root: ud.clone(),
            downloads: ud.clone(),
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(|| false),
            now: crate::net_fetch::now_ms,
        },
        Arc::new(Told),
    );
    // after the start, which writes lines of its own
    let log = ud.join("logs").join(crate::app_log::LOG_FILE);
    write(log.clone(), format!("{dirty}\ninstalled {OWN_MOD} from D:\\Hidden Games\\x.vpk\n"));
    write(std::path::PathBuf::from(format!("{}.1", log.display())), format!("{dirty}\n"));
    // the cut to 2000 characters falls inside the home folder
    let home = crate::diagnostics::home_dir().unwrap();
    let long = format!("{}{home}", "x".repeat(2000 - home.chars().count() + 1));
    for text in [dirty, long] {
        o.invoke("diag:rendererError", &[json!(text)]).unwrap().unwrap();
    }
    Fixture { o, root }
}

/// What of it is still in a text, whatever the case and the slashes.
fn left_in(text: &str) -> Vec<String> {
    let flat = |s: &str| {
        let mut out = String::new();
        for c in s.to_lowercase().replace('\\', "/").chars() {
            if c != '/' || !out.ends_with('/') {
                out.push(c);
            }
        }
        out
    };
    let home = flat(&crate::diagnostics::home_dir().unwrap());
    // the home folder cut one letter short is still the person's name
    let cut = home[..home.char_indices().next_back().unwrap().0].to_string();
    let mut gone = vec![cut, "cd06~1".into(), flat(NAME), DISCORD_ID.into(), HANDLE.into(), "qvzbvefs".into()];
    gone.extend(["k3y-of-the-match".into(), "proxy.example".into()]);
    gone.extend(STEAM_IDS.iter().map(|s| flat(s)));
    let text = flat(text);
    gone.retain(|g| text.contains(g.as_str()));
    gone
}

fn header(h: &str) -> Value {
    serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(h).unwrap()).unwrap()
}

#[test]
fn no_file_of_a_report_holds_who_sent_it() {
    let f = fixture();
    let p = pack(&f.o, &json!({ "note": "it does not work", "discord": false })).unwrap();
    let names: Vec<&str> = p.entries.iter().map(|(n, _)| n.as_str()).collect();
    for name in [
        "SUMMARY.txt",
        "REPORT.md",
        "report.json",
        "manifest.json",
        "crashes.json",
        "app.log",
        "app.previous.log",
        "dota/console.log",
        "dota/boot.vcfg",
        "dota/gameinfo.gi",
        "dota/gameinfo_branchspecific.gi",
        "mod-folder-listing.txt",
        "userdata-listing.txt",
    ] {
        assert!(names.contains(&name), "{name} is not in {names:?}");
    }
    for (name, bytes) in &p.entries {
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(left_in(&text), Vec::<String>::new(), "in {name}:\n{text}");
        if name.ends_with(".json") {
            serde_json::from_str::<Value>(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    let file = |name: &str| String::from_utf8(p.entries.iter().find(|(n, _)| n == name).unwrap().1.clone()).unwrap();
    let report: Value = serde_json::from_str(&file("report.json")).unwrap();
    assert_eq!(report["settings"]["account"], json!({ "signedIn": true }));
    assert_eq!(report["settings"]["matchModeToken"], "<set>");
    assert_eq!(report["settings"]["downloadProxy"], "<set>");
    assert!(file("dota/console.log").contains("missing models/x.vmdl_c"), "what helps stays");
}

#[test]
fn the_discord_name_goes_in_the_header_and_only_with_the_box_ticked() {
    let f = fixture();
    let sent = |discord: Value| {
        let p = pack(&f.o, &json!({ "note": "it does not work", "discord": discord })).unwrap();
        assert!(p.entries.iter().all(|(_, b)| !String::from_utf8_lossy(b).contains(NAME)));
        header(&p.header)
    };
    assert_eq!(sent(json!(true))["discord"], NAME);
    for off in [json!(false), Value::Null] {
        let h = sent(off);
        assert_eq!(left_in(&h.to_string()), Vec::<String>::new());
    }
}

#[test]
fn a_crash_sent_on_its_own_holds_no_path_and_no_name() {
    let f = fixture();
    let p = pack_crash(&f.o).unwrap().unwrap();
    let head = header(&p.header);
    let mut texts: Vec<(String, String)> =
        p.entries.iter().map(|(n, b)| (n.clone(), String::from_utf8(b.clone()).unwrap())).collect();
    texts.push(("the header".into(), head.to_string()));
    texts.push(("the first line".into(), p.first_line.clone()));
    for (name, text) in &texts {
        assert_eq!(left_in(text), Vec::<String>::new(), "in {name}:\n{text}");
        for gone in ["Hidden Games", OWN_MOD] {
            assert!(!text.contains(gone), "{gone} stayed in {name}:\n{text}");
        }
    }
    let crash: Value = serde_json::from_str(&texts[0].1).unwrap();
    assert!(crash[0]["text"].as_str().unwrap().contains("\n  at crates/mm-core/src/x.rs:3\n"), "{crash}");
    assert_eq!(crash[0]["frames"], "app.exe+0x10 foo.dll+0x20");
    assert_eq!(head["signature"], super::signature("x\n  at crates/mm-core/src/x.rs:3"));
}
