//! Builds the single dashboard JSON object out of raw dumps and embeds it into `tpl.html`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use super::aggregate::{day_files, is_complete, load_day};
use crate::js::{add_days_iso, parse_iso_date, weekday_utc};
use crate::Out;

/// The Cloudflare limits outage: the server took next to no data.
pub const GAP: [&str; 4] = ["2026-12-21", "2026-12-22", "2026-12-23", "2026-12-24"];
/// The server trimmed the raw pings of these days, only daily totals are left.
pub const THIN: [&str; 2] = ["2026-12-26", "2026-12-27"];
/// Telemetry appeared in 4.8.0.
const FIRST_DAY: &str = "2026-12-04";
/// The first days are old users updating, not new ones.
const RETENTION_FROM: &str = "2026-12-08";
const HOURS_FROM: &str = "2026-12-14";
/// Every install reported at once as the server came back.
const HOURS_SKIP: &str = "2026-12-25";

const PERIOD_DAYS: usize = 7;
/// Whole weeks back, so that the same weekdays are compared.
const PERIOD_SHIFTS: [i64; 3] = [14, 21, 28];

const CRASHES: [&str; 3] = ["crash:app", "crash:dota", "diag:rendererError"];
const LAUNCH: &str = "game:launch";
const MOD_BUCKETS: [(i64, i64); 8] =
    [(0, 0), (1, 5), (6, 15), (16, 30), (31, 60), (61, 120), (121, 250), (251, 1_000_000_000)];

pub struct Paths {
    pub raw: PathBuf,
    pub tpl: PathBuf,
    pub worker: PathBuf,
    pub findings: PathBuf,
    pub html: PathBuf,
}

fn read_json(dir: &Path, file: &str) -> Result<Value, String> {
    let p = dir.join(file);
    let raw = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", p.display()))
}

fn read_json_opt(dir: &Path, file: &str) -> Value {
    read_json(dir, file).unwrap_or_else(|_| Value::Array(Vec::new()))
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn str_field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn field(v: &Value, k: &str) -> Value {
    v.get(k).cloned().unwrap_or(Value::Null)
}

fn int(v: Option<&Value>) -> i64 {
    v.and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}

/// Names in the worker's `AUTOMATIC` set: channels the app calls by itself.
pub fn automatic_channels(worker: &str) -> Result<HashSet<String>, String> {
    let body = worker
        .split_once("AUTOMATIC = new Set([")
        .and_then(|(_, rest)| rest.split_once("])"))
        .ok_or("worker.mjs: no AUTOMATIC set")?
        .0;
    Ok(body
        .lines()
        .flat_map(|line| {
            let code = line.split("//").next().unwrap_or("");
            code.split(['\'', '"']).skip(1).step_by(2)
        })
        .map(str::to_string)
        .collect())
}

/// A channel that reads as something people do.
fn is_feature(key: &str, automatic: &HashSet<String>) -> bool {
    let quality = key == LAUNCH || CRASHES.contains(&key);
    !key.starts_with("rerr") && (quality || !automatic.contains(key))
}

struct Ping {
    id: String,
    version: String,
    os: String,
    lang: String,
    country: String,
    build: String,
    discord: bool,
    own: bool,
    mods: i64,
    at: i64,
    usage: HashSet<String>,
    heroes: Vec<(String, f64)>,
    catalog: Vec<String>,
}

impl Ping {
    fn new(r: &Value) -> Self {
        let inner = |k: &str| -> Value { serde_json::from_str(str_field(r, k)).unwrap_or(Value::Null) };
        let truthy = |k: &str| r.get(k).is_some_and(mm_core::js::truthy);
        Ping {
            id: str_field(r, "id").into(),
            version: str_field(r, "version").into(),
            os: str_field(r, "os").into(),
            lang: str_field(r, "lang").into(),
            country: str_field(r, "country").into(),
            build: str_field(r, "build").into(),
            discord: truthy("discord"),
            own: truthy("own"),
            mods: int(r.get("mods")),
            at: int(r.get("at")),
            usage: inner("usage").as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default(),
            heroes: inner("heroes")
                .as_object()
                .map(|m| m.iter().map(|(k, n)| (k.clone(), n.as_f64().unwrap_or(0.0))).collect())
                .unwrap_or_default(),
            catalog: items(&inner("catalog")).iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        }
    }

    fn has(&self, key: &str) -> bool {
        self.usage.contains(key)
    }
}

type Days = BTreeMap<String, Vec<Ping>>;

fn rows<'a>(pings: &'a Days, days: &'a [String]) -> impl Iterator<Item = &'a Ping> {
    days.iter().filter_map(|d| pings.get(d)).flatten()
}

fn shift(day: &str, n: i64) -> String {
    add_days_iso(day, n).unwrap_or_default()
}

fn span_days(from: &str, to: &str) -> i64 {
    parse_iso_date(to).unwrap_or(0) - parse_iso_date(from).unwrap_or(0)
}

/// 0 is Monday.
fn weekday(day: &str) -> usize {
    (weekday_utc(parse_iso_date(day).unwrap_or(0)) + 6) % 7
}

/// A: the latest unbroken run of whole days, at most a week. B: the same weekdays a few weeks
/// earlier, empty when no such run is whole.
pub(super) fn periods(whole: &BTreeSet<String>) -> (Vec<String>, Vec<String>) {
    let mut a: Vec<String> = Vec::new();
    let mut day = whole.last().cloned().unwrap_or_default();
    while a.len() < PERIOD_DAYS && whole.contains(&day) {
        let before = shift(&day, -1);
        a.push(std::mem::replace(&mut day, before));
    }
    a.reverse();
    let b = PERIOD_SHIFTS
        .iter()
        .map(|&n| a.iter().map(|d| shift(d, -n)).collect::<Vec<_>>())
        .find(|b| b.iter().all(|d| whole.contains(d)))
        .unwrap_or_default();
    (a, b)
}

fn count<'a>(keys: impl IntoIterator<Item = &'a str>) -> IndexMap<String, u64> {
    let mut m: IndexMap<String, u64> = IndexMap::new();
    for k in keys {
        *m.entry(k.to_string()).or_insert(0) += 1;
    }
    m
}

/// Largest first, ties in the order first seen.
fn ranked(m: IndexMap<String, u64>) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = m.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v
}

/// For every key the installs that had it.
fn users<'a, I>(rows: impl Iterator<Item = &'a Ping>, keys: impl Fn(&'a Ping) -> I) -> IndexMap<String, u64>
where
    I: Iterator<Item = &'a String>,
{
    let mut m: IndexMap<&str, HashSet<&str>> = IndexMap::new();
    for r in rows {
        for k in keys(r) {
            m.entry(k).or_default().insert(&r.id);
        }
    }
    m.into_iter().map(|(k, ids)| (k.to_string(), ids.len() as u64)).collect()
}

fn get(m: &IndexMap<String, u64>, k: &str) -> u64 {
    m.get(k).copied().unwrap_or(0)
}

/// `[[key, installs in A, installs in B]]`, most used first.
fn compared(a: IndexMap<String, u64>, b: &IndexMap<String, u64>) -> Value {
    json!(ranked(a)
        .into_iter()
        .map(|(k, n)| {
            let before = get(b, &k);
            json!([k, n, before])
        })
        .collect::<Vec<_>>())
}

fn vkey(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).take(3).collect()
}

/// `major.minor.patch` and nothing else.
fn is_release(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Versions that count a Dota crash only with a dump.
fn new_counter(v: &str) -> bool {
    is_release(v) && vkey(v) >= vec![6, 2, 0]
}

fn major(v: &str) -> String {
    v.split('.').next().unwrap_or("").to_string()
}

fn series(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// The newest version group a fair share of the installs had: one in five of the biggest group's. A
/// release of the last hours is on few of them yet.
fn newest(pings: &Days, days: &[String], group: fn(&str) -> String) -> String {
    let mut m: HashMap<String, HashSet<&str>> = HashMap::new();
    for r in rows(pings, days) {
        m.entry(group(&r.version)).or_default().insert(&r.id);
    }
    let most = m.values().map(HashSet::len).max().unwrap_or(0);
    m.into_iter()
        .filter(|(_, ids)| ids.len() * 5 >= most)
        .map(|(name, _)| name)
        .max_by_key(|name| vkey(name))
        .unwrap_or_default()
}

fn launches<'a>(rows: impl Iterator<Item = &'a Ping>) -> (u64, u64) {
    rows.filter(|r| r.has(LAUNCH)).fold((0, 0), |(n, c), r| (n + 1, c + u64::from(r.has("crash:dota"))))
}

fn bucket(mods: i64) -> usize {
    MOD_BUCKETS.iter().position(|&(lo, hi)| (lo..=hi).contains(&mods)).unwrap_or(0)
}

/// Correctly rounded to `places` decimals.
fn rounded(x: f64, places: usize) -> f64 {
    format!("{x:.places$}").parse().unwrap_or(x)
}

fn number(x: f64) -> Value {
    mm_core::js::json_number(x)
}

/// `[[key, number]]` of an object, largest first.
fn by_size(v: Option<&Value>) -> Value {
    let mut pairs: Vec<(&String, &Value)> = v.and_then(Value::as_object).into_iter().flatten().collect();
    pairs.sort_by(|a, b| {
        let n = |x: &Value| x.as_f64().unwrap_or(0.0);
        n(b.1).total_cmp(&n(a.1))
    });
    json!(pairs)
}

struct Installs<'a> {
    /// The first day each install was seen.
    first: HashMap<&'a str, &'a str>,
    seen: HashMap<&'a str, HashSet<&'a str>>,
    ids: HashMap<&'a str, HashSet<&'a str>>,
    new: HashMap<&'a str, u64>,
}

impl<'a> Installs<'a> {
    fn new(pings: &'a Days) -> Self {
        let mut s = Installs { first: HashMap::new(), seen: HashMap::new(), ids: HashMap::new(), new: HashMap::new() };
        for (day, list) in pings {
            for r in list {
                let (id, day) = (r.id.as_str(), day.as_str());
                if *s.first.entry(id).or_insert(day) == day && !s.ids.get(day).is_some_and(|x| x.contains(id)) {
                    *s.new.entry(day).or_insert(0) += 1;
                }
                s.seen.entry(id).or_default().insert(day);
                s.ids.entry(day).or_default().insert(id);
            }
        }
        s
    }

    fn on(&self, day: &str) -> usize {
        self.ids.get(day).map_or(0, HashSet::len)
    }

    fn new_on(&self, day: &str) -> u64 {
        self.new.get(day).copied().unwrap_or(0)
    }

    fn union(&self, days: &[String]) -> HashSet<&'a str> {
        days.iter().filter_map(|d| self.ids.get(d.as_str())).flatten().copied().collect()
    }

    fn period(&self, days: &[String]) -> Value {
        let all = self.union(days);
        let active: usize = days.iter().map(|d| self.on(d)).sum();
        let mut opened = vec![0u64; days.len()];
        for id in &all {
            let n = days.iter().filter(|d| self.seen[id].contains(d.as_str())).count();
            opened[n - 1] += 1;
        }
        json!({
            "wau": all.len(),
            "dau": number(if days.is_empty() { 0.0 } else { active as f64 / days.len() as f64 }),
            "new": days.iter().map(|d| self.new_on(d)).sum::<u64>(),
            "days": opened,
        })
    }
}

/// Pure transformation of the raw dumps in `raw_dir` into the dashboard `D` object.
pub fn build_data(raw_dir: &Path, automatic: &HashSet<String>) -> Result<Value, String> {
    let pings_dir = raw_dir.join("pings");
    let mut pings: Days = BTreeMap::new();
    let mut whole: BTreeSet<String> = BTreeSet::new();
    let mut fetched = 0i64;
    for day in day_files(&pings_dir)? {
        let (at, list) = load_day(&pings_dir, &day)?;
        fetched = fetched.max(at);
        if is_complete(&day, at) && !GAP.contains(&day.as_str()) && !THIN.contains(&day.as_str()) {
            whole.insert(day.clone());
        }
        pings.insert(day, list.iter().map(Ping::new).collect());
    }
    let last = whole.last().cloned().ok_or("no whole day of pings yet")?;
    let (a, b) = periods(&whole);
    let days: Vec<String> = whole.iter().cloned().collect();
    let all_days: Vec<String> = (0..=span_days(FIRST_DAY, &last)).map(|i| shift(FIRST_DAY, i)).collect();

    let pubstats = read_json(raw_dir, "pubstats.json")?;
    let public: HashMap<&str, i64> =
        items(&pubstats["days"]).iter().map(|r| (str_field(r, "day"), int(r.get("users")))).collect();

    let mut d = Map::new();
    let mut put = |k: &str, v: Value| d.insert(k.to_string(), v);
    put("fetched", json!(fetched));
    put("last", json!(last));
    put("A", json!(a));
    put("B", json!(b));
    put("gap", json!(GAP));
    put("thin", json!(THIN));

    // ---- installs ----
    let who = Installs::new(&pings);
    put("unique", json!(who.first.len()));
    let dau: Vec<Value> = all_days
        .iter()
        .map(|day| {
            let gap = GAP.contains(&day.as_str());
            let no_rows = gap || THIN.contains(&day.as_str());
            let u = public.get(day.as_str()).copied().unwrap_or(0).max(who.on(day) as i64);
            let discord = pings.get(day).filter(|_| !no_rows).map(|list| list.iter().filter(|r| r.discord).count());
            json!({
                "d": day,
                "u": (!gap && u > 0).then_some(u),
                "n": (!no_rows).then(|| who.new_on(day)),
                "ds": discord,
            })
        })
        .collect();
    put("dau", json!(dau));
    put("wa", who.period(&a));
    put("wb", who.period(&b));
    let since_gap: u64 =
        who.new.iter().filter(|(day, _)| **day >= GAP[0] && **day <= last.as_str()).map(|(_, n)| n).sum();
    let week_before: u64 = (1..=7).map(|i| who.new_on(&shift(GAP[0], -i))).sum();
    put(
        "newrate",
        json!([number(since_gap as f64 / (span_days(GAP[0], &last) + 1) as f64), number(week_before as f64 / 7.0),]),
    );
    put("back", json!(who.union(&a).intersection(&who.union(&b)).count()));
    let used = |days: &[String]| {
        let mut m = users(rows(&pings, days), |r| r.usage.iter());
        m.retain(|k, _| is_feature(k, automatic));
        m
    };
    put("usage", compared(used(&a), &used(&b)));

    // ---- retention: cohorts by first day, day 0 is that day ----
    let mut cohorts = Vec::new();
    for day in days.iter().filter(|x| x.as_str() >= RETENTION_FROM) {
        let joined: Vec<&str> = who.first.iter().filter(|(_, f)| **f == day.as_str()).map(|(id, _)| *id).collect();
        let v: Vec<Option<usize>> = (0..=span_days(day, &last))
            .map(|k| {
                let on = shift(day, k);
                whole.contains(&on).then(|| joined.iter().filter(|id| who.seen[**id].contains(on.as_str())).count())
            })
            .collect();
        cohorts.push(json!({ "d": day, "n": joined.len(), "v": v }));
    }
    put("cohorts", json!(cohorts));

    // ---- the installs of A, as last seen ----
    let mut latest: IndexMap<&str, &Ping> = IndexMap::new();
    for r in rows(&pings, &a) {
        latest.insert(&r.id, r);
    }
    let latest: Vec<&Ping> = latest.into_values().collect();
    let tally = |f: fn(&Ping) -> &str| ranked(count(latest.iter().map(|r| f(r))));
    put("os", json!(tally(|r| r.os.split_whitespace().next().unwrap_or(""))));
    put("lang", json!(tally(|r| &r.lang)));
    put("build", json!(tally(|r| &r.build)));
    let mut countries = tally(|r| if r.country.is_empty() { "??" } else { &r.country });
    countries.truncate(40);
    put("country", json!(countries));
    put("ver", json!(tally(|r| &r.version)));
    put("discord", json!(latest.iter().filter(|r| r.discord).count()));
    let mut ms: Vec<i64> = latest.iter().map(|r| r.mods).collect();
    ms.sort_unstable();
    put("median", json!(ms.get(ms.len() / 2).copied().unwrap_or(0)));
    put("mean", number(ms.iter().sum::<i64>() as f64 / ms.len().max(1) as f64));
    let buckets: Vec<Value> = MOD_BUCKETS
        .iter()
        .map(|&(lo, hi)| json!([lo, hi, ms.iter().filter(|m| (lo..=hi).contains(*m)).count()]))
        .collect();
    put("mods", json!(buckets));
    put("own", json!(latest.iter().filter(|r| r.own).count()));

    // ---- versions and quality ----
    let thin = read_json_opt(raw_dir, "thin.json");
    let mut by_day: BTreeMap<&str, IndexMap<String, i64>> = days
        .iter()
        .map(|day| {
            let versions = count(pings[day].iter().map(|r| r.version.as_str()));
            (day.as_str(), versions.into_iter().map(|(k, n)| (k, n as i64)).collect())
        })
        .collect();
    let mut totals: HashMap<(&str, &str), i64> = HashMap::new();
    for r in items(&thin) {
        let (day, key, value) = (str_field(r, "day"), str_field(r, "key"), int(r.get("value")));
        match str_field(r, "metric") {
            "version" => {
                by_day.entry(day).or_default().insert(key.to_string(), value);
            }
            "usage" => {
                totals.insert((day, key), value);
            }
            _ => {}
        }
    }
    let verday: Vec<Value> = by_day
        .into_iter()
        .map(|(day, versions)| {
            let mut v: Vec<(String, i64)> = versions.into_iter().collect();
            v.sort_by_cached_key(|x| vkey(&x.0));
            json!([day, v])
        })
        .collect();
    put("verday", json!(verday));

    // install-days of A per version, and how many of them had the event
    let mut quality: IndexMap<&str, [u64; 5]> = IndexMap::new();
    for r in rows(&pings, &a).filter(|r| is_release(&r.version)) {
        let x = quality.entry(&r.version).or_default();
        x[0] += 1;
        for (i, k) in CRASHES.iter().chain([&LAUNCH]).enumerate() {
            x[i + 1] += u64::from(r.has(k));
        }
    }
    let mut quality: Vec<(&str, [u64; 5])> = quality.into_iter().collect();
    quality.sort_by_cached_key(|x| vkey(x.0));
    put("quality", json!(quality.iter().map(|(v, x)| json!([v, x[0], x[1], x[2], x[3], x[4]])).collect::<Vec<_>>()));

    let mut qday: Vec<(&str, Value)> = days
        .iter()
        .map(|day| {
            let list = &pings[day];
            let n = CRASHES.map(|k| list.iter().filter(|r| r.has(k)).count());
            (day.as_str(), json!([day, n[0], n[1], n[2], list.len()]))
        })
        .collect();
    for day in THIN {
        if let (true, Some(all)) = (totals.contains_key(&(day, "crash:dota")), public.get(day)) {
            let n = CRASHES.map(|k| totals.get(&(day, k)).copied().unwrap_or(0));
            qday.push((day, json!([day, n[0], n[1], n[2], all])));
        }
    }
    qday.sort_by_key(|x| x.0);
    put("qday", json!(qday.into_iter().map(|x| x.1).collect::<Vec<_>>()));

    // ---- mods: share of installs with it on, and Dota crashes against installs with as many mods ----
    let on = |days: &[String]| users(rows(&pings, days), |r| r.catalog.iter());
    put("on", compared(on(&a), &on(&b)));
    let launched: Vec<&Ping> = rows(&pings, &a).filter(|r| r.has(LAUNCH) && new_counter(&r.version)).collect();
    let mut base: BTreeMap<usize, (u64, u64)> = BTreeMap::new();
    for r in &launched {
        let x = base.entry(bucket(r.mods)).or_default();
        x.0 += 1;
        x.1 += u64::from(r.has("crash:dota"));
    }
    let mut per: IndexMap<&str, (u64, u64, f64)> = IndexMap::new();
    for r in &launched {
        let (n, c) = base[&bucket(r.mods)];
        for k in &r.catalog {
            let x = per.entry(k).or_default();
            x.0 += 1;
            x.1 += u64::from(r.has("crash:dota"));
            x.2 += c as f64 / n as f64;
        }
    }
    put(
        "crashbase",
        json!(base.iter().map(|(&i, &(n, c))| json!([MOD_BUCKETS[i].0, MOD_BUCKETS[i].1, n, c])).collect::<Vec<_>>()),
    );
    let mut suspects: Vec<(&str, u64, u64, f64)> = per
        .into_iter()
        .filter(|&(_, (n, c, x))| n >= 200 && c >= 12 && (c as f64 - x) / x.max(1.0).sqrt() > 3.0)
        .map(|(k, (n, c, x))| (k, n, c, rounded(x, 1)))
        .collect();
    suspects.sort_by(|p, q| (q.2 as f64 / q.3).total_cmp(&(p.2 as f64 / p.3)));
    suspects.truncate(25);
    put("suspects", json!(suspects));

    let mut picks: IndexMap<&str, (HashSet<&str>, f64)> = IndexMap::new();
    for r in rows(&pings, &a) {
        for (k, n) in &r.heroes {
            let x = picks.entry(k).or_default();
            x.0.insert(&r.id);
            x.1 += n;
        }
    }
    let mut heroes: Vec<(&str, usize, f64)> = picks.into_iter().map(|(k, (ids, n))| (k, ids.len(), n)).collect();
    heroes.sort_by_key(|x| std::cmp::Reverse(x.1));
    put("heroes", json!(heroes.into_iter().map(|(k, u, n)| json!([k, u, number(n)])).collect::<Vec<_>>()));

    // average pings per weekday and hour, Moscow time
    let mut heat = [[0f64; 24]; 7];
    let hour_days: Vec<&String> =
        days.iter().filter(|x| x.as_str() >= HOURS_FROM && x.as_str() != HOURS_SKIP).collect();
    let mut weekdays = [0u32; 7];
    for day in &hour_days {
        weekdays[weekday(day)] += 1;
    }
    for day in hour_days {
        let w = weekday(day);
        for r in &pings[day] {
            let hour = (r.at + 3 * 3_600_000).div_euclid(3_600_000).rem_euclid(24) as usize;
            heat[w][hour] += 1.0 / f64::from(weekdays[w]);
        }
    }
    put("heat", json!(heat.map(|row| row.map(number))));

    // ---- reports, errors, history ----
    let d1 = read_json(raw_dir, "d1.json")?;
    let reports: Vec<Value> = items(&d1["reports"])
        .iter()
        .map(|r| {
            json!({
                "id": field(r, "id"), "at": field(r, "at"), "kind": field(r, "kind"),
                "v": field(r, "version"), "c": field(r, "country"), "sig": field(r, "signature"),
                "st": field(r, "status"), "fix": field(r, "fixed_in"), "note": field(r, "note"),
                "shots": field(r, "shots"),
            })
        })
        .collect();
    put("reports", json!(reports));
    put("rerr", read_json_opt(raw_dir, "rerr.json"));
    put("hist", read_json_opt(raw_dir, "history.json"));

    // ---- GitHub ----
    let releases = read_json(raw_dir, "releases.json")?;
    let mut rel: Vec<(String, Value)> = items(&releases)
        .iter()
        .filter(|r| !str_field(r, "published_at").is_empty())
        .map(|r| {
            let [mut win, mut portable, mut linux, mut mac] = [0i64; 4];
            for asset in items(&r["assets"]) {
                let name = str_field(asset, "name");
                let skip = ["latest", "beta", "portable.yml", ".blockmap", ".sig", "SHA256", "cdx", "intoto"];
                if skip.iter().any(|x| name.contains(x)) {
                    continue;
                }
                let n = int(asset.get("download_count"));
                if name.contains("Portable") {
                    portable += n;
                } else if name.ends_with(".exe") {
                    win += n;
                } else if ["AppImage", ".deb", ".rpm"].iter().any(|x| name.ends_with(x)) {
                    linux += n;
                } else if name.ends_with(".dmg") {
                    mac += n;
                }
            }
            let at = str_field(r, "published_at");
            (at.to_string(), json!([field(r, "tag_name"), at, win, portable, linux, mac]))
        })
        .collect();
    rel.sort_by(|x, y| x.0.cmp(&y.0));
    put("rel", json!(rel.into_iter().map(|x| x.1).collect::<Vec<_>>()));

    let stars = read_json(raw_dir, "stars.json")?;
    let mut starred: BTreeMap<&str, u64> = BTreeMap::new();
    for s in items(&stars) {
        let at = str_field(s, "starred_at");
        *starred.entry(&at[..at.len().min(10)]).or_insert(0) += 1;
    }
    put("stars", json!(starred.into_iter().collect::<Vec<_>>()));
    let repo = read_json(raw_dir, "repo.json")?;
    put("repo", json!([field(&repo, "stargazers_count"), field(&repo, "forks_count")]));
    let issues = read_json(raw_dir, "issues.json")?;
    let (prs, plain): (Vec<&Value>, Vec<&Value>) = items(&issues).iter().partition(|x| x.get("pull_request").is_some());
    let open = plain.iter().filter(|x| str_field(x, "state") == "open").count();
    put("gh", json!([prs.len(), plain.len(), open]));
    let views = read_json(raw_dir, "views.json")?;
    put(
        "ghv",
        json!(items(&views["views"])
            .iter()
            .map(|x| {
                let at = str_field(x, "timestamp");
                json!([&at[..at.len().min(10)], field(x, "uniques"), field(x, "count")])
            })
            .collect::<Vec<_>>()),
    );
    let referrers = read_json(raw_dir, "referrers.json")?;
    put(
        "ghr",
        json!(items(&referrers)
            .iter()
            .map(|x| json!([field(x, "referrer"), field(x, "uniques"), field(x, "count")]))
            .collect::<Vec<_>>()),
    );

    // ---- catalog, likes, presets, Discord ----
    put("dl", by_size(Some(&read_json(raw_dir, "downloads.json")?)));
    let counts = read_json(raw_dir, "counts.json")?;
    put("likes", by_size(counts.get("likes")));
    put("fol", by_size(counts.get("followers")));
    let presets = read_json(raw_dir, "presets.json")?;
    put(
        "presets",
        json!(items(&presets["presets"])
            .iter()
            .map(|p| ["name", "author", "mods", "likes", "dislikes", "created"].map(|k| field(p, k)))
            .collect::<Vec<_>>()),
    );
    put("ds", read_json(raw_dir, "discord.json")?[0].clone());

    // ---- site ----
    let first_dim =
        |x: &Value| x["dimensions"].as_object().and_then(|o| o.values().next()).cloned().unwrap_or(Value::Null);
    let zone_raw = read_json(raw_dir, "site_human.json")?;
    let zone = zone_raw.pointer("/data/viewer/zones/0").ok_or("site_human.json missing data.viewer.zones[0]")?;
    let site: Map<String, Value> = [("day", "a"), ("country", "b"), ("path", "c"), ("dev", "e")]
        .iter()
        .map(|&(name, alias)| {
            let list: Vec<Value> =
                items(&zone[alias]).iter().map(|x| json!([first_dim(x), field(x, "count")])).collect();
            (name.to_string(), Value::Array(list))
        })
        .collect();
    put("site", Value::Object(site));
    let rum = |name: &str| -> Result<Vec<Value>, String> {
        let r = read_json(raw_dir, &format!("rum_{name}.json"))?;
        let list = r
            .pointer("/data/viewer/accounts/0/rumPageloadEventsAdaptiveGroups")
            .ok_or_else(|| format!("rum_{name}.json missing rumPageloadEventsAdaptiveGroups"))?;
        Ok(items(list).iter().map(|x| json!([first_dim(x), x["sum"]["visits"]])).collect())
    };
    let mut dates = rum("date")?;
    dates.sort_by(|x, y| x[0].as_str().cmp(&y[0].as_str()));
    put("rum", json!(dates));
    put("rumref", json!(rum("refererHost")?));

    // ---- by app generation: a channel the new app renamed must not read as a change in people ----
    let new = newest(&pings, &a, series);
    let old = newest(&pings, &b, major);
    let generation = |days: &[String], group: fn(&str) -> String, name: &str| {
        let of = || rows(&pings, days).filter(|r| group(&r.version) == name);
        let installs = of().map(|r| r.id.as_str()).collect::<HashSet<_>>().len();
        let mut m = users(of(), |r| r.usage.iter());
        m.retain(|k, _| is_feature(k, automatic));
        (installs, m)
    };
    let (n_new, u_new) = generation(&a, series, &new);
    let (n_old, u_old) = generation(&b, major, &old);
    let u: Map<String, Value> =
        u_new.keys().chain(u_old.keys()).map(|k| (k.clone(), json!([get(&u_new, k), get(&u_old, k)]))).collect();
    put("gen", json!({ "n6": n_new, "n5": n_old, "new": new, "old": old, "u": u }));

    let total = |days: &[String]| launches(rows(&pings, days));
    put("launch", json!([total(&a), total(&b)]));
    // the first trimmed day still has its pings up to the morning
    let quick: Map<String, Value> = days
        .iter()
        .map(String::as_str)
        .chain([THIN[0]])
        .map(|day| {
            let shares = [false, true].map(|newer| {
                let list = pings.get(day).map(Vec::as_slice).unwrap_or(&[]);
                let (n, c) = launches(list.iter().filter(|r| new_counter(&r.version) == newer));
                (n >= 300).then(|| rounded(c as f64 / n as f64 * 100.0, 2))
            });
            (day.to_string(), json!(shares))
        })
        .collect();
    put("quick", Value::Object(quick));
    let mut versions: IndexMap<&str, (u64, u64)> = IndexMap::new();
    for r in rows(&pings, &a).filter(|r| r.has(LAUNCH)) {
        let x = versions.entry(&r.version).or_default();
        x.0 += 1;
        x.1 += u64::from(r.has("crash:dota"));
    }
    let mut lver: Vec<(&str, u64, u64)> =
        versions.into_iter().filter(|(_, x)| x.0 >= 100).map(|(v, x)| (v, x.0, x.1)).collect();
    lver.sort_by_cached_key(|x| vkey(x.0));
    put("lver", json!(lver));

    Ok(Value::Object(d))
}

/// JSON safe inside a `<script>` block.
fn embed(v: &Value) -> String {
    mm_core::js::stringify(v, "").replace("</", "<\\/")
}

pub fn run_prep(paths: &Paths, out: Out) -> Result<(), String> {
    let text = |p: &Path| fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let automatic = automatic_channels(&text(&paths.worker)?)?;
    let data = embed(&build_data(&paths.raw, &automatic)?);
    let findings = if paths.findings.exists() {
        let v: Value =
            serde_json::from_str(&text(&paths.findings)?).map_err(|e| format!("{}: {e}", paths.findings.display()))?;
        embed(&v)
    } else {
        "[]".into()
    };
    // findings first: its mark comes later in the page, so the data cannot be mistaken for it
    let html = text(&paths.tpl)?.replacen("/*FIND*/[]", &findings, 1).replacen("/*DATA*/null", &data, 1);
    if let Some(parent) = paths.html.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(&paths.html, html).map_err(|e| format!("{}: {e}", paths.html.display()))?;
    let kb = mm_core::js::to_fixed(data.encode_utf16().count() as f64 / 1024.0, 0);
    tell!(out, "ok {kb} KB");
    Ok(())
}
