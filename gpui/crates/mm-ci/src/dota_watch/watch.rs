//! `mm-ci dota-watch`: watch GameTracking-Dota2 for each new Dota build and report it in the
//! "Dota updates" GitHub issue, pinging Discord when the app's patch inputs change.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::{json, Value};

use super::diff::{PakDiff, Report};
use super::diff_io::{build_commits, compare};
use super::http::{Http, UreqHttp};
use super::{cmp_ci, day_of, env_non_empty, fmt_build, fmt_schema_bytes, github_token, is_sha40};
use crate::Out;

pub const TITLE: &str = "Dota updates";
const DEFAULT_REPO: &str = "dota2modmanager/dota2-mod-manager";
const MARK_PREFIX: &str = "<!-- dota-watch last=";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub build: u64,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMod {
    pub name: String,
    pub category_id: String,
    pub style_label: Option<String>,
    pub paths: Vec<String>,
}

pub type CatalogPaths = IndexMap<String, CatalogMod>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogImpactEntry {
    pub key: String,
    pub name: String,
    pub category_id: String,
    pub style_label: Option<String>,
    pub changed: usize,
    pub removed: usize,
}

// ---------- pure logic ----------

/// The build and commit the issue last reported, or None.
pub fn last_seen(body: Option<&str>) -> Option<Seen> {
    let mut text = body?;
    while let Some(pos) = text.find(MARK_PREFIX) {
        let rest = &text[pos + MARK_PREFIX.len()..];
        if let Some((digits, after_build)) = rest.split_once(" sha=") {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                if let (Ok(build), Some(sha), Some(tail)) = (digits.parse::<u64>(), after_build.get(..40), after_build.get(40..)) {
                    if is_sha40(sha) && tail.starts_with(" -->") {
                        return Some(Seen { build, sha: sha.to_string() });
                    }
                }
            }
        }
        text = rest;
    }
    None
}

/// The issue body: what this is, and where it stopped.
pub fn issue_body(build: u64, sha: &str) -> String {
    [
        "Every Dota build, compared with the one before it, from [SteamTracking/GameTracking-Dota2](https://github.com/SteamTracking/GameTracking-Dota2). Written by `mm-ci dota-watch` every thirty minutes; each new build is a comment below.".to_string(),
        String::new(),
        "Each comment starts with what the app depends on: the search paths in `gameinfo.gi` (the item table patch copies them), the search-path keys the engine reads, `gameinfo_branchspecific.gi` and `items_game.txt`. Then the `pak01` changes, and the catalog mods that replace files the update changed or removed: those are the mods to rebuild.".to_string(),
        String::new(),
        "To compare any two builds yourself: `npm run dota:diff -- <from> <to>`.".to_string(),
        String::new(),
        format!("<!-- dota-watch last={build} sha={sha} -->"),
    ]
    .join("\n")
}

/// `mod-paths.json` back into key -> { name, category_id, style_label, paths }.
pub fn read_catalog_paths(json: Option<&Value>) -> CatalogPaths {
    let mut out = IndexMap::new();
    let Some(mods) = json.and_then(|j| j.get("mods")).and_then(Value::as_object) else {
        return out;
    };
    for (key, m) in mods {
        let mut paths = Vec::new();
        if let Some(dirs) = m.get("dirs").and_then(Value::as_object) {
            for (dir, files) in dirs {
                if let Some(arr) = files.as_array() {
                    for f in arr.iter().filter_map(Value::as_str) {
                        paths.push(if dir.is_empty() { f.to_string() } else { format!("{dir}/{f}") });
                    }
                }
            }
        }
        let name = m.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let category_id = m.get("categoryId").and_then(Value::as_str).unwrap_or("").to_string();
        let style_label = m.get("styleLabel").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        out.insert(key.clone(), CatalogMod { name, category_id, style_label, paths });
    }
    out
}

/// Catalog mods the update reached, busiest first. A file Valve ships for the first time under a
/// mod's path counts as changed, as it does in the app (update_impact.rs).
pub fn catalog_impact(catalog: &CatalogPaths, diff: &PakDiff) -> Vec<CatalogImpactEntry> {
    let changed: HashSet<&str> = diff.modified.iter().chain(diff.added.iter()).map(String::as_str).collect();
    let gone: HashSet<&str> = diff.removed.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for (key, m) in catalog {
        let mut c = 0usize;
        let mut r = 0usize;
        for p in &m.paths {
            if changed.contains(p.as_str()) {
                c += 1;
            } else if gone.contains(p.as_str()) {
                r += 1;
            }
        }
        if c > 0 || r > 0 {
            out.push(CatalogImpactEntry {
                key: key.clone(),
                name: m.name.clone(),
                category_id: m.category_id.clone(),
                style_label: m.style_label.clone(),
                changed: c,
                removed: r,
            });
        }
    }
    out.sort_by(|a, b| (b.changed + b.removed).cmp(&(a.changed + a.removed)).then_with(|| cmp_ci(&a.key, &b.key)));
    out
}

/// Whether the report touches what the app's patch is built from.
pub fn critical(r: &Report) -> bool {
    let w = &r.watch;
    !w.search_paths.gone.is_empty()
        || !w.search_paths.came.is_empty()
        || !w.engine_keys.gone.is_empty()
        || !w.engine_keys.came.is_empty()
        || w.branch_changed
}

fn code(s: &str) -> String {
    format!("`{}`", s.replace('`', "'"))
}

/// The comment for one report.
pub fn render_markdown(r: &Report, impact: Option<&[CatalogImpactEntry]>, top: usize, mods_limit: usize) -> String {
    let mut l: Vec<String> = Vec::new();
    l.push(format!("## Dota {} \u{2192} {}", fmt_build(r.from.build), fmt_build(r.to.build)));
    l.push(String::new());
    l.push(format!(
        "[Compare on GameTracking]({}) \u{00b7} {} \u{2192} {}",
        r.compare,
        day_of(&r.from.date),
        day_of(&r.to.date)
    ));
    l.push(String::new());

    l.push("### What the app depends on".into());
    l.push(String::new());
    let sp = &r.watch.search_paths;
    if !sp.gone.is_empty() || !sp.came.is_empty() {
        l.push("- **The search paths in `gameinfo.gi` changed.** The patch copies this block (`gpui/crates/mm-core/src/game/patcher_gameinfo.rs`); the app rebuilds it on the next start, check that the result still mounts the language folder:".into());
        l.push(String::new());
        l.push("```diff".into());
        for line in &sp.gone {
            l.push(format!("- {line}"));
        }
        for line in &sp.came {
            l.push(format!("+ {line}"));
        }
        l.push("```".into());
    } else {
        l.push("- Search paths in `gameinfo.gi`: unchanged".into());
    }
    let ek = &r.watch.engine_keys;
    if !ek.gone.is_empty() || !ek.came.is_empty() {
        let parts: Vec<String> = ek
            .gone
            .iter()
            .map(|k| code(&format!("-{k}")))
            .chain(ek.came.iter().map(|k| code(&format!("+{k}"))))
            .collect();
        l.push(format!("- **Engine search-path keys changed:** {}", parts.join(" ")));
    } else {
        l.push("- Engine search-path keys: unchanged".into());
    }
    l.push(if r.watch.branch_changed {
        "- **`gameinfo_branchspecific.gi` changed:** Steam rewrote it, so the patch has to go back in".into()
    } else {
        "- `gameinfo_branchspecific.gi`: unchanged".into()
    });
    l.push(match &r.watch.schema {
        Some(s) => format!(
            "- `items_game.txt` changed ({} \u{2192} {}): the item table is rebuilt on the next start",
            fmt_schema_bytes(s.from.as_deref()),
            fmt_schema_bytes(s.to.as_deref())
        ),
        None => "- `items_game.txt`: unchanged".into(),
    });
    l.push(String::new());

    l.push(format!("### pak01: {} added, {} changed, {} removed", r.pak.added_count, r.pak.modified_count, r.pak.removed_count));
    l.push(String::new());
    let mut folders = |title: &str, rows: &[(String, usize)]| {
        if rows.is_empty() {
            return;
        }
        l.push(format!("<details><summary>{title} ({} folders)</summary>", rows.len()));
        l.push(String::new());
        l.push("| Files | Folder |".into());
        l.push("|---:|---|".into());
        for (folder, n) in rows.iter().take(top) {
            l.push(format!("| {n} | {} |", code(folder)));
        }
        if rows.len() > top {
            l.push(format!("| | and {} more |", rows.len() - top));
        }
        l.push(String::new());
        l.push("</details>".into());
        l.push(String::new());
    };
    folders("Added", &r.pak.added);
    folders("Changed", &r.pak.modified);
    folders("Removed", &r.pak.removed);

    if !r.pak.heroes.is_empty() {
        let shown: Vec<String> = r
            .pak
            .heroes
            .iter()
            .take(top)
            .map(|h| format!("{} (+{} ~{} -{})", h.hero, h.added, h.modified, h.removed))
            .collect();
        let more = if r.pak.heroes.len() > top { format!(", and {} more", r.pak.heroes.len() - top) } else { String::new() };
        l.push(format!("**Heroes:** {}{more}", shown.join(", ")));
        l.push(String::new());
    }

    if let Some(impact) = impact {
        l.push(format!("### Catalog mods that replace files this update changed or removed: {}", impact.len()));
        l.push(String::new());
        if !impact.is_empty() {
            l.push("A mod like this puts its old copies back over Valve's new files. Usually nothing shows; sometimes a HUD or a screen breaks until the mod is rebuilt.".into());
            l.push(String::new());
            l.push("| Mod | Category | Changed | Removed |".into());
            l.push("|---|---|---:|---:|".into());
            for m in impact.iter().take(mods_limit) {
                let style = m.style_label.as_deref().map_or_else(String::new, |s| format!(" ({s})"));
                l.push(format!("| {}{style} | {} | {} | {} |", m.name, m.category_id, m.changed, m.removed));
            }
            if impact.len() > mods_limit {
                l.push(format!("| and {} more | | | |", impact.len() - mods_limit));
            }
            l.push(String::new());
        }
    } else {
        l.push("_The catalog's file lists were not available, so the mods are not listed._".into());
        l.push(String::new());
    }
    l.join("\n")
}

/// The Discord message for a change that reaches the patch. Short: the issue has the rest.
pub fn discord_text(r: &Report, url: &str) -> String {
    let mut what = Vec::new();
    let sp = &r.watch.search_paths;
    if !sp.gone.is_empty() || !sp.came.is_empty() {
        let parts: Vec<String> =
            sp.gone.iter().map(|l| format!("-{l}")).chain(sp.came.iter().map(|l| format!("+{l}"))).collect();
        what.push(format!("gameinfo.gi search paths ({})", parts.join("; ")));
    }
    if !r.watch.engine_keys.gone.is_empty() || !r.watch.engine_keys.came.is_empty() {
        what.push("engine search-path keys".into());
    }
    if r.watch.branch_changed {
        what.push("gameinfo_branchspecific.gi".into());
    }
    format!("Dota {} changed what the mod patch is built from: {}. {url}", fmt_build(r.to.build), what.join(", "))
}

// ---------- GitHub & CLI ----------

pub struct WatchEnv {
    pub repo: String,
    pub token: String,
    pub webhook: String,
}

impl WatchEnv {
    pub fn from_env() -> Self {
        Self {
            repo: env_non_empty("GITHUB_REPOSITORY").unwrap_or_else(|| DEFAULT_REPO.into()),
            token: github_token(),
            webhook: env_non_empty("RADAR_DISCORD_WEBHOOK").unwrap_or_default(),
        }
    }
}

fn api(http: &dyn Http, route: &str, method: &str, body: Option<&Value>, token: &str) -> Result<Value, String> {
    let what = format!("{method} {route}");
    let url = format!("https://api.github.com/{route}");
    let auth;
    let payload;
    let mut headers =
        vec![("Accept", "application/vnd.github+json"), ("User-Agent", "dota2-mod-manager/dota-watch")];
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
    if !res.ok() {
        return Err(format!("{method} {route}: HTTP {}", res.status));
    }
    if res.status == 204 {
        return Ok(Value::Null);
    }
    res.json()
}

fn load_catalog(file: Option<&str>, out: Out) -> Result<Option<CatalogPaths>, String> {
    let Some(path) = file else { return Ok(None) };
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
    match parsed {
        Ok(json) => Ok(Some(read_catalog_paths(Some(&json)))),
        Err(e) => {
            tell!(out, "::warning::catalog file lists not read ({e}); the report goes out without them");
            Ok(None)
        }
    }
}

pub fn run_with(args: &[String], http: &dyn Http, env: &WatchEnv, out: Out) -> Result<u8, String> {
    let dry = args.iter().any(|a| a == "--dry");
    let catalog_arg = args.iter().position(|a| a == "--catalog").and_then(|i| args.get(i + 1)).map(String::as_str);
    let catalog = load_catalog(catalog_arg, out)?;
    let refs: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--catalog"))
        .map(|(_, a)| a.as_str())
        .collect();

    let commits = build_commits(http, &env.token, 2)?;
    let Some(newest) = commits.first() else {
        return Err("no build commits in GameTracking".into());
    };
    let newest_build = newest.build.ok_or("newest GameTracking commit has no build number")?;

    // a pair asked for by hand: print it and stop
    if !refs.is_empty() {
        let r = compare(http, &env.token, Some(refs[0]), refs.get(1).copied(), &[], true, Some(&commits))?;
        let impact = catalog.as_ref().and_then(|c| r.diff.as_ref().map(|d| catalog_impact(c, d)));
        tell!(out, "{}", render_markdown(&r, impact.as_deref(), 12, 40));
        return Ok(0);
    }

    let issues_val = if !env.token.is_empty() {
        api(http, &format!("repos/{}/issues?state=open&per_page=100", env.repo), "GET", None, &env.token)?
    } else {
        Value::Array(Vec::new())
    };
    let mut issue = issues_val.as_array().and_then(|list| {
        list.iter()
            .find(|i| i.get("title").and_then(Value::as_str) == Some(TITLE) && i.get("pull_request").is_none_or(Value::is_null))
            .cloned()
    });
    let seen = issue.as_ref().and_then(|i| last_seen(i.get("body").and_then(Value::as_str)));
    if let Some(s) = &seen {
        if s.build >= newest_build {
            tell!(out, "nothing new: the issue has {}, GameTracking's newest is {newest_build}", s.build);
            return Ok(0);
        }
    }

    // with no issue yet, the first comment is the newest build against the one before it
    let r = compare(
        http,
        &env.token,
        seen.as_ref().map(|s| s.sha.as_str()),
        Some(newest.sha.as_str()),
        &[],
        true,
        Some(&commits),
    )?;
    let impact = catalog.as_ref().and_then(|c| r.diff.as_ref().map(|d| catalog_impact(c, d)));
    let comment = render_markdown(&r, impact.as_deref(), 12, 40);

    if dry || env.token.is_empty() {
        tell!(out, "{comment}");
        if critical(&r) {
            tell!(out, "\n[discord] {}", discord_text(&r, "<issue url>"));
        }
        if env.token.is_empty() && !dry {
            tell!(out, "::warning::no GH_TOKEN, so nothing was written");
        }
        return Ok(0);
    }

    if issue.is_none() {
        let body = json!({ "title": TITLE, "body": issue_body(newest_build, &newest.sha) });
        issue = Some(api(http, &format!("repos/{}/issues", env.repo), "POST", Some(&body), &env.token)?);
    }
    let issue_num = issue
        .as_ref()
        .and_then(|i| i.get("number"))
        .and_then(Value::as_u64)
        .ok_or("GitHub issue response had no number")?;
    let posted = api(
        http,
        &format!("repos/{}/issues/{issue_num}/comments", env.repo),
        "POST",
        Some(&json!({ "body": comment })),
        &env.token,
    )?;
    api(
        http,
        &format!("repos/{}/issues/{issue_num}", env.repo),
        "PATCH",
        Some(&json!({ "body": issue_body(newest_build, &newest.sha) })),
        &env.token,
    )?;
    tell!(out, "reported {} -> {} in #{issue_num}", fmt_build(r.from.build), fmt_build(r.to.build));

    if critical(&r) {
        if env.webhook.is_empty() {
            tell!(out, "::warning::the update reaches the patch and RADAR_DISCORD_WEBHOOK is not set, so nobody was messaged");
            return Ok(0);
        }
        let posted_url = posted.get("html_url").and_then(Value::as_str).unwrap_or("");
        let payload = serde_json::to_vec(&json!({
            "content": discord_text(&r, posted_url),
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
            tell!(out, "maintainer messaged on Discord");
        } else {
            tell!(out, "::warning::Discord answered {}", res.status);
        }
    }
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    run_with(args, &http, &WatchEnv::from_env(), out)
}
