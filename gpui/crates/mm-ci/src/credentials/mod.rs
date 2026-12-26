//! `mm-ci check-credentials`: probes every secret listed in `.github/credentials.json` against its
//! own service and writes `credentials-status.json` for `mm-ci radar`.

pub mod checks;
pub mod ssh;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use serde_json::{Map, Value};

use crate::dota_watch::http::{Http, HttpError, UreqHttp};
use crate::google_auth::google_access_token_classified_at;
use crate::js::format_iso_utc;
use crate::r2::client::{R2Client, DEFAULT_BUCKET};
use crate::repo::repo_root;
use crate::Out;
use checks::{check_all, check_r2, CheckResult, CredIo, HttpReply, DEFAULT_REPO};

const GOOGLE_WEBMASTERS_SCOPE: &str = "https://www.googleapis.com/auth/webmasters.readonly";

pub struct RealCredIo<'a> {
    pub http: &'a dyn Http,
    pub root: PathBuf,
    pub repo: String,
    pub now_ms: i64,
}

impl<'a> CredIo for RealCredIo<'a> {
    fn http(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<HttpReply, HttpError> {
        let res = self
            .http
            .request_classified(what, method, url, headers, body)?;
        let json = if method == "HEAD" || res.body.is_empty() {
            None
        } else {
            res.json().ok()
        };
        Ok(HttpReply {
            status: res.status,
            json,
        })
    }

    fn google(&self, key_json: &str) -> Result<String, HttpError> {
        let iat = u64::try_from(self.now_ms.div_euclid(1000)).unwrap_or(0);
        google_access_token_classified_at(self.http, key_json, GOOGLE_WEBMASTERS_SCOPE, iat)
    }

    fn ssh(&self, private_key: &str) -> Result<String, HttpError> {
        ssh::real_ssh(private_key)
    }

    fn r2(&self, env: &IndexMap<String, String>) -> Result<CheckResult, HttpError> {
        let r2 = R2Client::new(
            env.get("R2_ACCOUNT_ID").cloned().unwrap_or_default(),
            env.get("R2_ACCESS_KEY_ID").cloned().unwrap_or_default(),
            env.get("R2_SECRET_ACCESS_KEY").cloned().unwrap_or_default(),
            std::env::var("R2_BUCKET").unwrap_or_else(|_| DEFAULT_BUCKET.into()),
        );
        let clock = || self.now_ms;
        check_r2(&r2, self.http, &clock)
    }

    fn r2_workflow_text(&self) -> Option<String> {
        fs::read_to_string(self.root.join(".github").join("workflows").join("r2.yml")).ok()
    }

    fn repo(&self) -> &str {
        &self.repo
    }
}

pub fn render_status_json(
    now_ms: i64,
    results: &IndexMap<String, CheckResult>,
) -> Result<String, String> {
    let mut res_obj = Map::new();
    for (name, r) in results {
        res_obj.insert(name.clone(), r.to_json());
    }
    let mut root = Map::new();
    root.insert("checkedAt".into(), Value::String(format_iso_utc(now_ms)));
    root.insert("results".into(), Value::Object(res_obj));
    let mut out = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    out.push('\n');
    Ok(out)
}

pub fn run_with(
    root: &Path,
    env: &IndexMap<String, String>,
    io: &dyn CredIo,
    now_ms: i64,
    out: Out,
) -> Result<u8, String> {
    let reg_path = root.join(".github").join("credentials.json");
    let raw = fs::read_to_string(&reg_path).map_err(|e| format!("{}: {e}", reg_path.display()))?;
    let parsed: Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", reg_path.display()))?;
    let secrets = parsed
        .get("secrets")
        .and_then(Value::as_object)
        .ok_or_else(|| ".github/credentials.json has no secrets object".to_string())?;
    let names: Vec<String> = secrets.keys().cloned().collect();

    let results = check_all(&names, env, io);
    let status_json = render_status_json(now_ms, &results)?;
    let status_path = root.join("credentials-status.json");
    fs::write(&status_path, status_json).map_err(|e| format!("{}: {e}", status_path.display()))?;

    let mut bad = Vec::new();
    for (name, r) in &results {
        let exp = r
            .expires
            .as_deref()
            .map_or(String::new(), |d| format!(" (expires {d})"));
        tell!(out, "{:<9} {name}{exp}: {}", r.state, r.detail);
        if r.state != "ok" {
            bad.push(name.as_str());
        }
    }
    if !bad.is_empty() {
        tell!(
            out,
            "::warning::{} secret(s) need attention: {}",
            bad.len(),
            bad.join(", ")
        );
    }
    Ok(0)
}

pub fn run(_args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let reg_path = root.join(".github").join("credentials.json");
    let raw = fs::read_to_string(&reg_path).map_err(|e| format!("{}: {e}", reg_path.display()))?;
    let parsed: Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", reg_path.display()))?;
    let secrets = parsed
        .get("secrets")
        .and_then(Value::as_object)
        .ok_or_else(|| ".github/credentials.json has no secrets object".to_string())?;

    let mut env = IndexMap::new();
    for name in secrets.keys() {
        env.insert(name.clone(), std::env::var(name).unwrap_or_default());
    }
    // Also pass CLOUDFLARE_ZONE_ID if set in the environment.
    if let Ok(zone) = std::env::var("CLOUDFLARE_ZONE_ID") {
        if !zone.is_empty() {
            env.insert("CLOUDFLARE_ZONE_ID".into(), zone);
        }
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let repo = std::env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_REPO.into());
    let http = UreqHttp::new();
    let io = RealCredIo {
        http: &http,
        root: root.clone(),
        repo,
        now_ms,
    };
    run_with(&root, &env, &io, now_ms, out)
}
