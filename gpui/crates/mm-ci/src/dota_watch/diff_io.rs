//! Network, VPK scanning and CLI entry point for `mm-ci dota-diff`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mm_core::vpk;
use serde_json::Value;

use super::diff::{
    build_of, by_folder, by_hero, diff_lists, engine_keys, line_diff, mod_impact_sets, parse_pak_list, pretty_json_1,
    render, report_to_json, search_path_lines, Commit, ModReport, PakDiff, PakSection, Report, SchemaChange,
    WatchSection,
};
use super::http::{Http, UreqHttp};
use super::{fmt_build, github_token, is_sha40};
use crate::Out;

pub const GAMETRACKING_REPO: &str = "SteamTracking/GameTracking-Dota2";
const FILE_INF: &str = "game/dota/steam.inf";
const FILE_GAMEINFO: &str = "game/dota/gameinfo.gi";
const FILE_BRANCH: &str = "game/dota/gameinfo_branchspecific.gi";
pub const FILE_PAK: &str = "game/dota/pak01_dir.txt";
const FILE_ENGINE: &str = "game/bin/win64/engine2_strings.txt";
const SCHEMA: &str = "scripts/items/items_game.txt";

fn parse_commit_build(message: &str) -> Option<u64> {
    let (prefix, _) = message.split_once(" |")?;
    if !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_digit()) {
        prefix.parse::<u64>().ok()
    } else {
        None
    }
}

fn is_build_ref(s: &str) -> bool {
    (3..=5).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

fn github_get(http: &dyn Http, token: &str, url: &str) -> Result<Value, String> {
    let auth;
    let mut headers =
        vec![("User-Agent", "dota2-mod-manager/dota-diff"), ("Accept", "application/vnd.github+json")];
    if !token.is_empty() {
        auth = format!("Bearer {token}");
        headers.push(("Authorization", &auth));
    }
    let res = http.request(url, "GET", url, &headers, None)?;
    if !res.ok() {
        return Err(format!("{url}: HTTP {}", res.status));
    }
    res.json()
}

/// GameTracking commits that are builds ("6952 | 6 files | ..."), newest first.
pub fn build_commits(http: &dyn Http, token: &str, pages: usize) -> Result<Vec<Commit>, String> {
    let mut out = Vec::new();
    for page in 1..=pages {
        let url = format!("https://api.github.com/repos/{GAMETRACKING_REPO}/commits?per_page=100&page={page}");
        let val = github_get(http, token, &url)?;
        let list = val.as_array().ok_or_else(|| format!("{url}: expected JSON array"))?;
        for c in list {
            let sha = c.get("sha").and_then(Value::as_str).unwrap_or("");
            let msg = c.pointer("/commit/message").and_then(Value::as_str).unwrap_or("");
            let date = c.pointer("/commit/author/date").and_then(Value::as_str).unwrap_or("");
            if let Some(build) = parse_commit_build(msg) {
                out.push(Commit { sha: sha.to_string(), build: Some(build), date: date.to_string() });
            }
        }
        if list.len() < 100 {
            break;
        }
    }
    Ok(out)
}

fn resolve_ref(http: &dyn Http, token: &str, ref_str: &str, commits: &[Commit]) -> Result<Commit, String> {
    if is_build_ref(ref_str) {
        let wanted = ref_str.parse::<u64>().ok();
        return commits
            .iter()
            .find(|c| c.build == wanted)
            .cloned()
            .ok_or_else(|| format!("build {ref_str} is not among the last {} tracked builds", commits.len()));
    }
    if is_sha40(ref_str) {
        if let Some(hit) = commits.iter().find(|c| c.sha == ref_str) {
            return Ok(hit.clone());
        }
    }
    let url = format!("https://api.github.com/repos/{GAMETRACKING_REPO}/commits/{ref_str}");
    let c = github_get(http, token, &url)?;
    let sha = c.get("sha").and_then(Value::as_str).ok_or_else(|| format!("{url}: missing sha"))?;
    let msg = c.pointer("/commit/message").and_then(Value::as_str).unwrap_or("");
    let date = c.pointer("/commit/author/date").and_then(Value::as_str).unwrap_or("");
    Ok(Commit { sha: sha.to_string(), build: parse_commit_build(msg), date: date.to_string() })
}

fn raw_file(http: &dyn Http, sha: &str, rel: &str) -> Result<Option<String>, String> {
    if !is_sha40(sha) {
        return Err(format!("not a commit: {sha}"));
    }
    let url = format!("https://raw.githubusercontent.com/{GAMETRACKING_REPO}/{sha}/{rel}");
    let headers = [("User-Agent", "dota2-mod-manager/dota-diff")];
    let res = http.request(&url, "GET", &url, &headers, None)?;
    if res.status == 404 {
        return Ok(None);
    }
    if !res.ok() {
        return Err(format!("{rel} at {}: HTTP {}", &sha[..7], res.status));
    }
    Ok(Some(res.latin1()))
}

fn is_vpk_index(path: &Path, named: bool) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".vpk") {
        return false;
    }
    let stem = &lower[..lower.len() - 4];
    if stem.len() >= 4 {
        let tail = &stem.as_bytes()[stem.len() - 4..];
        if tail[0] == b'_' && tail[1..].iter().all(u8::is_ascii_digit) {
            return false;
        }
    }
    named || lower != "pak01_dir.vpk"
}

/// Every VPK index under the given files and folders. Data volumes (_000.vpk) are skipped, and a
/// pak01_dir.vpk found inside a folder is Valve's own unless named directly.
pub fn vpks_in(targets: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    fn walk(p: &Path, named: bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let meta = std::fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if meta.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(p)
                .map_err(|e| format!("{}: {e}", p.display()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("{}: {e}", p.display()))?;
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                walk(&entry.path(), false, out)?;
            }
            return Ok(());
        }
        if is_vpk_index(p, named) {
            out.push(p.to_path_buf());
        }
        Ok(())
    }
    let mut out = Vec::new();
    for t in targets {
        walk(t, true, &mut out)?;
    }
    Ok(out)
}

fn mods_report(targets: &[PathBuf], diff: &PakDiff) -> Result<Vec<ModReport>, String> {
    let changed: HashSet<&str> = diff.modified.iter().map(String::as_str).collect();
    let gone: HashSet<&str> = diff.removed.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for file in vpks_in(targets)? {
        let label = file.to_string_lossy().into_owned();
        let read = vpk::read_index_file(&file)
            .and_then(|idx| vpk::list_paths(&idx))
            .map_err(|e| format!("{}: {e}", file.display()));
        match read {
            Err(err) => out.push(ModReport { vpk: label, files: 0, modified: vec![], removed: vec![], error: Some(err) }),
            Ok(paths) => {
                let imp = mod_impact_sets(&paths, &changed, &gone);
                out.push(ModReport {
                    vpk: label,
                    files: paths.len(),
                    modified: imp.modified,
                    removed: imp.removed,
                    error: None,
                });
            }
        }
    }
    Ok(out)
}

pub fn compare(
    http: &dyn Http,
    token: &str,
    from_ref: Option<&str>,
    to_ref: Option<&str>,
    mods: &[PathBuf],
    keep_diff: bool,
    known_commits: Option<&[Commit]>,
) -> Result<Report, String> {
    let fetched;
    let commits = match known_commits {
        Some(c) => c,
        None => {
            fetched = build_commits(http, token, 2)?;
            &fetched
        }
    };
    if commits.is_empty() {
        return Err("no build commits found in GameTracking".into());
    }
    let to = match to_ref {
        Some(r) => resolve_ref(http, token, r, commits)?,
        None => commits[0].clone(),
    };
    let from = match from_ref {
        Some(r) => resolve_ref(http, token, r, commits)?,
        None => to
            .build
            .and_then(|tb| commits.iter().find(|c| c.build.is_some_and(|cb| cb < tb)).cloned())
            .ok_or_else(|| format!("no build before {} among the tracked commits", fmt_build(to.build)))?,
    };

    let fetch_set = |sha: &str| -> Result<[Option<String>; 5], String> {
        Ok([
            raw_file(http, sha, FILE_INF)?,
            raw_file(http, sha, FILE_GAMEINFO)?,
            raw_file(http, sha, FILE_BRANCH)?,
            raw_file(http, sha, FILE_PAK)?,
            raw_file(http, sha, FILE_ENGINE)?,
        ])
    };
    let [a_inf, a_gi, a_branch, a_pak, a_eng] = fetch_set(&from.sha)?;
    let [b_inf, b_gi, b_branch, b_pak, b_eng] = fetch_set(&to.sha)?;

    let before = parse_pak_list(a_pak.as_deref().unwrap_or(""));
    let after = parse_pak_list(b_pak.as_deref().unwrap_or(""));
    let diff = diff_lists(&before, &after);

    let from_build = build_of(a_inf.as_deref()).or(from.build);
    let to_build = build_of(b_inf.as_deref()).or(to.build);
    let compare_url = format!(
        "https://github.com/{GAMETRACKING_REPO}/compare/{}...{}",
        &from.sha[..from.sha.len().min(12)],
        &to.sha[..to.sha.len().min(12)]
    );

    let schema = if before.get(SCHEMA) != after.get(SCHEMA) {
        Some(SchemaChange { from: before.get(SCHEMA).cloned(), to: after.get(SCHEMA).cloned() })
    } else {
        None
    };

    let mod_rows = if mods.is_empty() { None } else { Some(mods_report(mods, &diff)?) };

    Ok(Report {
        from: Commit { build: from_build, ..from },
        to: Commit { build: to_build, ..to },
        compare: compare_url,
        watch: WatchSection {
            search_paths: line_diff(&search_path_lines(a_gi.as_deref()), &search_path_lines(b_gi.as_deref())),
            branch_changed: a_branch != b_branch,
            engine_keys: line_diff(&engine_keys(a_eng.as_deref()), &engine_keys(b_eng.as_deref())),
            schema,
        },
        pak: PakSection {
            added_count: diff.added.len(),
            modified_count: diff.modified.len(),
            removed_count: diff.removed.len(),
            added: by_folder(&diff.added, 3),
            modified: by_folder(&diff.modified, 3),
            removed: by_folder(&diff.removed, 3),
            heroes: by_hero(&diff),
            removed_paths: diff.removed.clone(),
        },
        mods: mod_rows,
        diff: keep_diff.then_some(diff),
    })
}

pub fn run_with(args: &[String], http: &dyn Http, token: &str, out: Out) -> Result<u8, String> {
    let as_json = args.iter().any(|a| a == "--json");
    let mods_at = args.iter().position(|a| a == "--mods");
    let mods: Vec<PathBuf> = match mods_at {
        None => Vec::new(),
        Some(at) => args[at + 1..].iter().filter(|a| !a.starts_with("--")).map(PathBuf::from).collect(),
    };
    let ref_slice = match mods_at {
        None => args,
        Some(at) => &args[..at],
    };
    let refs: Vec<&str> = ref_slice.iter().filter(|a| !a.starts_with("--")).map(String::as_str).collect();
    let (from_ref, to_ref) = match refs.as_slice() {
        [] => (None, None),
        [one] => (None, Some(*one)),
        [first, second, ..] => (Some(*first), Some(*second)),
    };
    let r = compare(http, token, from_ref, to_ref, &mods, false, None)?;
    if as_json {
        tell!(out, "{}", pretty_json_1(&report_to_json(&r), ""));
    } else {
        tell!(out, "{}", render(&r, 15));
    }
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let http = UreqHttp::new();
    run_with(args, &http, &github_token(), out)
}
