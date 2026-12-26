//! Raw ping incremental sync into a per-day JSON cache and offline aggregation.
//!
//! Ported from `tools/ops/stats/aggregate.mjs`. The cache is the only long history (the worker
//! drops raw pings after 7 days), so a finished day is never read from D1 again.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use crate::js::{add_days_iso, day_of_ms, parse_iso_date, weekday_utc};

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

/// Cached files are `{ fetched: ms, rows }`; a day is complete once it was read after it ended.
pub fn cached_days(dir: &Path) -> Result<Vec<CachedDay>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_day_file(&name) {
            continue;
        }
        let day = name[..10].to_string();
        let raw = fs::read_to_string(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", entry.path().display()))?;
        let fetched = parsed
            .get("fetched")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
            .unwrap_or(0);
        let complete = day_of_ms(fetched) > day;
        out.push(CachedDay { day, complete });
    }
    out.sort_by(|a, b| mm_core::js::locale_compare(&a.day, &b.day));
    Ok(out)
}

/// First day that must be read: right after the newest complete cached day (or `first_day`).
pub fn since_day(dir: &Path, first_day: &str) -> Result<String, String> {
    let complete: Vec<String> = cached_days(dir)?
        .into_iter()
        .filter(|d| d.complete)
        .map(|d| d.day)
        .collect();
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

pub fn load_rows(dir: &Path) -> Result<Vec<Value>, String> {
    let mut all = Vec::new();
    for d in cached_days(dir)? {
        let path = dir.join(format!("{}.json", d.day));
        let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(rows) = parsed.get("rows").and_then(Value::as_array) {
            all.extend(rows.iter().cloned());
        }
    }
    Ok(all)
}

fn parse_json_str(v: Option<&Value>) -> Option<Value> {
    let s = v.and_then(Value::as_str)?;
    if s.is_empty() {
        return None;
    }
    serde_json::from_str(s).ok()
}

fn as_i64(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        _ => 0,
    }
}

fn as_f64(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

fn str_val<'a>(r: &'a Value, k: &str) -> &'a str {
    r.get(k).and_then(Value::as_str).unwrap_or("")
}

#[derive(Default)]
struct DayAcc {
    day: String,
    users: u64,
    discord: i64,
    beta: i64,
    ms: f64,
    mn: u64,
}

/// Computes the same dashboard aggregates as `tools/ops/stats/aggregate.mjs` (except `reports`).
pub fn aggregate(rows: &[Value]) -> Value {
    let mut days: IndexMap<String, DayAcc> = IndexMap::new();
    let mut first_day: IndexMap<String, String> = IndexMap::new();
    let mut latest: IndexMap<String, &Value> = IndexMap::new();
    let mut per_id: IndexMap<String, u64> = IndexMap::new();
    let mut hour = [0u64; 24];
    let mut heat: IndexMap<(usize, usize), u64> = IndexMap::new();
    let mut vd: IndexMap<(String, String), u64> = IndexMap::new();
    let mut cohort: IndexMap<(String, String), u64> = IndexMap::new();
    let mut usage: IndexMap<String, f64> = IndexMap::new();
    let mut heroes: IndexMap<String, f64> = IndexMap::new();
    let mut owners: HashSet<String> = HashSet::new();
    let mut discord_ever: HashSet<String> = HashSet::new();
    let mut usage_users: HashMap<String, HashSet<String>> = HashMap::new();
    let mut hero_users: HashMap<String, HashSet<String>> = HashMap::new();
    let mut cat_users: IndexMap<String, HashSet<String>> = IndexMap::new();

    for r in rows {
        let day = str_val(r, "day");
        let id = str_val(r, "id");
        let d = days.entry(day.to_string()).or_insert_with(|| DayAcc {
            day: day.to_string(),
            ..Default::default()
        });
        d.users += 1;
        d.discord += as_i64(r.get("discord"));
        d.beta += as_i64(r.get("beta"));
        if let Some(m) = as_f64(r.get("mods")) {
            d.ms += m;
            d.mn += 1;
        }

        match first_day.get_mut(id) {
            Some(prev) if day < prev.as_str() => *prev = day.to_string(),
            None => {
                first_day.insert(id.to_string(), day.to_string());
            }
            _ => {}
        }
        match latest.get_mut(id) {
            Some(prev) if day > str_val(prev, "day") => *prev = r,
            None => {
                latest.insert(id.to_string(), r);
            }
            _ => {}
        }
        *per_id.entry(id.to_string()).or_insert(0) += 1;

        let at = as_i64(r.get("at"));
        let h = at.div_euclid(3_600_000).rem_euclid(24) as usize;
        hour[h] += 1;
        if let Some(d_days) = parse_iso_date(day) {
            let w = weekday_utc(d_days);
            *heat.entry((w, h)).or_insert(0) += 1;
        }
        let version = str_val(r, "version");
        *vd.entry((day.to_string(), version.to_string())).or_insert(0) += 1;

        if as_i64(r.get("own")) > 0 {
            owners.insert(id.to_string());
        }
        if as_i64(r.get("discord")) == 1 {
            discord_ever.insert(id.to_string());
        }

        if let Some(Value::Object(map)) = parse_json_str(r.get("usage")) {
            for (k, v) in map {
                let n = v.as_f64().unwrap_or(0.0);
                *usage.entry(k.clone()).or_insert(0.0) += n;
                usage_users.entry(k).or_default().insert(id.to_string());
            }
        }
        if let Some(Value::Object(map)) = parse_json_str(r.get("heroes")) {
            for (k, v) in map {
                let n = v.as_f64().unwrap_or(0.0);
                *heroes.entry(k.clone()).or_insert(0.0) += n;
                hero_users.entry(k).or_default().insert(id.to_string());
            }
        }
        if let Some(Value::Array(arr)) = parse_json_str(r.get("catalog")) {
            for item in arr {
                if let Some(k) = item.as_str() {
                    cat_users.entry(k.to_string()).or_default().insert(id.to_string());
                }
            }
        }
    }

    let mut sorted_days: Vec<&DayAcc> = days.values().collect();
    sorted_days.sort_by(|a, b| mm_core::js::locale_compare(&a.day, &b.day));

    for r in rows {
        let id = str_val(r, "id");
        let day = str_val(r, "day");
        if let Some(f) = first_day.get(id) {
            *cohort.entry((f.clone(), day.to_string())).or_insert(0) += 1;
        }
    }

    let mut first_count: IndexMap<String, u64> = IndexMap::new();
    for f in first_day.values() {
        *first_count.entry(f.clone()).or_insert(0) += 1;
    }
    let mut first_vec: Vec<(String, u64)> = first_count.into_iter().collect();
    first_vec.sort_by(|a, b| mm_core::js::locale_compare(&a.0, &b.0));

    let mut per_days: IndexMap<u64, u64> = IndexMap::new();
    for &n in per_id.values() {
        *per_days.entry(n).or_insert(0) += 1;
    }
    let mut per_days_vec: Vec<(u64, u64)> = per_days.into_iter().collect();
    per_days_vec.sort_by_key(|(n, _)| *n);

    let mut usage_vec: Vec<(String, f64)> = usage.into_iter().collect();
    usage_vec.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut heroes_vec: Vec<(String, f64)> = heroes.into_iter().collect();
    heroes_vec.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut cat_vec: Vec<(String, usize)> = cat_users.into_iter().map(|(k, s)| (k, s.len())).collect();
    cat_vec.sort_by_key(|a| std::cmp::Reverse(a.1));
    cat_vec.truncate(300);

    let dau: Vec<Value> = sorted_days
        .iter()
        .map(|d| {
            let mods = if d.mn > 0 {
                mm_core::js::json_number(d.ms / d.mn as f64)
            } else {
                Value::Null
            };
            json!({
                "day": d.day,
                "users": d.users,
                "discord": d.discord,
                "beta": d.beta,
                "mods": mods,
            })
        })
        .collect();

    let latest_out: Vec<Value> = latest
        .values()
        .map(|r| {
            let mut m = Map::new();
            for key in [
                "id", "day", "os", "version", "lang", "country", "build", "discord", "beta", "mods", "own",
            ] {
                if let Some(v) = r.get(key) {
                    m.insert(key.into(), v.clone());
                }
            }
            Value::Object(m)
        })
        .collect();

    json!({
        "dau": dau,
        "first": first_vec.into_iter().map(|(day, n)| json!({ "day": day, "n": n })).collect::<Vec<_>>(),
        "cohort": cohort.into_iter().map(|((f, day), n)| json!({ "f": f, "day": day, "n": n })).collect::<Vec<_>>(),
        "daysPerId": per_days_vec.into_iter().map(|(n, ids)| json!({ "n": n, "ids": ids })).collect::<Vec<_>>(),
        "hour": hour.iter().enumerate().filter(|(_, &n)| n > 0).map(|(h, &n)| json!({ "h": h, "n": n })).collect::<Vec<_>>(),
        "heat": heat.into_iter().map(|((w, h), n)| json!({ "w": w, "h": h, "n": n })).collect::<Vec<_>>(),
        "latest": latest_out,
        "ownTotal": [{ "n": owners.len() }],
        "discordEver": [{ "n": discord_ever.len() }],
        "usage": usage_vec.into_iter().map(|(k, calls)| {
            let users = usage_users.get(&k).map_or(0, HashSet::len);
            json!({ "k": k, "calls": mm_core::js::json_number(calls), "users": users })
        }).collect::<Vec<_>>(),
        "heroes": heroes_vec.into_iter().map(|(k, picks)| {
            let users = hero_users.get(&k).map_or(0, HashSet::len);
            json!({ "k": k, "picks": mm_core::js::json_number(picks), "users": users })
        }).collect::<Vec<_>>(),
        "catalog": cat_vec.into_iter().map(|(k, users)| json!({ "k": k, "users": users })).collect::<Vec<_>>(),
        "versionDay": vd.into_iter().map(|((day, version), n)| json!({ "day": day, "version": version, "n": n })).collect::<Vec<_>>(),
    })
}
