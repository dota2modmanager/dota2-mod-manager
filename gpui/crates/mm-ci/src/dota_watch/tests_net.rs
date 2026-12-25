//! Canned-network tests for dota-diff, dota-watch and patch-impact, plus real local-socket tests
//! for UreqHttp error formatting and secret-URL redaction.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::diff_io::{self, GAMETRACKING_REPO};
use super::http::{Http, Response, UreqHttp};
use super::patch_impact;
use super::watch::{self, WatchEnv, TITLE};

const SHA_1: &str = "1111111111111111111111111111111111111111";
const SHA_2: &str = "2222222222222222222222222222222222222222";
const SHA_3: &str = "3333333333333333333333333333333333333333";

#[derive(Debug, Clone)]
struct RecordedCall {
    what: String,
    method: String,
    url: String,
    body: Option<String>,
}

struct FakeHttp {
    routes: HashMap<(String, String), Result<Response, String>>,
    calls: RefCell<Vec<RecordedCall>>,
}

impl FakeHttp {
    fn new() -> Self {
        Self { routes: HashMap::new(), calls: RefCell::new(Vec::new()) }
    }

    fn on(&mut self, method: &str, url: impl Into<String>, status: u16, body: impl Into<Vec<u8>>) {
        self.routes.insert((method.into(), url.into()), Ok(Response { status, body: body.into() }));
    }

    fn on_json(&mut self, method: &str, url: impl Into<String>, status: u16, val: &Value) {
        self.on(method, url, status, serde_json::to_vec(val).unwrap());
    }

    fn on_err(&mut self, method: &str, url: impl Into<String>, err: impl Into<String>) {
        self.routes.insert((method.into(), url.into()), Err(err.into()));
    }

    fn calls(&self) -> Vec<RecordedCall> {
        self.calls.borrow().clone()
    }
}

impl Http for FakeHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.calls.borrow_mut().push(RecordedCall {
            what: what.into(),
            method: method.into(),
            url: url.into(),
            body: body.map(|b| String::from_utf8_lossy(b).into_owned()),
        });
        match self.routes.get(&(method.into(), url.into())) {
            Some(Ok(res)) => Ok(res.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(format!("{what}: unexpected request {method} {url}")),
        }
    }
}

fn raw_url(sha: &str, rel: &str) -> String {
    format!("https://raw.githubusercontent.com/{GAMETRACKING_REPO}/{sha}/{rel}")
}

fn commits_url(page: usize) -> String {
    format!("https://api.github.com/repos/{GAMETRACKING_REPO}/commits?per_page=100&page={page}")
}

/// Seed GameTracking commits (6944 at SHA_1, 6952 at SHA_2) and their tracked files.
fn seed_gametracking(http: &mut FakeHttp, critical_rename: bool) {
    http.on_json(
        "GET",
        commits_url(1),
        200,
        &json!([
            { "sha": SHA_2, "commit": { "message": "6952 | 6 files", "author": { "date": "2026-10-07T17:50:35Z" } } },
            { "sha": SHA_1, "commit": { "message": "6944 | 4 files", "author": { "date": "2026-10-05T20:33:26Z" } } },
        ]),
    );
    let gi_a = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame_Language\tdota_*LANGUAGE*\n\t\t\tGame\tdota\n\t\t}\n\t}\n}\n";
    let gi_b = if critical_rename {
        gi_a.replace("Game_Language", "Game_AudioLanguage")
    } else {
        gi_a.to_string()
    };
    let pak_a = "models/heroes/pudge/pudge/old.vtex_c CRC:00aaaaaaaa size:10\npanorama/layout/hud/hud.vxml_c CRC:0011111111 size:20\n";
    let pak_b = "models/heroes/pudge/pudge/new.vtex_c CRC:00bbbbbbbb size:11\npanorama/layout/hud/hud.vxml_c CRC:0033333333 size:21\n";
    let eng_a = "game_language\nmod\n";
    let eng_b = if critical_rename { "game_audiolanguage\nmod\n" } else { eng_a };

    for (sha, ver, gi, pak, eng) in [
        (SHA_1, "ClientVersion=6944\n", gi_a, pak_a, eng_a),
        (SHA_2, "ClientVersion=6952\n", gi_b.as_str(), pak_b, eng_b),
    ] {
        http.on("GET", raw_url(sha, "game/dota/steam.inf"), 200, ver.as_bytes());
        http.on("GET", raw_url(sha, "game/dota/gameinfo.gi"), 200, gi.as_bytes());
        http.on("GET", raw_url(sha, "game/dota/gameinfo_branchspecific.gi"), 200, b"same\n");
        http.on("GET", raw_url(sha, "game/dota/pak01_dir.txt"), 200, pak.as_bytes());
        http.on("GET", raw_url(sha, "game/bin/win64/engine2_strings.txt"), 200, eng.as_bytes());
    }
}

fn env_with(token: &str, webhook: &str) -> WatchEnv {
    WatchEnv { repo: "o/r".into(), token: token.into(), webhook: webhook.into() }
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("mm-ci-dwnet-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

#[test]
fn watch_nothing_new_stops_without_writing() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, false);
    http.on_json(
        "GET",
        "https://api.github.com/repos/o/r/issues?state=open&per_page=100",
        200,
        &json!([{ "number": 7, "title": TITLE, "body": watch::issue_body(6952, SHA_2) }]),
    );
    let mut out = Vec::new();
    let code = watch::run_with(&[], &http, &env_with("tok", ""), &mut out).unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.trim(), "nothing new: the issue has 6952, GameTracking's newest is 6952");
    assert!(http.calls().iter().all(|c| c.method == "GET"));
}

#[test]
fn watch_first_run_creates_issue_comments_then_patches_in_order() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, false);
    http.on_json("GET", "https://api.github.com/repos/o/r/issues?state=open&per_page=100", 200, &json!([]));
    http.on_json("POST", "https://api.github.com/repos/o/r/issues", 201, &json!({ "number": 42 }));
    http.on_json(
        "POST",
        "https://api.github.com/repos/o/r/issues/42/comments",
        201,
        &json!({ "html_url": "https://github.com/o/r/issues/42#issuecomment-1" }),
    );
    http.on_json("PATCH", "https://api.github.com/repos/o/r/issues/42", 200, &json!({ "number": 42 }));

    let mut out = Vec::new();
    let code = watch::run_with(&[], &http, &env_with("tok", ""), &mut out).unwrap();
    assert_eq!(code, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "reported 6944 -> 6952 in #42");

    let writes: Vec<(String, String)> = http
        .calls()
        .into_iter()
        .filter(|c| c.method != "GET")
        .map(|c| (c.method, c.url))
        .collect();
    assert_eq!(
        writes,
        vec![
            ("POST".into(), "https://api.github.com/repos/o/r/issues".into()),
            ("POST".into(), "https://api.github.com/repos/o/r/issues/42/comments".into()),
            ("PATCH".into(), "https://api.github.com/repos/o/r/issues/42".into()),
        ]
    );
}

#[test]
fn watch_new_build_on_existing_issue_comments_then_patches_body() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, false);
    http.on_json(
        "GET",
        "https://api.github.com/repos/o/r/issues?state=open&per_page=100",
        200,
        &json!([{ "number": 225, "title": TITLE, "body": watch::issue_body(6944, SHA_1) }]),
    );
    http.on_json(
        "POST",
        "https://api.github.com/repos/o/r/issues/225/comments",
        201,
        &json!({ "html_url": "https://github.com/o/r/issues/225#issuecomment-9" }),
    );
    http.on_json("PATCH", "https://api.github.com/repos/o/r/issues/225", 200, &json!({ "number": 225 }));

    let mut out = Vec::new();
    let code = watch::run_with(&[], &http, &env_with("tok", ""), &mut out).unwrap();
    assert_eq!(code, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "reported 6944 -> 6952 in #225");

    let writes: Vec<RecordedCall> = http.calls().into_iter().filter(|c| c.method != "GET").collect();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].method, "POST");
    assert!(writes[0].url.ends_with("/issues/225/comments"));
    assert_eq!(writes[1].method, "PATCH");
    assert!(writes[1].url.ends_with("/issues/225"));
    assert!(writes[1].body.as_deref().unwrap().contains(&format!("<!-- dota-watch last=6952 sha={SHA_2} -->")));
}

#[test]
fn watch_dry_prints_comment_and_discord_preview_without_writes() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, true);
    http.on_json("GET", "https://api.github.com/repos/o/r/issues?state=open&per_page=100", 200, &json!([]));

    let mut out = Vec::new();
    let code = watch::run_with(&["--dry".into()], &http, &env_with("tok", "https://discord.example/hook"), &mut out).unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("## Dota 6944 \u{2192} 6952"));
    assert!(text.contains("[discord] Dota 6952 changed what the mod patch is built from:"));
    assert!(!text.contains("::warning::no GH_TOKEN"));
    assert!(http.calls().iter().all(|c| c.method == "GET"));
}

#[test]
fn watch_no_token_prints_comment_and_warning_without_writing() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, false);

    let mut out = Vec::new();
    let code = watch::run_with(&[], &http, &env_with("", ""), &mut out).unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("## Dota 6944 \u{2192} 6952"));
    assert!(text.contains("::warning::no GH_TOKEN, so nothing was written"));
    assert!(http.calls().iter().all(|c| c.method == "GET" && !c.url.contains("/issues")));
}

#[test]
fn watch_critical_change_with_and_without_webhook() {
    let hook_url = "https://discord.example/api/webhooks/1/secret-token";
    // with webhook
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, true);
    http.on_json("GET", "https://api.github.com/repos/o/r/issues?state=open&per_page=100", 200, &json!([{ "number": 9, "title": TITLE, "body": watch::issue_body(6944, SHA_1) }]));
    http.on_json("POST", "https://api.github.com/repos/o/r/issues/9/comments", 201, &json!({ "html_url": "https://github.com/o/r/issues/9#c1" }));
    http.on_json("PATCH", "https://api.github.com/repos/o/r/issues/9", 200, &json!({ "number": 9 }));
    http.on("POST", hook_url, 204, b"");

    let mut out = Vec::new();
    watch::run_with(&[], &http, &env_with("tok", hook_url), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("reported 6944 -> 6952 in #9"));
    assert!(text.contains("maintainer messaged on Discord"));
    assert!(!text.contains(hook_url));
    let discord_call = http.calls().into_iter().find(|c| c.url == hook_url).unwrap();
    assert_eq!(discord_call.what, "the Discord webhook");
    let body: Value = serde_json::from_str(discord_call.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["allowed_mentions"], json!({ "parse": [] }));
    assert!(body["content"].as_str().unwrap().contains("https://github.com/o/r/issues/9#c1"));

    // without webhook
    let mut http2 = FakeHttp::new();
    seed_gametracking(&mut http2, true);
    http2.on_json("GET", "https://api.github.com/repos/o/r/issues?state=open&per_page=100", 200, &json!([{ "number": 9, "title": TITLE, "body": watch::issue_body(6944, SHA_1) }]));
    http2.on_json("POST", "https://api.github.com/repos/o/r/issues/9/comments", 201, &json!({ "html_url": "https://github.com/o/r/issues/9#c1" }));
    http2.on_json("PATCH", "https://api.github.com/repos/o/r/issues/9", 200, &json!({ "number": 9 }));

    let mut out2 = Vec::new();
    watch::run_with(&[], &http2, &env_with("tok", ""), &mut out2).unwrap();
    let text2 = String::from_utf8(out2).unwrap();
    assert!(text2.contains("::warning::the update reaches the patch and RADAR_DISCORD_WEBHOOK is not set, so nobody was messaged"));
}

#[test]
fn patch_impact_keeps_earlier_builds_when_listing_fails_halfway_and_exits_zero() {
    let dir = temp("halfway");
    let catalog_path = dir.0.join("mod-paths.json");
    let out_path = dir.0.join("patch-impact.json");
    std::fs::write(
        &catalog_path,
        json!({
            "mods": {
                "huds/HUD": { "name": "HUD", "categoryId": "huds", "styleLabel": null, "dirs": { "panorama/layout": ["a.vxml_c"] } }
            }
        })
        .to_string(),
    )
    .unwrap();

    let mut http = FakeHttp::new();
    http.on_json(
        "GET",
        commits_url(1),
        200,
        &json!([
            { "sha": SHA_3, "commit": { "message": "6997 | c", "author": { "date": "2026-11-26T00:00:00Z" } } },
            { "sha": SHA_2, "commit": { "message": "6996 | b", "author": { "date": "2026-11-25T00:00:00Z" } } },
            { "sha": SHA_1, "commit": { "message": "6995 | a", "author": { "date": "2026-11-24T00:00:00Z" } } },
        ]),
    );
    http.on("GET", raw_url(SHA_1, "game/dota/pak01_dir.txt"), 200, b"panorama/layout/a.vxml_c CRC:00000001 size:10\n");
    http.on("GET", raw_url(SHA_2, "game/dota/pak01_dir.txt"), 200, b"panorama/layout/a.vxml_c CRC:00000002 size:11\n");
    http.on_err("GET", raw_url(SHA_3, "game/dota/pak01_dir.txt"), "pak01_dir.txt: connection reset");

    let args = [
        "--catalog",
        catalog_path.to_str().unwrap(),
        "--state",
        out_path.to_str().unwrap(),
        "--out",
        out_path.to_str().unwrap(),
    ]
    .map(String::from);

    let mut out = Vec::new();
    let code = patch_impact::run_with(&args, &http, "", &mut out).unwrap();
    assert_eq!(code, 0, "patch-impact never fails its job");
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("6995 -> 6996: 1 catalog mod(s) reached"), "{text}");
    assert!(text.contains("::warning::patch-impact.json stopped, the builds compared before this are kept:"), "{text}");

    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(saved["last"]["build"], 6996);
    assert_eq!(saved["builds"].as_array().unwrap().len(), 1);
    assert_eq!(saved["builds"][0]["build"], 6996);
}

#[test]
fn patch_impact_logs_wrote_once() {
    let dir = temp("once");
    let catalog_path = dir.0.join("mod-paths.json");
    let out_path = dir.0.join("patch-impact.json");
    std::fs::write(&catalog_path, json!({ "mods": {} }).to_string()).unwrap();

    let mut http = FakeHttp::new();
    http.on_json(
        "GET",
        commits_url(1),
        200,
        &json!([
            { "sha": SHA_2, "commit": { "message": "6996 | b", "author": { "date": "2026-11-25T00:00:00Z" } } },
            { "sha": SHA_1, "commit": { "message": "6995 | a", "author": { "date": "2026-11-24T00:00:00Z" } } },
        ]),
    );
    http.on("GET", raw_url(SHA_1, "game/dota/pak01_dir.txt"), 200, b"a.txt CRC:00000001 size:10\n");
    http.on("GET", raw_url(SHA_2, "game/dota/pak01_dir.txt"), 200, b"a.txt CRC:00000002 size:11\n");

    let args = ["--catalog", catalog_path.to_str().unwrap(), "--out", out_path.to_str().unwrap()].map(String::from);
    let mut out = Vec::new();
    let code = patch_impact::run_with(&args, &http, "", &mut out).unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("wrote ")).count(), 1, "{text}");
}

#[test]
fn dota_diff_cli_text_and_json() {
    let mut http = FakeHttp::new();
    seed_gametracking(&mut http, true);

    let mut out = Vec::new();
    let code = diff_io::run_with(&[], &http, "", &mut out).unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("Dota 6944 -> 6952  (2026-10-05 -> 2026-10-07)"));
    assert!(text.contains("! gameinfo.gi search paths changed."));
    assert!(text.contains("! engine search-path keys: -game_language +game_audiolanguage"));

    let mut out_json = Vec::new();
    let code2 = diff_io::run_with(&["--json".into()], &http, "", &mut out_json).unwrap();
    assert_eq!(code2, 0);
    let parsed: Value = serde_json::from_slice(&out_json).unwrap();
    assert_eq!(parsed["from"]["build"], 6944);
    assert_eq!(parsed["to"]["build"], 6952);
    assert_eq!(parsed["pak"]["counts"]["modified"], 1);
}

#[test]
fn ureq_http_names_where_and_why_on_failure_and_never_leaks_secret_url() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = listener.local_addr().unwrap().port();
    drop(listener);

    let client = UreqHttp::new();
    let err = client
        .request("the build list", "GET", &format!("http://127.0.0.1:{dead_port}/"), &[], None)
        .unwrap_err();
    assert!(err.starts_with("the build list: "), "expected label prefix, got: {err}");

    let secret_url = format!("http://127.0.0.1:{dead_port}/api/webhooks/999/top-secret-token");
    let secret_err = client.request("the Discord webhook", "POST", &secret_url, &[], Some(b"{}")).unwrap_err();
    // no message on these two: a failing one would print the address it is about
    assert!(secret_err.starts_with("the Discord webhook: "));
    assert!(!secret_err.contains("top-secret-token"));

    let ok_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ok_port = ok_listener.local_addr().unwrap().port();
    let srv = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = ok_listener.accept() {
            let mut req = [0u8; 512];
            let _ = stream.read(&mut req);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        }
    });
    let res = client.request("local test", "GET", &format!("http://127.0.0.1:{ok_port}/"), &[], None).unwrap();
    let _ = srv.join();
    assert_eq!(res.status, 200);
    assert_eq!(res.latin1(), "hello");
}
