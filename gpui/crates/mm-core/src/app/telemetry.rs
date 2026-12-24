//! Anonymous usage statistics: once a day, what version runs where, how many mods, which of the
//! app's functions were used and how often, and which heroes wear items picked in the item builder.
//! It answers what a Discord poll cannot: how many people are on an old version, which screens
//! nobody opens, which catalog mods are actually kept switched on.
//!
//! What it is not. No name, no Discord id (only whether somebody signed in), no Steam id, no
//! hardware, no paths, no names of mods that are not in the catalog (only how many there are),
//! no log. The install is a random id made here, from nothing, and Settings can make a new one.
//! The exact JSON that would go is one click away in Settings ("Show what is sent").
//!
//! When. Only a build CI made (it carries the download counter's token) or a run pointed at a test
//! service with MM_TELEMETRY_URL; never a run in the sandbox's write jail. Settings → Privacy
//! switches it off, and the signed remote config can too (`telemetry`). Off, the counts are dropped
//! and nothing waits to be sent.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Ours, beside the problem reports (tools/ops/report-worker/worker.mjs).
pub const PING_API: &str = "https://report.dota2modmanager.com/ping";
pub const DAY_MS: f64 = 86_400_000.0;
const RETRY_MS: f64 = DAY_MS / 2.0;
/// How long one install number lives before a new one replaces it.
pub const ID_LIFE_MS: f64 = 365.0 * DAY_MS;
/// Counts are kept on disk every this many calls, so a crash loses little.
const SAVE_EVERY: u32 = 25;
/// The service drops anything past these; keeping under them here keeps a ping small.
pub const MAX_USAGE: usize = 300;
pub const MAX_CATALOG: usize = 200;
pub const MAX_HEROES: usize = 150;

#[derive(Serialize, Deserialize, Default, Clone)]
struct Saved {
    id: String,
    /// When this number was made (ms); 0 in a file from before numbers had an age.
    #[serde(default)]
    born: f64,
    #[serde(default)]
    last_sent: f64,
    /// When a ping last failed to go (ms).
    #[serde(default)]
    failed: f64,
    #[serde(default)]
    usage: BTreeMap<String, u64>,
}

pub struct Telemetry {
    file: PathBuf,
    official: bool,
    state: Mutex<(Saved, u32)>,
}

/// A fresh install id: a random (v4) uuid as 32 hex digits, tied to nothing.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Which builds may send: one CI made, or one pointed at a test service; never a jailed run otherwise.
pub fn may_send(app_root: &Path) -> bool {
    // a test points it somewhere on purpose, the sandbox included
    if pointed_elsewhere() {
        return true;
    }
    if !crate::write_jail::roots().is_empty() {
        return false;
    }
    crate::app_files::read(app_root, "build/stats/download-stats.token").is_some()
}

/// MM_TELEMETRY_URL is set: a test run, sending to the address it names.
pub fn pointed_elsewhere() -> bool {
    std::env::var("MM_TELEMETRY_URL").is_ok_and(|u| !u.is_empty())
}

pub fn api() -> String {
    std::env::var("MM_TELEMETRY_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| PING_API.into())
}

impl Telemetry {
    pub fn new(user_data: &Path, official: bool) -> Telemetry {
        let file = user_data.join("telemetry.json");
        let mut saved: Saved =
            std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if !valid_id(&saved.id) {
            saved.id = new_id();
            let _ = std::fs::write(&file, serde_json::to_string(&saved).unwrap_or_default());
        }
        Telemetry { file, official, state: Mutex::new((saved, 0)) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, (Saved, u32)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, s: &Saved) {
        let _ = std::fs::write(&self.file, serde_json::to_string(s).unwrap_or_default());
    }

    pub fn official(&self) -> bool {
        self.official
    }

    pub fn id(&self) -> String {
        self.state().0.id.clone()
    }

    /// One call of a window channel. Only the channel's name is kept, never its arguments.
    pub fn count(&self, channel: &'static str) {
        self.count_key(channel.to_string());
    }

    /// One error of the window, counted under where it was raised (`renderer_error_key`): the
    /// day's numbers then say which error it is, not only that there was one. At most
    /// `MAX_ERROR_KEYS` such keys a day; the rest go to `rerr:more`.
    pub fn count_renderer_error(&self, text: &str) {
        let key = renderer_error_key(text);
        let crowded = {
            let st = self.state();
            !st.0.usage.contains_key(&key)
                && st.0.usage.keys().filter(|k| k.starts_with("rerr:")).count() >= MAX_ERROR_KEYS
        };
        self.count_key(if crowded { "rerr:more".into() } else { key });
    }

    fn count_key(&self, key: String) {
        let mut st = self.state();
        if !st.0.usage.contains_key(&key) && st.0.usage.len() >= MAX_USAGE {
            return;
        }
        *st.0.usage.entry(key).or_insert(0) += 1;
        st.1 += 1;
        if st.1 >= SAVE_EVERY {
            st.1 = 0;
            let s = st.0.clone();
            drop(st);
            self.save(&s);
        }
    }

    /// The counts on disk now, not at the next SAVE_EVERY: the process is about to end (an update
    /// installing itself exits from inside the updater).
    pub fn save_now(&self) {
        let s = self.state().0.clone();
        self.save(&s);
    }

    /// Off: what was counted goes, so switching back on does not send the time it was off.
    pub fn forget_counts(&self) {
        let mut st = self.state();
        st.0.usage.clear();
        let s = st.0.clone();
        drop(st);
        self.save(&s);
    }

    /// A new id, and the counts start again: what was sent before cannot be joined to what comes.
    pub fn new_identity(&self) -> String {
        let mut st = self.state();
        st.0 = Saved { id: new_id(), usage: BTreeMap::new(), ..Saved::default() };
        let s = st.0.clone();
        drop(st);
        self.save(&s);
        s.id
    }

    /// A number lives a year at most, then a new one starts with nothing behind it (the rule
    /// regulators set for audience counting without consent, CNIL's 13 months among them). A number
    /// from before numbers had an age starts its year now.
    pub fn renew_if_old(&self, now: f64) -> bool {
        let mut st = self.state();
        if st.0.born <= 0.0 {
            st.0.born = now;
            let s = st.0.clone();
            drop(st);
            self.save(&s);
            return false;
        }
        if now - st.0.born < ID_LIFE_MS {
            return false;
        }
        st.0 = Saved { id: new_id(), born: now, usage: BTreeMap::new(), ..st.0 };
        let s = st.0.clone();
        drop(st);
        self.save(&s);
        true
    }

    pub fn due(&self, now: f64) -> bool {
        let st = self.state();
        // a time ahead of the clock was written by a clock that was wrong
        let since = |at: f64| if at > now { f64::INFINITY } else { now - at };
        since(st.0.last_sent) >= DAY_MS && since(st.0.failed) >= RETRY_MS
    }

    /// The ping did not go. The next try waits hours: every install asking a service that is down
    /// again each hour is what kept it down (2026-12-22).
    pub fn not_sent(&self, now: f64) {
        let mut st = self.state();
        st.0.failed = now;
        let s = st.0.clone();
        drop(st);
        self.save(&s);
    }

    pub fn usage(&self) -> BTreeMap<String, u64> {
        self.state().0.usage.clone()
    }

    /// The ping went: its counts are subtracted (calls made while it was in flight stay).
    pub fn sent(&self, now: f64, usage: &BTreeMap<String, u64>) {
        let mut st = self.state();
        st.0.last_sent = now;
        for (k, n) in usage {
            if let Some(v) = st.0.usage.get_mut(k) {
                *v = v.saturating_sub(*n);
            }
        }
        st.0.usage.retain(|_, v| *v > 0);
        let s = st.0.clone();
        drop(st);
        self.save(&s);
    }
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What the app knows about itself, gathered by the owner (owner/owner_telemetry.rs).
pub struct Facts {
    pub version: String,
    pub os: String,
    pub lang: String,
    pub portable: bool,
    pub beta: bool,
    pub discord: bool,
    pub records: Vec<Value>,
    pub mods_data: Option<Value>,
}

/// The hero ids an item builder pick is for: its slot is `item:<hero>+<hero>:<slot>`.
pub fn heroes_of_slot(slot: &str) -> Vec<String> {
    let mut parts = slot.splitn(3, ':');
    match (parts.next(), parts.next()) {
        (Some("item"), Some(heroes)) => heroes
            .split('+')
            .map(|h| h.trim_start_matches("npc_dota_hero_").to_string())
            .filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
            .collect(),
        _ => vec![],
    }
}

/// The names of the user's own mods (no catalog key): what a crash report's log must not carry.
pub fn own_names(f: &Facts) -> Vec<String> {
    f.records
        .iter()
        .filter(|r| r.get("categoryId").and_then(Value::as_str) != Some("cosmetic"))
        .filter_map(|r| {
            let name = r.get("name").and_then(Value::as_str)?;
            let cat = r.get("categoryId").and_then(Value::as_str).unwrap_or("");
            let keys = crate::download_stats::stat_keys_for(f.mods_data.as_ref(), cat, name, r.get("styleLabel"));
            (keys.is_empty() && name.trim().chars().count() >= 3).then(|| name.to_string())
        })
        .collect()
}

/// The ping: the facts reduced to counts and public catalog keys.
pub fn payload(id: &str, f: &Facts, usage: &BTreeMap<String, u64>) -> Value {
    let enabled: Vec<&Value> = f.records.iter().filter(|r| r.get("enabled") != Some(&Value::Bool(false))).collect();
    let mut catalog: Vec<String> = Vec::new();
    let mut own = 0usize;
    let mut heroes: BTreeMap<String, u64> = BTreeMap::new();
    for r in &enabled {
        let cat = r.get("categoryId").and_then(Value::as_str).unwrap_or("");
        if cat == "cosmetic" {
            let slot = r.get("slot").and_then(Value::as_str).unwrap_or("");
            for h in heroes_of_slot(slot) {
                if heroes.contains_key(&h) || heroes.len() < MAX_HEROES {
                    *heroes.entry(h).or_insert(0) += 1;
                }
            }
            continue;
        }
        let name = r.get("name").and_then(Value::as_str).unwrap_or("");
        let keys = crate::download_stats::stat_keys_for(f.mods_data.as_ref(), cat, name, r.get("styleLabel"));
        match keys.into_iter().next() {
            Some(k) if catalog.len() < MAX_CATALOG => catalog.push(k),
            Some(_) => {}
            None => own += 1,
        }
    }
    catalog.sort();
    catalog.dedup();
    let usage: BTreeMap<&String, &u64> = usage.iter().take(MAX_USAGE).collect();
    json!({
        "id": id,
        "version": f.version,
        "os": f.os,
        "lang": f.lang,
        "build": if f.portable { "portable" } else { "installer" },
        "beta": f.beta,
        "discord": f.discord,
        "mods": enabled.len(),
        "own": own,
        "catalog": catalog,
        "heroes": heroes,
        "usage": usage,
    })
}

/// Distinct window errors kept in a day's usage.
const MAX_ERROR_KEYS: usize = 20;

/// Where a window error was raised, as a usage key the report worker takes
/// (`[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}`): the bundle file's name and line, from
/// "... @ http://tauri.localhost/assets/GLTFLoader-Dd9_szmU.js:4073:5711" -> `rerr:GLTFLoaderDd9szmU4073`.
/// Only the app's own file and line leave the machine, never the message, which can carry a path
/// or a mod's name. Without a location, the error's kind (`rerr:TypeError`), or `rerr:other`.
pub fn renderer_error_key(text: &str) -> String {
    let alnum = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let at = text.rfind("/assets/").map(|i| &text[i + "/assets/".len()..]);
    if let Some(rest) = at {
        let file = rest.split(".js").next().unwrap_or("");
        let line = rest.split(".js:").nth(1).map(|l| l.chars().take_while(char::is_ascii_digit).collect::<String>());
        let key: String = format!("{}{}", alnum(file), line.unwrap_or_default()).chars().take(40).collect();
        if !key.is_empty() {
            return format!("rerr:{key}");
        }
    }
    if text.starts_with("scroll stuck") {
        return "rerr:scrollStuck".into();
    }
    for kind in [
        "TypeError",
        "ReferenceError",
        "RangeError",
        "SyntaxError",
        "SecurityError",
        "AbortError",
        "NotAllowedError",
        "QuotaExceededError",
    ] {
        if text.contains(kind) {
            return format!("rerr:{kind}");
        }
    }
    "rerr:other".into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_error_is_counted_by_its_place_and_never_by_its_words() {
        use super::renderer_error_key as k;
        let key = k("window.onerror: Uncaught TypeError: Cannot read properties of undefined (reading 'length') @ http://tauri.localhost/assets/GLTFLoader-Dd9_szmU.js:4073:5711");
        assert_eq!(key, "rerr:GLTFLoaderDd9szmU4073");
        assert_eq!(k("unhandledrejection: TypeError: C:\\Users\\misha\\mods failed"), "rerr:TypeError");
        assert_eq!(k("scroll stuck (#330): {\"pane\":\"ul\"}"), "rerr:scrollStuck");
        assert_eq!(k("something odd"), "rerr:other");
        let re = regex::Regex::new(r"^[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}$").unwrap();
        let long = format!("x @ http://tauri.localhost/assets/{}-abc.js:99:1", "A".repeat(80));
        for key in [key, k(&long), k("@ /assets/.js:"), k("TypeError")] {
            assert!(re.is_match(&key), "the worker would refuse {key}");
        }
    }

    use super::*;

    #[test]
    fn an_install_number_lives_a_year_then_a_new_one_starts_clean() {
        let d = std::env::temp_dir().join(format!("mm-tel-age-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let t = Telemetry::new(&d, true);
        let first = t.id();
        assert!(!t.renew_if_old(1_000.0), "an old file's number starts its year now");
        t.count("mods:list");
        assert!(!t.renew_if_old(1_000.0 + ID_LIFE_MS - 1.0));
        assert_eq!(t.id(), first);
        assert!(t.renew_if_old(1_000.0 + ID_LIFE_MS));
        assert_ne!(t.id(), first);
        assert!(t.usage().is_empty(), "nothing carries over to the new number");
        assert_eq!(Telemetry::new(&d, true).id(), t.id(), "and it is saved");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn facts(records: Vec<Value>) -> Facts {
        Facts {
            version: "4.9.0".into(),
            os: "win32 x64".into(),
            lang: "ru".into(),
            portable: false,
            beta: false,
            discord: true,
            records,
            mods_data: Some(json!({ "heroes": [{ "name": "Spectre Arcana" }] })),
        }
    }

    #[test]
    fn a_ping_names_catalog_mods_by_their_public_key_and_counts_the_users_own() {
        let recs = vec![
            json!({ "categoryId": "heroes", "name": "Spectre Arcana" }),
            json!({ "categoryId": "heroes", "name": "my secret mod C:\\Users\\Misha" }),
            json!({ "categoryId": "heroes", "name": "switched off", "enabled": false }),
            json!({ "categoryId": "cosmetic", "name": "x", "slot": "item:npc_dota_hero_axe:head" }),
            json!({ "categoryId": "cosmetic", "name": "y", "slot": "item:axe+lina:weapon" }),
        ];
        let p = payload(&new_id(), &facts(recs), &BTreeMap::from([("mods:list".to_string(), 3)]));
        assert_eq!(p["catalog"], json!(["heroes/Spectre Arcana"]));
        assert_eq!(p["own"], 1);
        assert_eq!(p["mods"], 4);
        assert_eq!(p["heroes"], json!({ "axe": 2, "lina": 1 }));
        assert_eq!(p["usage"], json!({ "mods:list": 3 }));
        assert_eq!(p["discord"], true);
        // nothing the user named and nothing of their machine
        let text = p.to_string();
        assert!(!text.contains("secret") && !text.contains("Misha"));
    }

    #[test]
    fn the_ping_has_exactly_these_fields() {
        let p = payload("0123456789abcdef0123456789abcdef", &facts(vec![]), &BTreeMap::new());
        let mut keys: Vec<_> = p.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["beta", "build", "catalog", "discord", "heroes", "id", "lang", "mods", "os", "own", "usage", "version"]
        );
    }

    #[test]
    fn a_slot_gives_its_heroes_and_anything_else_gives_none() {
        assert_eq!(heroes_of_slot("item:npc_dota_hero_axe+npc_dota_hero_lina:head"), ["axe", "lina"]);
        assert!(heroes_of_slot("weapon").is_empty());
        assert!(heroes_of_slot("item:Bad Name:head").is_empty());
    }

    #[test]
    fn ids_are_random_hex_and_a_new_identity_drops_the_counts() {
        let dir = std::env::temp_dir().join(format!("mm-telemetry-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = Telemetry::new(&dir, true);
        let first = t.id();
        assert!(valid_id(&first));
        assert_ne!(first, new_id());
        t.count("mods:list");
        t.count("mods:list");
        assert_eq!(t.usage()["mods:list"], 2);
        // it outlives a restart
        t.sent(0.0, &BTreeMap::new());
        assert_eq!(Telemetry::new(&dir, true).id(), first);
        let second = t.new_identity();
        assert_ne!(first, second);
        assert!(t.usage().is_empty());
        assert!(t.due(DAY_MS));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sent_ping_takes_away_only_what_it_carried() {
        let dir = std::env::temp_dir().join(format!("mm-telemetry-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = Telemetry::new(&dir, true);
        t.count("a:b");
        let carried = t.usage();
        t.count("a:b");
        t.count("c:d");
        t.sent(1000.0, &carried);
        assert_eq!(t.usage(), BTreeMap::from([("a:b".to_string(), 1), ("c:d".to_string(), 1)]));
        assert!(!t.due(1000.0 + DAY_MS - 1.0));
        // one that did not go is not tried again the same hour, nor by the next start
        let later = 1000.0 + DAY_MS;
        assert!(t.due(later));
        t.not_sent(later);
        assert!(!Telemetry::new(&dir, true).due(later + 3_600_000.0));
        assert!(t.due(later + RETRY_MS));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
