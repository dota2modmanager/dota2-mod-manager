//! Community presets: the ones people published from the app, with their likes and dislikes.
//!
//! They live on the catalog's account service, the worker that keeps likes and follows
//! (catalog/social.rs): one sign-in, one database, the catalog's moderators. The list is public
//! and comes straight from the worker over HTTPS (`GET /api/presets`, cached at its edge for a
//! minute), so there is no mirror in between to forge it; it is kept here between starts, with the
//! time it was asked, so it is there offline once seen and not asked again while it is fresh. Writing (publishing, taking down, voting) goes through the same
//! session the likes use, in owner_community.rs.
//!
//! A preset is its link's code and nothing else: catalog identities and looks from the game. The
//! code is decoded here with the link's own reader (preset_link.rs), and a preset taken is
//! resolved against the signed catalog like any received one, so nothing published can put an
//! unsigned byte on anybody's disk.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::js::slice_utf16;
use crate::i18n::t;
use crate::service_rest::within;
use crate::social::{Got, Refused, Social};

/// The service's own limits (its presets routes): a list answer, a name, a description.
pub const MAX_PRESETS: usize = 2000;
pub const MAX_NAME: usize = 80;
pub const MAX_ABOUT: usize = 500;
const MINUTE_MS: f64 = 60_000.0;
/// How long the list, and the person's own part of it, serve before they are asked again. What is
/// done here (a vote, a preset put up or taken down) changes them at once.
const LIST_TTL_MS: f64 = 30.0 * MINUTE_MS;
/// The refresh button asks no oftener, and a call that failed is not repeated sooner.
const AGAIN_MS: f64 = MINUTE_MS;
/// The person's own part, as the service's kept answers name it (catalog/service_kept.rs).
const MINE: &str = "mine-presets";
/// Written into the kept answer beside the service's own fields: when it came, and from where.
const FETCHED_AT: &str = "fetchedAt";
const FETCHED_FROM: &str = "fetchedFrom";
/// An answer bigger than this is not the list: 2000 presets of 64 KB codes at most, with room.
const MAX_LIST_BYTES: usize = 160 * 1024 * 1024;

/// A preset id as the service writes it: 12 characters of [0-9a-z].
pub fn is_id(s: &str) -> bool {
    s.len() == 12 && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn text(v: Option<&Value>, max: usize) -> String {
    v.and_then(Value::as_str).map(|s| slice_utf16(crate::js::trim(s), max)).unwrap_or_default()
}

/// A unix time in seconds; nothing sensible past the year 5000.
fn secs(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0 && *n < 1e11).map_or(0, |n| n as u64)
}

fn count(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).map_or(0, |n| n.min(1e9) as u64)
}

/// The service's list as the window shows it: each preset whose code reads, with what it holds.
/// `{ id, name, about, author, created, updated, likes, dislikes, mods }`, times in unix seconds.
pub fn normalize_list(raw: &Value) -> Vec<Value> {
    let Some(list) = raw.get("presets").and_then(Value::as_array) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in list.iter().take(MAX_PRESETS) {
        let id = text(p.get("id"), 12);
        if !is_id(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let code = text(p.get("code"), 64 * 1024);
        let Ok(decoded) = crate::preset_link::decode_preset_link(&json!(code)) else { continue };
        if decoded.mods.is_empty() {
            continue;
        }
        let name = text(p.get("name"), MAX_NAME);
        out.push(json!({
            "id": id,
            "name": if name.is_empty() { slice_utf16(&decoded.name, MAX_NAME) } else { name },
            "about": text(p.get("about"), MAX_ABOUT),
            "author": text(p.get("author"), 80),
            "created": secs(p.get("created")),
            "updated": secs(p.get("updated")),
            "likes": count(p.get("likes")),
            "dislikes": count(p.get("dislikes")),
            "mods": decoded.mods,
        }));
    }
    out
}

/// What the signed-in person has to do with the list (`GET /api/presets/mine`): their presets,
/// their votes, whether the account may publish yet, and whether it moderates.
pub fn normalize_mine(raw: &Value) -> Value {
    let ids: Vec<Value> = raw
        .get("presets")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).filter(|s| is_id(s)).map(Value::from).collect())
        .unwrap_or_default();
    let mut votes = serde_json::Map::new();
    if let Some(m) = raw.get("votes").and_then(Value::as_object) {
        for (id, v) in m.iter().take(5000) {
            match v.as_i64() {
                Some(v @ (1 | -1)) if is_id(id) => {
                    votes.insert(id.clone(), json!(v));
                }
                _ => {}
            }
        }
    }
    json!({
        "presets": ids,
        "votes": votes,
        "canPublish": raw.get("canPublish") == Some(&Value::Bool(true)),
        "moderator": raw.get("moderator") == Some(&Value::Bool(true)),
    })
}

/// The person's own part of the list: what is kept of it, asked anew when `refresh` and it is old.
pub fn mine(social: &Social, api: &str, refresh: bool, pressed: bool) -> Got {
    if refresh {
        return social.mine(api, MINE, "api/presets/mine", LIST_TTL_MS, pressed, &normalize_mine);
    }
    Got { value: social.last(api, MINE), why: None }
}

/// One vote changed in what is kept of the signed-in person.
pub fn voted(social: &Social, api: &str, id: &str, vote: i64) {
    social.edit(api, MINE, |m| {
        if let Some(v) = m["votes"].as_object_mut() {
            if vote == 0 {
                v.remove(id);
            } else {
                v.insert(id.to_string(), json!(vote));
            }
        }
    });
}

/// A preset is theirs, or no longer, before `/mine` is asked again.
pub fn owned(social: &Social, api: &str, id: &str, own: bool) {
    social.edit(api, MINE, |m| {
        if let Some(a) = m["presets"].as_array_mut() {
            a.retain(|x| x.as_str() != Some(id));
            if own {
                a.push(json!(id));
            }
        }
    });
}

/// The kept answer as read: the presets in it, and when and from where it came. A file written
/// before those were kept is a list of unknown age.
#[derive(Clone, Default)]
struct Held {
    list: Vec<Value>,
    at: Option<f64>,
    from: String,
}

impl Held {
    fn of(raw: &Value) -> Held {
        Held {
            list: normalize_list(raw),
            at: raw[FETCHED_AT].as_f64(),
            from: raw[FETCHED_FROM].as_str().unwrap_or("").to_string(),
        }
    }
}

/// The list kept between starts.
pub struct CommunityPresets {
    file: PathBuf,
    /// the file as last read; it is written only under this lock
    cache: Mutex<Option<Held>>,
    /// one call at a time, and when the last one failed, and why
    turn: Mutex<Option<(f64, Refused)>>,
}

impl CommunityPresets {
    pub fn new(user_data: &Path) -> CommunityPresets {
        CommunityPresets {
            file: user_data.join("community-presets.json"),
            cache: Mutex::new(None),
            turn: Mutex::new(None),
        }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, Option<Held>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn raw(&self) -> Option<Value> {
        let raw = serde_json::from_str::<Value>(&std::fs::read_to_string(&self.file).ok()?).ok()?;
        raw.is_object().then_some(raw)
    }

    fn held(&self) -> Held {
        self.cache().get_or_insert_with(|| self.raw().map(|r| Held::of(&r)).unwrap_or_default()).clone()
    }

    pub fn list(&self) -> Vec<Value> {
        self.held().list
    }

    fn keep(&self, cache: &mut Option<Held>, raw: &Value) -> std::io::Result<()> {
        *cache = Some(Held::of(raw));
        crate::atomic_file::write_file_atomic(&self.file, raw.to_string().as_bytes())
    }

    /// The list, asked anew once it is old, or by the refresh button (`pressed`); when it cannot
    /// be had, the last one kept and why, in words.
    pub fn refresh(
        &self,
        social: &Social,
        api: &str,
        pressed: bool,
        log: &mut dyn FnMut(&str),
    ) -> (Vec<Value>, Option<String>) {
        let mut failed = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let (held, now) = (self.held(), social.now());
        let serves = if pressed { AGAIN_MS } else { LIST_TTL_MS };
        if held.from == api && held.at.is_some_and(|at| within(at, serves, now)) {
            return (held.list, None);
        }
        let last = failed.as_ref().filter(|(at, _)| within(*at, AGAIN_MS, now)).map(|(_, r)| r.clone());
        let r = last.map_or_else(|| self.ask(social, api, pressed, log).inspect_err(|r| {
            log(&format!("community presets not fetched: {}", r.message));
            // a rest has a time of its own
            *failed = (!r.resting).then(|| (now, r.clone()));
        }), Err);
        let why = match r {
            Ok(list) => return (list, None),
            Err(r) if r.resting => t("{0}. Показан последний список", &[json!(r.message)]),
            Err(r) if r.status == 200 => t("Список пресетов сообщества пришёл повреждённым", &[]),
            Err(_) => t("Не удалось обновить пресеты сообщества — показан последний список", &[]),
        };
        (held.list, Some(why))
    }

    /// The service's list now. A 200 that is not a list is refused as one.
    fn ask(
        &self,
        social: &Social,
        api: &str,
        pressed: bool,
        log: &mut dyn FnMut(&str),
    ) -> Result<Vec<Value>, Refused> {
        let (status, body) = social.shared(api, "api/presets", pressed)?;
        let bad = |message: String| Refused { status, message, ..Refused::default() };
        if status != 200 {
            return Err(bad(format!("HTTP {status}")));
        }
        if body.len() > MAX_LIST_BYTES {
            return Err(bad("too big".into()));
        }
        let mut raw: Value = serde_json::from_slice(&body).map_err(|e| bad(e.to_string()))?;
        if !raw.get("presets").is_some_and(Value::is_array) {
            return Err(bad("no presets".into()));
        }
        raw[FETCHED_AT] = json!(social.now());
        raw[FETCHED_FROM] = json!(api);
        let mut cache = self.cache();
        // a list that cannot be kept still serves this run
        if let Err(e) = self.keep(&mut cache, &raw) {
            log(&format!("community presets not kept: {e}"));
        }
        let list = cache.as_ref().map(|h| h.list.clone()).unwrap_or_default();
        log(&format!("community presets: {}", list.len()));
        Ok(list)
    }

    pub fn get(&self, id: &str) -> Option<Value> {
        self.list().into_iter().find(|p| p.get("id").and_then(Value::as_str) == Some(id))
    }

    /// Change the kept list, in the file too: the next start is to show it as it was left.
    fn edit(&self, change: impl FnOnce(&mut Vec<Value>)) {
        let mut cache = self.cache();
        let mut raw = self.raw().unwrap_or_else(|| json!({ "presets": [] }));
        if !raw["presets"].is_array() {
            raw["presets"] = json!([]);
        }
        if let Some(list) = raw["presets"].as_array_mut() {
            change(list);
        }
        let _ = self.keep(&mut cache, &raw);
    }

    /// A preset taken down leaves the list here before the service's next answer.
    pub fn forget(&self, id: &str) {
        self.edit(|list| list.retain(|p| p.get("id").and_then(Value::as_str) != Some(id)));
    }

    /// The counts a vote came back with, put on the kept list so the next draw shows them.
    pub fn counted(&self, id: &str, likes: u64, dislikes: u64) {
        self.edit(|list| {
            if let Some(p) = list.iter_mut().find(|p| p.get("id").and_then(Value::as_str) == Some(id)) {
                p["likes"] = json!(likes);
                p["dislikes"] = json!(dislikes);
            }
        });
    }

    /// A preset just published, as the service will list it, joins the list without asking for all
    /// of it; one published again keeps its place and its votes.
    pub fn published(&self, preset: Value) {
        self.edit(|list| match list.iter_mut().find(|p| p.get("id") == preset.get("id")) {
            Some(p) => {
                for k in ["name", "about", "code", "updated"] {
                    p[k] = preset[k].clone();
                }
            }
            None => list.insert(0, preset),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str) -> Value {
        let link = crate::preset_link::encode_preset_link(
            &json!(name),
            &json!(""),
            &[
                json!({ "categoryId": "heroes", "name": "Some Mod" }),
                json!({ "categoryId": "terrains", "name": "Flat" }),
            ],
        );
        json!({ "id": id, "name": name, "about": "two mods", "code": link.code, "author": "Alice",
            "created": 1_795_000_000, "updated": 1_795_000_100, "likes": 3, "dislikes": 1 })
    }

    #[test]
    fn a_preset_is_read_out_of_its_code_and_a_broken_one_is_dropped() {
        let mut broken = entry("bbbbbbbbbbbb", "Broken");
        broken["code"] = json!("not-a-code!");
        let raw = json!({ "presets": [
            entry("aaaaaaaaaaaa", "Build"), broken, entry("aaaaaaaaaaaa", "Twice"), entry("short", "Bad id"),
            { "id": "cccccccccccc" }
        ], "at": 1 });
        let list = normalize_list(&raw);
        assert_eq!(list.len(), 1, "{list:?}");
        let p = &list[0];
        assert_eq!(
            (p["id"].as_str(), p["name"].as_str(), p["author"].as_str()),
            (Some("aaaaaaaaaaaa"), Some("Build"), Some("Alice"))
        );
        assert_eq!(
            (p["likes"].as_u64(), p["dislikes"].as_u64(), p["created"].as_u64()),
            (Some(3), Some(1), Some(1_795_000_000))
        );
        assert_eq!(p["mods"].as_array().map(Vec::len), Some(2));
        assert_eq!(p["mods"][0]["categoryId"], "heroes");
        assert!(normalize_list(&json!({ "error": "x" })).is_empty());
    }

    #[test]
    fn mine_keeps_only_ids_and_real_votes() {
        let m = normalize_mine(&json!({
            "presets": ["aaaaaaaaaaaa", "nope", 5],
            "votes": { "bbbbbbbbbbbb": 1, "cccccccccccc": -1, "dddddddddddd": 7, "x": 1 },
            "canPublish": true, "moderator": "yes",
        }));
        assert_eq!(m["presets"], json!(["aaaaaaaaaaaa"]));
        assert_eq!(m["votes"], json!({ "bbbbbbbbbbbb": 1, "cccccccccccc": -1 }));
        assert_eq!((m["canPublish"].as_bool(), m["moderator"].as_bool()), (Some(true), Some(false)));
    }

    #[test]
    fn the_list_kept_on_disk_is_read_back_and_follows_votes_and_take_downs() {
        let dir = std::env::temp_dir().join(format!("mm-community-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let raw = json!({ "presets": [entry("aaaaaaaaaaaa", "One"), entry("bbbbbbbbbbbb", "Two")] });
        std::fs::write(dir.join("community-presets.json"), raw.to_string()).unwrap();
        let c = CommunityPresets::new(&dir);
        assert_eq!(c.list().len(), 2);
        c.counted("bbbbbbbbbbbb", 9, 2);
        assert_eq!(c.get("bbbbbbbbbbbb").unwrap()["likes"], 9);
        c.forget("aaaaaaaaaaaa");
        assert_eq!(c.list().len(), 1);
        c.published(entry("cccccccccccc", "New"));
        let mut again = entry("bbbbbbbbbbbb", "Renamed");
        again["likes"] = json!(0);
        c.published(again);
        let c = CommunityPresets::new(&dir);
        assert_eq!(c.list().len(), 2, "the next start shows it as it was left");
        let b = c.get("bbbbbbbbbbbb").unwrap();
        assert_eq!((b["likes"].as_u64(), b["name"].as_str()), (Some(9), Some("Renamed")));
        assert!(c.get("cccccccccccc").is_some());
        std::fs::write(dir.join("community-presets.json"), "{\"presets\":[").unwrap();
        assert!(CommunityPresets::new(&dir).list().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_is_asked_when_old_or_pressed_and_kept_when_the_service_rests() {
        use crate::social::tests::{run, serve, NOW};
        let spent = std::sync::Arc::new(Mutex::new(false));
        let says = spent.clone();
        let (api, asked) = serve(move |_| {
            if *says.lock().unwrap() {
                return (429, String::new(), "error code: 1027".into());
            }
            (200, String::new(), json!({ "presets": [entry("aaaaaaaaaaaa", "One")] }).to_string())
        });
        let dir = std::env::temp_dir().join(format!("mm-community-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        // a list from the version before, with no time in it, is shown and asked again
        std::fs::write(
            dir.join("community-presets.json"),
            json!({ "presets": [entry("bbbbbbbbbbbb", "Old")] }).to_string(),
        )
        .unwrap();
        let now = std::sync::Arc::new(Mutex::new(NOW));
        let social = run(&dir, &now);
        let calls = || asked.lock().unwrap().len();
        assert_eq!(CommunityPresets::new(&dir).list()[0]["name"], "Old");
        assert_eq!(CommunityPresets::new(&dir).refresh(&social, &api, false, &mut |_| {}).0[0]["name"], "One");
        let c = CommunityPresets::new(&dir);
        c.refresh(&social, &api, false, &mut |_| {});
        c.refresh(&social, &api, true, &mut |_| {});
        assert_eq!(calls(), 1, "fresh, and the button within a minute");
        *now.lock().unwrap() += 2.0 * MINUTE_MS;
        c.refresh(&social, &api, true, &mut |_| {});
        assert_eq!(calls(), 2);
        *spent.lock().unwrap() = true;
        *now.lock().unwrap() += 31.0 * MINUTE_MS;
        for _ in 0..3 {
            let (list, why) = c.refresh(&social, &api, true, &mut |_| {});
            assert_eq!(list.len(), 1);
            assert!(why.unwrap().starts_with(&social.public(&api, "api/counts").unwrap_err().message));
        }
        assert_eq!(calls(), 3);
        // the clock was ahead when the list came: it does not stay for good
        *spent.lock().unwrap() = false;
        *now.lock().unwrap() -= 30.0 * 24.0 * 60.0 * MINUTE_MS;
        c.refresh(&social, &api, false, &mut |_| {});
        assert_eq!(calls(), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
