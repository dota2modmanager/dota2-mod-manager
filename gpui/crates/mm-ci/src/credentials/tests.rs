//! Tests for `check-credentials`: ported from `test/credentials-check.test.js`, plus panic-safe
//! temp SSH key cleanup, typed `HttpError::Unreachable` vs `Other`, R2 caching and `radar` JSON format.

use std::cell::{Cell, RefCell};
use std::net::TcpListener;
use std::path::PathBuf;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use indexmap::IndexMap;
use serde_json::{json, Value};

use super::checks::{
    check_all, check_one, check_r2, zone_id_from_workflow, CheckResult, CredIo, HttpReply,
    DEFAULT_REPO, KNOWN_CHECKS,
};
use super::ssh::with_temp_key_file;
use super::{render_status_json, run_with};
use crate::dota_watch::http::{Http, HttpError, Response, UreqHttp};
use crate::r2::client::R2Client;

struct Call {
    key: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct MockIo {
    routes: Vec<(String, Result<HttpReply, HttpError>)>,
    calls: RefCell<Vec<Call>>,
    ssh_reply: RefCell<Option<Result<String, HttpError>>>,
    google_reply: RefCell<Option<Result<String, HttpError>>>,
    r2_reply: RefCell<Option<Result<CheckResult, HttpError>>>,
    r2_count: Cell<usize>,
    r2_yml: Option<String>,
    repo: String,
}

impl MockIo {
    fn new(routes: Vec<(&str, Result<HttpReply, HttpError>)>) -> Self {
        Self {
            routes: routes
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            calls: RefCell::new(Vec::new()),
            ssh_reply: RefCell::new(None),
            google_reply: RefCell::new(None),
            r2_reply: RefCell::new(None),
            r2_count: Cell::new(0),
            r2_yml: None,
            repo: DEFAULT_REPO.into(),
        }
    }

    fn header(&self, call_idx: usize, name: &str) -> Option<String> {
        self.calls.borrow()[call_idx]
            .headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

impl CredIo for MockIo {
    fn http(
        &self,
        _what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<HttpReply, HttpError> {
        let key = format!("{method} {url}");
        self.calls.borrow_mut().push(Call {
            key: key.clone(),
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            body: body.unwrap_or_default().to_vec(),
        });
        for (needle, reply) in &self.routes {
            if key.contains(needle) {
                return reply.clone();
            }
        }
        Ok(HttpReply {
            status: 404,
            json: None,
        })
    }

    fn google(&self, _key_json: &str) -> Result<String, HttpError> {
        self.google_reply
            .borrow()
            .clone()
            .unwrap_or_else(|| Ok("ya29.tok".into()))
    }

    fn ssh(&self, _private_key: &str) -> Result<String, HttpError> {
        self.ssh_reply
            .borrow()
            .clone()
            .unwrap_or_else(|| Ok(String::new()))
    }

    fn r2(&self, _env: &IndexMap<String, String>) -> Result<CheckResult, HttpError> {
        self.r2_count.set(self.r2_count.get() + 1);
        self.r2_reply.borrow().clone().unwrap_or_else(|| {
            Ok(CheckResult {
                state: "ok".into(),
                detail: "lists the mirror bucket".into(),
                expires: None,
            })
        })
    }

    fn r2_workflow_text(&self) -> Option<String> {
        self.r2_yml.clone()
    }

    fn repo(&self) -> &str {
        &self.repo
    }
}

fn env_of(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn reply(status: u16, json: Option<Value>) -> Result<HttpReply, HttpError> {
    Ok(HttpReply { status, json })
}

fn cf_ok() -> Result<HttpReply, HttpError> {
    reply(
        200,
        Some(
            json!({ "success": true, "result": { "status": "active", "expires_on": "2027-01-01T00:00:00Z" } }),
        ),
    )
}

fn cf_good() -> Result<HttpReply, HttpError> {
    reply(200, Some(json!({ "success": true, "result": [] })))
}

fn cf_denied() -> Result<HttpReply, HttpError> {
    reply(
        403,
        Some(json!({ "success": false, "errors": [{ "message": "Authentication error" }] })),
    )
}

fn cf_env() -> IndexMap<String, String> {
    env_of(&[
        ("CLOUDFLARE_API_TOKEN", "cf-token-value"),
        ("CLOUDFLARE_ACCOUNT_ID", "acct"),
        ("CLOUDFLARE_ZONE_ID", "b1b7154350d99e0812859bbc6d775806"),
    ])
}

#[test]
fn every_secret_in_the_registry_has_a_check() {
    let root = crate::repo::repo_root().unwrap();
    let raw = std::fs::read_to_string(root.join(".github/credentials.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let secrets = val["secrets"].as_object().unwrap();
    let unchecked: Vec<&str> = secrets
        .keys()
        .map(String::as_str)
        .filter(|name| !KNOWN_CHECKS.contains(name))
        .collect();
    assert!(
        unchecked.is_empty(),
        "listed in .github/credentials.json with no check in mm-ci: {}",
        unchecked.join(", ")
    );
}

#[test]
fn cloudflare_token_ok_with_expiry_and_catches_missing_pages_or_purge() {
    let io = MockIo::new(vec![
        ("tokens/verify", cf_ok()),
        ("pages/projects", cf_good()),
        (
            "POST https://api.cloudflare.com/client/v4/zones/",
            cf_good(),
        ),
    ]);
    let r = check_one("CLOUDFLARE_API_TOKEN", &cf_env(), &io)
        .unwrap()
        .unwrap();
    assert_eq!(r.state, "ok");
    assert_eq!(r.expires.as_deref(), Some("2027-01-01"));
    assert_eq!(
        io.header(0, "Authorization").as_deref(),
        Some("Bearer cf-token-value")
    );

    // 2026-09-15 near miss: Cache Purge added in place of Pages.
    let no_pages = MockIo::new(vec![
        ("tokens/verify", cf_ok()),
        ("pages/projects", cf_denied()),
        ("purge_cache", cf_good()),
    ]);
    let r2 = check_one("CLOUDFLARE_API_TOKEN", &cf_env(), &no_pages)
        .unwrap()
        .unwrap();
    assert_eq!(r2.state, "failed");
    assert!(r2.detail.contains("site cannot be deployed"));
    assert!(r2.detail.contains("Cloudflare Pages, Edit"));

    // Cannot purge.
    let no_purge = MockIo::new(vec![
        ("tokens/verify", cf_ok()),
        ("pages/projects", cf_good()),
        ("purge_cache", cf_denied()),
    ]);
    let r3 = check_one("CLOUDFLARE_API_TOKEN", &cf_env(), &no_purge)
        .unwrap()
        .unwrap();
    assert_eq!(r3.state, "failed");
    assert!(r3.detail.contains("cannot purge the cache"));

    // Rejected token.
    let rejected = MockIo::new(vec![(
        "tokens/verify",
        reply(401, Some(json!({ "success": false }))),
    )]);
    let r4 = check_one("CLOUDFLARE_API_TOKEN", &cf_env(), &rejected)
        .unwrap()
        .unwrap();
    assert_eq!(r4.state, "failed");
    assert!(r4.detail.contains("Cloudflare rejects the token"));
}

#[test]
fn gitlab_token_reports_expiry_and_revocation() {
    let gl = MockIo::new(vec![(
        "personal_access_tokens/self",
        reply(
            200,
            Some(json!({ "active": true, "revoked": false, "expires_at": "2027-09-09" })),
        ),
    )]);
    let env = env_of(&[(
        "MIRROR_PUSH_URL",
        "https://oauth2:glpat-secret123@gitlab.com/x/y.git",
    )]);
    let r = check_one("MIRROR_PUSH_URL", &env, &gl).unwrap().unwrap();
    assert_eq!(
        r,
        CheckResult {
            state: "ok".into(),
            detail: "active".into(),
            expires: Some("2027-09-09".into())
        }
    );
    assert_eq!(
        gl.header(0, "PRIVATE-TOKEN").as_deref(),
        Some("glpat-secret123")
    );

    let revoked = MockIo::new(vec![(
        "personal_access_tokens/self",
        reply(200, Some(json!({ "active": false, "revoked": true }))),
    )]);
    assert_eq!(
        check_one("MIRROR_PUSH_URL", &env, &revoked)
            .unwrap()
            .unwrap()
            .state,
        "failed"
    );
}

#[test]
fn webhook_missing_secret_and_deploy_key_checks() {
    let gone = MockIo::new(vec![]);
    let wh_env = env_of(&[(
        "RADAR_DISCORD_WEBHOOK",
        "https://discord.com/api/webhooks/1/abc",
    )]);
    assert_eq!(
        check_one("RADAR_DISCORD_WEBHOOK", &wh_env, &gone)
            .unwrap()
            .unwrap()
            .state,
        "failed"
    );

    let alive = MockIo::new(vec![(
        "webhooks",
        reply(200, Some(json!({ "id": "1", "name": "Radar" }))),
    )]);
    assert_eq!(
        check_one("RADAR_DISCORD_WEBHOOK", &wh_env, &alive)
            .unwrap()
            .unwrap()
            .state,
        "ok"
    );

    assert_eq!(
        check_one("BING_API_KEY", &env_of(&[]), &gone)
            .unwrap()
            .unwrap()
            .state,
        "missing"
    );

    let ssh_ok = MockIo::new(vec![]);
    *ssh_ok.ssh_reply.borrow_mut() = Some(Ok(format!(
        "Hi {DEFAULT_REPO}! You've successfully authenticated, but GitHub does not provide shell access."
    )));
    assert_eq!(
        check_one(
            "FINGERPRINTS_DEPLOY_KEY",
            &env_of(&[("FINGERPRINTS_DEPLOY_KEY", "k")]),
            &ssh_ok
        )
        .unwrap()
        .unwrap()
        .state,
        "ok"
    );

    let ssh_bad = MockIo::new(vec![]);
    *ssh_bad.ssh_reply.borrow_mut() =
        Some(Ok("git@github.com: Permission denied (publickey).".into()));
    assert_eq!(
        check_one(
            "FINGERPRINTS_DEPLOY_KEY",
            &env_of(&[("FINGERPRINTS_DEPLOY_KEY", "k")]),
            &ssh_bad
        )
        .unwrap()
        .unwrap()
        .state,
        "failed"
    );
}

#[test]
fn error_is_failed_and_secret_is_scrubbed_from_detail() {
    let env = env_of(&[("BING_API_KEY", "bing-key-1234567890")]);
    let io = MockIo::new(vec![(
        "GetUserSites",
        Err(HttpError::Other(
            "unexpected answer from https://ssl.bing.com/?key=bing-key-1234567890".into(),
        )),
    )]);
    let results = check_all(&["BING_API_KEY".into()], &env, &io);
    let r = &results["BING_API_KEY"];
    assert_eq!(r.state, "failed");
    assert!(!r.detail.contains("bing-key-1234567890"));
    assert!(r.detail.contains("***"));
}

#[test]
fn unreachable_service_is_kept_apart_from_failed_by_typed_seam() {
    let env = env_of(&[("YANDEX_OAUTH_TOKEN", "y-token-1234567890")]);
    for reason in ["connection failed", "timeout (Connect)", "host not found"] {
        let io = MockIo::new(vec![(
            "api.webmaster.yandex.net",
            Err(HttpError::Unreachable(format!(
                "{reason} y-token-1234567890"
            ))),
        )]);
        let results = check_all(&["YANDEX_OAUTH_TOKEN".into()], &env, &io);
        let r = &results["YANDEX_OAUTH_TOKEN"];
        assert_eq!(r.state, "unreachable", "{reason}");
        assert!(r.detail.contains("did not answer"));
        assert!(!r.detail.contains("y-token-1234567890"));
    }

    // An HTTP 401 is still a failed token.
    let refused = MockIo::new(vec![("api.webmaster.yandex.net", reply(401, None))]);
    let results = check_all(&["YANDEX_OAUTH_TOKEN".into()], &env, &refused);
    assert_eq!(results["YANDEX_OAUTH_TOKEN"].state, "failed");
}

#[test]
fn real_ureq_refused_port_classifies_as_unreachable_not_other() {
    // Bind and drop a socket so the port immediately refuses connections.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let http = UreqHttp::new();
    let err = http
        .request_classified(
            "probe",
            "GET",
            &format!("http://127.0.0.1:{port}/"),
            &[],
            None,
        )
        .unwrap_err();
    assert!(
        matches!(err, HttpError::Unreachable(_)),
        "expected Unreachable for closed port, got {err:?}"
    );
}

#[test]
fn zone_id_is_read_from_r2_workflow() {
    let root = crate::repo::repo_root().unwrap();
    let text = std::fs::read_to_string(root.join(".github/workflows/r2.yml")).unwrap();
    let id = zone_id_from_workflow(&text).expect("r2.yml should carry CLOUDFLARE_ZONE_ID");
    assert_eq!(id.len(), 32);
    assert!(id
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert_eq!(zone_id_from_workflow("nothing here"), None);
}

struct StubR2Http(Result<Response, HttpError>);

impl Http for StubR2Http {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.request_classified(what, method, url, headers, body)
            .map_err(HttpError::into_message)
    }

    fn request_classified(
        &self,
        _what: &str,
        _method: &str,
        _url: &str,
        _headers: &[(&str, &str)],
        _body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        self.0.clone()
    }
}

#[test]
fn check_r2_accepts_non_empty_and_empty_listings_and_reports_refusal() {
    let r2 = R2Client::new(
        "acct".into(),
        "key".into(),
        "secret".into(),
        "d2mm-mods".into(),
    );
    let clock = || 1_789_043_696_789i64;

    let non_empty = StubR2Http(Ok(Response {
        status: 200,
        body: b"<ListBucketResult><Contents><Key>index.json</Key><Size>120</Size></Contents></ListBucketResult>".to_vec(),
    }));
    assert_eq!(check_r2(&r2, &non_empty, &clock).unwrap().state, "ok");

    let empty = StubR2Http(Ok(Response {
        status: 200,
        body: b"<ListBucketResult/>".to_vec(),
    }));
    assert_eq!(check_r2(&r2, &empty, &clock).unwrap().state, "ok");

    let denied = StubR2Http(Ok(Response {
        status: 403,
        body: b"<Error><Code>AccessDenied</Code></Error>".to_vec(),
    }));
    let refused = check_r2(&r2, &denied, &clock).unwrap();
    assert_eq!(refused.state, "failed");
    assert!(refused.detail.contains("HTTP 403"));

    let unconfigured = R2Client::new("".into(), "".into(), "".into(), "d2mm-mods".into());
    assert_eq!(
        check_r2(&unconfigured, &empty, &clock).unwrap().state,
        "failed"
    );
}

#[test]
fn virustotal_stats_uploader_and_tauri_key_checks() {
    let vt = MockIo::new(vec![(
        "files/44d88612fea8a8f36de82e1278abb02f",
        reply(200, Some(json!({ "data": {} }))),
    )]);
    let good = check_one(
        "VIRUSTOTAL_API_KEY",
        &env_of(&[("VIRUSTOTAL_API_KEY", "vt-key")]),
        &vt,
    )
    .unwrap()
    .unwrap();
    assert_eq!(good.state, "ok");
    assert_eq!(vt.header(0, "x-apikey").as_deref(), Some("vt-key"));
    assert!(!vt.calls.borrow()[0].key.contains("vt-key"));

    let vt_revoked = MockIo::new(vec![("files/", reply(401, None))]);
    let bad = check_one(
        "VIRUSTOTAL_API_KEY",
        &env_of(&[("VIRUSTOTAL_API_KEY", "old")]),
        &vt_revoked,
    )
    .unwrap()
    .unwrap();
    assert_eq!(bad.state, "failed");
    assert!(bad.detail.contains("revoked"));
    assert_eq!(
        check_one("VIRUSTOTAL_API_KEY", &env_of(&[]), &vt)
            .unwrap()
            .unwrap()
            .state,
        "missing"
    );

    // STATS_APP_TOKEN
    let counter = MockIo::new(vec![("workers.dev/hit", reply(204, None))]);
    let c_ok = check_one(
        "STATS_APP_TOKEN",
        &env_of(&[("STATS_APP_TOKEN", "tok")]),
        &counter,
    )
    .unwrap()
    .unwrap();
    assert_eq!(c_ok.state, "ok");
    assert_eq!(counter.header(0, "X-App-Token").as_deref(), Some("tok"));
    assert_eq!(
        serde_json::from_slice::<Value>(&counter.calls.borrow()[0].body).unwrap(),
        json!({ "hits": {} })
    );

    let c_refused = MockIo::new(vec![("hit", reply(403, None))]);
    assert_eq!(
        check_one(
            "STATS_APP_TOKEN",
            &env_of(&[("STATS_APP_TOKEN", "old")]),
            &c_refused
        )
        .unwrap()
        .unwrap()
        .state,
        "failed"
    );
    assert_eq!(
        check_one("STATS_APP_TOKEN", &env_of(&[]), &counter)
            .unwrap()
            .unwrap()
            .state,
        "missing"
    );

    // UPLOADER_APP_TOKEN
    let uploader = MockIo::new(vec![("api/status", reply(200, None))]);
    assert_eq!(
        check_one(
            "UPLOADER_APP_TOKEN",
            &env_of(&[("UPLOADER_APP_TOKEN", "up-tok")]),
            &uploader
        )
        .unwrap()
        .unwrap()
        .state,
        "ok"
    );
    assert_eq!(
        uploader.header(0, "Authorization").as_deref(),
        Some("Bearer up-tok")
    );

    // TAURI_SIGNING_PRIVATE_KEY
    assert_eq!(
        check_one("TAURI_SIGNING_PRIVATE_KEY", &env_of(&[]), &vt)
            .unwrap()
            .unwrap()
            .state,
        "missing"
    );
    let bad_key = STANDARD.encode("a password\n");
    assert_eq!(
        check_one(
            "TAURI_SIGNING_PRIVATE_KEY",
            &env_of(&[("TAURI_SIGNING_PRIVATE_KEY", &bad_key)]),
            &vt
        )
        .unwrap()
        .unwrap()
        .state,
        "failed"
    );
    let mut raw_secret = b"Ed".to_vec();
    raw_secret.extend_from_slice(&[0u8; 156]);
    let wrapped = STANDARD.encode(format!(
        "untrusted comment: rsign encrypted secret key\n{}\n",
        STANDARD.encode(&raw_secret)
    ));
    assert_eq!(
        check_one(
            "TAURI_SIGNING_PRIVATE_KEY",
            &env_of(&[("TAURI_SIGNING_PRIVATE_KEY", &wrapped)]),
            &vt
        )
        .unwrap()
        .unwrap()
        .state,
        "ok"
    );
}

#[test]
fn r2_check_is_cached_once_across_all_three_r2_secrets() {
    let io = MockIo::new(vec![]);
    let env = env_of(&[
        ("R2_ACCOUNT_ID", "acct"),
        ("R2_ACCESS_KEY_ID", "key"),
        ("R2_SECRET_ACCESS_KEY", "secret"),
    ]);
    let names = vec![
        "R2_ACCOUNT_ID".into(),
        "R2_ACCESS_KEY_ID".into(),
        "R2_SECRET_ACCESS_KEY".into(),
    ];
    let res = check_all(&names, &env, &io);
    assert_eq!(io.r2_count.get(), 1);
    for n in &names {
        assert_eq!(res[n].state, "ok");
    }
}

#[test]
fn temp_ssh_key_file_is_removed_on_normal_return_and_on_panic() {
    let mut captured_path = PathBuf::new();
    let res = with_temp_key_file("FAKE-PRIVATE-KEY", |key_file, _known| {
        captured_path = key_file.to_path_buf();
        let text = std::fs::read_to_string(key_file).unwrap();
        assert_eq!(text, "FAKE-PRIVATE-KEY\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(key_file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        Ok(())
    });
    assert!(res.is_ok());
    assert!(!captured_path.exists());
    assert!(!captured_path.parent().unwrap().exists());

    // Even a panic inside the closure must clean up the key file and directory.
    let panic_path = std::sync::Mutex::new(PathBuf::new());
    let caught = std::panic::catch_unwind(|| {
        let _ = with_temp_key_file("PANIC-KEY", |key_file, _| -> Result<(), HttpError> {
            *panic_path.lock().unwrap() = key_file.to_path_buf();
            assert!(key_file.exists());
            panic!("simulated failure while running ssh");
        });
    });
    assert!(caught.is_err());
    let path = panic_path.into_inner().unwrap();
    assert!(!path.exists(), "key file survived a panic");
    assert!(
        !path.parent().unwrap().exists(),
        "temp dir survived a panic"
    );
}

#[test]
fn run_with_writes_credentials_status_json_in_radar_format() {
    let tmp = std::env::temp_dir().join(format!("d2mm-cred-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join(".github")).unwrap();
    std::fs::write(
        tmp.join(".github/credentials.json"),
        r#"{"secrets":{"BING_API_KEY":{},"CLOUDFLARE_ACCOUNT_ID":{}}}"#,
    )
    .unwrap();

    let io = MockIo::new(vec![("GetUserSites", reply(200, Some(json!({}))))]);
    let env = env_of(&[("BING_API_KEY", "bing-ok-12345678")]);
    let mut out = Vec::new();
    let code = run_with(&tmp, &env, &io, 1_789_043_696_789, &mut out).unwrap();
    assert_eq!(code, 0);

    let written = std::fs::read_to_string(tmp.join("credentials-status.json")).unwrap();
    let parsed: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(parsed["checkedAt"], "2026-09-10T12:34:56.789Z");
    assert_eq!(parsed["results"]["BING_API_KEY"]["state"], "ok");
    assert!(parsed["results"]["BING_API_KEY"].get("expires").is_none());
    assert_eq!(
        parsed["results"]["CLOUDFLARE_ACCOUNT_ID"]["state"],
        "missing"
    );

    let stdout = String::from_utf8(out).unwrap();
    assert!(stdout.contains("ok        BING_API_KEY: Bing accepts the key\n"));
    assert!(stdout.contains("missing   CLOUDFLARE_ACCOUNT_ID: CLOUDFLARE_ACCOUNT_ID is not set in the repository's secrets\n"));
    assert!(stdout.contains("::warning::1 secret(s) need attention: CLOUDFLARE_ACCOUNT_ID\n"));

    let _ = std::fs::remove_dir_all(&tmp);

    // Check render_status_json includes expires when present.
    let mut map = IndexMap::new();
    map.insert(
        "MIRROR_PUSH_URL".into(),
        CheckResult {
            state: "ok".into(),
            detail: "active".into(),
            expires: Some("2027-09-09".into()),
        },
    );
    let rendered = render_status_json(1_789_043_696_789, &map).unwrap();
    let v: Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(v["results"]["MIRROR_PUSH_URL"]["expires"], "2027-09-09");
}
