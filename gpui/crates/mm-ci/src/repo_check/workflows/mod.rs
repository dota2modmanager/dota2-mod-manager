//! Repository workflow rules (`mm-ci repo-check`): holds `.github/workflows/` to the invariants
//! nobody should have to remember.
//!
//! Each rule started as a real gap on 2026-09-15 or a later incident: unpinned actions, missing
//! top-level permissions, a release built from a red commit, required checks drifting out of the
//! merge queue, caches leaking across pull requests, and workflows that hung or skipped silently.
//! Every rule treats a missing job, step or section as a broken rule rather than a pass.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use serde_json::Value;

use super::{Problem, Repo, Rule};

mod caches;
mod checks;
mod ci_tools;
mod permissions;
mod release_after;
mod release_build;
mod release_gate;
mod release_publish;
mod secrets;
mod site_data;
#[cfg(test)]
mod tests;

pub(super) const WF_DIR: &str = ".github/workflows";
pub(super) const RELEASE_YML: &str = ".github/workflows/release.yml";
pub(super) const CREDENTIALS_JSON: &str = ".github/credentials.json";
pub(super) const REQUIRED_CHECKS_JSON: &str = ".github/required-checks.json";

/// Compile a static regex once. Patterns are compile-time literals, never runtime input.
macro_rules! re {
    ($pat:expr) => {{
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new($pat).expect("static workflow rule regex"))
    }};
}
pub(super) use re;

pub fn rules() -> Vec<Rule> {
    let mut out = Vec::new();
    out.extend(permissions::rules());
    out.extend(secrets::rules());
    out.extend(release_gate::rules());
    out.extend(release_build::rules());
    out.extend(release_publish::rules());
    out.extend(release_after::rules());
    out.extend(checks::rules());
    out.extend(ci_tools::rules());
    out.extend(caches::rules());
    out.extend(site_data::rules());
    out
}

pub(super) fn wf_path(name: &str) -> String {
    format!("{WF_DIR}/{name}")
}

/// Every `.yml` / `.yaml` file under `.github/workflows`, sorted. Empty is a broken rule.
pub(super) fn workflow_files(repo: &dyn Repo, rule: &'static str) -> Result<Vec<String>, Problem> {
    let entries = repo.list_dir(WF_DIR).map_err(|e| Problem::new(rule, WF_DIR, e))?;
    let mut files: Vec<String> = entries
        .into_iter()
        .filter(|e| !e.is_dir && (e.name.ends_with(".yml") || e.name.ends_with(".yaml")))
        .map(|e| e.name)
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(Problem::new(rule, WF_DIR, "no workflow files found"));
    }
    Ok(files)
}

pub(super) fn read_wf(repo: &dyn Repo, rule: &'static str, file: &str) -> Result<String, Problem> {
    repo.read_lf(&wf_path(file))
        .map_err(|e| Problem::new(rule, wf_path(file), e))
}

pub(super) fn read_json(repo: &dyn Repo, rule: &'static str, rel: &str) -> Result<Value, Problem> {
    let raw = repo.read_text(rel).map_err(|e| Problem::new(rule, rel, e))?;
    serde_json::from_str(&raw).map_err(|e| Problem::new(rule, rel, format!("invalid JSON: {e}")))
}

pub(super) struct RequiredChecks {
    pub branch: Vec<String>,
    pub release: Vec<String>,
    pub pull_request_only: Vec<String>,
}

pub(super) fn required_checks(repo: &dyn Repo, rule: &'static str) -> Result<RequiredChecks, Problem> {
    let val = read_json(repo, rule, REQUIRED_CHECKS_JSON)?;
    let list = |key: &str| -> Result<Vec<String>, Problem> {
        let arr = val
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| Problem::new(rule, REQUIRED_CHECKS_JSON, format!("missing `{key}` array")))?;
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            let s = item
                .as_str()
                .ok_or_else(|| Problem::new(rule, REQUIRED_CHECKS_JSON, format!("non-string entry in `{key}`")))?;
            out.push(s.to_string());
        }
        Ok(out)
    };
    Ok(RequiredChecks {
        branch: list("branch")?,
        release: list("release")?,
        pull_request_only: list("pullRequestOnly")?,
    })
}

/// One job under `jobs:` in a workflow file. `body` always starts and ends with `\n`.
#[derive(Debug, Clone)]
pub(super) struct JobEntry {
    pub body: String,
    pub needs: Vec<String>,
}

/// Text after top-level `jobs:\n` up to the next top-level key (if any).
pub(super) fn jobs_section(text: &str) -> Option<&str> {
    let after = if let Some(rest) = text.strip_prefix("jobs:\n") {
        rest
    } else {
        text.split_once("\njobs:\n")?.1
    };
    let mut end = after.len();
    let mut offset = 0;
    for line in after.split_inclusive('\n') {
        if let Some(first) = line.as_bytes().first() {
            if !first.is_ascii_whitespace() && *first != b'#' {
                end = offset;
                break;
            }
        }
        offset += line.len();
    }
    Some(&after[..end])
}

/// Parse every job under `jobs:` in declaration order. Returns `None` if `jobs:` is missing or empty.
pub(super) fn parse_jobs(text: &str) -> Option<IndexMap<String, JobEntry>> {
    let section = jobs_section(text)?;
    let job_hdr = re!(r"^  ([A-Za-z0-9_-]+):\s*$");
    let needs_re = re!(r"\n    needs:\s*(\[[^\]]*\]|[\w-]+)");

    let mut jobs: IndexMap<String, JobEntry> = IndexMap::new();
    let mut current_id: Option<String> = None;
    let mut current_lines: Vec<&str> = Vec::new();

    let flush = |id: Option<String>, lines: &mut Vec<&str>, out: &mut IndexMap<String, JobEntry>| {
        if let Some(id) = id {
            let body = format!("\n{}\n", lines.join("\n"));
            let needs = needs_re
                .captures(&body)
                .map(|c| {
                    c[1].replace(['[', ']'], "")
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            out.insert(id, JobEntry { body, needs });
            lines.clear();
        }
    };

    for line in section.lines() {
        if let Some(cap) = job_hdr.captures(line) {
            flush(current_id.take(), &mut current_lines, &mut jobs);
            current_id = Some(cap[1].to_string());
        } else if current_id.is_some() {
            current_lines.push(line);
        }
    }
    flush(current_id, &mut current_lines, &mut jobs);

    if jobs.is_empty() {
        None
    } else {
        Some(jobs)
    }
}

pub(super) fn job_of(text: &str, name: &str) -> Option<String> {
    parse_jobs(text)?.get(name).map(|j| j.body.clone())
}

pub(super) fn require_job(text: &str, file: &str, job: &str, rule: &'static str) -> Result<String, Problem> {
    job_of(text, job).ok_or_else(|| Problem::new(rule, wf_path(file), format!("missing job `{job}`")))
}

/// Display name GitHub shows for a job (`    name: ...` or its id).
pub(super) fn job_display_name(id: &str, body: &str) -> String {
    let name_re = re!(r"\n    name:\s*([^\n]+)");
    match name_re.captures(body) {
        Some(cap) => cap[1].trim().trim_matches(|c| c == '\'' || c == '"').to_string(),
        None => id.to_string(),
    }
}

/// Job-level `    if: ...` expression, if present (single-line or block scalar).
pub(super) fn job_if(body: &str) -> Option<String> {
    let mut lines = body.split('\n');
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("    if: ") else {
            continue;
        };
        let trimmed = rest.trim();
        if matches!(trimmed, ">" | ">-" | "|" | "|-") {
            let mut parts = Vec::new();
            for next in lines {
                if next.trim().is_empty() {
                    continue;
                }
                if next.starts_with("      ") {
                    parts.push(next.trim());
                } else {
                    break;
                }
            }
            return Some(parts.join(" "));
        }
        return Some(rest.to_string());
    }
    None
}

/// Steps of one job (`      - name:` / `- uses:` / `- run:`), with the `      - ` prefix removed
/// and a trailing `\n` on each step.
pub(super) fn steps_of(job_body: &str) -> Vec<String> {
    let Some((_, after)) = job_body.split_once("\n    steps:\n") else {
        return Vec::new();
    };
    let mut steps = Vec::new();
    let mut cur: Option<String> = None;
    for line in after.lines() {
        if let Some(rest) = line.strip_prefix("      - ") {
            if rest.starts_with("name:") || rest.starts_with("uses:") || rest.starts_with("run:") {
                if let Some(mut s) = cur.take() {
                    s.push('\n');
                    steps.push(s);
                }
                cur = Some(rest.to_string());
                continue;
            }
        }
        if let Some(s) = cur.as_mut() {
            s.push('\n');
            s.push_str(line);
        }
    }
    if let Some(mut s) = cur {
        s.push('\n');
        steps.push(s);
    }
    steps
}

/// Every step across a whole workflow file (`- name:`, `- uses:` or `- run:` at any indentation).
pub(super) fn all_steps(text: &str) -> Vec<String> {
    let mut steps = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("- ") {
            if rest.starts_with("name:") || rest.starts_with("uses:") || rest.starts_with("run:") {
                if let Some(mut s) = cur.take() {
                    s.push('\n');
                    steps.push(s);
                }
                cur = Some(rest.to_string());
                continue;
            }
        }
        if let Some(s) = cur.as_mut() {
            s.push('\n');
            s.push_str(line);
        }
    }
    if let Some(mut s) = cur {
        s.push('\n');
        steps.push(s);
    }
    steps
}

pub(super) struct ReleaseGraph {
    pub jobs: IndexMap<String, JobEntry>,
    /// Every job that runs once `publish` finishes (transitively needing `publish`, excluding `publish`).
    pub after: BTreeSet<String>,
}

/// The jobs of `release.yml` by name, their `needs`, and the set of jobs after `publish`.
pub(super) fn release_jobs(repo: &dyn Repo, rule: &'static str) -> Result<(String, ReleaseGraph), Problem> {
    let text = read_wf(repo, rule, "release.yml")?;
    let jobs = parse_jobs(&text).ok_or_else(|| Problem::new(rule, RELEASE_YML, "release.yml has no jobs section"))?;
    let mut after = BTreeSet::new();
    let mut grew = true;
    while grew {
        grew = false;
        for (name, job) in &jobs {
            if after.contains(name) || name == "publish" {
                continue;
            }
            if job.needs.iter().any(|n| n == "publish" || after.contains(n)) {
                after.insert(name.clone());
                grew = true;
            }
        }
    }
    Ok((text, ReleaseGraph { jobs, after }))
}

fn is_unquoted_yaml_key(body: &str) -> bool {
    let Some(first) = body.chars().next() else {
        return false;
    };
    if first.is_whitespace() || matches!(first, '#' | '\'' | '"' | '{' | '[' | ']') {
        return false;
    }
    let Some(colon) = body.find(':') else {
        return false;
    };
    let rest = &body[colon + 1..];
    rest.is_empty() || rest.starts_with(char::is_whitespace)
}

fn is_quoted_yaml_key(body: &str) -> bool {
    let bytes = body.as_bytes();
    let Some(&q) = bytes.first().filter(|&&b| b == b'\'' || b == b'"') else {
        return false;
    };
    let q_char = q as char;
    let rest = &body[1..];
    for (idx, _) in rest.match_indices(q_char) {
        let after_q = &rest[idx + 1..];
        if let Some(after_colon) = after_q.strip_prefix(':') {
            if after_colon.is_empty() || after_colon.starts_with(char::is_whitespace) {
                return true;
            }
        }
    }
    false
}

fn opens_block_scalar(body: &str) -> bool {
    re!(r"^(?:- )?[^#\s][^:]*:\s*[|>][-+0-9]*\s*(?:#.*)?$").is_match(body) || re!(r"^- [|>][-+0-9]*\s*$").is_match(body)
}

/// Lines GitHub's YAML parser would refuse, found without a YAML library. A `run: |` block holds
/// every line indented deeper than its first one; a line less indented ends it, and has to be a key,
/// a list item or a comment of the level it falls back to. Text that is none of those makes the whole
/// file unreadable, and the workflow does not start at all.
pub(super) fn yaml_shape_problems(text: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let mut block: Option<(usize, Option<isize>)> = None;
    for (i, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let body = line.trim_start();
        let indent = line.len() - body.len();
        if let Some((parent, ref mut content)) = block {
            if content.is_none() {
                *content = Some(if indent > parent { indent as isize } else { -1 });
            }
            if let Some(c) = *content {
                if c >= 0 && indent >= c as usize {
                    continue;
                }
            }
            block = None;
        }
        if line[..indent].contains('\t') {
            bad.push(format!("{}: a tab in the indentation", i + 1));
        }
        let shaped = body.starts_with('#')
            || body == "-"
            || body.starts_with("- ")
            || is_unquoted_yaml_key(body)
            || is_quoted_yaml_key(body);
        if !shaped {
            let snippet: String = body.chars().take(70).collect();
            bad.push(format!("{}: {snippet}", i + 1));
        }
        if opens_block_scalar(body) {
            let parent = indent + if body.starts_with("- ") { 2 } else { 0 };
            block = Some((parent, None));
        }
    }
    bad
}
