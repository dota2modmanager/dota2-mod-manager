//! Canned-network and canned-process tests for `mm-ci radar`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::io::{run_with, Auditor, RadarEnv};
use super::model::AuditSource;
use super::time::parse_date_ms;
use super::{BADGE_PROJECT, MARK, TITLE};
use crate::dota_watch::http::{Http, Response};

#[derive(Debug, Clone)]
struct RecordedCall {
    what: String,
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

struct FakeHttp {
    routes: HashMap<(String, String), Result<Response, String>>,
    calls: RefCell<Vec<RecordedCall>>,
}

impl FakeHttp {
    fn new() -> Self {
        Self {
            routes: HashMap::new(),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn on(&mut self, method: &str, url: impl Into<String>, status: u16, body: impl Into<Vec<u8>>) {
        self.routes.insert(
            (method.into(), url.into()),
            Ok(Response {
                status,
                body: body.into(),
            }),
        );
    }

    fn on_json(&mut self, method: &str, url: impl Into<String>, status: u16, val: &Value) {
        self.on(method, url, status, serde_json::to_vec(val).unwrap());
    }

    fn on_err(&mut self, method: &str, url: impl Into<String>, err: impl Into<String>) {
        self.routes
            .insert((method.into(), url.into()), Err(err.into()));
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
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        self.calls.borrow_mut().push(RecordedCall {
            what: what.into(),
            method: method.into(),
            url: url.into(),
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            body: body.map(|b| String::from_utf8_lossy(b).into_owned()),
        });
        match self.routes.get(&(method.into(), url.into())) {
            Some(Ok(res)) => Ok(res.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(format!("{what}: unexpected request {method} {url}")),
        }
    }
}

struct FakeAuditor {
    app: AuditSource,
    site: AuditSource,
}

impl FakeAuditor {
    fn clean() -> Self {
        Self {
            app: AuditSource::Report(json!({ "auditReportVersion": 2, "vulnerabilities": {} })),
            site: AuditSource::Report(json!({ "auditReportVersion": 2, "vulnerabilities": {} })),
        }
    }
}

impl Auditor for FakeAuditor {
    fn audit(&self, dir: &Path) -> AuditSource {
        if dir.file_name().is_some_and(|n| n == "site") {
            self.site.clone()
        } else {
            self.app.clone()
        }
    }
}

struct TempRepo(PathBuf);
impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn seed_repo(name: &str) -> TempRepo {
    let dir = std::env::temp_dir().join(format!("mm-ci-radar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".github/workflows")).unwrap();
    std::fs::create_dir_all(dir.join(".github/ISSUE_TEMPLATE")).unwrap();
    std::fs::create_dir_all(dir.join("docs/incidents")).unwrap();
    std::fs::create_dir_all(dir.join("site")).unwrap();
    std::fs::write(
        dir.join(".github/workflows/radar.yml"),
        "name: Radar\non:\n  schedule:\n    - cron: '30 6 * * *'\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".github/workflows/virustotal.yml"),
        "name: VirusTotal\non:\n  release:\n    types: [published]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".github/ISSUE_TEMPLATE/bug.yml"),
        "name: Bug\ndescription: Something broke\nbody: []\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("docs/incidents/2026-09-20-x.md"),
        "# X\n\n| Field | Value |\n| --- | --- |\n| Issue | #41 |\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".bestpractices.json"),
        json!({ "a_status": "Met" }).to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join(".github/credentials.json"),
        json!({
            "secrets": {
                "MIRROR_PUSH_URL": { "what": "mirror", "kind": "project-token", "expires": "2027-09-09", "rotate": "gitlab" }
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("DECISIONS.md"),
        "Last gone over on 2026-09-20, at version 6.0.0.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".github/required-checks.json"),
        json!({ "branch": ["test"] }).to_string(),
    )
    .unwrap();
    TempRepo(dir)
}

fn seed_quiet_http(http: &mut FakeHttp, repo: &str) {
    let base = format!("https://api.github.com/repos/{repo}");
    http.on_json(
        "GET",
        format!("{base}/pulls?state=open&per_page=100"),
        200,
        &json!([]),
    );
    http.on_json(
        "GET",
        format!("{base}/issues?state=open&per_page=100"),
        200,
        &json!([
            { "number": 1, "title": TITLE, "html_url": format!("https://github.com/{repo}/issues/1"), "node_id": "I_1", "labels": [] },
            { "number": 3, "title": "Search visibility", "html_url": format!("https://github.com/{repo}/issues/3"), "labels": [] },
            { "number": 10, "title": "GFI 1", "author_association": "OWNER", "created_at": "2026-09-21T00:00:00Z", "comments": 0, "labels": [{ "name": "good first issue" }] },
            { "number": 11, "title": "GFI 2", "author_association": "OWNER", "created_at": "2026-09-21T00:00:00Z", "comments": 0, "labels": [{ "name": "good first issue" }] },
            { "number": 12, "title": "GFI 3", "author_association": "OWNER", "created_at": "2026-09-21T00:00:00Z", "comments": 0, "labels": [{ "name": "good first issue" }] }
        ]),
    );
    http.on_json(
        "GET",
        format!("{base}/rules/branches/main"),
        200,
        &json!([
            { "type": "required_status_checks", "parameters": { "required_status_checks": [{ "context": "test" }] } },
            { "type": "code_scanning", "parameters": { "code_scanning_tools": [{ "tool": "CodeQL" }] } }
        ]),
    );
    http.on_json(
        "GET",
        format!("{base}/issues?labels=regression&state=all&per_page=100"),
        200,
        &json!([]),
    );
    http.on_json(
        "GET",
        format!("{base}/issues/3/comments?per_page=100"),
        200,
        &json!([{ "user": { "login": "github-actions[bot]" }, "body": "## Search, week of 2026-09-21", "created_at": "2026-09-21T06:00:00Z" }]),
    );
    http.on_json(
        "GET",
        format!("https://www.bestpractices.dev/projects/{BADGE_PROJECT}.json"),
        200,
        &json!({ "badge_level": "silver", "badge_percentage_1": 100, "a_status": "Met" }),
    );
    http.on_json(
        "GET",
        format!("{base}/code-scanning/alerts?state=open&per_page=100"),
        200,
        &json!([]),
    );
    http.on_json(
        "GET",
        format!("{base}/private-vulnerability-reporting"),
        200,
        &json!({ "enabled": true }),
    );
    http.on_json(
        "GET",
        format!("{base}/community/profile"),
        200,
        &json!({ "health_percentage": 87, "files": { "issue_template": null, "readme": {} } }),
    );
    http.on_json(
        "GET",
        format!("{base}/actions/workflows?per_page=100"),
        200,
        &json!({
            "workflows": [
                { "id": 1, "name": "Radar", "path": ".github/workflows/radar.yml", "state": "active", "html_url": "https://github.com/o/r/actions/1", "created_at": "2026-09-01T00:00:00Z" },
                { "id": 2, "name": "VirusTotal", "path": ".github/workflows/virustotal.yml", "state": "active", "html_url": "https://github.com/o/r/actions/2", "created_at": "2026-09-01T00:00:00Z" },
                { "id": 3, "name": "Pages", "path": "dynamic/pages/pages-build-deployment", "state": "active", "html_url": "u", "created_at": "2026-09-01T00:00:00Z" }
            ]
        }),
    );
    http.on_json(
        "GET",
        format!("{base}/actions/workflows/1/runs?branch=main&status=completed&per_page=1"),
        200,
        &json!({ "workflow_runs": [{ "id": 101, "conclusion": "success", "created_at": "2026-09-22T06:00:00Z", "html_url": "r1", "head_branch": "main" }] }),
    );
    // VirusTotal has no run on main, so radar falls back to any completed run (release tag)
    http.on_json(
        "GET",
        format!("{base}/actions/workflows/2/runs?branch=main&status=completed&per_page=1"),
        200,
        &json!({ "workflow_runs": [] }),
    );
    http.on_json(
        "GET",
        format!("{base}/actions/workflows/2/runs?status=completed&per_page=1"),
        200,
        &json!({ "workflow_runs": [{ "id": 102, "conclusion": "success", "created_at": "2026-09-20T00:00:00Z", "html_url": "r2", "head_branch": "v6.0.0" }] }),
    );
    http.on_json(
        "GET",
        format!("{base}/releases/latest"),
        404,
        &json!({ "message": "Not Found" }),
    );
}

#[test]
fn dry_run_prints_body_and_no_discord_when_quiet_and_writes_nothing() {
    let repo_dir = seed_repo("dry-quiet");
    let mut http = FakeHttp::new();
    seed_quiet_http(&mut http, "o/r");
    let env = RadarEnv {
        repo: "o/r".into(),
        token: "tok".into(),
        webhook: "https://discord.example/hook".into(),
    };
    let now_ms = parse_date_ms("2026-09-22T06:30:00Z");

    let mut out = Vec::new();
    let code = run_with(
        &["--dry".into()],
        &repo_dir.0,
        &http,
        &FakeAuditor::clean(),
        &env,
        now_ms,
        &mut out,
    )
    .unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with(MARK));
    assert!(text.contains("Updated **2026-09-22 06:30 UTC**"));
    assert!(text.contains("Badge entry matches this repository: silver, silver at 100%"));
    assert!(text.contains("\n--- Discord: nothing overdue, no message ---\n"));
    assert!(http.calls().iter().all(|c| c.method == "GET"));
    // bestpractices.dev must never receive the GitHub token
    let badge_call = http
        .calls()
        .into_iter()
        .find(|c| c.url.contains("bestpractices.dev"))
        .unwrap();
    assert!(!badge_call
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("Authorization")));
}

#[test]
fn live_run_patches_existing_issue_and_posts_discord_alert() {
    let repo_dir = seed_repo("live-patch");
    let mut http = FakeHttp::new();
    seed_quiet_http(&mut http, "o/r");
    // make private reporting off so there is an overdue item
    http.on_json(
        "GET",
        "https://api.github.com/repos/o/r/private-vulnerability-reporting",
        200,
        &json!({ "enabled": false }),
    );
    http.on_json(
        "PATCH",
        "https://api.github.com/repos/o/r/issues/1",
        200,
        &json!({ "number": 1 }),
    );
    let webhook = "https://discord.example/api/webhooks/1/secret";
    http.on("POST", webhook, 204, b"");

    let env = RadarEnv {
        repo: "o/r".into(),
        token: "tok".into(),
        webhook: webhook.into(),
    };
    let now_ms = parse_date_ms("2026-09-22T06:30:00Z");

    let mut out = Vec::new();
    let code = run_with(
        &[],
        &repo_dir.0,
        &http,
        &FakeAuditor::clean(),
        &env,
        now_ms,
        &mut out,
    )
    .unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("updated #1: 1 overdue, 0 waiting, 1 red\n"));
    assert!(text.contains("sent the overdue list to Discord\n"));
    assert!(!text.contains(webhook));

    let discord_call = http.calls().into_iter().find(|c| c.url == webhook).unwrap();
    assert_eq!(discord_call.what, "the Discord webhook");
    let body: Value = serde_json::from_str(discord_call.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["username"], "Radar");
    assert_eq!(body["allowed_mentions"], json!({ "parse": [] }));
    assert!(body["content"]
        .as_str()
        .unwrap()
        .contains("https://github.com/o/r/issues/1"));
}

#[test]
fn live_run_creates_and_pins_new_issue_and_warns_when_pin_or_webhook_missing() {
    let repo_dir = seed_repo("live-create");
    let mut http = FakeHttp::new();
    seed_quiet_http(&mut http, "o/r");
    // no existing "Project status" issue
    http.on_json(
        "GET",
        "https://api.github.com/repos/o/r/issues?state=open&per_page=100",
        200,
        &json!([]),
    );
    http.on_json(
        "GET",
        "https://api.github.com/repos/o/r/private-vulnerability-reporting",
        200,
        &json!({ "enabled": false }),
    );
    http.on_json(
        "POST",
        "https://api.github.com/repos/o/r/issues",
        201,
        &json!({ "number": 99, "html_url": "https://github.com/o/r/issues/99", "node_id": "I_99" }),
    );
    http.on("POST", "https://api.github.com/graphql", 403, b"forbidden");

    let env = RadarEnv {
        repo: "o/r".into(),
        token: "tok".into(),
        webhook: String::new(),
    };
    let now_ms = parse_date_ms("2026-09-22T06:30:00Z");

    let mut out = Vec::new();
    let code = run_with(
        &[],
        &repo_dir.0,
        &http,
        &FakeAuditor::clean(),
        &env,
        now_ms,
        &mut out,
    )
    .unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains(
        "::warning::created #99 but could not pin it: POST graphql: HTTP 403 forbidden\n"
    ));
    assert!(text.contains("updated #99: 1 overdue, 0 waiting, 1 red\n"));
    assert!(text.contains("::warning::something is overdue and RADAR_DISCORD_WEBHOOK is not set, so nobody was messaged\n"));
}

#[test]
fn allowed_statuses_and_badge_outage_become_look_lines_not_errors() {
    let repo_dir = seed_repo("allowed-403");
    let mut http = FakeHttp::new();
    seed_quiet_http(&mut http, "o/r");
    let base = "https://api.github.com/repos/o/r";
    http.on("GET", format!("{base}/rules/branches/main"), 403, b"denied");
    http.on(
        "GET",
        format!("{base}/code-scanning/alerts?state=open&per_page=100"),
        403,
        b"denied",
    );
    http.on(
        "GET",
        format!("{base}/private-vulnerability-reporting"),
        404,
        b"missing",
    );
    http.on("GET", format!("{base}/community/profile"), 404, b"missing");
    http.on_err(
        "GET",
        format!("https://www.bestpractices.dev/projects/{BADGE_PROJECT}.json"),
        "the OpenSSF badge entry: connection failed",
    );

    let env = RadarEnv {
        repo: "o/r".into(),
        token: "tok".into(),
        webhook: String::new(),
    };
    let now_ms = parse_date_ms("2026-09-22T06:30:00Z");
    let auditor = FakeAuditor {
        app: AuditSource::Unreadable,
        site: AuditSource::Unreadable,
    };

    let mut out = Vec::new();
    let code = run_with(
        &["--dry".into()],
        &repo_dir.0,
        &http,
        &auditor,
        &env,
        now_ms,
        &mut out,
    )
    .unwrap();
    assert_eq!(code, 0);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("Code scanning alerts could not be read"));
    assert!(text.contains("The OpenSSF badge entry could not be read"));
    assert!(text.contains("The branch rule on main could not be read"));
    assert!(text.contains("npm audit could not run for the app"));
    assert!(text.contains("npm audit could not run for the site"));
}
