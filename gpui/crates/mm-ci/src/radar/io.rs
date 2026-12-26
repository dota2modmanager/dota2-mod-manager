//! CLI entry point, GitHub API wrapper, npm audit runner and Discord webhook delivery.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::eval::evaluate;
use super::gather::gather;
use super::model::{AuditSource, RenderMeta};
use super::render::{render_discord, render_issue};
use super::{DEFAULT_REPO, POLICY, TITLE};
use crate::dota_watch::http::{Http, UreqHttp};
use crate::dota_watch::{env_non_empty, github_token};
use crate::Out;

pub struct RadarEnv {
    pub repo: String,
    pub token: String,
    pub webhook: String,
}

impl RadarEnv {
    pub fn from_env() -> Self {
        Self {
            repo: env_non_empty("GITHUB_REPOSITORY").unwrap_or_else(|| DEFAULT_REPO.into()),
            token: github_token(),
            webhook: env_non_empty("RADAR_DISCORD_WEBHOOK").unwrap_or_default(),
        }
    }
}

pub trait Auditor {
    fn audit(&self, dir: &Path) -> AuditSource;
}

/// npm audit from the lockfile alone: nothing installed, no token. Unreadable when npm could not answer.
pub struct NpmAuditor;

impl Auditor for NpmAuditor {
    fn audit(&self, dir: &Path) -> AuditSource {
        let bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let Ok(out) = Command::new(bin)
            .args(["audit", "--json", "--package-lock-only"])
            .current_dir(dir)
            .output()
        else {
            return AuditSource::Unreadable;
        };
        let Ok(report) = serde_json::from_slice::<Value>(&out.stdout) else {
            return AuditSource::Unreadable;
        };
        if report.get("vulnerabilities").is_some_and(Value::is_object) {
            AuditSource::Report(report)
        } else {
            AuditSource::Unreadable
        }
    }
}

#[derive(Debug, Clone)]
pub struct RadarIssueRef {
    pub number: u64,
    pub html_url: String,
    pub node_id: String,
}

pub(crate) enum ApiReply {
    Allowed,
    Json(Value),
}

pub(crate) fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(String::from)
}

pub(crate) fn api(
    http: &dyn Http,
    pathname: &str,
    method: &str,
    body: Option<&Value>,
    token: &str,
    allow: &[u16],
) -> Result<ApiReply, String> {
    let url = if pathname.starts_with("https://") {
        pathname.to_string()
    } else {
        format!("https://api.github.com/{pathname}")
    };
    let what = format!("{method} {pathname}");
    let auth;
    let payload;
    let mut headers = vec![
        ("Accept", "application/vnd.github+json"),
        ("User-Agent", "dota2-mod-manager-radar"),
    ];
    if !token.is_empty() {
        auth = format!("Bearer {token}");
        headers.push(("Authorization", &auth));
    }
    let bytes = if let Some(v) = body {
        headers.push(("Content-Type", "application/json"));
        payload = serde_json::to_vec(v).map_err(|e| e.to_string())?;
        Some(payload.as_slice())
    } else {
        None
    };
    let res = http.request(&what, method, &url, &headers, bytes)?;
    if allow.contains(&res.status) {
        return Ok(ApiReply::Allowed);
    }
    if !res.ok() {
        let preview: String = String::from_utf8_lossy(&res.body)
            .chars()
            .take(160)
            .collect();
        return Err(format!(
            "{method} {pathname}: HTTP {} {preview}",
            res.status
        ));
    }
    if res.status == 204 {
        return Ok(ApiReply::Json(json!({})));
    }
    res.json().map(ApiReply::Json)
}

pub(crate) fn api_json(
    http: &dyn Http,
    pathname: &str,
    method: &str,
    body: Option<&Value>,
    token: &str,
) -> Result<Value, String> {
    match api(http, pathname, method, body, token, &[])? {
        ApiReply::Json(v) => Ok(v),
        ApiReply::Allowed => unreachable!(),
    }
}

pub fn run_with(
    args: &[String],
    root: &Path,
    http: &dyn Http,
    auditor: &dyn Auditor,
    env: &RadarEnv,
    now_ms: f64,
    out: Out,
) -> Result<u8, String> {
    let dry = args.iter().any(|a| a == "--dry");
    let (radar_issue, data) = gather(root, http, auditor, &env.repo, &env.token)?;
    let result = evaluate(&data, now_ms, &POLICY);
    let issue_url = radar_issue
        .as_ref()
        .map(|i| i.html_url.clone())
        .unwrap_or_else(|| format!("https://github.com/{}/issues", env.repo));
    let meta = RenderMeta {
        workflow_url: Some(format!(
            "https://github.com/{}/actions/workflows/radar.yml",
            env.repo
        )),
        issue_url: Some(issue_url.clone()),
    };
    let body = render_issue(&result, now_ms, &meta);
    let message = render_discord(&result, &meta);

    if dry {
        tell!(out, "{body}");
        match &message {
            Some(msg) => tell!(out, "\n--- Discord ---\n{msg}"),
            None => tell!(out, "\n--- Discord: nothing overdue, no message ---"),
        }
        return Ok(0);
    }

    let issue = match radar_issue {
        Some(existing) => {
            api_json(
                http,
                &format!("repos/{}/issues/{}", env.repo, existing.number),
                "PATCH",
                Some(&json!({ "body": body })),
                &env.token,
            )?;
            existing
        }
        None => {
            let created = api_json(
                http,
                &format!("repos/{}/issues", env.repo),
                "POST",
                Some(&json!({ "title": TITLE, "body": body })),
                &env.token,
            )?;
            let created_ref = RadarIssueRef {
                number: created
                    .get("number")
                    .and_then(Value::as_u64)
                    .ok_or("GitHub issue response had no number")?,
                html_url: str_field(&created, "html_url").unwrap_or_default(),
                node_id: str_field(&created, "node_id").unwrap_or_default(),
            };
            let pin = api_json(
                http,
                "graphql",
                "POST",
                Some(&json!({
                    "query": "mutation($id: ID!) { pinIssue(input: {issueId: $id}) { issue { number } } }",
                    "variables": { "id": created_ref.node_id },
                })),
                &env.token,
            );
            if let Err(err) = pin {
                tell!(
                    out,
                    "::warning::created #{} but could not pin it: {err}",
                    created_ref.number
                );
            }
            created_ref
        }
    };
    tell!(
        out,
        "updated #{}: {} overdue, {} waiting, {} red",
        issue.number,
        result.overdue.len(),
        result.decide.len(),
        result.red.len()
    );

    if let Some(msg) = &message {
        if !env.webhook.is_empty() {
            // The address is a credential: it never goes into the log, including in an error.
            let content = msg.replacen(&issue_url, &issue.html_url, 1);
            let payload = serde_json::to_vec(&json!({
                "content": content,
                "username": "Radar",
                "allowed_mentions": { "parse": [] },
            }))
            .map_err(|e| e.to_string())?;
            let res = http.request(
                "the Discord webhook",
                "POST",
                &env.webhook,
                &[("Content-Type", "application/json")],
                Some(&payload),
            )?;
            if res.ok() {
                tell!(out, "sent the overdue list to Discord");
            } else {
                tell!(out, "::warning::Discord answered HTTP {}", res.status);
            }
        } else {
            tell!(
                out,
                "::warning::something is overdue and RADAR_DISCORD_WEBHOOK is not set, so nobody was messaged"
            );
        }
    }
    Ok(0)
}

fn find_repo_root() -> PathBuf {
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            if dir.join(".github").join("credentials.json").is_file() {
                return dir;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64);
    run_with(
        args,
        &find_repo_root(),
        &http,
        &NpmAuditor,
        &RadarEnv::from_env(),
        now_ms,
        out,
    )
}
