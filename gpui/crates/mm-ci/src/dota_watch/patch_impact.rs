//! `mm-ci patch-impact`: maintain `patch-impact.json`, holding per recent Dota build which catalog
//! mods replace files that build changed or removed. Never fails its job: every error becomes a
//! `::warning::` with exit code 0, and the file is written after every build.

use std::collections::HashSet;
use std::path::Path;

use serde_json::{json, Value};

use super::diff::{diff_lists, parse_pak_list, Commit, PakDiff, PakMap};
use super::diff_io::{build_commits, FILE_PAK, GAMETRACKING_REPO};
use super::http::{Http, UreqHttp};
use super::watch::{read_catalog_paths, CatalogPaths};
use super::{cmp_ci, fmt_build, github_token, is_sha40};
use crate::Out;

pub const FORMAT: i64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastBuild {
    pub build: u64,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildRow {
    pub build: u64,
    pub date: Value,
    pub mods: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub format: i64,
    pub last: Option<LastBuild>,
    pub builds: Vec<BuildRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPair {
    pub from: Commit,
    pub to: Commit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachEntry {
    pub category_id: String,
    pub name: String,
    pub style_label: Option<String>,
    pub changed: usize,
    pub removed: usize,
    pub layout: usize,
    pub models: usize,
}

// ---------- pure logic ----------

/// The file as read, or an empty one. Anything of another format starts over.
pub fn read_state(json: Option<&Value>) -> State {
    let empty = State { format: FORMAT, last: None, builds: Vec::new() };
    let Some(obj) = json.and_then(Value::as_object) else { return empty };
    if obj.get("format").and_then(Value::as_i64) != Some(FORMAT) {
        return empty;
    }
    let Some(raw_builds) = obj.get("builds").and_then(Value::as_array) else { return empty };
    let last = obj.get("last").and_then(Value::as_object).and_then(|l| {
        let build = l.get("build").and_then(Value::as_u64)?;
        let sha = l.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
        Some(LastBuild { build, sha })
    });
    let builds = raw_builds
        .iter()
        .filter_map(|b| {
            let b_obj = b.as_object()?;
            let build = b_obj.get("build").and_then(Value::as_u64)?;
            let mods = b_obj.get("mods").and_then(Value::as_array)?.clone();
            let date = b_obj.get("date").cloned().unwrap_or(Value::Null);
            Some(BuildRow { build, date, mods })
        })
        .collect();
    State { format: FORMAT, last, builds }
}

/// Builds newer than `last`, oldest first, each paired with the build before it. Duplicate commits
/// for one build collapse to the first (newest) commit, matching `dota-diff`.
pub fn pending(commits: &[Commit], last: Option<&LastBuild>, seed: usize) -> Vec<PendingPair> {
    let mut seen = HashSet::new();
    let mut builds = Vec::new();
    for c in commits {
        let Some(b) = c.build else { continue };
        if seen.insert(b) {
            builds.push(c.clone());
        }
    }
    builds.sort_by_key(|a| std::cmp::Reverse(a.build));
    if builds.len() < 2 {
        return Vec::new();
    }
    let up_to = match last {
        None => seed.min(builds.len() - 1),
        Some(l) => builds.iter().position(|b| b.build <= Some(l.build)).unwrap_or(builds.len() - 1),
    };
    let mut out = Vec::new();
    for i in (0..up_to).rev() {
        out.push(PendingPair { from: builds[i + 1].clone(), to: builds[i].clone() });
    }
    out
}

fn is_layout(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    lower.starts_with("panorama/") && (lower.ends_with(".vxml_c") || lower.ends_with(".vjs_c"))
}

fn is_model(p: &str) -> bool {
    p.to_ascii_lowercase().ends_with(".vmdl_c")
}

/// Catalog mods the diff reached: counts of changed, removed, changed layouts/scripts and models.
pub fn reach(catalog: &CatalogPaths, diff: &PakDiff) -> Vec<ReachEntry> {
    let changed: HashSet<&str> = diff.modified.iter().chain(diff.added.iter()).map(String::as_str).collect();
    let gone: HashSet<&str> = diff.removed.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for (_, m) in catalog {
        let (mut c, mut r, mut layout, mut models) = (0usize, 0usize, 0usize, 0usize);
        for p in &m.paths {
            if changed.contains(p.as_str()) {
                c += 1;
                if is_layout(p) {
                    layout += 1;
                } else if is_model(p) {
                    models += 1;
                }
            } else if gone.contains(p.as_str()) {
                r += 1;
            }
        }
        if c > 0 || r > 0 {
            out.push(ReachEntry {
                category_id: m.category_id.clone(),
                name: m.name.clone(),
                style_label: m.style_label.clone(),
                changed: c,
                removed: r,
                layout,
                models,
            });
        }
    }
    out
}

/// One build's entry: `[category, name, look or null, changed, removed, layouts, models]`, sorted.
pub fn build_entry(to: &Commit, impact: &[ReachEntry]) -> BuildRow {
    let mut sorted = impact.to_vec();
    sorted.sort_by(|a, b| {
        cmp_ci(&a.category_id, &b.category_id)
            .then_with(|| cmp_ci(&a.name, &b.name))
            .then_with(|| cmp_ci(a.style_label.as_deref().unwrap_or("null"), b.style_label.as_deref().unwrap_or("null")))
    });
    let mods = sorted
        .into_iter()
        .map(|m| {
            let look = m.style_label.filter(|s| !s.is_empty());
            json!([m.category_id, m.name, look, m.changed, m.removed, m.layout, m.models])
        })
        .collect();
    BuildRow { build: to.build.unwrap_or(0), date: Value::String(to.date.clone()), mods }
}

/// The state with one more build compared: kept when it reached a mod, newest first, `keep` of them.
pub fn add_build(state: &State, to: &Commit, impact: &[ReachEntry], keep: usize) -> State {
    let to_build = to.build.unwrap_or(0);
    let mut builds: Vec<BuildRow> = state.builds.iter().filter(|b| b.build != to_build).cloned().collect();
    if !impact.is_empty() {
        builds.push(build_entry(to, impact));
    }
    builds.sort_by_key(|a| std::cmp::Reverse(a.build));
    builds.truncate(keep);
    State { format: FORMAT, last: Some(LastBuild { build: to_build, sha: to.sha.clone() }), builds }
}

/// Renders `value` as JSON, keeping any value whose one-line form is at most `inline_at` UTF-16
/// code units on a single line and expanding containers above it (matching `tools/json-lines.js`).
pub fn json_lines(value: &Value, inline_at: usize, indent: &str) -> String {
    let flat = serde_json::to_string(value).unwrap_or_default();
    if (!value.is_array() && !value.is_object()) || flat.encode_utf16().count() <= inline_at {
        return flat;
    }
    let pad = format!("{indent}  ");
    match value {
        Value::Array(arr) => {
            if arr.is_empty() {
                return "[]".into();
            }
            let parts: Vec<String> = arr.iter().map(|v| format!("{pad}{}", json_lines(v, inline_at, &pad))).collect();
            format!("[\n{}\n{indent}]", parts.join(",\n"))
        }
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".into();
            }
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| {
                    format!("{pad}{}: {}", serde_json::to_string(k).unwrap_or_default(), json_lines(v, inline_at, &pad))
                })
                .collect();
            format!("{{\n{}\n{indent}}}", parts.join(",\n"))
        }
        _ => flat,
    }
}

pub fn json_lines_file(value: &Value, inline_at: usize) -> String {
    format!("{}\n", json_lines(value, inline_at, ""))
}

pub fn state_to_json(state: &State) -> Value {
    let last = state.last.as_ref().map(|l| json!({ "build": l.build, "sha": l.sha }));
    let builds: Vec<Value> = state
        .builds
        .iter()
        .map(|b| json!({ "build": b.build, "date": b.date, "mods": b.mods }))
        .collect();
    json!({ "format": state.format, "last": last, "builds": builds })
}

/// The file. One build per line and one mod per line inside it, so a commit reads as what changed.
pub fn render(state: &State) -> String {
    json_lines_file(&state_to_json(state), 400)
}

// ---------- GameTracking & CLI ----------

fn pak_at(http: &dyn Http, sha: &str) -> Result<Option<PakMap>, String> {
    if !is_sha40(sha) {
        return Err(format!("not a commit: {sha}"));
    }
    let url = format!("https://raw.githubusercontent.com/{GAMETRACKING_REPO}/{sha}/{FILE_PAK}");
    let res = http.request(&url, "GET", &url, &[("User-Agent", "dota2-mod-manager/patch-impact")], None)?;
    if res.status == 404 {
        return Ok(None);
    }
    if !res.ok() {
        return Err(format!("{FILE_PAK} at {}: HTTP {}", &sha[..7], res.status));
    }
    Ok(Some(parse_pak_list(&res.latin1())))
}

fn flag_val<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn parse_usize_flag(args: &[String], name: &str, fallback: usize) -> Result<usize, String> {
    match flag_val(args, name) {
        None => Ok(fallback),
        Some(v) => v.parse::<usize>().map_err(|_| format!("invalid {name}: {v}")),
    }
}

fn read_json_file(path: &str) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn run_inner(args: &[String], http: &dyn Http, token: &str, out: Out) -> Result<(), String> {
    let dry = args.iter().any(|a| a == "--dry");
    let catalog_file = flag_val(args, "--catalog").unwrap_or("mod-paths.json");
    let state_file = flag_val(args, "--state").unwrap_or("patch-impact.json");
    let out_file = flag_val(args, "--out").unwrap_or(state_file);
    let seed = parse_usize_flag(args, "--seed", 12)?;
    let keep = parse_usize_flag(args, "--keep", 60)?;
    let most = parse_usize_flag(args, "--most", 8)?;

    let Some(catalog_json) = read_json_file(catalog_file) else {
        tell!(out, "::warning::{catalog_file} not read; patch-impact.json left as it was");
        return Ok(());
    };
    let catalog = read_catalog_paths(Some(&catalog_json));
    let mut state = read_state(read_json_file(state_file).as_ref());

    let todo = pending(&build_commits(http, token, 2)?, state.last.as_ref(), seed);
    if todo.is_empty() {
        let last = state.last.as_ref().map_or_else(|| "none".into(), |l| l.build.to_string());
        tell!(out, "nothing new: last compared build {last}");
        return Ok(());
    }
    // a long gap is caught up over several runs, oldest first, so the file is right at every step
    let now = &todo[..todo.len().min(most)];
    // written after every build: a listing that fails halfway keeps the builds before it, so the
    // next run starts after them instead of fetching their 40 MB listings again
    let save = |st: &State| -> Result<(), String> {
        if dry {
            return Ok(());
        }
        let target = Path::new(out_file);
        if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(target, render(st)).map_err(|e| format!("{out_file}: {e}"))
    };

    let mut prev: Option<(String, Option<PakMap>)> = None;
    for pair in now {
        let before = match prev.take() {
            Some((sha, list)) if sha == pair.from.sha => list,
            _ => pak_at(http, &pair.from.sha)?,
        };
        let after = pak_at(http, &pair.to.sha)?;
        match (&before, &after) {
            (Some(b), Some(a)) => {
                let impact = reach(&catalog, &diff_lists(b, a));
                tell!(
                    out,
                    "{} -> {}: {} catalog mod(s) reached",
                    fmt_build(pair.from.build),
                    fmt_build(pair.to.build),
                    impact.len()
                );
                state = add_build(&state, &pair.to, &impact, keep);
            }
            _ => {
                state = add_build(&state, &pair.to, &[], keep);
            }
        }
        save(&state)?;
        prev = Some((pair.to.sha.clone(), after));
    }

    if dry {
        tell!(out, "{}", render(&state));
        return Ok(());
    }
    let last = state.last.as_ref().map_or_else(|| "none".into(), |l| l.build.to_string());
    let left = if todo.len() > now.len() { format!(", {} left for the next run", todo.len() - now.len()) } else { String::new() };
    tell!(out, "wrote {out_file}: {} build(s), last {last}{left}", state.builds.len());
    Ok(())
}

/// Never fails its job: any error becomes a `::warning::` line and exit code 0.
pub fn run_with(args: &[String], http: &dyn Http, token: &str, out: Out) -> Result<u8, String> {
    if let Err(e) = run_inner(args, http, token, out) {
        tell!(out, "::warning::patch-impact.json stopped, the builds compared before this are kept: {e}");
    }
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    run_with(args, &http, &github_token(), out)
}
