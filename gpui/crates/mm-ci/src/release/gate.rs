//! `mm-ci release-gate`: a release goes out only from a commit that is on main and has passed its
//! checks.
//!
//! The `gate` job of release.yml runs this beside the builds; the draft, the signatures and all that
//! follows wait for it. It waits while a required check is still running or has not started, and
//! fails the moment one fails. The list is .github/required-checks.json, the one the branch ruleset
//! is kept in line with.

use std::collections::HashMap;
use std::path::Path;

use mm_core::js::{number, round, to_number};
use serde_json::Value;

use super::state::{head_of, text};
use super::{borrowed, World};
use crate::Out;

/// The checks a release waits for, from the one file both gates read.
pub fn required_checks(root: &Path, kind: &str) -> Result<Vec<String>, String> {
    let path = root.join(".github").join("required-checks.json");
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let all: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let list: Option<Vec<String>> = all
        .get(kind)
        .and_then(Value::as_array)
        .and_then(|l| l.iter().map(|n| n.as_str().map(String::from)).collect());
    list.filter(|l| !l.is_empty()).ok_or_else(|| format!(".github/required-checks.json has no \"{kind}\" list"))
}

#[derive(Debug, Default, PartialEq)]
pub struct Verdict {
    pub state: &'static str,
    pub passed: Vec<String>,
    pub pending: Vec<String>,
    pub missing: Vec<String>,
    pub failed: Vec<String>,
}

/// Where a commit stands against a list of required checks.
///
/// Only runs made by GitHub Actions count, and of a re-run the newest is the answer. A check passes
/// only on "success": "skipped" or "neutral" means it did not actually run.
pub fn evaluate(check_runs: &[Value], required: &[String]) -> Verdict {
    let mut latest: HashMap<&str, &Value> = HashMap::new();
    let id = |run: &Value| run.get("id").and_then(Value::as_f64).unwrap_or(0.0);
    for run in check_runs {
        let slug = run.get("app").and_then(|a| a.get("slug")).and_then(Value::as_str).unwrap_or("");
        if !slug.is_empty() && slug != "github-actions" {
            continue;
        }
        let name = text(run, "name");
        if latest.get(name).is_none_or(|prev| id(run) > id(prev)) {
            latest.insert(name, run);
        }
    }
    let mut out = Verdict { state: "pass", ..Verdict::default() };
    for name in required {
        match latest.get(name.as_str()) {
            None => out.missing.push(name.clone()),
            Some(run) if text(run, "status") != "completed" => out.pending.push(name.clone()),
            Some(run) if text(run, "conclusion") == "success" => out.passed.push(name.clone()),
            Some(run) => {
                let how = run.get("conclusion").and_then(Value::as_str).unwrap_or("null");
                out.failed.push(format!("{name} ({how})"));
            }
        }
    }
    if !out.failed.is_empty() {
        out.state = "fail";
    } else if !out.pending.is_empty() || !out.missing.is_empty() {
        out.state = "wait";
    }
    out
}

/// A one-line account of the state, for the log.
pub fn describe(result: &Verdict) -> String {
    let parts: Vec<String> = [
        ("failed", &result.failed),
        ("running", &result.pending),
        ("not started", &result.missing),
        ("passed", &result.passed),
    ]
    .iter()
    .filter(|(_, l)| !l.is_empty())
    .map(|(what, l)| format!("{what}: {}", l.join(", ")))
    .collect();
    format!("{}  {}", result.state, parts.join("; "))
}

/// Whether a commit is on main, from the status GitHub's compare API gives for main...sha.
/// "ahead" and "diverged" carry something main does not have, and an unread answer is a refusal.
pub fn on_main(status: Option<&str>) -> bool {
    matches!(status, Some("identical" | "behind"))
}

fn get(w: &World, what: &str, url: &str, token: &str) -> Result<Value, String> {
    let mut headers = w.github_headers(token);
    headers.push(("User-Agent", "dota2-mod-manager-release-gate".into()));
    let res = w.http.request(what, "GET", url, &borrowed(&headers), None)?;
    if !res.ok() {
        return Err(format!("{what}: HTTP {} {}", res.status, head_of(&res.body, 160)));
    }
    res.json()
}

/// GitHub's word on where a commit stands against main.
pub fn compare_with_main(w: &World, repo: &str, sha: &str, token: &str) -> Result<Option<String>, String> {
    let url = format!("https://api.github.com/repos/{repo}/compare/main...{sha}");
    let body = get(w, &format!("compare main...{sha}"), &url, token)?;
    Ok(body.get("status").and_then(Value::as_str).map(String::from))
}

fn check_runs_for(w: &World, repo: &str, sha: &str, token: &str) -> Result<Vec<Value>, String> {
    let mut runs = Vec::new();
    for page in 1..=10 {
        let url = format!("https://api.github.com/repos/{repo}/commits/{sha}/check-runs?per_page=100&page={page}");
        let body = get(w, &format!("check runs for {sha}"), &url, token)?;
        let got = body.get("check_runs").and_then(Value::as_array).cloned().unwrap_or_default();
        let total = body.get("total_count").and_then(Value::as_f64).unwrap_or(0.0);
        let empty = got.is_empty();
        runs.extend(got);
        if runs.len() as f64 >= total || empty {
            break;
        }
    }
    Ok(runs)
}

fn setting(w: &World, name: &str, default: f64) -> f64 {
    let raw = w.env(name);
    let n = if raw.is_empty() { default } else { to_number(&Value::String(raw)) };
    if n.is_finite() && n >= 0.0 {
        n
    } else {
        default
    }
}

pub fn run(args: &[String], root: &Path, w: &World, out: Out, err: Out) -> Result<u8, String> {
    let sha = args.first().map_or("", String::as_str);
    let once = args.iter().any(|a| a == "--once");
    let repo = w.repository();
    let token = Some(w.env("GH_TOKEN")).filter(|s| !s.is_empty()).unwrap_or_else(|| w.env("GITHUB_TOKEN"));
    let timeout_ms = setting(w, "GATE_TIMEOUT_MINUTES", 60.0) * 60_000.0;
    let poll_ms = setting(w, "GATE_POLL_SECONDS", 30.0) * 1000.0;
    let is_sha = (7..=40).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_sha {
        let _ = writeln!(err, "usage: mm-ci release-gate <commit sha> [--once]");
        return Ok(64);
    }
    let short = &sha[..7];
    let at = compare_with_main(w, &repo, sha, &token)?;
    if !on_main(at.as_deref()) {
        let at = at.as_deref().unwrap_or("undefined");
        let _ = writeln!(err, "::error::{short} is not on main (compare says \"{at}\"). A release goes out only from a commit that reached main through an approved pull request: merge it, then tag the merged commit.");
        return Ok(1);
    }
    tell!(out, "{short} is on main");
    let required = required_checks(root, "release")?;
    let started = (w.now_ms)();
    loop {
        let result = evaluate(&check_runs_for(w, &repo, sha, &token)?, &required);
        tell!(out, "{}", describe(&result));
        out.flush().map_err(|e| e.to_string())?;
        if result.state == "pass" {
            tell!(out, "{short} passed every check a release needs");
            return Ok(0);
        }
        if result.state == "fail" {
            let _ = writeln!(err, "::error::{short} did not pass {}. Nothing is signed or published from it: fix main, then tag the commit that passes.", result.failed.join(", "));
            return Ok(1);
        }
        if once {
            return Ok(2);
        }
        if ((w.now_ms)() - started) as f64 > timeout_ms {
            let waiting = [&result.pending[..], &result.missing[..]].concat().join(", ");
            let _ = writeln!(err, "::error::after {} minutes still waiting on {waiting}. A check that never starts is usually a workflow whose paths filter this commit did not match.", number(round(timeout_ms / 60_000.0)));
            return Ok(1);
        }
        (w.sleep)(poll_ms as u64);
    }
}
