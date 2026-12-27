//! The one thing the app can be told after it has shipped: a small signed file on main that can switch a feature off with a
//! reason, put a dated notice in front of people, name the beta's testers, add hosts to the
//! mirror chain, mark catalog mods that misbehave and name the catalog's account service.
//!
//! Everything is default-safe: no file, no network, malformed JSON, a field of the wrong type, a
//! bad signature all leave the app exactly as it is with everything on and nothing to say. A
//! remote switch that fails open is a feature; one that fails closed is an outage.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::js::{slice_utf16, trim};
use crate::net_fetch::{FetchOptions, Net};

/// The time in milliseconds, handed in so a test can set the day.
pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

pub const CONFIG_URL: &str = "https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/main/config/app.json";
/// Ours, not the catalog author's: `mm-ci sign-catalog` signs the config and the ready presets.
pub const CONFIG_PUBLIC_KEY: &str = "MCowBQYDK2VwAyEA8M9IOVLfxK6V1n2fHAHlE9zzCsXFoUAJki8RdqLPBdA=";

/// What the app is willing to be told to switch off; any other name is ignored. A single channel
/// is named `channel:<name>` (owner/switches.rs says which channels can be).
pub const SWITCHABLE: &[&str] = crate::owner::switches::FEATURES;
/// The names 6.10.0 and older read: they ignore every other name and `minSupported`.
pub const SWITCHABLE_6_10: [&str; 5] = ["install", "cosmetics", "voice", "report", "telemetry"];
/// How old the last fetched copy may be for `minSupported` to hold: a copy that cannot reach the
/// config must not be locked by an old one.
pub const FRESH_FOR_MS: f64 = 7. * 86_400_000.;
const MAX_SWITCHES: usize = 200;
/// The first version that reads `blocks`.
pub const BLOCKS_SINCE: &str = "2.6.13";
const MAX_NOTICES: usize = 20;
pub const MAX_TESTERS: usize = 100;
pub const MAX_MIRRORS: usize = 4;
const RAW_MIRROR_HOST: &str = "raw.githubusercontent.com";
const MAX_TEXT: usize = 500;
const MAX_ISSUES: usize = 100;

/// An object, or an array read as one (JavaScript's `typeof` says object for both, and an
/// array has none of the keys asked for here).
fn obj(v: &Value) -> Option<Map<String, Value>> {
    match v {
        Value::Object(o) => Some(o.clone()),
        Value::Array(_) => Some(Map::new()),
        _ => None,
    }
}

fn str_of(v: Option<&Value>, max: usize) -> String {
    match v {
        Some(Value::String(s)) => slice_utf16(s, max),
        _ => String::new(),
    }
}

fn opt(s: String) -> Value {
    if s.is_empty() {
        Value::Null
    } else {
        Value::String(s)
    }
}

/// `parseInt(n, 10) || 0`: leading space, a sign, the digits that start it.
fn parse_int(s: &str) -> f64 {
    let t = trim(s);
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let n: f64 = digits.parse().unwrap_or(0.0);
    if neg {
        -n
    } else {
        n
    }
}

fn parts(v: &str) -> Vec<f64> {
    v.split('.').map(parse_int).collect()
}

/// Two versions compared part by part as numbers, so 10.0.0 comes after 2.0.0.
pub fn cmp_version(a: &str, b: &str) -> i32 {
    let (x, y) = (parts(a), parts(b));
    for i in 0..3 {
        let (p, q) = (x.get(i).copied().unwrap_or(0.0), y.get(i).copied().unwrap_or(0.0));
        if p != q {
            return if p < q { -1 } else { 1 };
        }
    }
    0
}

fn field<'a>(e: &'a Value, k: &str) -> Option<&'a str> {
    e.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Does an entry with optional version bounds and a last day hold for this build today?
pub fn applies(entry: &Value, version: &str, today: &str) -> bool {
    field(entry, "minVersion").is_none_or(|m| cmp_version(version, m) >= 0)
        && field(entry, "maxVersion").is_none_or(|m| cmp_version(version, m) <= 0)
        && field(entry, "until").is_none_or(|u| today <= u)
}

/// A feature name or `channel:<name>` this build can switch off.
pub fn switch_name_ok(name: &str) -> bool {
    SWITCHABLE.contains(&name) || name.strip_prefix("channel:").is_some_and(crate::owner::switches::switchable_channel)
}

/// `1.2.3`, the only shape `minSupported` takes.
pub fn is_version(s: &str) -> bool {
    static V: OnceLock<Regex> = OnceLock::new();
    V.get_or_init(|| Regex::new(r"^[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}$").unwrap()).is_match(s)
}

/// The lowest version the config still supports, or null: `{ version, until, ru, en }`.
fn min_supported_of(v: Option<&Value>) -> Value {
    let Some(m) = v.and_then(obj) else { return Value::Null };
    let version = str_of(m.get("version"), 20);
    if !is_version(&version) {
        return Value::Null;
    }
    json!({
        "version": version,
        "until": valid_day(m.get("until")),
        "ru": str_of(m.get("ru"), MAX_TEXT),
        "en": str_of(m.get("en"), MAX_TEXT),
    })
}

/// Whether `minSupported` locks this copy now. It must not when the copy cannot have heard of a
/// fix: no network copy of the config in the last week, no newer release the update check knows
/// for this system, or a minimum above the newest release. A damaged or unsigned file never gets
/// this far (normalize leaves no `minSupported`, refresh keeps only signed copies).
pub fn lock_holds(
    min: &Value,
    app_version: &str,
    today: &str,
    now: f64,
    fetched_at: Option<f64>,
    newest: Option<&str>,
) -> bool {
    let Some(version) = min.get("version").and_then(Value::as_str).filter(|v| is_version(v)) else { return false };
    let fresh = fetched_at.is_some_and(|at| at <= now + 86_400_000. && now - at <= FRESH_FOR_MS);
    let Some(newest) = newest.filter(|n| !n.is_empty()) else { return false };
    cmp_version(app_version, version) < 0
        && field(min, "until").is_none_or(|u| today <= u)
        && fresh
        && cmp_version(newest, app_version) > 0
        && cmp_version(version, newest) <= 0
}

/// A real `YYYY-MM-DD`, as Date.parse takes it (any day up to 31 in any month), or null.
fn valid_day(v: Option<&Value>) -> Value {
    static DAY: OnceLock<Regex> = OnceLock::new();
    let re = DAY.get_or_init(|| Regex::new(r"^[0-9]{4}-([0-9]{2})-([0-9]{2})$").unwrap());
    let Some(s) = v.and_then(Value::as_str) else { return Value::Null };
    match re.captures(s) {
        Some(c)
            if (1..=12).contains(&c[1].parse::<u32>().unwrap_or(0))
                && (1..=31).contains(&c[2].parse::<u32>().unwrap_or(0)) =>
        {
            json!(s)
        }
        _ => Value::Null,
    }
}

/// The fetched JSON cut down to what this build can act on: anything malformed, too long or
/// aimed at a feature that cannot be switched is dropped rather than trusted.
pub fn normalize(raw: &Value) -> Value {
    normalize_with(raw, &switch_name_ok, true)
}

/// `normalize` with the names a build reads and whether it reads `minSupported`: 6.10.0 read the
/// five of `SWITCHABLE_6_10` and no `minSupported`, which is how a test checks that old copies go on
/// reading a file written for new ones.
pub fn normalize_with(raw: &Value, switch_ok: &dyn Fn(&str) -> bool, reads_min: bool) -> Value {
    let mut features = Map::new();
    let (mut notices, mut blocks, mut mirrors, mut issues) = (vec![], vec![], vec![], vec![]);
    let mut beta = Value::Null;
    let Some(raw) = obj(raw) else {
        let mut empty = json!({ "features": {}, "notices": [], "blocks": [], "beta": null, "mirrors": [], "issues": [], "cloud": null });
        if reads_min {
            empty["minSupported"] = Value::Null;
        }
        return empty;
    };
    let list = |k: &str, max: usize| -> Vec<Value> {
        raw.get(k).and_then(Value::as_array).map(|a| a.iter().take(max).cloned().collect()).unwrap_or_default()
    };

    let fs = raw.get("features").and_then(obj).unwrap_or_default();
    for (name, f) in fs.iter().filter(|(n, _)| switch_ok(n)).take(MAX_SWITCHES) {
        let Some(f) = obj(f) else { continue };
        if f.get("off") != Some(&Value::Bool(true)) {
            continue;
        }
        features.insert(
            name.clone(),
            json!({ "off": true, "ru": str_of(f.get("ru"), MAX_TEXT), "en": str_of(f.get("en"), MAX_TEXT) }),
        );
    }

    static HTTPS: OnceLock<Regex> = OnceLock::new();
    let https = HTTPS.get_or_init(|| Regex::new(r"(?i-u)^https://").unwrap());
    for n in list("notices", MAX_NOTICES) {
        let Some(n) = obj(&n) else { continue };
        let id = str_of(n.get("id"), 80);
        if id.is_empty() {
            continue;
        }
        let url = str_of(n.get("url"), 300);
        notices.push(json!({
            "id": id,
            "date": str_of(n.get("date"), 20),
            "level": if n.get("level").and_then(Value::as_str) == Some("warn") { "warn" } else { "info" },
            "ru": str_of(n.get("ru"), MAX_TEXT),
            "en": str_of(n.get("en"), MAX_TEXT),
            "url": if https.is_match(&url) { json!(url) } else { Value::Null },
            "minVersion": opt(str_of(n.get("minVersion"), 20)),
            "maxVersion": opt(str_of(n.get("maxVersion"), 20)),
            "until": valid_day(n.get("until")),
        }));
    }

    for b in list("blocks", MAX_NOTICES) {
        let Some(b) = obj(&b) else { continue };
        let id = str_of(b.get("id"), 80);
        let until = valid_day(b.get("until"));
        let feature = b.get("feature").and_then(Value::as_str).filter(|f| switch_ok(f));
        let Some(feature) = feature.filter(|_| !id.is_empty() && !until.is_null()) else { continue };
        blocks.push(json!({
            "id": id,
            "feature": feature,
            "ru": str_of(b.get("ru"), MAX_TEXT),
            "en": str_of(b.get("en"), MAX_TEXT),
            "minVersion": opt(str_of(b.get("minVersion"), 20)),
            "maxVersion": opt(str_of(b.get("maxVersion"), 20)),
            "until": until,
        }));
    }

    if let Some(b) = raw.get("beta").and_then(obj) {
        static HASH: OnceLock<Regex> = OnceLock::new();
        let hash = HASH.get_or_init(|| Regex::new(r"(?i-u)^[0-9a-f]{64}$").unwrap());
        let ids: Vec<String> = b
            .get("ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|id| hash.is_match(trim(id)))
                    .take(MAX_TESTERS)
                    .map(|id| trim(id).to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        if !ids.is_empty() {
            beta = json!({ "salt": str_of(b.get("salt"), 80), "ids": ids });
        }
    }

    for m in list("mirrors", MAX_MIRRORS) {
        let Some(m) = obj(&m) else { continue };
        let base = str_of(m.get("base"), 300);
        let Ok(u) = url::Url::parse(&base) else { continue };
        if u.scheme() != "https"
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some_and(|q| !q.is_empty())
            || u.fragment().is_some_and(|f| !f.is_empty())
            || !u.path().ends_with('/')
        {
            continue;
        }
        let host = crate::net_mirrors::host_of(&base);
        if host == RAW_MIRROR_HOST {
            continue;
        }
        let id = Some(str_of(m.get("id"), 40)).filter(|i| !i.is_empty()).unwrap_or_else(|| host.clone());
        if mirrors.iter().any(|x: &Value| x["id"] == json!(id) || x["base"] == json!(base)) {
            continue;
        }
        mirrors.push(json!({ "id": id, "base": base, "host": host }));
    }

    for i in list("issues", MAX_ISSUES) {
        let Some(i) = obj(&i) else { continue };
        let (cat, m, ru, en) = (
            str_of(i.get("cat"), 40),
            str_of(i.get("mod"), 120),
            str_of(i.get("ru"), MAX_TEXT),
            str_of(i.get("en"), MAX_TEXT),
        );
        if cat.is_empty() || m.is_empty() || (ru.is_empty() && en.is_empty()) {
            continue;
        }
        let mut issue = json!({ "cat": cat, "mod": m, "ru": ru, "en": en, "until": valid_day(i.get("until")) });
        if i.get("revoked") == Some(&Value::Bool(true)) {
            issue["revoked"] = json!(true);
        }
        issues.push(issue);
    }

    let mut out = json!({ "features": features, "notices": notices, "blocks": blocks, "beta": beta, "mirrors": mirrors, "issues": issues, "cloud": cloud_of(raw.get("cloud")) });
    if reads_min {
        out["minSupported"] = min_supported_of(raw.get("minSupported"));
    }
    out
}

/// The catalog's account service (catalog/social.rs): an https origin and nothing else, or null.
/// Until the config names one, sign-in goes straight to Discord and there are no likes.
fn cloud_of(v: Option<&Value>) -> Value {
    let base = str_of(v.and_then(obj).as_ref().and_then(|c| c.get("api")), 200);
    let Ok(u) = url::Url::parse(&base) else { return Value::Null };
    let bare = u.scheme() == "https"
        && u.host_str().is_some()
        && u.username().is_empty()
        && u.password().is_none()
        && u.path() == "/"
        && u.query().is_none()
        && u.fragment().is_none();
    if !bare {
        return Value::Null;
    }
    json!({ "api": u.origin().ascii_serialization() })
}

/// `YYYY-MM-DD` of a time in milliseconds, in UTC.
pub fn day_of(ms: f64) -> String {
    jiff::Timestamp::from_millisecond(ms as i64).map(|d| d.strftime("%Y-%m-%d").to_string()).unwrap_or_default()
}

fn say(e: &Value, lang: &str) -> String {
    let (ru, en) =
        (e.get("ru").and_then(Value::as_str).unwrap_or(""), e.get("en").and_then(Value::as_str).unwrap_or(""));
    let first = if lang == "ru" { ru } else { en };
    [first, en, ru].into_iter().find(|s| !s.is_empty()).unwrap_or("").to_string()
}

/// The signed config: the last good copy kept between starts, and what it says to this build.
pub struct RemoteConfig {
    file: PathBuf,
    public_key: String,
    app_version: String,
    now: Clock,
    cache: Mutex<Option<Value>>,
}

impl RemoteConfig {
    pub fn new(user_data: &Path, app_version: &str, public_key: Option<&str>, now: Clock) -> RemoteConfig {
        RemoteConfig {
            file: user_data.join("remote-config.json"),
            public_key: public_key.unwrap_or(CONFIG_PUBLIC_KEY).to_string(),
            app_version: app_version.to_string(),
            now,
            cache: Mutex::new(None),
        }
    }

    fn read(&self) -> Value {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if c.is_none() {
            let raw = std::fs::read_to_string(&self.file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let raw = raw.unwrap_or(Value::Null);
            let mut parsed = normalize(&raw);
            // when the network copy was had; older copies drop it and write theirs without it
            if let Some(at) = raw.get("fetchedAt").and_then(Value::as_f64).filter(|at| at.is_finite()) {
                parsed["fetchedAt"] = json!(at);
            }
            *c = Some(parsed);
        }
        c.clone().unwrap_or(Value::Null)
    }

    /// Fetch, check and keep; never fails, being offline is the normal case.
    pub fn refresh(&self, net: &Net, log: &mut dyn FnMut(&str)) -> Value {
        let r = (|| -> Result<Value, String> {
            let text = net.fetch_text(CONFIG_URL, FetchOptions::default()).map_err(|e| e.message)?;
            let sig = net.fetch_text(&format!("{CONFIG_URL}.sig"), FetchOptions::default()).map_err(|e| e.message)?;
            if !crate::catalog_signature::verify(text.as_bytes(), &sig, &self.public_key) {
                return Err("signature does not match".into());
            }
            let raw: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let mut parsed = normalize(&raw);
            parsed["fetchedAt"] = json!((self.now)());
            std::fs::write(&self.file, crate::js::stringify(&parsed, "  ")).map_err(|e| e.to_string())?;
            Ok(parsed)
        })();
        match r {
            Ok(parsed) => {
                let off = parsed["features"].as_object().map_or(0, Map::len);
                let n = parsed["notices"].as_array().map_or(0, Vec::len);
                log(&format!("remote config: {off} switch(es) off, {n} notice(s)"));
                *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed.clone());
                parsed
            }
            Err(e) => {
                log(&format!("remote config not fetched: {e}"));
                self.read()
            }
        }
    }

    fn today(&self) -> String {
        day_of((self.now)())
    }

    /// Is this feature off right now, and what should the user be told?
    pub fn feature(&self, name: &str, lang: &str) -> (bool, String) {
        let cfg = self.read();
        if let Some(off) = cfg["features"].get(name) {
            return (true, say(off, lang));
        }
        let today = self.today();
        match cfg["blocks"]
            .as_array()
            .and_then(|b| b.iter().find(|b| b["feature"] == json!(name) && applies(b, &self.app_version, &today)))
        {
            Some(b) => (true, say(b, lang)),
            None => (false, String::new()),
        }
    }

    /// The note when this feature, or this one channel (`channel:<name>`), is off; None when on.
    pub fn off(&self, feature: &str, channel: Option<&str>, lang: &str) -> Option<String> {
        let (off, note) = self.feature(feature, lang);
        if off {
            return Some(note);
        }
        let (off, note) = self.feature(&format!("channel:{}", channel?), lang);
        off.then_some(note)
    }

    /// Every feature and channel off for this build today, with its note (empty: no note given).
    pub fn off_list(&self, lang: &str) -> Map<String, Value> {
        let cfg = self.read();
        let mut names: Vec<String> = SWITCHABLE.iter().map(|s| s.to_string()).collect();
        names.extend(cfg["features"].as_object().into_iter().flat_map(|m| m.keys().cloned()));
        names.extend(cfg["blocks"].as_array().into_iter().flatten().filter_map(|b| b["feature"].as_str().map(String::from)));
        let mut out = Map::new();
        for n in names {
            if out.contains_key(&n) {
                continue;
            }
            let (off, note) = self.feature(&n, lang);
            if off {
                out.insert(n, json!(note));
            }
        }
        out
    }

    /// `minSupported` when it locks this copy now (see [`lock_holds`]): `{ version, text }`.
    /// `newest` is the newest release the update check found for this system.
    pub fn required(&self, newest: Option<&str>, lang: &str) -> Option<Value> {
        let cfg = self.read();
        let min = &cfg["minSupported"];
        let now = (self.now)();
        let fetched = cfg["fetchedAt"].as_f64();
        if !lock_holds(min, &self.app_version, &day_of(now), now, fetched, newest) {
            return None;
        }
        Some(json!({ "version": min["version"], "newest": newest, "text": say(min, lang) }))
    }

    /// Notices meant for this build, newest first, the text in one language.
    pub fn notices(&self, lang: &str) -> Vec<Value> {
        let today = self.today();
        let mut out: Vec<Value> = self.read()["notices"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|n| applies(n, &self.app_version, &today))
            .map(|n| json!({ "id": n["id"], "date": n["date"], "level": n["level"], "url": n["url"], "text": say(&n, lang) }))
            .filter(|n| n["text"] != json!(""))
            .collect();
        out.sort_by(|a, b| crate::js::locale_compare(&crate::js::string(&b["date"]), &crate::js::string(&a["date"])));
        out
    }

    pub fn beta(&self) -> Value {
        self.read()["beta"].clone()
    }

    pub fn mirrors(&self) -> Value {
        self.read()["mirrors"].clone()
    }

    /// The account service's origin, when the config names one.
    pub fn cloud_api(&self) -> Option<String> {
        self.read()["cloud"]["api"].as_str().map(String::from)
    }

    /// Catalog mods marked as misbehaving, still in date, the text in one language.
    pub fn issues(&self, lang: &str) -> Vec<Value> {
        let today = self.today();
        self.read()["issues"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i["until"].as_str().is_none_or(|u| u >= today.as_str()))
            .map(|i| {
                let mut o = json!({ "cat": i["cat"], "mod": i["mod"], "text": say(&i, lang) });
                if i.get("revoked").is_some() {
                    o["revoked"] = json!(true);
                }
                o
            })
            .collect()
    }
}

#[cfg(test)]
mod cloud_tests {
    use super::*;

    #[test]
    fn the_account_service_is_an_https_origin_or_nothing() {
        let cloud = |v: Value| normalize(&json!({ "cloud": v }))["cloud"].clone();
        assert_eq!(
            cloud(json!({ "api": "https://d2pfx-api.example.workers.dev" })),
            json!({ "api": "https://d2pfx-api.example.workers.dev" })
        );
        assert_eq!(
            cloud(json!({ "api": "https://d2pfx-api.example.workers.dev/" }))["api"],
            "https://d2pfx-api.example.workers.dev"
        );
        for bad in [
            json!({ "api": "http://d2pfx-api.example.workers.dev" }),
            json!({ "api": "https://x.dev/api" }),
            json!({ "api": "https://x.dev/?a=1" }),
            json!({ "api": "https://user@x.dev" }),
            json!({ "api": 5 }),
            json!("https://x.dev"),
            Value::Null,
        ] {
            assert_eq!(cloud(bad.clone()), Value::Null, "{bad}");
        }
        assert_eq!(normalize(&json!([]))["cloud"], Value::Null);
    }
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    use crate::net_mirrors::{Map as Route, Mirror};
    use std::io::{Read, Write};

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-config-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 16 September 2026, noon.
    const DAY: f64 = 1_789_560_000_000.;

    fn copy_of(dir: &Path, version: &str, now: f64) -> RemoteConfig {
        RemoteConfig::new(dir, version, None, Box::new(move || now))
    }

    #[test]
    fn a_block_holds_for_the_broken_versions_through_its_last_day_and_nowhere_else() {
        let dir = temp();
        let config = json!({
            "features": { "voice": { "off": true, "en": "Voices are paused.", "ru": "Озвучка на паузе." } },
            "blocks": [
                { "id": "b", "feature": "install", "minVersion": "2.7.0", "maxVersion": "2.7.1", "until": "2026-09-30", "en": "Update.", "ru": "Обнови." },
                { "id": "typo", "feature": "cosmetics", "until": "soon", "en": "x" },
            ],
            "notices": [
                { "id": "old", "date": "2026-09-01", "en": "first", "until": "2026-09-16" },
                { "id": "new", "date": "2026-09-10", "en": "second", "url": "http://plain.example" },
                { "id": "aimed", "date": "2026-09-11", "en": "third", "maxVersion": "2.7.0" },
            ],
        });
        std::fs::write(dir.join("remote-config.json"), config.to_string()).unwrap();
        for (version, off) in [("2.6.13", false), ("2.7.0", true), ("2.7.1", true), ("2.7.2", false), ("2.10.0", false)] {
            assert_eq!(copy_of(&dir, version, DAY).feature("install", "en").0, off, "{version}");
        }
        let days = |n: f64| DAY + n * 86_400_000.;
        assert_eq!(copy_of(&dir, "2.7.0", DAY).feature("install", "ru"), (true, "Обнови.".into()));
        assert!(copy_of(&dir, "2.7.0", days(14.)).feature("install", "en").0, "the last day still counts");
        assert!(!copy_of(&dir, "2.7.0", days(15.)).feature("install", "en").0);
        assert!(!copy_of(&dir, "2.7.0", DAY).feature("cosmetics", "en").0, "a block with a damaged day is dropped");
        assert!(copy_of(&dir, "9.0.0", days(999.)).feature("voice", "en").0, "a plain switch is for every version");

        let ids = |version: &str, now: f64| -> Vec<Value> {
            copy_of(&dir, version, now).notices("en").iter().map(|n| n["id"].clone()).collect()
        };
        assert_eq!(ids("2.7.1", DAY), [json!("new"), json!("old")], "newest first");
        assert_eq!(ids("2.7.0", days(1.)), [json!("aimed"), json!("new")]);
        assert_eq!(copy_of(&dir, "2.7.1", DAY).notices("en")[0]["url"], Value::Null, "a link must be https");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_switches_nothing_off() {
        let dir = temp();
        for text in ["", "{ torn", "[1]", "null", "{\"features\":{\"selfDestruct\":{\"off\":true}},\"blocks\":7}"] {
            std::fs::write(dir.join("remote-config.json"), text).unwrap();
            let c = copy_of(&dir, "5.1.0", DAY);
            for name in SWITCHABLE.iter().chain(&["selfDestruct"]) {
                assert!(!c.feature(name, "en").0, "{text:?} {name}");
            }
            assert!(c.notices("en").is_empty());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The config comes through public proxies: one that rewrites it is not believed, and the last
    /// good copy stays in force.
    #[test]
    fn a_config_the_pinned_key_did_not_sign_is_thrown_away() {
        use base64::Engine;
        use ed25519_dalek::{Signer, SigningKey};
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let signer = SigningKey::from_bytes(&[7; 32]);
        let mut der = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
        der.extend_from_slice(signer.verifying_key().as_bytes());
        let good = json!({ "features": { "voice": { "off": true, "en": "x" } } }).to_string();
        let forged = json!({ "features": { "install": { "off": true, "en": "x" } } }).to_string();
        let sig = b64(&signer.sign(good.as_bytes()).to_bytes());

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            // each refresh asks for the config and then for its signature
            for (body, sig) in [(&good, &sig), (&forged, &sig)] {
                for reply in [body, sig] {
                    let (mut sock, _) = listener.accept().unwrap();
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf).unwrap();
                    write!(sock, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
                }
            }
        });
        let net = Net::new(|| 0.0);
        let mirror = Mirror { host: "test".into(), map: Route::Prefix(base), origin: true, small_only: false, pictures: None };
        net.chain().set_mirrors(Some(vec![mirror]));
        let dir = temp();
        let config = RemoteConfig::new(&dir, "5.1.0", Some(&b64(&der)), Box::new(|| DAY));
        let mut said = Vec::new();
        config.refresh(&net, &mut |l| said.push(l.to_string()));
        config.refresh(&net, &mut |l| said.push(l.to_string()));
        server.join().unwrap();
        assert!(said[1].contains("signature does not match"), "{said:?}");
        for c in [&config, &copy_of(&dir, "5.1.0", DAY)] {
            assert!(c.feature("voice", "en").0 && !c.feature("install", "en").0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn min_supported_locks_only_when_fresh_signed_and_an_update_exists_for_this_system() {
        let dir = temp();
        let day = 86_400_000.;
        let cfg = |fetched_at: Option<f64>, min: Value| {
            let mut o = json!({ "minSupported": min });
            if let Some(at) = fetched_at {
                o["fetchedAt"] = json!(at);
            }
            std::fs::write(dir.join("remote-config.json"), o.to_string()).unwrap();
        };
        let req = json!({ "version": "6.12.0", "until": "2026-09-30", "en": "Update now.", "ru": "Обнови." });

        // happy path: below min, fresh copy from last 7 days, update check found >= min > app
        cfg(Some(DAY - 2. * day), req.clone());
        let got = copy_of(&dir, "6.11.0", DAY).required(Some("6.12.0"), "ru").expect("locks");
        assert_eq!(got["version"], "6.12.0");
        assert_eq!(got["newest"], "6.12.0");
        assert_eq!(got["text"], "Обнови.");
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.13.0"), "en").is_some(), "newest above min still locks");
        assert!(copy_of(&dir, "6.12.0", DAY).required(Some("6.13.0"), "en").is_none(), "at min: does not lock");
        assert!(copy_of(&dir, "6.11.0", DAY + 14. * day).required(Some("6.12.0"), "en").is_none(), "past 7d fresh window");

        // must not lock without a network copy from the last 7 days
        cfg(None, req.clone());
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.12.0"), "en").is_none(), "no fetchedAt");
        cfg(Some(DAY - FRESH_FOR_MS - 1.), req.clone());
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.12.0"), "en").is_none(), "older than 7 days");
        cfg(Some(DAY + 2. * day), req.clone());
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.12.0"), "en").is_none(), "clock far behind fetchedAt");

        // must not lock when no newer version is known for this system, or config is above newest
        cfg(Some(DAY), req.clone());
        assert!(copy_of(&dir, "6.11.0", DAY).required(None, "en").is_none(), "no update known");
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.11.0"), "en").is_none(), "newest equals app");
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.10.0"), "en").is_none(), "newest below app");
        assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.11.5"), "en").is_none(), "min above newest release");

        // must not lock after until day
        cfg(Some(DAY + 15. * day), req);
        assert!(copy_of(&dir, "6.11.0", DAY + 15. * day).required(Some("6.12.0"), "en").is_none(), "past until");

        // must not lock when config is damaged
        for bad in ["{ torn", "null", r#"{"minSupported":{"version":"latest"},"fetchedAt":1789560000000}"#] {
            std::fs::write(dir.join("remote-config.json"), bad).unwrap();
            assert!(copy_of(&dir, "6.11.0", DAY).required(Some("6.12.0"), "en").is_none(), "{bad}");
        }

        // must not lock when config on the network is unsigned / bad signature
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let body = json!({ "minSupported": { "version": "6.12.0", "en": "x", "ru": "x" } }).to_string();
        let server = std::thread::spawn(move || {
            for reply in [&body, &"not-a-signature".to_string()] {
                let (mut sock, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).unwrap();
                write!(sock, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            }
        });
        let net = Net::new(|| 0.0);
        net.chain().set_mirrors(Some(vec![Mirror {
            host: "test".into(),
            map: Route::Prefix(base),
            origin: true,
            small_only: false,
            pictures: None,
        }]));
        let fresh_dir = temp();
        let rc = copy_of(&fresh_dir, "6.11.0", DAY);
        rc.refresh(&net, &mut |_| {});
        server.join().unwrap();
        assert!(rc.required(Some("6.12.0"), "en").is_none(), "unsigned config must not lock");
        let _ = std::fs::remove_dir_all(&fresh_dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_copies_keep_reading_a_file_with_new_switches_channels_and_min_supported() {
        let file = json!({
            "features": {
                "voice": { "off": true, "en": "Voices off", "ru": "Озвучка выключена" },
                "preview3d": { "off": true, "en": "3D off", "ru": "3D выключено" },
                "channel:social:mark": { "off": true, "en": "Marks off", "ru": "Отметки выключены" },
                "channel:mods:remove": { "off": true, "en": "Always stays on", "ru": "Нельзя" },
            },
            "blocks": [
                { "id": "b1", "feature": "install", "minVersion": "6.10.0", "maxVersion": "6.10.0", "until": "2026-10-01", "en": "old", "ru": "old" },
                { "id": "b2", "feature": "minigames", "minVersion": "6.10.0", "maxVersion": "6.11.0", "until": "2026-10-01", "en": "new", "ru": "new" },
                { "id": "b3", "feature": "channel:presets:apply", "minVersion": "6.11.0", "maxVersion": "6.11.0", "until": "2026-10-01", "en": "ch", "ru": "ch" },
            ],
            "minSupported": { "version": "6.12.0", "until": "2027-01-01", "en": "Update.", "ru": "Обнови." },
            "notices": [{ "id": "n1", "date": "2026-09-16", "until": "2026-10-01", "en": "Hello", "ru": "Привет" }],
            "mirrors": [{ "id": "m1", "base": "https://mirror.example/files/" }],
        });

        // 6.10.0 rules: only the original five switches, no channel switches, no minSupported
        let old = normalize_with(&file, &|n| SWITCHABLE_6_10.contains(&n), false);
        assert_eq!(old["features"].as_object().unwrap().keys().collect::<Vec<_>>(), ["voice"]);
        let old_blocks: Vec<&str> = old["blocks"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
        assert_eq!(old_blocks, ["b1"]);
        assert!(old.get("minSupported").is_none());
        assert_eq!(old["notices"].as_array().unwrap().len(), 1);
        assert_eq!(old["mirrors"].as_array().unwrap().len(), 1);

        // current rules: accepts new features, switchable channels and minSupported, still drops Always channel
        let cur = normalize(&file);
        assert!(cur["features"].get("voice").is_some());
        assert!(cur["features"].get("preview3d").is_some());
        assert!(cur["features"].get("channel:social:mark").is_some());
        assert!(cur["features"].get("channel:mods:remove").is_none());
        let cur_blocks: Vec<&str> = cur["blocks"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
        assert_eq!(cur_blocks, ["b1", "b2", "b3"]);
        assert_eq!(cur["minSupported"]["version"], "6.12.0");
    }
}
