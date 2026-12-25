//! Pure parsing, diffing and rendering for `mm-ci dota-diff`.

use std::collections::{BTreeSet, HashMap, HashSet};

use mm_core::hero_names;
use serde_json::{json, Value};

use super::{cmp_ci, day_of, fmt_build, fmt_schema_bytes};

pub type PakMap = HashMap<String, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PakDiff {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroCount {
    pub hero: String,
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineDiff {
    pub gone: Vec<String>,
    pub came: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModImpact {
    pub modified: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub build: Option<u64>,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaChange {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSection {
    pub search_paths: LineDiff,
    pub branch_changed: bool,
    pub engine_keys: LineDiff,
    pub schema: Option<SchemaChange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PakSection {
    pub added_count: usize,
    pub modified_count: usize,
    pub removed_count: usize,
    pub added: Vec<(String, usize)>,
    pub modified: Vec<(String, usize)>,
    pub removed: Vec<(String, usize)>,
    pub heroes: Vec<HeroCount>,
    pub removed_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModReport {
    pub vpk: String,
    pub files: usize,
    pub modified: Vec<String>,
    pub removed: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub from: Commit,
    pub to: Commit,
    pub compare: String,
    pub watch: WatchSection,
    pub pak: PakSection,
    pub mods: Option<Vec<ModReport>>,
    pub diff: Option<PakDiff>,
}

/// GameTracking's pak01_dir.txt: "path CRC:00xxxxxxxx size:N" per line, as path -> "crc:size".
pub fn parse_pak_list(text: &str) -> PakMap {
    let mut out = HashMap::new();
    for line in text.split('\n') {
        if let Some((path, val)) = parse_pak_line(line) {
            out.insert(path.to_string(), val);
        }
    }
    out
}

fn parse_pak_line(line: &str) -> Option<(&str, String)> {
    let trimmed = line.trim_end();
    let lower = trimmed.to_ascii_lowercase();
    let size_pos = lower.rfind(" size:")?;
    let size = &trimmed[size_pos + 6..];
    if size.is_empty() || !size.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let crc_pos = lower[..size_pos].rfind(" crc:")?;
    let path = &trimmed[..crc_pos];
    if path.is_empty() {
        return None;
    }
    let crc_raw = &trimmed[crc_pos + 5..size_pos];
    if crc_raw.is_empty() || !crc_raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let crc_stripped = crc_raw.trim_start_matches('0');
    let crc = if crc_stripped.is_empty() { "0" } else { crc_stripped };
    Some((path, format!("{}:{size}", crc.to_ascii_lowercase())))
}

/// Paths added, changed (CRC or size) and removed between two lists, each sorted.
pub fn diff_lists(before: &PakMap, after: &PakMap) -> PakDiff {
    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut removed = Vec::new();
    for (p, v) in after {
        match before.get(p) {
            None => added.push(p.clone()),
            Some(prev) if prev != v => modified.push(p.clone()),
            Some(_) => {}
        }
    }
    for p in before.keys() {
        if !after.contains_key(p) {
            removed.push(p.clone());
        }
    }
    added.sort();
    modified.sort();
    removed.sort();
    PakDiff { added, modified, removed }
}

/// Paths counted by their first `depth` folders, largest first.
pub fn by_folder(paths: &[String], depth: usize) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for p in paths {
        let parts: Vec<&str> = p.split('/').collect();
        let take = depth.min(parts.len().saturating_sub(1));
        let key = if take == 0 { "(root)".to_string() } else { parts[..take].join("/") };
        *counts.entry(key).or_insert(0) += 1;
    }
    let mut rows: Vec<(String, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| cmp_ci(&a.0, &b.0)));
    rows
}

fn folder_of(p: &str) -> Option<&str> {
    const PREFIXES: [&str; 7] = [
        "models/heroes/",
        "materials/models/heroes/",
        "particles/units/heroes/hero_",
        "models/items/",
        "materials/models/items/",
        "particles/econ/items/",
        "sounds/vo/",
    ];
    for prefix in PREFIXES {
        if let Some(rest) = p.strip_prefix(prefix) {
            if let Some((seg, _)) = rest.split_once('/') {
                if !seg.is_empty() {
                    return Some(seg);
                }
            }
            return None;
        }
    }
    if let Some(rest) = p.strip_prefix("panorama/images/heroes/") {
        let rest = rest.strip_prefix("selection/").or_else(|| rest.strip_prefix("icons/")).unwrap_or(rest);
        if let Some(after) = rest.strip_prefix("npc_dota_hero_") {
            // match `([a-z_]+?)(?:_png|_alt\d*|\.)` non-greedily
            let bytes = after.as_bytes();
            for i in 1..bytes.len() {
                let b = bytes[i - 1];
                if !(b.is_ascii_lowercase() || b == b'_') {
                    return None;
                }
                let tail = &after[i..];
                if tail.starts_with("_png") || tail.starts_with("_alt") || tail.starts_with('.') {
                    return Some(&after[..i]);
                }
            }
        }
    }
    None
}

/// The hero a path belongs to, as the game's canonical id, or None.
#[cfg(test)]
pub fn hero_of(p: &str) -> Option<String> {
    folder_of(p).map(|id| hero_names::canonical(id).to_string())
}

/// Per hero, by the name people know it by: how many files were added, changed and removed.
pub fn by_hero(diff: &PakDiff) -> Vec<HeroCount> {
    let mut rows: HashMap<String, HeroCount> = HashMap::new();
    for (kind, list) in [(0u8, &diff.added), (1, &diff.modified), (2, &diff.removed)] {
        for p in list {
            let Some(id) = folder_of(p) else { continue };
            let key = hero_names::key(id);
            let entry = rows.entry(key).or_insert_with(|| HeroCount {
                hero: hero_names::display_name(id),
                added: 0,
                modified: 0,
                removed: 0,
            });
            match kind {
                0 => entry.added += 1,
                1 => entry.modified += 1,
                _ => entry.removed += 1,
            }
        }
    }
    let mut out: Vec<HeroCount> = rows.into_values().collect();
    out.sort_by(|a, b| {
        let ta = a.added + a.modified + a.removed;
        let tb = b.added + b.modified + b.removed;
        tb.cmp(&ta).then_with(|| cmp_ci(&a.hero, &b.hero))
    });
    out
}

/// The lines of gameinfo.gi's SearchPaths block that mean something: no comments, spacing collapsed.
pub fn search_path_lines(gameinfo: Option<&str>) -> Vec<String> {
    let Some(text) = gameinfo else { return Vec::new() };
    let Some(at) = text.find("SearchPaths") else { return Vec::new() };
    let Some(rel_open) = text[at..].find('{') else { return Vec::new() };
    let open = at + rel_open;
    let mut depth = 0usize;
    let mut end = text.len();
    for (off, b) in text.as_bytes()[open..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = open + off;
                    break;
                }
            }
            _ => {}
        }
    }
    text[open + 1..end]
        .lines()
        .map(|l| {
            let no_comment = l.split_once("//").map_or(l, |(before, _)| before);
            no_comment.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// Lines only in `a`, lines only in `b`. Order is ignored for matching.
pub fn line_diff(a: &[String], b: &[String]) -> LineDiff {
    let sa: HashSet<&str> = a.iter().map(String::as_str).collect();
    let sb: HashSet<&str> = b.iter().map(String::as_str).collect();
    LineDiff {
        gone: a.iter().filter(|l| !sb.contains(l.as_str())).cloned().collect(),
        came: b.iter().filter(|l| !sa.contains(l.as_str())).cloned().collect(),
    }
}

fn is_engine_key(s: &str) -> bool {
    const PREFIXES: [&str; 5] = ["game", "mod", "addonroot", "write", "publiccontent"];
    PREFIXES.iter().any(|p| {
        let Some(rest) = s.strip_prefix(p) else { return false };
        rest.is_empty()
            || rest.strip_prefix('_').is_some_and(|suf| !suf.is_empty() && suf.bytes().all(|b| b.is_ascii_lowercase()))
    })
}

/// The search-path keys the engine knows, from engine2's string dump.
pub fn engine_keys(strings: Option<&str>) -> Vec<String> {
    let Some(text) = strings else { return Vec::new() };
    let set: BTreeSet<String> = text.lines().map(str::trim).filter(|l| is_engine_key(l)).map(str::to_string).collect();
    set.into_iter().collect()
}

/// Which of a mod's files the update changed and removed.
pub fn mod_impact_sets(mod_paths: &[String], changed: &HashSet<&str>, gone: &HashSet<&str>) -> ModImpact {
    let mut modified = Vec::new();
    let mut removed = Vec::new();
    for p in mod_paths {
        let k = p.to_lowercase().replace('\\', "/");
        if changed.contains(k.as_str()) {
            modified.push(k);
        } else if gone.contains(k.as_str()) {
            removed.push(k);
        }
    }
    modified.sort();
    removed.sort();
    ModImpact { modified, removed }
}

#[cfg(test)]
pub fn mod_impact(mod_paths: &[String], diff: &PakDiff) -> ModImpact {
    let changed: HashSet<&str> = diff.modified.iter().map(String::as_str).collect();
    let gone: HashSet<&str> = diff.removed.iter().map(String::as_str).collect();
    mod_impact_sets(mod_paths, &changed, &gone)
}

/// The build number in a steam.inf, or None.
pub fn build_of(inf: Option<&str>) -> Option<u64> {
    let text = inf?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("ClientVersion=") {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty() {
                return digits.parse::<u64>().ok();
            }
        }
    }
    None
}

pub fn report_to_json(r: &Report) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("from".into(), json!({ "sha": r.from.sha, "build": r.from.build, "date": r.from.date }));
    obj.insert("to".into(), json!({ "sha": r.to.sha, "build": r.to.build, "date": r.to.date }));
    obj.insert("compare".into(), json!(r.compare));
    let schema = r.watch.schema.as_ref().map(|s| json!({ "from": s.from, "to": s.to }));
    obj.insert(
        "watch".into(),
        json!({
            "searchPaths": { "gone": r.watch.search_paths.gone, "came": r.watch.search_paths.came },
            "branchChanged": r.watch.branch_changed,
            "engineKeys": { "gone": r.watch.engine_keys.gone, "came": r.watch.engine_keys.came },
            "schema": schema,
        }),
    );
    let heroes: Vec<Value> = r
        .pak
        .heroes
        .iter()
        .map(|h| json!({ "hero": h.hero, "added": h.added, "modified": h.modified, "removed": h.removed }))
        .collect();
    obj.insert(
        "pak".into(),
        json!({
            "counts": { "added": r.pak.added_count, "modified": r.pak.modified_count, "removed": r.pak.removed_count },
            "added": r.pak.added,
            "modified": r.pak.modified,
            "removed": r.pak.removed,
            "heroes": heroes,
            "removedPaths": r.pak.removed_paths,
        }),
    );
    if let Some(mods) = &r.mods {
        let rows: Vec<Value> = mods
            .iter()
            .map(|m| match &m.error {
                Some(err) => json!({ "vpk": m.vpk, "error": err }),
                None => json!({ "vpk": m.vpk, "files": m.files, "modified": m.modified, "removed": m.removed }),
            })
            .collect();
        obj.insert("mods".into(), Value::Array(rows));
    }
    if let Some(diff) = &r.diff {
        obj.insert("diff".into(), json!({ "added": diff.added, "modified": diff.modified, "removed": diff.removed }));
    }
    Value::Object(obj)
}

pub fn render(r: &Report, top: usize) -> String {
    let mut l: Vec<String> = Vec::new();
    l.push(format!(
        "Dota {} -> {}  ({} -> {})",
        fmt_build(r.from.build),
        fmt_build(r.to.build),
        day_of(&r.from.date),
        day_of(&r.to.date)
    ));
    l.push(r.compare.clone());
    l.push(String::new());

    l.push("What the app has to act on".into());
    let sp = &r.watch.search_paths;
    if !sp.gone.is_empty() || !sp.came.is_empty() {
        l.push("  ! gameinfo.gi search paths changed. The patch copies this block: check gpui/crates/mm-core/src/game/patcher_gameinfo.rs".into());
        for line in &sp.gone {
            l.push(format!("      - {line}"));
        }
        for line in &sp.came {
            l.push(format!("      + {line}"));
        }
    } else {
        l.push("  ok gameinfo.gi search paths unchanged".into());
    }
    let ek = &r.watch.engine_keys;
    if !ek.gone.is_empty() || !ek.came.is_empty() {
        let parts: Vec<String> =
            ek.gone.iter().map(|k| format!("-{k}")).chain(ek.came.iter().map(|k| format!("+{k}"))).collect();
        l.push(format!("  ! engine search-path keys: {}", parts.join(" ")));
    } else {
        l.push("  ok engine search-path keys unchanged".into());
    }
    l.push(if r.watch.branch_changed {
        "  ! gameinfo_branchspecific.gi changed: Steam rewrote it, the patch has to go back in".into()
    } else {
        "  ok gameinfo_branchspecific.gi unchanged".into()
    });
    l.push(match &r.watch.schema {
        Some(s) => format!(
            "  i  items_game.txt changed ({} -> {}): the built item table is rebuilt on the next start",
            fmt_schema_bytes(s.from.as_deref()),
            fmt_schema_bytes(s.to.as_deref())
        ),
        None => "  ok items_game.txt unchanged".into(),
    });
    l.push(String::new());

    l.push(format!("pak01: {} added, {} changed, {} removed", r.pak.added_count, r.pak.modified_count, r.pak.removed_count));
    for (title, rows) in [("added", &r.pak.added), ("changed", &r.pak.modified), ("removed", &r.pak.removed)] {
        if rows.is_empty() {
            continue;
        }
        l.push(format!("  {title}:"));
        for (folder, n) in rows.iter().take(top) {
            l.push(format!("    {n:>6}  {folder}"));
        }
        if rows.len() > top {
            l.push(format!("    ... {} more folders", rows.len() - top));
        }
    }
    if !r.pak.heroes.is_empty() {
        l.push(String::new());
        l.push("heroes (added / changed / removed files):".into());
        for h in r.pak.heroes.iter().take(top) {
            l.push(format!("  {:<24} +{} ~{} -{}", h.hero, h.added, h.modified, h.removed));
        }
        if r.pak.heroes.len() > top {
            l.push(format!("  ... {} more", r.pak.heroes.len() - top));
        }
    }
    if let Some(mods) = &r.mods {
        l.push(String::new());
        l.push("mods:".into());
        for m in mods {
            if let Some(err) = &m.error {
                l.push(format!("  {}: not readable ({err})", m.vpk));
                continue;
            }
            let hit = m.modified.len() + m.removed.len();
            let mark = if hit > 0 { "!" } else { "ok" };
            l.push(format!(
                "  {mark} {}: {} files, {} changed by Valve, {} removed by Valve",
                m.vpk,
                m.files,
                m.modified.len(),
                m.removed.len()
            ));
            for p in m.removed.iter().take(5) {
                l.push(format!("      - {p}"));
            }
            for p in m.modified.iter().take(5) {
                l.push(format!("      ~ {p}"));
            }
            if hit > 10 {
                l.push(format!("      ... {} more", hit - m.removed.len().min(5) - m.modified.len().min(5)));
            }
        }
    }
    l.join("\n")
}

pub fn pretty_json_1(value: &Value, indent: &str) -> String {
    match value {
        Value::Array(arr) => {
            if arr.is_empty() {
                return "[]".into();
            }
            let pad = format!("{indent} ");
            let parts: Vec<String> = arr.iter().map(|v| format!("{pad}{}", pretty_json_1(v, &pad))).collect();
            format!("[\n{}\n{indent}]", parts.join(",\n"))
        }
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".into();
            }
            let pad = format!("{indent} ");
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| {
                    format!("{pad}{}: {}", serde_json::to_string(k).unwrap_or_default(), pretty_json_1(v, &pad))
                })
                .collect();
            format!("{{\n{}\n{indent}}}", parts.join(",\n"))
        }
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}
