//! The release commands against a made-up GitHub, Discord, bucket, mirror and VirusTotal, and the
//! HTTP client against a server on this machine.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::state::{required_assets, ANNOUNCED};
use super::{gate, mirror, preflight, virustotal, watch, World};
use crate::dota_watch::http::{Http, Response, UreqHttp};
use crate::package::release::{make_temp_dir, TempDirGuard};

type Answer = Box<dyn Fn(&str, &str) -> Option<(u16, Vec<u8>)>>;

struct Fake {
    answer: Answer,
    /// "METHOD url" of every request, and its body.
    asked: RefCell<Vec<(String, String)>>,
}

impl Fake {
    fn new(answer: impl Fn(&str, &str) -> Option<(u16, Vec<u8>)> + 'static) -> Self {
        Self { answer: Box::new(answer), asked: RefCell::default() }
    }

    fn sent(&self, start: &str) -> Vec<String> {
        self.asked.borrow().iter().filter(|(r, _)| r.starts_with(start)).map(|(_, b)| b.clone()).collect()
    }
}

impl Http for Fake {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        let body = String::from_utf8_lossy(body.unwrap_or_default()).into_owned();
        self.asked.borrow_mut().push((format!("{method} {url}"), body));
        match (self.answer)(method, url) {
            Some((status, body)) => Ok(Response { status, body }),
            None => Err(format!("{what}: connection failed")),
        }
    }

    fn head_with(&self, what: &str, url: &str, headers: &[(&str, &str)]) -> Result<(u16, Option<u64>), String> {
        let res = self.request(what, "HEAD", url, headers, None)?;
        Ok((res.status, std::str::from_utf8(&res.body).ok().and_then(|s| s.parse().ok())))
    }
}

fn ok(v: Value) -> Option<(u16, Vec<u8>)> {
    Some((200, v.to_string().into_bytes()))
}

/// Runs `f` with a world of these variables; the clock moves only when something sleeps.
fn world<T>(http: &Fake, vars: &[(&str, &str)], dir: PathBuf, f: impl FnOnce(&World) -> T) -> T {
    let env = |name: &str| vars.iter().find(|(k, _)| *k == name).map_or_else(String::new, |(_, v)| v.to_string());
    let clock = std::cell::Cell::new(1_000_000i64);
    let sleep = |ms: u64| clock.set(clock.get() + ms as i64);
    let now = || clock.get();
    f(&World { http, env: &env, sleep: &sleep, now_ms: &now, dir })
}

fn text(out: Vec<u8>) -> String {
    String::from_utf8(out).unwrap()
}

const SHA: &str = "abcdef0123456789";

fn gate_world(compare: &'static str, conclusion: Option<&'static str>) -> Fake {
    Fake::new(move |_, url| {
        if url.ends_with(&format!("/repos/o/r/compare/main...{SHA}")) {
            return ok(json!({ "status": compare }));
        }
        let root = crate::repo::repo_root().unwrap();
        let runs: Vec<Value> = gate::required_checks(&root, "release")
            .unwrap()
            .iter()
            .map(|n| {
                let status = if conclusion.is_some() { "completed" } else { "queued" };
                json!({ "id": 1, "name": n, "status": status, "conclusion": conclusion })
            })
            .collect();
        ok(json!({ "total_count": runs.len(), "check_runs": runs }))
    })
}

fn gate_run(fake: &Fake, args: &[&str], vars: &[(&str, &str)]) -> (Result<u8, String>, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let root = crate::repo::repo_root().unwrap();
    let mut vars = vars.to_vec();
    vars.push(("GITHUB_REPOSITORY", "o/r"));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = world(fake, &vars, PathBuf::new(), |w| gate::run(&args, &root, w, &mut out, &mut err));
    (code, text(out), text(err))
}

#[test]
fn the_gate_passes_waits_and_refuses_with_the_old_exit_codes() {
    let (code, out, _) = gate_run(&gate_world("behind", Some("success")), &[SHA], &[]);
    assert_eq!(code, Ok(0));
    assert!(out.starts_with("abcdef0 is on main\npass  passed: test, "), "{out}");
    let (code, _, err) = gate_run(&gate_world("diverged", Some("success")), &[SHA], &[]);
    assert_eq!(code, Ok(1));
    assert!(err.contains("abcdef0 is not on main (compare says \"diverged\")"));
    let (code, _, err) = gate_run(&gate_world("identical", Some("failure")), &[SHA], &[]);
    assert_eq!(code, Ok(1));
    assert!(err.contains("::error::abcdef0 did not pass test (failure)"));
    assert_eq!(gate_run(&gate_world("identical", None), &[SHA, "--once"], &[]).0, Ok(2));
    let waited = gate_world("identical", None);
    let (code, _, err) = gate_run(&waited, &[SHA], &[("GATE_TIMEOUT_MINUTES", "2")]);
    assert_eq!(code, Ok(1));
    assert!(err.contains("after 2 minutes still waiting on test, "), "{err}");
    assert!(waited.asked.borrow().len() > 4);
    for bad in [&["v6.7.0"][..], &[], &["--once", SHA]] {
        assert_eq!(gate_run(&gate_world("identical", None), bad, &[]).0, Ok(64));
    }
}

#[test]
fn a_compare_github_could_not_answer_fails_the_release() {
    let fake = Fake::new(|_, _| Some((404, b"Not Found".to_vec())));
    let failed = gate_run(&fake, &[SHA], &[]).0.unwrap_err();
    assert!(failed.contains("HTTP 404 Not Found"), "{failed}");
    assert!(gate_run(&Fake::new(|_, _| None), &[SHA], &[]).0.is_err());
}

const HOOK: &str = "https://discord.example/api/webhooks/1/very-private";

fn checkout(version: &str) -> (PathBuf, TempDirGuard) {
    let dir = make_temp_dir("mm-preflight-").unwrap();
    std::fs::write(dir.join("package.json"), json!({ "version": version }).to_string()).unwrap();
    std::fs::write(dir.join("CHANGELOG.md"), "## 6.2.0\n\n### Highlights\n\n- **One.** Two.\n").unwrap();
    std::fs::write(dir.join("CHANGELOG.ru.md"), "## 6.2.0\n\n### Главное\n\n- **Раз.** Два.\n").unwrap();
    (dir.clone(), TempDirGuard(dir))
}

fn preflight_run(fake: &Fake, vars: &[(&str, &str)], package: &str) -> (Result<u8, String>, String) {
    let (dir, _guard) = checkout(package);
    let mut out = Vec::new();
    let code = world(fake, vars, dir, |w| preflight::run(w, &mut out));
    (code, text(out))
}

fn preflight_world(published: bool, state: &'static str, hook: u16) -> Fake {
    Fake::new(move |_, url| {
        if url == HOOK {
            return Some((hook, json!({ "id": "1", "name": "Releases" }).to_string().into_bytes()));
        }
        if url.contains("/releases/tags/") {
            return if published { ok(json!({ "draft": false })) } else { Some((404, Vec::new())) };
        }
        if url.contains("/actions/workflows/") {
            return ok(json!({ "state": state }));
        }
        Some((200, b"<Key>updates/latest.yml</Key><Size>1</Size>".to_vec()))
    })
}

const KEYS: [(&str, &str); 6] = [
    ("TAG", "v6.2.0"),
    ("BETA", "false"),
    ("DISCORD_WEBHOOK_URL", HOOK),
    ("R2_ACCOUNT_ID", "a"),
    ("R2_ACCESS_KEY_ID", "b"),
    ("R2_SECRET_ACCESS_KEY", "c"),
];

#[test]
fn the_preflight_passes_when_everything_after_publishing_will_work() {
    let (code, out) = preflight_run(&preflight_world(false, "active", 200), &KEYS, "6.2.0");
    assert_eq!(code, Ok(0), "{out}");
    for line in [
        "ok      package.json carries 6.2.0",
        "ok      v6.2.0 is not published yet",
        "ok      the Discord webhook answers (Releases)",
        "ok      the update mirror's bucket answers (1 object(s) under updates/)",
        "ok      release-watch.yml is active",
        "\n\neverything after publishing has what it needs\n",
    ] {
        assert!(out.contains(line), "{line} in {out}");
    }
}

#[test]
fn the_preflight_refuses_what_would_break_and_never_shows_the_webhook() {
    let (code, out) = preflight_run(&preflight_world(true, "disabled_inactivity", 404), &KEYS[..3], "6.1.0");
    assert_eq!(code, Ok(1));
    for line in [
        "::error::the tag says 6.2.0 and package.json says 6.1.0",
        "::error::v6.2.0 is already published",
        "::error::the Discord webhook answers HTTP 404",
        "::error::the R2 keys are not set",
        "::error::virustotal.yml is disabled_inactivity",
        "6 thing(s) would break after publishing.",
    ] {
        assert!(out.contains(line), "{line} in {out}");
    }
    assert!(!out.contains("very-private"));
    let mut beta = KEYS;
    beta[1] = ("BETA", "true");
    beta[2] = ("DISCORD_WEBHOOK_URL", "");
    let (code, out) = preflight_run(&preflight_world(false, "active", 200), &beta, "6.2.0");
    assert_eq!(code, Ok(0));
    assert!(out.contains("::warning::DISCORD_WEBHOOK_URL is not set"));
    assert!(out.ends_with("(1 warning(s) for a beta)\n"), "{out}");
}

#[test]
fn the_preflight_does_not_take_an_error_for_a_tag_nobody_published() {
    for status in [401, 403, 500] {
        let fine = preflight_world(false, "active", 200);
        let fake = Fake::new(move |method, url| {
            if url.contains("/releases/tags/") { Some((status, Vec::new())) } else { (fine.answer)(method, url) }
        });
        let (code, out) = preflight_run(&fake, &KEYS, "6.2.0");
        assert_eq!(code, Ok(1), "{out}");
        assert!(out.contains(&format!("::error::GitHub answered HTTP {status} about v6.2.0")), "{out}");
        assert!(!out.contains("is not published yet"), "{out}");
    }
}

fn release(tag: &str, extra: Value) -> Value {
    let assets: Vec<Value> = required_assets()
        .iter()
        .map(|n| json!({ "name": n, "size": 3, "browser_download_url": format!("https://gh.example/{tag}/{n}") }))
        .collect();
    let mut r = json!({ "id": 7, "tag_name": tag, "draft": false, "prerelease": false, "assets": assets,
        "published_at": "2026-11-01T10:00:00Z", "html_url": "https://gh.example/r", "body": "Notes." });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

/// The mirror serving `version`, the bucket holding a stale beta, and the release's files.
fn mirror_world(version: &'static str) -> Fake {
    Fake::new(move |method, url| {
        if url.contains("api.github.com") {
            return ok(json!([release("v6.2.0", json!({}))]));
        }
        if url.starts_with("https://cdn.") {
            let feed = format!("version: {version}\n").into_bytes();
            return Some((200, if method == "HEAD" { b"3".to_vec() } else { feed }));
        }
        if url.starts_with("https://gh.example/") {
            return Some((200, if url.ends_with(".json") { b"{\"platforms\":{}}".to_vec() } else { b"abc".to_vec() }));
        }
        let listed = b"<Key>updates/Dota-2-Mod-Manager-Setup-beta.exe</Key><Size>3</Size>".to_vec();
        Some((200, if method == "GET" { listed } else { Vec::new() }))
    })
}

fn mirror_run(fake: &Fake, args: &[&str]) -> (Result<u8, String>, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = world(fake, &KEYS, PathBuf::new(), |w| mirror::run(&args, w, &mut out, &mut err));
    (code, text(out))
}

#[test]
fn the_mirror_is_checked_without_writing_and_brought_up_with_current() {
    let fake = mirror_world("6.1.0");
    let (code, out) = mirror_run(&fake, &["--check"]);
    assert_eq!(code, Ok(1));
    assert!(out.contains("  WRONG  latest.yml\n") && out.contains("  ok     Dota-2-Mod-Manager.AppImage\n"), "{out}");
    assert!(fake.asked.borrow().iter().all(|(r, _)| r.starts_with("GET ") || r.starts_with("HEAD ")));

    let fake = mirror_world("6.2.0");
    let (code, out) = mirror_run(&fake, &["--current"]);
    assert_eq!(code, Ok(0), "{out}");
    assert_eq!(fake.sent("PUT ").len(), 12);
    assert_eq!(fake.sent("DELETE ").len(), 1);
    assert!(out.contains("\n12 of 12 files in place\n"), "{out}");

    let fake = mirror_world("6.2.0");
    assert_eq!(mirror_run(&fake, &["--current", "--dry"]).0, Ok(0));
    assert!(fake.sent("PUT ").is_empty() && fake.sent("DELETE ").is_empty());
    assert_eq!(mirror_run(&mirror_world("6.2.0"), &["nonsense"]).0, Ok(1));
}

#[test]
fn a_mirror_that_still_serves_the_old_release_is_red() {
    assert_eq!(mirror_run(&mirror_world("6.1.0"), &["--current"]).0, Ok(1));
}

#[test]
fn a_missing_file_is_a_warning_and_a_red_run_and_no_keys_stop_it() {
    let fake = Fake::new(|method, url| {
        if url.contains("/releases/tags/") {
            return ok(release("v6.2.0", json!({ "assets": [] })));
        }
        Some((200, if method == "GET" { Vec::new() } else { b"3".to_vec() }))
    });
    let (code, out) = mirror_run(&fake, &["v6.2.0"]);
    assert_eq!(code, Ok(1));
    assert!(out.contains("::warning::skipped latest.yml: v6.2.0 carries no latest.yml"), "{out}");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = ["6.2.0".to_string()];
    let none = world(&fake, &[], PathBuf::new(), |w| mirror::run(&args, w, &mut out, &mut err));
    assert!(none.unwrap_err().contains("R2 credentials are not set"));
}

#[test]
fn nothing_is_removed_when_a_file_did_not_arrive_and_the_run_is_red() {
    for args in [["6.2.0"], ["--current"]] {
        let fine = mirror_world("6.2.0");
        let fake = Fake::new(move |method, url| {
            if url.contains("/releases/tags/") {
                return ok(release("v6.2.0", json!({})));
            }
            if url.starts_with("https://gh.example/") && url.ends_with("-Setup.exe") {
                return Some((500, Vec::new()));
            }
            (fine.answer)(method, url)
        });
        let (code, out) = mirror_run(&fake, &args);
        assert_eq!(code, Ok(1), "{out}");
        assert_eq!(fake.sent("PUT ").len(), 11, "{out}");
        assert!(fake.sent("DELETE ").is_empty(), "{out}");
        assert!(out.contains("nothing is removed, because 1 file(s) could not be put in place"), "{out}");
    }
}

fn watch_world(releases: Value) -> Fake {
    Fake::new(move |method, url| {
        if url.ends_with("releases?per_page=30") {
            return ok(releases.clone());
        }
        if url.contains("workflows/release.yml/runs") {
            return ok(json!({ "workflow_runs": [{ "id": 5, "head_branch": "v6.2.0", "status": "completed",
                "run_attempt": 1, "html_url": "u" }] }));
        }
        if url.contains("/jobs?") {
            return ok(json!({ "jobs": [{ "name": "notify", "conclusion": "failure" }] }));
        }
        if url.contains("virustotal.yml/runs") {
            return ok(json!({ "workflow_runs": [] }));
        }
        if url.starts_with("https://cdn.") {
            let feed = b"version: 6.2.0\n".to_vec();
            return Some((200, if method == "HEAD" { b"3".to_vec() } else { feed }));
        }
        Some((204, Vec::new()))
    })
}

fn watch_run(fake: &Fake, args: &[&str]) -> (Result<u8, String>, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = world(fake, &KEYS, PathBuf::new(), |w| watch::run(&args, w, &mut out, &mut err));
    (code, text(out))
}

#[test]
fn the_watch_looks_without_changing_and_repairs_when_asked() {
    let fake = watch_world(json!([release("v6.2.0", json!({}))]));
    let (code, out) = watch_run(&fake, &[]);
    assert_eq!(code, Ok(1));
    for line in [
        "::error::v6.2.0 was never announced in Discord",
        "::error::v6.2.0 has no Mac images yet",
        "::error::v6.2.0: nothing ran the antivirus check",
    ] {
        assert!(out.contains(line), "{line} in {out}");
    }
    assert!(fake.sent("POST ").is_empty() && fake.sent("PATCH ").is_empty());

    let fake = watch_world(json!([release("v6.2.0", json!({}))]));
    let (code, out) = watch_run(&fake, &["--repair"]);
    assert_eq!(code, Ok(0), "{out}");
    assert_eq!(fake.sent(&format!("POST {HOOK}?wait=true")).len(), 1);
    assert_eq!(fake.sent("PATCH ")[0], json!({ "body": format!("Notes.\n\n{ANNOUNCED}\n") }).to_string());
    assert_eq!(fake.sent("POST https://api.github.com").len(), 2, "the Mac jobs and the antivirus check");
    assert!(out.contains("fixed: asked for the antivirus check on v6.2.0"));
}

#[test]
fn a_watch_with_nothing_published_is_red() {
    let (code, out) = watch_run(&watch_world(json!([])), &["--repair"]);
    assert_eq!(code, Ok(1));
    assert_eq!(out, "::error::GitHub lists no published release\n");
    assert!(watch_run(&Fake::new(|_, _| Some((403, b"no".to_vec()))), &[]).0.is_err());
}

#[test]
fn virustotal_uploads_what_it_has_not_seen_and_goes_red_on_many_engines() {
    let fake = Fake::new(|_, url| {
        if url.contains("/files/") {
            return Some((404, Vec::new()));
        }
        if url.contains("/analyses/") {
            return ok(json!({ "data": { "attributes": { "status": "completed", "stats": { "malicious": 4, "undetected": 60 } } } }));
        }
        ok(json!({ "data": { "id": "an-analysis" } }))
    });
    let (dir, _guard) = checkout("6.2.0");
    let edited = RefCell::new(String::new());
    let gh = |args: &[&str]| -> Result<Vec<u8>, String> {
        if args.contains(&"--jq") {
            let assets = json!([{ "name": "SHA256SUMS", "id": 1 }, { "name": "a.exe", "id": 2 }]);
            return Ok(json!({ "body": "Notes.", "assets": assets }).to_string().into_bytes());
        }
        if args[0] == "release" {
            *edited.borrow_mut() = std::fs::read_to_string(args[6]).unwrap();
            return Ok(Vec::new());
        }
        let sums = args.last().is_some_and(|a| a.ends_with("/1"));
        Ok(if sums { format!("{}  a.exe\n", "a".repeat(64)).into_bytes() } else { b"bytes".to_vec() })
    };
    let mut out = Vec::new();
    let args = ["v6.2.0".to_string()];
    let vars = [("VIRUSTOTAL_API_KEY", "k")];
    let code = world(&fake, &vars, dir.clone(), |w| virustotal::run(&args, w, &gh, &mut out));
    assert_eq!(code, Ok(1), "{}", text(out.clone()));
    assert!(text(out).contains("::error::4 engines call a file of v6.2.0 malicious"));
    assert!(edited.borrow().contains("| `a.exe` | 64 | 4 of 64 |"));
    assert!(!dir.join("vt-notes.md").exists());
    assert!(fake.sent("POST ")[0].contains("filename=\"a.exe\""));

    let mut out = Vec::new();
    let code = world(&fake, &[], dir, |w| virustotal::run(&args, w, &gh, &mut out));
    assert_eq!(code, Ok(0));
    assert!(text(out).contains("VIRUSTOTAL_API_KEY is not set"));
}

/// One connection per answer; gives back what each request said.
fn server(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let done = std::thread::spawn(move || {
        answers
            .into_iter()
            .map(|answer| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    let said = String::from_utf8_lossy(&got).into_owned();
                    let Some((head, body)) = said.split_once("\r\n\r\n") else { continue };
                    let length = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(str::to_string))
                        .and_then(|l| l.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if body.len() >= length || n == 0 {
                        break;
                    }
                }
                stream.write_all(answer.as_bytes()).unwrap();
                String::from_utf8_lossy(&got).into_owned()
            })
            .collect()
    });
    (url, done)
}

fn reply(status: &str, headers: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\n{headers}Connection: close\r\n\r\n{body}")
}

#[test]
fn a_redirect_is_followed_and_the_authorization_stays_behind() {
    let (there, second) = server(vec![reply("200 OK", "Content-Length: 4\r\n", "file")]);
    let moved = format!("Location: {there}/asset\r\nContent-Length: 0\r\n");
    let (here, first) = server(vec![reply("302 Found", &moved, "")]);
    let auth = [("Authorization", "Bearer private")];
    let res = UreqHttp::for_release().request("download", "GET", &here, &auth, None).unwrap();
    assert_eq!(res.body, b"file");
    assert!(first.join().unwrap()[0].to_ascii_lowercase().contains("authorization:"));
    assert!(!second.join().unwrap()[0].to_ascii_lowercase().contains("authorization:"));
}

#[test]
fn a_download_cut_short_is_an_error_and_a_head_tells_the_length() {
    let (url, done) = server(vec![
        reply("200 OK", "Content-Length: 10\r\n", "half"),
        reply("200 OK", "Content-Length: 1234\r\n", ""),
    ]);
    let http = UreqHttp::for_release();
    assert!(http.request("download", "GET", &url, &[], None).is_err());
    let head = http.head_with("mirror", &url, &[("Cache-Control", "no-cache")]).unwrap();
    assert_eq!(head, (200, Some(1234)));
    assert!(done.join().unwrap()[1].to_ascii_lowercase().contains("cache-control: no-cache"));
}

#[test]
fn an_upload_in_parts_says_its_length_and_arrives_whole() {
    let (url, done) = server(vec![reply("200 OK", "Content-Length: 2\r\n", "ok")]);
    let res = UreqHttp::for_release().post_parts("upload", &url, &[], &[b"one-", b"", b"two-", b"three"]).unwrap();
    assert_eq!(res.status, 200);
    let said = done.join().unwrap().remove(0);
    assert!(said.to_ascii_lowercase().contains("content-length: 13"), "{said}");
    assert!(said.ends_with("one-two-three"), "{said}");
}
