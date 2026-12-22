//! An author's submissions to the catalog, for the profile's publication history and the author's
//! window's upload history (history_row, merged_history): every upload,
//! from the site or from the app, becomes a pull request in the catalog's data repository, and
//! its description names who made the mod. GitHub's search finds the ones that name the author;
//! the description says in which role, and the pull request's state says what became of it:
//! merged is accepted, closed without merging is turned down, open is on moderation.
//!
//! The descriptions come in two shapes over the catalog's history: the older
//! `**Links:** author: \`Name\`, modder: \`Other\``, and the newer
//! `👤 **Author:** **Name, Other** _(new)_`. A source (`**Source:**`, `source:`) credits a place,
//! not a person, and does not count.
//!
//! GitHub answers ten searches a minute without a key, so one author's answer is kept for ten
//! minutes, and the last good one stands in when GitHub does not answer. Nothing here needs an
//! account: the repository is public.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::net_fetch::Net;

const REPO: &str = "h6rd/Dota2PornFxData";
const SEARCH_API: &str = "https://api.github.com/search/issues";
const PR_PAGE: &str = "https://github.com/h6rd/Dota2PornFxData/pull/";
const PREVIEW_PREFIX: &str = "https://raw.githubusercontent.com/h6rd/Dota2PornFxData/";
const FRESH_MS: f64 = 10.0 * 60_000.0;
const TIMEOUT_MS: u64 = 15_000;
/// The longest author name the catalog takes (catalog/social.rs MAX_AUTHOR).
pub const MAX_AUTHOR: usize = 64;

/// Each author's last answer, by the name in lower case: when it came, and the submissions.
type Kept = HashMap<String, (f64, Vec<Value>)>;
static CACHE: Mutex<Option<Kept>> = Mutex::new(None);

/// The search for pull requests whose description mentions the name.
pub fn search_url(author: &str) -> String {
    let q = format!("repo:{REPO} is:pr \"{}\" in:body", author.replace('"', ""));
    let q: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    format!("{SEARCH_API}?q={q}&per_page=100&sort=created&order=desc")
}

fn names(list: &str) -> Vec<String> {
    list.split(',').map(|n| n.trim().trim_matches('`').trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// The credits of a "Links" line: `label: value` pairs, a value in backticks or up to the next
/// comma. Only people count: author, co-author, modder (or "modded"); a source or a preview does not.
fn links(line: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(colon) = rest.find(':') {
        let label = rest[..colon].trim().trim_start_matches(',').trim().to_lowercase();
        let after = rest[colon + 1..].trim_start();
        let (value, next) = if let Some(v) = after.strip_prefix('`') {
            match v.find('`') {
                Some(end) => (&v[..end], &v[end + 1..]),
                None => (v, ""),
            }
        } else {
            match after.find(',') {
                Some(end) => (&after[..end], &after[end + 1..]),
                None => (after, ""),
            }
        };
        let role = match label.as_str() {
            "author" | "co-author" => Some(label.clone()),
            "modder" | "modded" | "modded by" => Some("modder".to_string()),
            _ => None,
        };
        if let Some(role) = role {
            out.extend(names(value).into_iter().map(|n| (role.clone(), n)));
        }
        rest = next;
    }
    out
}

/// Who a description credits, as (role, name): author, co-author or modder; sources left out.
pub fn credited(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in body.lines() {
        // the newer shape: "👤 **Author:** **A, B** _(new)_"
        if let Some(at) = line.find("**") {
            let rest = &line[at + 2..];
            if let Some(colon) = rest.find(":**") {
                let role = rest[..colon].trim().to_lowercase();
                let after = rest[colon + 3..].trim_start();
                if matches!(role.as_str(), "author" | "co-author" | "coauthor" | "modded by" | "modder") {
                    if let Some(v) = after.strip_prefix("**").and_then(|v| v.split("**").next()) {
                        let role = if role.starts_with("mod") { "modder" } else { role.as_str() };
                        out.extend(names(v).into_iter().map(|n| (role.to_string(), n)));
                    }
                }
                // the older shapes: "**Links:** author: `A`, modded: `B`" and, oldest,
                // "**Links:** author: A, author: B, preview: https://…"
                if role == "links" {
                    out.extend(links(after));
                }
            }
        }
    }
    out
}

fn field(body: &str, name: &str) -> Option<String> {
    let key = format!("**{name}:**");
    let line = body.lines().find(|l| l.contains(&key))?;
    let v = line[line.find(&key)? + key.len()..].trim().trim_matches('*').trim();
    let v = v.split("**").next().unwrap_or(v).trim();
    (!v.is_empty() && v != "—").then(|| v.chars().take(60).collect())
}

fn preview(body: &str) -> Option<String> {
    let at = body.find("](")? + 2;
    let end = body[at..].find(')')? + at;
    let url = &body[at..end];
    (url.starts_with(PREVIEW_PREFIX) && url.len() < 600 && !url.contains(char::is_whitespace)).then(|| url.to_string())
}

/// The search's answer, as what the profile draws: only the pull requests that credit `author`
/// (a mention in a comment or as a source does not), newest first.
pub fn parse(answer: &Value, author: &str) -> Vec<Value> {
    let want = author.trim().to_lowercase();
    let mut out: Vec<Value> = answer
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|it| {
                    let body = it.get("body").and_then(Value::as_str).unwrap_or("");
                    let role = credited(body).into_iter().find(|(_, n)| n.to_lowercase() == want)?.0;
                    let number = it.get("number").and_then(Value::as_u64)?;
                    let title = it.get("title").and_then(Value::as_str).unwrap_or("");
                    let (kind, name) = match title.split_once(':') {
                        Some((k, n)) if k.trim().eq_ignore_ascii_case("update") => ("update", n.trim()),
                        Some((k, n)) if k.trim().eq_ignore_ascii_case("mod") => ("new", n.trim()),
                        _ => ("new", title.trim()),
                    };
                    let merged = it.pointer("/pull_request/merged_at").is_some_and(|v| !v.is_null());
                    let state = match (merged, it.get("state").and_then(Value::as_str)) {
                        (true, _) => "accepted",
                        (false, Some("closed")) => "rejected",
                        _ => "moderation",
                    };
                    let text = |k: &str| it.get(k).and_then(Value::as_str).map(str::to_string);
                    Some(json!({
                        "number": number,
                        "name": name.chars().take(120).collect::<String>(),
                        "kind": kind,
                        "state": state,
                        "role": role,
                        "createdAt": text("created_at"),
                        "closedAt": text("closed_at"),
                        "category": field(body, "Category"),
                        "preview": preview(body),
                        "url": format!("{PR_PAGE}{number}"),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b["createdAt"].as_str().unwrap_or("").cmp(a["createdAt"].as_str().unwrap_or("")));
    out
}

/// The author's submissions: kept ten minutes, the last good answer when GitHub does not answer.
pub fn fetch(net: &Net, author: &str, now: f64) -> Result<Vec<Value>, String> {
    let key = author.trim().to_lowercase();
    if key.is_empty() || author.chars().count() > MAX_AUTHOR {
        return Err("no such author".into());
    }
    let kept = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|c| c.get(&key).cloned());
    if let Some((at, items)) = &kept {
        if now - at < FRESH_MS {
            return Ok(items.clone());
        }
    }
    let asked = net.direct("GET", &search_url(author), &[("accept", "application/vnd.github+json")], None, TIMEOUT_MS);
    let fresh = match asked {
        Ok((200, body)) => serde_json::from_slice::<Value>(&body).map(|v| parse(&v, author)).map_err(|e| e.to_string()),
        Ok((status, _)) => Err(format!("GitHub {status}")),
        Err(e) => Err(e.message),
    };
    match fresh {
        Ok(items) => {
            CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(HashMap::new)
                .insert(key, (now, items.clone()));
            Ok(items)
        }
        Err(e) => kept.map(|(_, items)| items).ok_or(e),
    }
}

/// One submission as the author's window draws a history row (renderer/api/creator.ts): the
/// state words are the same ones its panel reads, and the link is the pull request.
pub fn history_row(s: &Value) -> Value {
    json!({ "name": s["name"], "status": s["state"], "kind": s["kind"], "createdAt": s["createdAt"], "url": s["url"] })
}

/// The upload key's own record and the submissions found by author name, one row per pull
/// request, newest first. The record goes first because it can carry the moderator's reason.
pub fn merged_history(uploads: Vec<Value>, submissions: &[Value]) -> Vec<Value> {
    let mut seen: std::collections::HashSet<String> =
        uploads.iter().filter_map(|u| u["url"].as_str().map(str::to_string)).collect();
    let mut out = uploads;
    for s in submissions {
        if s["url"].as_str().is_none_or(|u| seen.insert(u.to_string())) {
            out.push(history_row(s));
        }
    }
    // a stable sort: a row with no date goes last, in the order it came
    out.sort_by(|a, b| b["createdAt"].as_str().unwrap_or("").cmp(a["createdAt"].as_str().unwrap_or("")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_has_one_row_per_pull_request_and_the_newest_first() {
        let uploads = vec![
            json!({ "name": "Old", "status": "rejected", "reason": "no", "createdAt": "2026-10-01T00:00:00Z", "url": "https://github.com/h6rd/Dota2PornFxData/pull/1" }),
            json!({ "name": "Undated", "status": "moderation" }),
        ];
        let found = vec![
            json!({ "name": "Old", "state": "rejected", "kind": "new", "createdAt": "2026-10-01T00:00:00Z", "url": "https://github.com/h6rd/Dota2PornFxData/pull/1" }),
            json!({ "name": "Fresh", "state": "accepted", "kind": "update", "createdAt": "2026-11-01T00:00:00Z", "url": "https://github.com/h6rd/Dota2PornFxData/pull/2" }),
        ];
        let out = merged_history(uploads, &found);
        let names: Vec<&str> = out.iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Fresh", "Old", "Undated"]);
        assert_eq!(out[1]["reason"], "no", "the upload's own record wins over the search's row");
        assert_eq!(
            [out[0]["status"].clone(), out[0]["kind"].clone()],
            [json!("accepted"), json!("update")],
            "the search's state words are the ones the panel reads"
        );
    }

    #[test]
    fn both_shapes_of_description_name_the_author_and_a_source_does_not() {
        let older = "**Name:** Hero Loadout\n**Links:** author: `Harlord`, modder: `Other`\n";
        assert_eq!(credited(older), vec![("author".into(), "Harlord".into()), ("modder".into(), "Other".into())]);
        let modded = "**Links:** author: `XIIIpsiblade`, modded: `Harlord`";
        assert_eq!(credited(modded)[1], ("modder".into(), "Harlord".into()));
        let oldest = "**Links:** author: Harlord, author: Arthas, preview: https://youtu.be/x";
        assert_eq!(credited(oldest), vec![("author".into(), "Harlord".into()), ("author".into(), "Arthas".into())]);
        let newer = "📦 **Name:** **X**\n👤 **Author:** **beedota** _(new)_\n👤 **Author:** **bb_b_bb, bandanaw** _(new)_\n🔗 **Source:** `https://sfmlab.com/`\n";
        let names: Vec<String> = credited(newer).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, ["beedota", "bb_b_bb", "bandanaw"]);
        assert!(credited("🔗 **Source:** **Harlord**\n**Links:** source: `Harlord`").is_empty());
    }

    #[test]
    fn the_state_of_the_pull_request_is_the_state_of_the_submission() {
        let item = |n: u64, state: &str, merged: bool, title: &str, body: &str, at: &str| {
            json!({ "number": n, "state": state, "title": title, "body": body, "created_at": at,
                    "pull_request": { "merged_at": if merged { json!("2026-11-01T00:00:00Z") } else { Value::Null } } })
        };
        let body = "**Category:** heroes\n**Links:** author: `Harlord`\n\n![preview](https://raw.githubusercontent.com/h6rd/Dota2PornFxData/submission/a/b.webp)";
        let answer = json!({ "items": [
            item(1, "closed", true, "Mod: Kunkka Viking", body, "2026-10-29T10:00:00Z"),
            item(2, "closed", false, "Update: Kunkka Viking", body, "2026-11-02T10:00:00Z"),
            item(3, "open", false, "Mod: Next", "👤 **Author:** **harlord**", "2026-11-20T10:00:00Z"),
            item(4, "open", false, "Mod: Somebody Else", "👤 **Author:** **Levi**\nthanks Harlord", "2026-11-21T10:00:00Z"),
            item(5, "open", false, "Mod: Evil", "**Links:** author: `Harlord`\n![preview](https://evil.example/x.png)", "2026-11-22T10:00:00Z"),
        ] });
        let out = parse(&answer, "Harlord");
        let row = |i: usize, k: &str| out[i][k].clone();
        assert_eq!(out.len(), 4, "a mention outside the credits does not count");
        assert_eq!(
            [row(0, "name"), row(0, "state"), row(0, "preview")],
            [json!("Evil"), json!("moderation"), Value::Null],
            "a picture from elsewhere is not shown"
        );
        assert_eq!([row(1, "name"), row(1, "state")], [json!("Next"), json!("moderation")]);
        assert_eq!([row(2, "kind"), row(2, "state")], [json!("update"), json!("rejected")]);
        assert_eq!(
            [row(3, "state"), row(3, "category"), row(3, "url")],
            [json!("accepted"), json!("heroes"), json!("https://github.com/h6rd/Dota2PornFxData/pull/1")]
        );
        assert!(row(3, "preview").as_str().unwrap().starts_with(PREVIEW_PREFIX));
    }

    #[test]
    fn the_search_names_the_repository_and_the_author_in_quotes() {
        let u = search_url("Har\"lord");
        assert!(u.starts_with(SEARCH_API));
        assert!(u.contains("repo%3Ah6rd%2FDota2PornFxData"));
        assert!(u.contains("%22Harlord%22"), "a quote in the name cannot break out of the phrase: {u}");
    }
}
