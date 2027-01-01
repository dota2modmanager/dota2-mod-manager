//! Raw ping incremental sync into a per-day JSON cache.
//!
//! The cache is the only long history (the worker
//! drops raw pings after 7 days), so a finished day is never read from D1 again.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::js::{add_days_iso, day_of_ms};

pub const PAGE: usize = 2000;
pub const MAX_ROWS: u64 = 300_000;
const COLS: &str = "day, id, at, version, os, lang, country, build, discord, beta, mods, own, usage, heroes, catalog";

fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn is_day_file(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 15
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && &b[10..] == b".json"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedDay {
    pub day: String,
    pub complete: bool,
}

/// Names of the cached day files, oldest first.
pub fn day_files(dir: &Path) -> Result<Vec<String>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_day_file(&name) {
            out.push(name[..10].to_string());
        }
    }
    out.sort();
    Ok(out)
}

/// One cached day, `{ fetched: ms, rows }`: when it was read and its rows.
pub fn load_day(dir: &Path, day: &str) -> Result<(i64, Vec<Value>), String> {
    let path = dir.join(format!("{day}.json"));
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let fetched = parsed.get("fetched").and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0);
    let rows = match parsed.get_mut("rows").map(Value::take) {
        Some(Value::Array(rows)) => rows,
        _ => Vec::new(),
    };
    Ok((fetched, rows))
}

/// A day is complete once it was read after it ended.
pub fn is_complete(day: &str, fetched: i64) -> bool {
    day_of_ms(fetched).as_str() > day
}

pub fn cached_days(dir: &Path) -> Result<Vec<CachedDay>, String> {
    day_files(dir)?
        .into_iter()
        .map(|day| {
            let (fetched, _) = load_day(dir, &day)?;
            let complete = is_complete(&day, fetched);
            Ok(CachedDay { day, complete })
        })
        .collect()
}

/// First day that must be read: right after the newest complete cached day (or `first_day`).
pub fn since_day(dir: &Path, first_day: &str) -> Result<String, String> {
    let complete: Vec<String> = cached_days(dir)?.into_iter().filter(|d| d.complete).map(|d| d.day).collect();
    if let Some(last) = complete.last() {
        add_days_iso(last, 1).ok_or_else(|| format!("invalid cached day: {last}"))
    } else {
        Ok(first_day.to_string())
    }
}

pub struct SyncOpts {
    pub now_ms: i64,
    pub force: bool,
    pub raw_days: i64,
}

/// Reads the days not cached yet (plus unfinished ones) from D1 and writes one file per day.
pub fn sync_pings<Q, E, L>(
    dir: &Path,
    opts: &SyncOpts,
    mut query: Q,
    mut estimate: Option<E>,
    mut log: L,
) -> Result<usize, String>
where
    Q: FnMut(&str) -> Result<Vec<Value>, String>,
    E: FnMut(&str, &str) -> Result<Option<u64>, String>,
    L: FnMut(&str),
{
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let today = day_of_ms(opts.now_ms);
    let first_day = add_days_iso(&today, -opts.raw_days).ok_or_else(|| format!("invalid day: {today}"))?;
    let since = since_day(dir, &first_day)?;

    if let Some(est_fn) = estimate.as_mut() {
        if let Some(est) = est_fn(&since, &today)? {
            if est > MAX_ROWS && !opts.force {
                return Err(format!(
                    "would read about {est} ping rows (limit {MAX_ROWS}); rerun with --force if that is fine"
                ));
            }
        }
    }

    let mut total = 0usize;
    let mut day = since;
    while day <= today {
        let mut rows = Vec::new();
        let mut after = String::new();
        loop {
            let sql = format!(
                "select {COLS} from pings where day = {} and id > {} order by id limit {PAGE}",
                sql_quote(&day),
                sql_quote(&after)
            );
            let page = query(&sql)?;
            let page_len = page.len();
            if let Some(last) = page.last() {
                after = last.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            }
            rows.extend(page);
            if page_len < PAGE {
                break;
            }
        }
        total += rows.len();
        if !rows.is_empty() {
            let payload = json!({ "fetched": opts.now_ms, "rows": rows });
            let path = dir.join(format!("{day}.json"));
            let text = mm_core::js::stringify(&payload, "");
            fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        log(&format!("  pings {day}: {}", rows.len()));
        day = add_days_iso(&day, 1).ok_or_else(|| format!("invalid day: {day}"))?;
    }
    log(&format!("  ping rows read this run: {total}"));
    Ok(total)
}
