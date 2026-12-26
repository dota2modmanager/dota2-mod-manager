//! Contributor licence agreement automation (`mm-ci cla <check|sign|remind|backfill>`).
//!
//! GitHub turns `pull_request_target` off on public repositories, so the work is split:
//! - `check`: on `pull_request`, read-only; fails if any commit author has not signed.
//! - `sign`: on `issue_comment`, from `main`; records the signature on `cla-signatures` and reruns
//!   a failed check on that pull request.
//! - `remind`: on `workflow_run`, from `main`; leaves one reminder comment on the pull request.
//! - `backfill`: on `workflow_dispatch`, from `main`; records comments posted on the signing issue.

pub mod logic;
#[cfg(test)]
mod tests;

use std::fs;

use serde_json::{json, Value};

use crate::dota_watch::http::{Http, UreqHttp};
use crate::Out;
use logic::{
    decode_signatures_file, encode_signatures_b64, is_signature, reminder_body, unsigned, BRANCH,
    DOC, FILE, MARK, SENTENCE, SIGNING_ISSUE,
};

pub struct ClaEnv {
    pub repo: String,
    pub token: String,
    pub event_path: String,
}

impl ClaEnv {
    pub fn from_env() -> Self {
        let get = |k: &str| std::env::var(k).unwrap_or_default();
        Self {
            repo: get("GITHUB_REPOSITORY"),
            token: get("GITHUB_TOKEN"),
            event_path: get("GITHUB_EVENT_PATH"),
        }
    }
}

struct ApiError {
    status: Option<u16>,
    message: String,
}

impl ApiError {
    fn from_msg(message: String) -> Self {
        Self {
            status: None,
            message,
        }
    }
}

fn api(
    http: &dyn Http,
    env: &ClaEnv,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Option<Value>, ApiError> {
    if env.repo.is_empty() {
        return Err(ApiError::from_msg("GITHUB_REPOSITORY is not set".into()));
    }
    let url = format!("https://api.github.com/repos/{}{path}", env.repo);
    let what = format!("{method} {path}");
    let auth = format!("Bearer {}", env.token);
    let mut headers = vec![
        ("authorization", auth.as_str()),
        ("accept", "application/vnd.github+json"),
        ("x-github-api-version", "2022-11-28"),
        ("user-agent", "dota2-mod-manager-cla"),
    ];
    let payload = body
        .map(|b| serde_json::to_vec(b).map_err(|e| ApiError::from_msg(format!("{what}: {e}"))))
        .transpose()?;
    if payload.is_some() {
        headers.push(("content-type", "application/json"));
    }

    let res = http
        .request(&what, method, &url, &headers, payload.as_deref())
        .map_err(ApiError::from_msg)?;
    if res.status == 404 && method == "GET" {
        return Ok(None);
    }
    if !res.ok() {
        let text = String::from_utf8_lossy(&res.body);
        return Err(ApiError {
            status: Some(res.status),
            message: format!("{method} {path}: {} {text}", res.status),
        });
    }
    if res.status == 204 {
        return Ok(None);
    }
    let val = res
        .json()
        .map_err(|e| ApiError::from_msg(format!("{method} {path}: {e}")))?;
    Ok(Some(val))
}

fn read_signatures(http: &dyn Http, env: &ClaEnv) -> Result<(Option<String>, Vec<Value>), String> {
    let path = format!("/contents/{FILE}?ref={BRANCH}");
    let Some(file) = api(http, env, "GET", &path, None).map_err(|e| e.message)? else {
        return Ok((None, Vec::new()));
    };
    let (sha, list) = decode_signatures_file(&file)?;
    Ok((Some(sha), list))
}

fn pr_commits(http: &dyn Http, env: &ClaEnv, number: u64) -> Result<Vec<Value>, String> {
    let mut all = Vec::new();
    for page in 1u32.. {
        let path = format!("/pulls/{number}/commits?per_page=100&page={page}");
        let reply = api(http, env, "GET", &path, None)
            .map_err(|e| e.message)?
            .ok_or_else(|| format!("GET {path}: 404"))?;
        let batch = reply
            .as_array()
            .ok_or_else(|| format!("GET {path}: expected JSON array"))?;
        let len = batch.len();
        all.extend(batch.iter().cloned());
        if len < 100 {
            return Ok(all);
        }
    }
    Ok(all)
}

fn check(http: &dyn Http, env: &ClaEnv, event: &Value, out: Out) -> Result<u8, String> {
    let pr_number = event
        .get("pull_request")
        .and_then(|p| p.get("number"))
        .and_then(Value::as_u64)
        .ok_or_else(|| "event missing pull_request.number".to_string())?;
    let (_, list) = read_signatures(http, env)?;
    let commits = pr_commits(http, env, pr_number)?;
    let missing = unsigned(&commits, &list)?;
    if missing.is_empty() {
        tell!(out, "Every author of this pull request has signed the CLA.");
        return Ok(0);
    }
    for m in &missing {
        tell!(out, "::error::{m} has not signed the CLA");
    }
    tell!(
        out,
        "Read {DOC} and post this comment on the pull request:\n{SENTENCE}"
    );
    Ok(1)
}

fn record(
    http: &dyn Http,
    env: &ClaEnv,
    comment: &Value,
    number: u64,
    repo_id: i64,
) -> Result<bool, String> {
    let user = comment
        .get("user")
        .ok_or_else(|| "comment missing user".to_string())?;
    let login = user
        .get("login")
        .and_then(Value::as_str)
        .ok_or_else(|| "comment.user missing login".to_string())?;
    let user_id = user
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "comment.user missing id".to_string())?;
    let comment_id = comment
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "comment missing id".to_string())?;
    let created_at = comment
        .get("created_at")
        .and_then(Value::as_str)
        .ok_or_else(|| "comment missing created_at".to_string())?;

    // Retry after a 409 conflict by reading the file again, so two people signing at once both land.
    for attempt in 0..3 {
        let (sha, mut list) = read_signatures(http, env)?;
        if list
            .iter()
            .any(|s| s.get("id").and_then(Value::as_i64) == Some(user_id))
        {
            return Ok(false);
        }
        list.push(json!({
            "name": login,
            "id": user_id,
            "comment_id": comment_id,
            "created_at": created_at,
            "repoId": repo_id,
            "pullRequestNo": number,
        }));
        let content = encode_signatures_b64(&list)?;
        let mut body = serde_json::Map::new();
        body.insert(
            "message".into(),
            Value::String(format!("@{login} signed the CLA in #{number}")),
        );
        body.insert("content".into(), Value::String(content));
        body.insert("branch".into(), Value::String(BRANCH.into()));
        if let Some(s) = sha {
            body.insert("sha".into(), Value::String(s));
        }
        match api(
            http,
            env,
            "PUT",
            &format!("/contents/{FILE}"),
            Some(&Value::Object(body)),
        ) {
            Ok(_) => return Ok(true),
            Err(e) if attempt < 2 && e.status == Some(409) => continue,
            Err(e) => return Err(e.message),
        }
    }
    Ok(false)
}

fn rerun(http: &dyn Http, env: &ClaEnv, number: u64) -> Result<(), String> {
    let pr_path = format!("/pulls/{number}");
    let pr = api(http, env, "GET", &pr_path, None)
        .map_err(|e| e.message)?
        .ok_or_else(|| format!("GET {pr_path}: 404"))?;
    let head_sha = pr
        .get("head")
        .and_then(|h| h.get("sha"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("GET {pr_path}: missing head.sha"))?;
    let runs_path = format!(
        "/actions/workflows/cla.yml/runs?event=pull_request&head_sha={head_sha}&per_page=5"
    );
    let runs = api(http, env, "GET", &runs_path, None)
        .map_err(|e| e.message)?
        .ok_or_else(|| format!("GET {runs_path}: 404"))?;
    let workflow_runs = runs
        .get("workflow_runs")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("GET {runs_path}: missing workflow_runs array"))?;
    if let Some(last) = workflow_runs.first() {
        if last.get("conclusion").and_then(Value::as_str) == Some("failure") {
            let id = last
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| "workflow run missing id".to_string())?;
            api(
                http,
                env,
                "POST",
                &format!("/actions/runs/{id}/rerun"),
                None,
            )
            .map_err(|e| e.message)?;
        }
    }
    Ok(())
}

fn sign(http: &dyn Http, env: &ClaEnv, event: &Value) -> Result<u8, String> {
    let comment = event
        .get("comment")
        .ok_or_else(|| "event missing comment".to_string())?;
    let issue = event
        .get("issue")
        .ok_or_else(|| "event missing issue".to_string())?;
    if !is_signature(comment.get("body").and_then(Value::as_str)) {
        return Ok(0);
    }
    let is_pr = issue.get("pull_request").is_some_and(|v| !v.is_null());
    let number = issue
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| "event missing issue.number".to_string())?;
    if !is_pr && number != SIGNING_ISSUE {
        return Ok(0);
    }
    let repo_id = event
        .get("repository")
        .and_then(|r| r.get("id"))
        .and_then(Value::as_i64)
        .ok_or_else(|| "event missing repository.id".to_string())?;
    if record(http, env, comment, number, repo_id)? {
        let login = comment
            .get("user")
            .and_then(|u| u.get("login"))
            .and_then(Value::as_str)
            .ok_or_else(|| "comment.user missing login".to_string())?;
        api(
            http,
            env,
            "POST",
            &format!("/issues/{number}/comments"),
            Some(&json!({ "body": format!("@{login} signed the CLA. Thank you.") })),
        )
        .map_err(|e| e.message)?;
    }
    if is_pr {
        rerun(http, env, number)?;
    }
    Ok(0)
}

fn backfill(http: &dyn Http, env: &ClaEnv, event: &Value, out: Out) -> Result<u8, String> {
    let repo_id = event
        .get("repository")
        .and_then(|r| r.get("id"))
        .and_then(Value::as_i64)
        .ok_or_else(|| "event missing repository.id".to_string())?;
    for page in 1u32.. {
        let path = format!("/issues/{SIGNING_ISSUE}/comments?per_page=100&page={page}");
        let reply = api(http, env, "GET", &path, None)
            .map_err(|e| e.message)?
            .ok_or_else(|| format!("GET {path}: 404"))?;
        let batch = reply
            .as_array()
            .ok_or_else(|| format!("GET {path}: expected JSON array"))?;
        for c in batch {
            if is_signature(c.get("body").and_then(Value::as_str))
                && record(http, env, c, SIGNING_ISSUE, repo_id)?
            {
                let login = c
                    .get("user")
                    .and_then(|u| u.get("login"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                tell!(out, "recorded @{login}");
            }
        }
        if batch.len() < 100 {
            return Ok(0);
        }
    }
    Ok(0)
}

fn remind(http: &dyn Http, env: &ClaEnv, event: &Value) -> Result<u8, String> {
    let run = event
        .get("workflow_run")
        .ok_or_else(|| "event missing workflow_run".to_string())?;
    if run.get("event").and_then(Value::as_str) != Some("pull_request")
        || run.get("conclusion").and_then(Value::as_str) != Some("failure")
    {
        return Ok(0);
    }
    let head_sha = run
        .get("head_sha")
        .and_then(Value::as_str)
        .ok_or_else(|| "workflow_run missing head_sha".to_string())?;

    let mut pr_numbers: Vec<u64> = run
        .get("pull_requests")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| p.get("number").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default();

    // GitHub leaves pull_requests empty for a run from a fork, so find it by the commit it checked.
    if pr_numbers.is_empty() {
        let path = "/pulls?state=open&per_page=100";
        let open = api(http, env, "GET", path, None)
            .map_err(|e| e.message)?
            .ok_or_else(|| format!("GET {path}: 404"))?;
        let arr = open
            .as_array()
            .ok_or_else(|| format!("GET {path}: expected JSON array"))?;
        for p in arr {
            if p.get("head")
                .and_then(|h| h.get("sha"))
                .and_then(Value::as_str)
                == Some(head_sha)
            {
                if let Some(num) = p.get("number").and_then(Value::as_u64) {
                    pr_numbers.push(num);
                }
            }
        }
    }

    for number in pr_numbers {
        let comments_path = format!("/issues/{number}/comments?per_page=100");
        let comments = api(http, env, "GET", &comments_path, None)
            .map_err(|e| e.message)?
            .ok_or_else(|| format!("GET {comments_path}: 404"))?;
        let arr = comments
            .as_array()
            .ok_or_else(|| format!("GET {comments_path}: expected JSON array"))?;
        if arr.iter().any(|c| {
            c.get("body")
                .and_then(Value::as_str)
                .is_some_and(|b| b.contains(MARK))
        }) {
            continue;
        }
        let (_, list) = read_signatures(http, env)?;
        let missing = unsigned(&pr_commits(http, env, number)?, &list)?;
        if missing.is_empty() {
            continue;
        }
        api(
            http,
            env,
            "POST",
            &format!("/issues/{number}/comments"),
            Some(&json!({ "body": reminder_body(&missing) })),
        )
        .map_err(|e| e.message)?;
    }
    Ok(0)
}

pub fn run_with(
    http: &dyn Http,
    env: &ClaEnv,
    args: &[String],
    out: Out,
    err: Out,
) -> Result<u8, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    if !matches!(cmd, "check" | "sign" | "remind" | "backfill") {
        let _ = writeln!(err, "usage: mm-ci cla <check|sign|remind|backfill>");
        return Ok(2);
    }
    if env.event_path.is_empty() {
        return Err("GITHUB_EVENT_PATH is not set".into());
    }
    let raw =
        fs::read_to_string(&env.event_path).map_err(|e| format!("{}: {e}", env.event_path))?;
    let event: Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", env.event_path))?;
    match cmd {
        "check" => check(http, env, &event, out),
        "sign" => sign(http, env, &event),
        "remind" => remind(http, env, &event),
        "backfill" => backfill(http, env, &event, out),
        _ => unreachable!(),
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    let env = ClaEnv::from_env();
    run_with(&http, &env, args, out, &mut std::io::stderr())
}
