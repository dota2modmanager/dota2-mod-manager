//! Pure parsers and helpers for the radar: workflow schedules, incident write-ups, npm audit,
//! osv-scanner.toml, issue forms, branch rules, badge drift and starved jobs.

use std::collections::{BTreeSet, HashMap, HashSet};

use indexmap::IndexMap;
use serde_json::Value;

use super::time::parse_date_ms;
use crate::dota_watch::cmp_ci;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowFile {
    pub file: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub file: String,
    pub name: String,
    pub interval_hours: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueAuthor {
    pub author_association: String,
    pub created_at: String,
    pub user_login: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueComment {
    pub author_association: String,
    pub created_at: String,
    pub user_login: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditFinding {
    pub name: String,
    pub severity: String,
    pub direct: bool,
    pub title: Option<String>,
    pub url: Option<String>,
    pub through: Vec<String>,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedAdvisory {
    pub id: String,
    pub until: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveredAdvisory {
    pub id: String,
    pub until: Option<String>,
    pub reason: String,
    pub expired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRuleGaps {
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    pub code_scanning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadgeDrift {
    pub behind: Vec<String>,
    pub disagree: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInfo {
    pub name: String,
    pub conclusion: String,
    pub runner_id: Option<u64>,
}

/// How often a cron expression fires, roughly, in hours. Only the shapes this repository uses need
/// to be right; anything else falls back to a day, which errs toward noticing a silence late
/// rather than raising a false one.
pub fn cron_interval_hours(expr: &str) -> Option<f64> {
    let f: Vec<&str> = expr.split_whitespace().collect();
    if f.len() != 5 {
        return None;
    }
    let (min, hour, dom, mon, dow) = (f[0], f[1], f[2], f[3], f[4]);
    let step = |field: &str| -> Option<f64> {
        let rest = field.strip_prefix("*/")?;
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = rest.parse::<f64>().ok()?;
        (n > 0.0).then_some(n)
    };
    if dow != "*" {
        return Some(168.0);
    }
    if dom != "*" || mon != "*" {
        return Some(720.0);
    }
    if hour == "*" {
        return Some(step(min).map_or(1.0, |s| s / 60.0));
    }
    if let Some(hs) = step(hour) {
        return Some(hs);
    }
    if hour.contains(',') {
        return Some(24.0 / (hour.split(',').count() as f64));
    }
    Some(24.0)
}

/// Scheduled workflows and how often each should run, read from the workflow files themselves.
pub fn schedules_from(files: &[WorkflowFile]) -> Vec<Schedule> {
    let mut out = Vec::new();
    for wf in files {
        let mut hours = Vec::new();
        let mut rest = wf.text.as_str();
        while let Some(pos) = rest.find("cron:") {
            rest = &rest[pos + 5..];
            let trimmed = rest.trim_start();
            let Some(q) = trimmed
                .as_bytes()
                .first()
                .copied()
                .filter(|&b| b == b'\'' || b == b'"')
            else {
                continue;
            };
            let after_open = &trimmed[1..];
            // Matches JS /cron:\s*['"]([^'"]+)['"]/g: stops at either quote kind
            if let Some(end) = after_open.find(['\'', '"']) {
                let expr = &after_open[..end];
                if !expr.is_empty() {
                    if let Some(h) = cron_interval_hours(expr).filter(|&h| h != 0.0) {
                        hours.push(h);
                    }
                }
                rest = &after_open[end + 1..];
            } else {
                let _ = q;
                break;
            }
        }
        if hours.is_empty() {
            continue;
        }
        let raw_name = wf
            .text
            .lines()
            .find_map(|line| {
                let line = line.strip_suffix('\r').unwrap_or(line);
                let after = line.strip_prefix("name:")?;
                let val = after.trim_start_matches([' ', '\t']);
                (!val.is_empty()).then_some(val)
            })
            .unwrap_or(&wf.file)
            .trim();
        let name = strip_outer_quotes(raw_name).to_string();
        let interval_hours = hours.into_iter().fold(f64::INFINITY, f64::min);
        out.push(Schedule {
            file: wf.file.clone(),
            name,
            interval_hours,
        });
    }
    out
}

/// Strip at most one leading and/or trailing `'` or `"`, matching `.replace(/^['"]|['"]$/g, '')`.
fn strip_outer_quotes(s: &str) -> &str {
    let s = s
        .strip_prefix('\'')
        .or_else(|| s.strip_prefix('"'))
        .unwrap_or(s);
    s.strip_suffix('\'')
        .or_else(|| s.strip_suffix('"'))
        .unwrap_or(s)
}

/// Workflows that only start when a release is published. They never run on main, so the radar has
/// to look at their last run wherever it happened, or a red one is invisible.
pub fn release_triggered(files: &[WorkflowFile]) -> Vec<String> {
    files
        .iter()
        .filter(|wf| {
            let on_block = split_top_level_blocks(&wf.text)
                .into_iter()
                .find(|block| block.starts_with("on:"))
                .unwrap_or("");
            on_block.lines().any(|line| line.starts_with("  release:"))
        })
        .map(|wf| wf.file.clone())
        .collect()
}

/// Match JS `text.split(/\n(?=[a-z])/)`.
fn split_top_level_blocks(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut blocks = Vec::new();
    let mut start = 0;
    for i in 0..bytes.len() {
        if bytes[i] == b'\n' && bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase) {
            blocks.push(&text[start..i]);
            start = i + 1;
        }
    }
    blocks.push(&text[start..]);
    blocks
}

pub fn last_gone_over(decisions_text: &str) -> Option<String> {
    const NEEDLE: &str = "Last gone over on ";
    let mut rest = decisions_text;
    while let Some(pos) = rest.find(NEEDLE) {
        let after = &rest[pos + NEEDLE.len()..];
        if let Some(date) = after.get(..10) {
            if super::time::is_yyyy_mm_dd(date) {
                return Some(date.to_string());
            }
        }
        rest = after;
    }
    None
}

fn is_maintainer(assoc: &str) -> bool {
    matches!(assoc, "OWNER" | "MEMBER" | "COLLABORATOR")
}

pub fn is_bot(login: Option<&str>) -> bool {
    login.is_some_and(|l| l.ends_with("[bot]"))
}

fn is_cla_signature(body: &str) -> bool {
    const PHRASE: &str = "i have read the cla document and i hereby sign the cla";
    let trimmed = body.trim_start();
    let Some(prefix) = trimmed.get(..PHRASE.len()) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case(PHRASE) {
        return false;
    }
    // `\b` word boundary after "CLA": end of string or non-[A-Za-z0-9_]
    match trimmed.as_bytes().get(PHRASE.len()) {
        None => true,
        Some(&b) => !(b.is_ascii_alphanumeric() || b == b'_'),
    }
}

/// Since when an issue has been waiting on the maintainer, or None when it is not. The last
/// word decides: a report nobody from the project has answered waits from when it was opened,
/// and a thread where someone replied after the maintainer waits from that reply. An issue the
/// maintainer opened and nobody else has touched is backlog, not a question. Neither is a signature
/// under the contributor licence agreement (#1026): cla.yml answers it on the spot.
pub fn waiting_since(issue: &IssueAuthor, comments: &[IssueComment]) -> Option<String> {
    let last = comments
        .iter()
        .rfind(|c| !is_bot(c.user_login.as_deref()) && !is_cla_signature(&c.body));
    if let Some(c) = last {
        return if is_maintainer(&c.author_association) {
            None
        } else {
            Some(c.created_at.clone())
        };
    }
    if is_maintainer(&issue.author_association) || is_bot(issue.user_login.as_deref()) {
        return None;
    }
    Some(issue.created_at.clone())
}

/// The issues the incident write-ups answer: the `Issue` row in each file under docs/incidents/.
pub fn incident_issues(texts: &[&str]) -> Vec<u64> {
    let mut named = BTreeSet::new();
    for text in texts {
        let row = text.lines().find_map(|line| {
            let trimmed = line.trim_end();
            let inner = trimmed.strip_prefix("| Issue | ")?.strip_suffix(" |")?;
            (!inner.is_empty()).then_some(inner)
        });
        if let Some(cell) = row {
            let bytes = cell.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'#' {
                    let start = i + 1;
                    let mut end = start;
                    while end < bytes.len() && bytes[end].is_ascii_digit() {
                        end += 1;
                    }
                    if end > start {
                        if let Ok(n) = cell[start..end].parse::<u64>() {
                            named.insert(n);
                        }
                        i = end;
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    named.into_iter().collect()
}

/// One entry per vulnerable package in an `npm audit --json` report (format 2), by name.
pub fn audit_findings(report: &Value) -> Vec<AuditFinding> {
    let Some(vulns) = report.get("vulnerabilities").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out: Vec<AuditFinding> = vulns
        .values()
        .map(|v| {
            let via = v.get("via").and_then(Value::as_array);
            // an advisory of its own is an object; a package that is only vulnerable through another names it
            let advisory = via.and_then(|arr| arr.iter().find(|x| x.is_object()));
            let through: Vec<String> = via
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            let fix = match v.get("fixAvailable") {
                Some(Value::Bool(true)) => Some("npm audit fix".into()),
                Some(Value::Object(o)) => {
                    let name = o.get("name").and_then(Value::as_str).unwrap_or("");
                    let version = o.get("version").and_then(Value::as_str).unwrap_or("");
                    let major = o
                        .get("isSemVerMajor")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    Some(format!(
                        "{name} {version}{}",
                        if major { ", a major update" } else { "" }
                    ))
                }
                _ => None,
            };
            AuditFinding {
                name: v
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                severity: v
                    .get("severity")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("unrated")
                    .to_string(),
                direct: v.get("isDirect").and_then(Value::as_bool).unwrap_or(false),
                title: advisory
                    .and_then(|a| a.get("title"))
                    .and_then(Value::as_str)
                    .map(String::from),
                url: advisory
                    .and_then(|a| a.get("url"))
                    .and_then(Value::as_str)
                    .map(String::from),
                through,
                fix,
            }
        })
        .collect();
    out.sort_by(|a, b| cmp_ci(&a.name, &b.name));
    out
}

/// The advisories this project decided to live with, from an osv-scanner.toml beside a lockfile.
///
/// One list answers two readers. OpenSSF Scorecard's Vulnerabilities check runs OSV-Scanner, which
/// skips what that file lists, and the radar stops asking for a decision on the same entries. Each
/// entry has a date it runs out on, so an accepted risk comes back as a question by itself rather
/// than staying accepted because nobody looked again. Only what the radar needs from the format is
/// read: [[IgnoredVulns]] tables with id, ignoreUntil and reason.
pub fn accepted_advisories(toml: Option<&str>) -> Vec<AcceptedAdvisory> {
    let Some(text) = toml else { return Vec::new() };
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut active = false;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim();
        if trimmed == "[[IgnoredVulns]]" {
            blocks.push(Vec::new());
            active = true;
            continue;
        }
        if trimmed.starts_with('[') {
            active = false;
            continue;
        }
        if active {
            if let Some(cur) = blocks.last_mut() {
                cur.push(line);
            }
        }
    }
    let get = |lines: &[&str], key: &str| -> Option<String> {
        for &line in lines {
            let trimmed = line.trim_start();
            let Some(after_key) = trimmed.strip_prefix(key) else {
                continue;
            };
            let after_ws = after_key.trim_start_matches([' ', '\t']);
            let Some(after_eq) = after_ws.strip_prefix('=') else {
                continue;
            };
            let val = after_eq.trim_start_matches([' ', '\t']);
            if let Some(rest) = val.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    return Some(rest[..end].to_string());
                }
            } else {
                let end = val
                    .find(|c: char| c.is_whitespace() || c == '#')
                    .unwrap_or(val.len());
                if end > 0 {
                    return Some(val[..end].to_string());
                }
            }
        }
        None
    };
    let mut out = Vec::new();
    for lines in &blocks {
        if let Some(id) = get(lines, "id").filter(|s| !s.is_empty()) {
            out.push(AcceptedAdvisory {
                id,
                until: get(lines, "ignoreUntil"),
                reason: get(lines, "reason").unwrap_or_default(),
            });
        }
    }
    out
}

/// Whether the repository's issue forms are ones GitHub counts: a .yml in .github/ISSUE_TEMPLATE
/// other than config.yml, with a name and a description at the top level. GitHub's community profile
/// API reports issue_template as missing for issue forms all the same (it looks for the older
/// Markdown templates), while the repository's own Community Standards page counts them, so the
/// radar checks the forms itself instead of believing that one field.
pub fn issue_forms_valid(files: &[(String, String)]) -> bool {
    files.iter().any(|(name, text)| {
        let lower = name.to_ascii_lowercase();
        let is_yaml = lower.ends_with(".yml") || lower.ends_with(".yaml");
        let is_config = lower == "config.yml" || lower == "config.yaml";
        is_yaml
            && !is_config
            && has_non_empty_field(text, "name:")
            && has_non_empty_field(text, "description:")
    })
}

/// Match JS `/^<prefix>\s*\S/m`.
fn has_non_empty_field(text: &str, prefix: &str) -> bool {
    let mut offset = 0;
    for line in text.split('\n') {
        if line.starts_with(prefix) {
            let after = &text[offset + prefix.len()..];
            if !after.trim_start().is_empty() {
                return true;
            }
        }
        offset += line.len() + 1;
    }
    false
}

/// Which findings an accepted advisory covers: the package it names, and every package that is
/// vulnerable only through covered ones (npm audit lists the whole chain up to a direct dependency).
pub fn accepted_findings(
    found: &[AuditFinding],
    accepted: &[AcceptedAdvisory],
    now_ms: f64,
) -> IndexMap<String, CoveredAdvisory> {
    let by_name: HashMap<&str, &AuditFinding> =
        found.iter().map(|f| (f.name.as_str(), f)).collect();
    let mut own: HashMap<&str, CoveredAdvisory> = HashMap::new();
    for f in found {
        let entry = accepted.iter().find(|a| {
            f.url
                .as_deref()
                .is_some_and(|u| u.ends_with(&format!("/{}", a.id)))
        });
        if let Some(a) = entry {
            let expired = a
                .until
                .as_deref()
                .filter(|u| !u.is_empty())
                .is_some_and(|u| parse_date_ms(u) < now_ms);
            own.insert(
                f.name.as_str(),
                CoveredAdvisory {
                    id: a.id.clone(),
                    until: a.until.clone(),
                    reason: a.reason.clone(),
                    expired,
                },
            );
        }
    }
    /* The advisories a package is vulnerable through, followed down the chain. npm audit's chain can
    loop (app-builder-lib through dmg-builder, dmg-builder through app-builder-lib), so each name is
    visited once. A name the report does not list is a root nobody accepted. */
    fn roots<'a>(
        name: &'a str,
        by_name: &HashMap<&'a str, &'a AuditFinding>,
        seen: &mut HashSet<&'a str>,
        out: &mut Vec<&'a str>,
    ) {
        if !seen.insert(name) {
            return;
        }
        let Some(f) = by_name.get(name) else {
            out.push(name);
            return;
        };
        if f.url.as_deref().is_some_and(|u| !u.is_empty()) {
            out.push(f.name.as_str());
        }
        for n in &f.through {
            roots(n.as_str(), by_name, seen, out);
        }
    }
    let mut out = IndexMap::new();
    for f in found {
        let mut r = Vec::new();
        roots(f.name.as_str(), &by_name, &mut HashSet::new(), &mut r);
        if r.is_empty() || !r.iter().all(|n| own.contains_key(n)) {
            continue;
        }
        let first = &own[r[0]];
        let expired = r.iter().any(|n| own[n].expired);
        out.insert(
            f.name.clone(),
            CoveredAdvisory {
                id: first.id.clone(),
                until: first.until.clone(),
                reason: first.reason.clone(),
                expired,
            },
        );
    }
    out
}

/// What the branch rule on main enforces, set against what the repository says it should.
pub fn branch_rule_gaps(rules: &[Value], listed: &[String]) -> BranchRuleGaps {
    let mut required: Vec<String> = Vec::new();
    for r in rules {
        if r.get("type").and_then(Value::as_str) == Some("required_status_checks") {
            if let Some(arr) = r
                .get("parameters")
                .and_then(|p| p.get("required_status_checks"))
                .and_then(Value::as_array)
            {
                for c in arr {
                    if let Some(ctx) = c.get("context").and_then(Value::as_str) {
                        required.push(ctx.to_string());
                    }
                }
            }
        }
    }
    let code_scanning = rules.iter().any(|r| {
        r.get("type").and_then(Value::as_str) == Some("code_scanning")
            && r.get("parameters")
                .and_then(|p| p.get("code_scanning_tools"))
                .and_then(Value::as_array)
                .is_some_and(|tools| {
                    tools
                        .iter()
                        .any(|t| t.get("tool").and_then(Value::as_str) == Some("CodeQL"))
                })
    });
    BranchRuleGaps {
        missing: listed
            .iter()
            .filter(|name| !required.contains(name))
            .cloned()
            .collect(),
        extra: required
            .into_iter()
            .filter(|name| !listed.contains(name))
            .collect(),
        code_scanning,
    }
}

/// Where the badge entry and this repository disagree about their own answers.
///
/// `behind` is a criterion this repository answers and the entry has not taken: the robot on the
/// form fills blanks only, so an answer written here after somebody pressed it never arrives.
/// `disagree` is worse and rarer: both sides have an answer and they are different, which means
/// somebody edited one of them by hand.
pub fn badge_drift(
    answers: &serde_json::Map<String, Value>,
    entry: &serde_json::Map<String, Value>,
) -> BadgeDrift {
    let mut behind = Vec::new();
    let mut disagree = Vec::new();
    for (key, ours) in answers {
        let Some(id) = key.strip_suffix("_status") else {
            continue;
        };
        // a criterion the entry does not carry at all belongs to a level nobody has opened yet
        let Some(theirs) = entry.get(key) else {
            continue;
        };
        let is_blank =
            theirs.is_null() || theirs.as_str().is_some_and(|s| s.is_empty() || s == "?");
        if is_blank {
            behind.push(id.to_string());
        } else if theirs != ours {
            disagree.push(format!(
                "{id}: the entry says {}, this repository says {}",
                js_str(theirs),
                js_str(ours)
            ));
        }
    }
    behind.sort();
    disagree.sort();
    BadgeDrift { behind, disagree }
}

fn js_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

/// The jobs of a failed run that GitHub never gave a machine, when nothing else in it went wrong;
/// None for any other failure. Such a job is cancelled after 15 minutes of waiting and has no runner.
/// On 2026-12-23 that was every Apple Silicon job for a day, and two red lines nobody could act on.
pub fn never_started(jobs: &[JobInfo]) -> Option<Vec<String>> {
    let bad: Vec<&JobInfo> = jobs
        .iter()
        .filter(|j| j.conclusion != "success" && j.conclusion != "skipped")
        .collect();
    if !bad.is_empty()
        && bad
            .iter()
            .all(|j| j.conclusion == "cancelled" && j.runner_id.unwrap_or(0) == 0)
    {
        Some(bad.into_iter().map(|j| j.name.clone()).collect())
    } else {
        None
    }
}
