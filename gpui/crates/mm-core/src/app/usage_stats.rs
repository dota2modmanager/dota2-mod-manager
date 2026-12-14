//! What the user has done with mods in this app, for the profile page: which mods were installed,
//! switched on and were on when Dota was started from Play, and how often a preset was applied.
//!
//! It stays on this machine. Nothing here is sent anywhere, and the account is not part of it: the
//! numbers are the computer's, whoever signs in. One small file, `usage-stats.json` in userData,
//! read and written whole under one lock; a file that does not read starts the count again rather
//! than stopping a switch or a launch.
//!
//! A mod is counted by its catalog identity (category and name) and not by its library id, so a mod
//! removed and installed again keeps its numbers. Looks from the game (cosmetic picks) are not mods
//! and are not counted.

use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

const FILE: &str = "usage-stats.json";
const VERSION: u64 = 1;
/// Past this many mods the least recently used ones are dropped: the file stays small.
const MAX_MODS: usize = 2000;
const MAX_TEXT: usize = 200;

static LOCK: Mutex<()> = Mutex::new(());

/// The longest stretch one write may add: a clock that jumped (the computer slept with Dota open)
/// is not hours of play.
const PLAY_CHUNK_MAX_MS: f64 = 10.0 * 60_000.0;
/// A gap between two looks at Dota longer than this was sleep, not play.
const PLAY_GAP_MAX_MS: f64 = 5.0 * 60_000.0;
/// Play time is written once it adds up to this, and when Dota closes.
const PLAY_FLUSH_MS: f64 = 60_000.0;

/// Time in Dota with mods on, between the game watch's turns (owner/owner_watch.rs). Kept in
/// memory and handed out a minute at a time, so a check every few seconds does not write a file
/// every few seconds.
#[derive(Debug, Default)]
pub struct PlayClock {
    at: Option<f64>,
    unsaved: f64,
}

impl PlayClock {
    /// Dota was open at the last look.
    pub fn running(&self) -> bool {
        self.at.is_some()
    }

    /// One look at Dota: whether it is open, and whether mods are on. The answer is play time to
    /// write now, if any has added up.
    pub fn tick(&mut self, open: bool, with_mods: bool, now: f64) -> Option<f64> {
        if let Some(at) = self.at {
            let gap = now - at;
            if with_mods && gap > 0.0 && gap <= PLAY_GAP_MAX_MS {
                self.unsaved += gap;
            }
        }
        self.at = open.then_some(now);
        let due = self.unsaved >= PLAY_FLUSH_MS || (!open && self.unsaved > 0.0);
        due.then(|| std::mem::take(&mut self.unsaved))
    }
}

/// Something the user did that the page counts.
pub enum Event<'a> {
    /// a mod installed from the catalog or imported
    Installed { category: &'a str, name: &'a str },
    /// a mod switched on
    Enabled { category: &'a str, name: &'a str },
    /// Dota started from Play, with these mods on
    Launched { on: Vec<(String, String)> },
    /// a preset applied
    PresetApplied,
    /// this long in Dota with mods on, measured by the game watch (`PlayClock`)
    Played { ms: f64 },
}

fn key(category: &str, name: &str) -> Option<String> {
    let (c, n) = (category.trim(), name.trim());
    (!c.is_empty() && !n.is_empty() && c.len() <= MAX_TEXT && n.len() <= MAX_TEXT && c != "cosmetic")
        .then(|| format!("{c}/{n}"))
}

fn read(file: &Path) -> Map<String, Value> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| match v {
            Value::Object(m) if m.get("version").and_then(Value::as_u64) == Some(VERSION) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn num(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0)
}

fn bump(m: &mut Map<String, Value>, k: &str) {
    let n = num(m, k) + 1.0;
    m.insert(k.into(), json!(n));
}

/// One mod's entry, made when it is first seen.
fn entry<'m>(
    mods: &'m mut Map<String, Value>,
    category: &str,
    name: &str,
    now: f64,
) -> Option<&'m mut Map<String, Value>> {
    let k = key(category, name)?;
    let e =
        mods.entry(k).or_insert_with(|| json!({ "categoryId": category.trim(), "name": name.trim(), "firstAt": now }));
    if !e.is_object() {
        *e = json!({ "categoryId": category.trim(), "name": name.trim(), "firstAt": now });
    }
    let e = e.as_object_mut()?;
    e.insert("lastAt".into(), json!(now));
    Some(e)
}

/// Keep the newest `MAX_MODS` by when they were last touched.
fn trim(mods: &mut Map<String, Value>) {
    if mods.len() <= MAX_MODS {
        return;
    }
    let mut by_age: Vec<(String, f64)> =
        mods.iter().map(|(k, v)| (k.clone(), v.as_object().map_or(0.0, |o| num(o, "lastAt")))).collect();
    by_age.sort_by(|a, b| a.1.total_cmp(&b.1));
    let drop = by_age.len() - MAX_MODS;
    for (k, _) in by_age.into_iter().take(drop) {
        mods.remove(&k);
    }
}

/// Count one event. Never fails the action it counts: a write that does not go through is logged
/// by the caller's diag at most, and the next event tries again.
pub fn record(user_data: &Path, now: f64, event: Event) -> std::io::Result<()> {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let file = user_data.join(FILE);
    let mut all = read(&file);
    all.insert("version".into(), json!(VERSION));
    if num(&all, "since") == 0.0 {
        all.insert("since".into(), json!(now));
    }
    let mut mods = match all.remove("mods") {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    match event {
        Event::Installed { category, name } => {
            if let Some(e) = entry(&mut mods, category, name, now) {
                bump(e, "installs");
            }
            bump(&mut all, "installs");
        }
        Event::Enabled { category, name } => {
            if let Some(e) = entry(&mut mods, category, name, now) {
                bump(e, "enables");
            }
        }
        Event::Launched { on } => {
            for (c, n) in &on {
                if let Some(e) = entry(&mut mods, c, n, now) {
                    bump(e, "launches");
                }
            }
            bump(&mut all, "launches");
            all.insert("lastLaunchAt".into(), json!(now));
        }
        Event::PresetApplied => bump(&mut all, "presetsApplied"),
        Event::Played { ms } => {
            let total = num(&all, "playedMs") + ms.clamp(0.0, PLAY_CHUNK_MAX_MS);
            all.insert("playedMs".into(), json!(total));
        }
    }
    trim(&mut mods);
    all.insert("mods".into(), Value::Object(mods));
    crate::atomic_file::write_file_atomic(&file, Value::Object(all).to_string().as_bytes())
}

/// The mods of a library that are on, as (category, name): what a launch counts.
pub fn enabled_mods(installed: &[Value]) -> Vec<(String, String)> {
    installed
        .iter()
        .filter(|r| r.get("enabled") != Some(&Value::Bool(false)))
        .filter_map(|r| {
            let c = r.get("categoryId").and_then(Value::as_str)?;
            let n = r.get("name").and_then(Value::as_str)?;
            key(c, n).map(|_| (c.to_string(), n.to_string()))
        })
        .collect()
}

/// A mod's weight in the top list: a launch with it on says the most, a switch on less, an
/// install least.
fn score(e: &Map<String, Value>) -> f64 {
    num(e, "launches") * 3.0 + num(e, "enables") * 2.0 + num(e, "installs")
}

/// What the profile page draws: the totals, and every counted mod, most used first.
pub fn snapshot(user_data: &Path) -> Value {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let all = read(&user_data.join(FILE));
    let mut mods: Vec<Value> = all
        .get("mods")
        .and_then(Value::as_object)
        .map(|m| {
            m.values()
                .filter_map(Value::as_object)
                .map(|e| {
                    json!({
                        "categoryId": e.get("categoryId").cloned().unwrap_or(Value::Null),
                        "name": e.get("name").cloned().unwrap_or(Value::Null),
                        "installs": num(e, "installs"),
                        "enables": num(e, "enables"),
                        "launches": num(e, "launches"),
                        "firstAt": num(e, "firstAt"),
                        "lastAt": num(e, "lastAt"),
                        "score": score(e),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    mods.sort_by(|a, b| {
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        s(b, "score").total_cmp(&s(a, "score")).then(s(b, "lastAt").total_cmp(&s(a, "lastAt")))
    });
    json!({
        "since": all.get("since").and_then(Value::as_f64),
        "installs": num(&all, "installs"),
        "launches": num(&all, "launches"),
        "lastLaunchAt": all.get("lastLaunchAt").and_then(Value::as_f64),
        "presetsApplied": num(&all, "presetsApplied"),
        "playedHours": num(&all, "playedMs") / 3_600_000.0,
        "mods": mods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mm-usage-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_launch_counts_every_mod_that_was_on_and_puts_it_first() {
        let d = dir();
        record(&d, 1.0, Event::Installed { category: "heroes", name: "Axe Kratos" }).unwrap();
        record(&d, 2.0, Event::Installed { category: "terrain", name: "Lava" }).unwrap();
        record(&d, 3.0, Event::Enabled { category: "heroes", name: "Axe Kratos" }).unwrap();
        let lib = vec![
            json!({ "categoryId": "terrain", "name": "Lava" }),
            json!({ "categoryId": "heroes", "name": "Axe Kratos", "enabled": false }),
            json!({ "categoryId": "cosmetic", "name": "Some look", "slot": "head", "itemId": 1 }),
        ];
        record(&d, 4.0, Event::Launched { on: enabled_mods(&lib) }).unwrap();
        record(&d, 5.0, Event::Launched { on: enabled_mods(&lib) }).unwrap();
        record(&d, 6.0, Event::PresetApplied).unwrap();
        let s = snapshot(&d);
        assert_eq!(s["installs"], json!(2.0));
        assert_eq!(s["launches"], json!(2.0));
        assert_eq!(s["presetsApplied"], json!(1.0));
        assert_eq!(s["since"], json!(1.0));
        let mods = s["mods"].as_array().unwrap();
        assert_eq!(mods.len(), 2, "a look from the game is not a mod");
        assert_eq!(mods[0]["name"], "Lava");
        assert_eq!(mods[0]["launches"], json!(2.0));
        assert_eq!(mods[1]["enables"], json!(1.0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_does_not_read_starts_again_and_the_list_stays_small() {
        let d = dir();
        std::fs::write(d.join(FILE), "{not json").unwrap();
        assert_eq!(snapshot(&d)["mods"], json!([]));
        record(&d, 7.0, Event::PresetApplied).unwrap();
        assert_eq!(snapshot(&d)["since"], json!(7.0), "counting started again from a clean file");
        let mut mods = Map::new();
        for i in 0..(MAX_MODS + 5) {
            entry(&mut mods, "heroes", &format!("m{i}"), i as f64);
        }
        trim(&mut mods);
        assert_eq!(mods.len(), MAX_MODS);
        assert!(!mods.contains_key("heroes/m0") && mods.contains_key("heroes/m5"), "the oldest went first");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn play_is_counted_while_dota_is_open_with_mods_and_written_a_minute_at_a_time() {
        let mut c = PlayClock::default();
        let s = 1000.0;
        assert_eq!(c.tick(true, true, 0.0), None, "the first look only starts the clock");
        assert_eq!(c.tick(true, true, 30.0 * s), None, "half a minute is kept in memory");
        assert_eq!(c.tick(true, true, 65.0 * s), Some(65.0 * s));
        assert_eq!(c.tick(true, false, 95.0 * s), None, "with every mod off, time is not counted");
        assert_eq!(c.tick(true, true, 1_000.0 * s), None, "a gap of minutes was sleep");
        assert_eq!(c.tick(false, true, 1_010.0 * s), Some(10.0 * s), "closing writes what is left");
        assert_eq!(c.tick(false, true, 2_000.0 * s), None, "closed Dota is not play");
        let d = dir();
        record(&d, 1.0, Event::Played { ms: 90.0 * 60_000.0 }).unwrap();
        record(&d, 2.0, Event::Played { ms: 3.0 * 60_000.0 }).unwrap();
        let h = snapshot(&d)["playedHours"].as_f64().unwrap();
        assert!((h - 13.0 / 60.0).abs() < 1e-9, "one write adds ten minutes at most: {h}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nameless_and_oversized_records_are_not_counted() {
        assert!(key("", "x").is_none());
        assert!(key("heroes", "  ").is_none());
        assert!(key("heroes", &"a".repeat(MAX_TEXT + 1)).is_none());
        assert_eq!(key(" heroes ", " Axe "), Some("heroes/Axe".into()));
    }
}
