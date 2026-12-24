//! The catalog: mods.json, constants.json and guides.json from the Dota2PornFx
//! repository, each checked against its author's signature, the last good copy kept on disk, and
//! the archive hashes the catalog publishes beside them.

// The mod catalog and everything fetched over the network: mirrors, the remote config, pictures, counters, links.
pub mod beta;
pub mod catalog_signature;
pub mod deep_links;
pub mod download_stats;
pub mod event_game;
pub mod event_gift;
pub mod event_rewards;
pub mod event_road;
pub mod feature_gate;
pub mod fingerprints;
pub mod icon_match;
pub mod manifest;
pub mod mod_preview;
pub mod mod_preview_pick;
pub mod mod_sounds;
pub mod edge;
pub mod net_fetch;
pub mod net_mirrors;
pub mod patch_impact;
pub mod preview_cache;
pub mod remote_config;
pub mod service_kept;
pub mod service_rest;
pub mod social;
pub mod submissions;
pub mod wiki_icons;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::catalog_signature as signature;
use crate::net_fetch::{FetchOptions, Net};
use crate::remote_config::Clock;

/// The upstream catalog repository, read raw.
pub const RAW_BASE: &str = "https://raw.githubusercontent.com/h6rd/Dota2PornFxWeb/main";
const DATA_FILES: [&str; 3] = ["mods.json", "constants.json", "guides.json"];
/// The published sha256 of every archive, signed like the data; the app can do without it.
pub const HASH_FILE: &str = "mod-hashes.json";
/// GitHub's ETag of mods.json as of the last refresh, in the cache directory.
const ETAG_FILE: &str = "mods.etag";

fn mods_url() -> String {
    format!("{RAW_BASE}/assets/data/mods.json")
}
/// The site's own copy, which goes out in one deploy and so is never half-updated.
pub const SNAPSHOT_BASE: &str = "https://dota2modmanager.com/mirror/";

/// Every mod in a mods.json, whatever shape its category is in: a plain list, or groups of lists
/// for the categories sorted by hero.
fn each_mod(mods_data: Option<&mut Value>, f: &mut dyn FnMut(&mut serde_json::Map<String, Value>)) {
    let Some(Value::Object(cats)) = mods_data else { return };
    for category in cats.values_mut() {
        let lists: Vec<&mut Value> = match category {
            Value::Array(_) => vec![category],
            Value::Object(o) => match o.get("groups") {
                Some(Value::Array(_)) => match o.get_mut("groups") {
                    Some(Value::Array(groups)) => {
                        groups.iter_mut().filter_map(|g| g.as_object_mut().and_then(|g| g.get_mut("mods"))).collect()
                    }
                    _ => vec![],
                },
                _ => o.get_mut("mods").into_iter().collect(),
            },
            _ => vec![],
        };
        for list in lists {
            if let Value::Array(mods) = list {
                for m in mods.iter_mut() {
                    if let Value::Object(m) = m {
                        f(m);
                    }
                }
            }
        }
    }
}

/// The download a tool built for both systems names for this one. The catalog gives such a tool
/// `fileWin` and `fileLinux` and no `file` (VPKTool, the Compiler...), and without one the
/// tool's window had nothing to download.
fn platform_file(m: &mut serde_json::Map<String, Value>) {
    if m.get("file").is_some_and(crate::js::truthy) {
        return;
    }
    // only this system's build: the other one would download and then not start. macOS keeps none
    // where the catalog has no build for it, so the window never offers a program that cannot run.
    let own = if cfg!(target_os = "linux") {
        "fileLinux"
    } else if cfg!(target_os = "macos") {
        "fileMac"
    } else {
        "fileWin"
    };
    if let Some(file) = m.get(own).filter(|v| v.as_str().is_some_and(|s| !s.is_empty())).cloned() {
        m.insert("file".into(), file);
    }
}

/// The older pair of link fields folded into the `links` array, so the rest of the app only
/// ever sees the array; a tool's file for this system put where every other mod keeps its file.
pub fn normalize_catalog(mods: &mut Value) {
    let data = mods.as_object_mut().and_then(|m| m.get_mut("modsData"));
    each_mod(data, &mut |m| {
        platform_file(m);
        let truthy = |k: &str| m.get(k).is_some_and(crate::js::truthy);
        if !truthy("linkType") || !truthy("linkUrl") {
            return;
        }
        let mut link = json!({ "type": m["linkType"], "url": m["linkUrl"] });
        if truthy("senderName") {
            link["name"] = m["senderName"].clone();
        }
        match m.get_mut("links") {
            Some(Value::Array(links)) => {
                if !links.iter().any(|l| l.get("type") == Some(&link["type"]) && l.get("url") == Some(&link["url"])) {
                    links.push(link);
                }
            }
            _ => {
                m.insert("links".into(), json!([link]));
            }
        }
    });
}

/// A cache file replaced whole: the download counts and the presets read mods.json while a refresh,
/// off the owner's lock, may be writing it.
fn write(file: &Path, text: impl AsRef<[u8]>) -> Result<(), String> {
    crate::atomic_file::write_file_atomic(file, text.as_ref()).map_err(|e| e.to_string())
}

/// The catalog on disk and on the wire.
/// The cache files' sizes and times of change, one for each (None for one missing).
type CacheVersion = Vec<Option<(u64, std::time::SystemTime)>>;

pub struct Catalog {
    pub cache_dir: PathBuf,
    /// where a data-and-signature pair from one moment is asked for when GitHub's copies disagree
    pub snapshot_base: String,
    public_key: String,
    /// the published archive hashes: None until read, Some(None) when there are none
    hashes: Mutex<Option<Option<Value>>>,
    now: Clock,
    /// one load at a time: a load runs without the owner's lock (its fetch can take seconds), and
    /// two refreshes writing the same files at once would leave either's half
    turn: Mutex<()>,
    /// the cache as last read and put in order, with the versions of the files it was read from:
    /// the library, the presets and the mod window each load it, and each read a megabyte again
    parsed: Mutex<Option<(CacheVersion, Value)>>,
}

impl Catalog {
    pub fn new(user_data: &Path, snapshot_base: Option<&str>, public_key: Option<&str>, now: Clock) -> Catalog {
        let cache_dir = user_data.join("catalog-cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        Catalog {
            cache_dir,
            snapshot_base: snapshot_base.unwrap_or(SNAPSHOT_BASE).into(),
            public_key: public_key.unwrap_or(signature::CATALOG_PUBLIC_KEY).into(),
            hashes: Mutex::new(None),
            now,
            turn: Mutex::new(()),
            parsed: Mutex::new(None),
        }
    }

    pub fn cache_path(&self, name: &str) -> PathBuf {
        self.cache_dir.join(name)
    }

    pub fn cache_info(&self) -> Value {
        std::fs::read_to_string(self.cache_path("meta.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| json!({ "fetchedAt": null }))
    }

    pub fn has_cache(&self) -> bool {
        DATA_FILES.iter().all(|f| self.cache_path(f).exists())
    }

    fn text(net: &Net, url: &str) -> Result<String, String> {
        net.fetch_text(url, FetchOptions::default()).map_err(|e| e.message)
    }

    fn parses(text: &str) -> Result<(), String> {
        serde_json::from_str::<Value>(text).map(|_| ()).map_err(|e| e.to_string())
    }

    /// One published file, refused when a key is pinned and it did not sign these bytes. A pair
    /// that does not verify is usually the two files from different moments on GitHub's cache,
    /// so the site's own copy, which is never half-updated, is asked before calling it forged.
    pub fn fetch_signed(&self, net: &Net, name: &str) -> Result<String, String> {
        let text = Self::text(net, &format!("{RAW_BASE}/assets/data/{name}"))?;
        if !signature::configured(&self.public_key) {
            Self::parses(&text)?;
            return Ok(text);
        }
        let sig = Self::text(net, &format!("{RAW_BASE}/{}/{name}{}", signature::SIG_DIR, signature::SIG_SUFFIX))?;
        if signature::verify(text.as_bytes(), &sig, &self.public_key) {
            Self::parses(&text)?;
            return Ok(text);
        }
        let snapshot = format!("{}{name}", self.snapshot_base);
        let consistent = Self::text(net, &snapshot)?;
        let consistent_sig = Self::text(net, &format!("{snapshot}{}", signature::SIG_SUFFIX))?;
        if !signature::verify(consistent.as_bytes(), &consistent_sig, &self.public_key) {
            return Err(format!("{name}: signature does not match the catalog's key"));
        }
        Self::parses(&consistent)?;
        Ok(consistent)
    }

    /// The releases' manifest, best effort: an app that cannot get it still has the old files tree.
    fn refresh_manifest(&self, net: &Net) {
        if let Ok(text) = manifest::fetch_text(net) {
            if let Ok(parsed) = manifest::Manifest::parse(&text) {
                // a cache we cannot write is still a manifest we can use now
                let _ = write(&self.cache_path(manifest::CACHE_FILE), &text);
                manifest::remember(parsed);
            }
        }
    }

    pub fn refresh(&self, net: &Net) -> Result<(), String> {
        for name in DATA_FILES {
            let text = self.fetch_signed(net, name)?;
            write(&self.cache_path(name), text)?;
        }
        // the hashes, which the app is allowed to do without
        match self.fetch_signed(net, HASH_FILE).and_then(|t| write(&self.cache_path(HASH_FILE), t)) {
            Ok(()) => {}
            Err(_) => *self.hashes.lock().unwrap_or_else(|e| e.into_inner()) = None,
        }
        // where the releases put each archive; without it downloads fall back to the old files tree
        self.refresh_manifest(net);
        write(
            &self.cache_path("meta.json"),
            crate::js::stringify(&json!({ "fetchedAt": crate::js::json_number((self.now)()) }), ""),
        )?;
        self.remember_etag(net);
        Ok(())
    }

    /// GitHub's validator for mods.json, kept beside the cache so a later check can ask "changed since
    /// this?" for a few hundred bytes. Best effort: with none kept, the check just starts over.
    fn remember_etag(&self, net: &Net) {
        let stamp = self.cache_path(ETAG_FILE);
        match net.probe(&mods_url(), &[], "etag") {
            Ok((status, Some(etag))) if (200..300).contains(&status) => {
                let _ = write(&stamp, etag);
            }
            _ => {
                let _ = std::fs::remove_file(stamp);
            }
        }
    }

    /// Whether GitHub's mods.json is no longer the one the cache came from. Only decides whether to
    /// refresh; the signature is still checked by the refresh itself. It does not take `turn`, so it
    /// never waits on a load, and a refresh finishing meanwhile at worst makes the answer one tick late.
    pub fn changed_upstream(&self, net: &Net) -> Result<bool, String> {
        if !self.has_cache() {
            return Ok(true);
        }
        let Some(stamp) = std::fs::read_to_string(self.cache_path(ETAG_FILE))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            // a cache from before the stamp existed: take today's file as the one it matches
            self.remember_etag(net);
            return Ok(false);
        };
        let held = [("If-None-Match".to_string(), stamp.clone())];
        match net.probe(&mods_url(), &held, "etag").map_err(|e| e.message)? {
            (304, _) => Ok(false),
            (200, etag) => Ok(etag.is_some_and(|e| e != stamp)),
            (status, _) => Err(format!("HTTP {status}")),
        }
    }

    /// The three files as the window is handed them; a catalog that could not be fetched is not
    /// no catalog, so a failed refresh over a cache says why it is old instead of failing.
    pub fn load(&self, net: &Net, force_refresh: bool) -> Result<Value, String> {
        manifest::load_cached(&self.cache_path(manifest::CACHE_FILE));
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stale = None;
        if force_refresh || !self.has_cache() {
            if let Err(e) = self.refresh(net) {
                if !self.has_cache() {
                    return Err(e);
                }
                stale = Some(e);
            }
        }
        let version: CacheVersion = ["mods.json", "constants.json", "guides.json", "meta.json"]
            .iter()
            .map(|n| std::fs::metadata(self.cache_path(n)).ok().and_then(|m| Some((m.len(), m.modified().ok()?))))
            .collect();
        let kept = self
            .parsed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|(v, _)| *v == version)
            .map(|(_, out)| out.clone());
        let mut out = match kept {
            Some(out) => out,
            None => {
                let read = |name: &str| -> Result<Value, String> {
                    let t = std::fs::read_to_string(self.cache_path(name)).map_err(|e| e.to_string())?;
                    serde_json::from_str(&t).map_err(|e| e.to_string())
                };
                let mut out = json!({ "fetchedAt": self.cache_info().get("fetchedAt").cloned().unwrap_or(Value::Null), "mods": read("mods.json")?, "constants": read("constants.json")?, "guides": read("guides.json")? });
                normalize_catalog(&mut out["mods"]);
                *self.parsed.lock().unwrap_or_else(|e| e.into_inner()) = Some((version, out.clone()));
                out
            }
        };
        if let Some(s) = stale {
            out["stale"] = json!(s);
        }
        Ok(out)
    }

    /// What the catalog says this archive should hash to, lower-case hex, or None when it does not say.
    pub fn published_hash(&self, category_id: &str, file: &str) -> Option<String> {
        let mut h = self.hashes.lock().unwrap_or_else(|e| e.into_inner());
        if h.is_none() {
            let read = std::fs::read_to_string(self.cache_path(HASH_FILE))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            *h = Some(read.filter(crate::js::truthy));
        }
        let hashes = h.as_ref().and_then(Option::as_ref)?;
        if category_id.is_empty() || file.is_empty() {
            return None;
        }
        let v = hashes.get(format!("{category_id}/{file}"))?.as_str()?;
        (v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())).then(|| v.to_lowercase())
    }
}

#[cfg(test)]
mod normalize {
    use super::normalize_catalog;
    use serde_json::{json, Value};

    #[test]
    fn a_tool_for_both_systems_gets_the_file_for_this_one() {
        let mut mods = json!({ "modsData": { "tools": [
            { "name": "VPKTool", "multiPlatform": true, "fileWin": "https://x/VPKTool-Win.zip", "fileLinux": "https://x/VPKTool-Linux.zip" },
            { "name": "Windows only", "fileWin": "https://x/only-Win.zip" },
            { "name": "Own file", "file": "own.zip", "fileWin": "https://x/other.zip" },
            { "name": "Mac build", "fileWin": "https://x/Shared-Win.zip", "fileMac": "https://x/Shared-Mac.zip" },
        ] } });
        normalize_catalog(&mut mods);
        let tools = &mods["modsData"]["tools"];
        let (own, only_win, mac_build) = if cfg!(target_os = "linux") {
            // the Mac build has no Linux file either: nothing to download rather than a Windows one
            (json!("https://x/VPKTool-Linux.zip"), Value::Null, Value::Null)
        } else if cfg!(target_os = "macos") {
            // no macOS build: nothing to download rather than a Windows program that will not start
            (Value::Null, Value::Null, json!("https://x/Shared-Mac.zip"))
        } else {
            (json!("https://x/VPKTool-Win.zip"), json!("https://x/only-Win.zip"), json!("https://x/Shared-Win.zip"))
        };
        assert_eq!(tools[0]["file"], own);
        // no build for this system: nothing to download rather than a program that will not start
        assert_eq!(tools[1]["file"], only_win);
        assert_eq!(tools[2]["file"], "own.zip");
        assert_eq!(tools[3]["file"], mac_build);
    }
}

#[cfg(test)]
mod off_the_lock {
    use super::{write, Catalog};
    use std::sync::Arc;

    #[test]
    fn loads_at_once_read_whole_files_while_the_cache_is_rewritten() {
        let ud = std::env::temp_dir().join(format!("mm-catalog-turn-{}", std::process::id()));
        let cat = Arc::new(Catalog::new(&ud, Some(""), Some(""), Box::new(|| 0.0)));
        let mods = |n: usize| {
            serde_json::to_string(&vec![serde_json::json!({ "id": "m", "name": "x".repeat(n) }); 400]).unwrap()
        };
        write(&cat.cache_path("mods.json"), mods(10)).unwrap();
        write(&cat.cache_path("constants.json"), "{}").unwrap();
        write(&cat.cache_path("guides.json"), "[]").unwrap();
        let net = Arc::new(crate::net_fetch::Net::new(|| 0.0));
        let writer = {
            let cat = cat.clone();
            std::thread::spawn(move || {
                for i in 0..60 {
                    write(&cat.cache_path("mods.json"), mods(10 + i * 50)).unwrap();
                }
            })
        };
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (cat, net) = (cat.clone(), net.clone());
                std::thread::spawn(move || {
                    for _ in 0..30 {
                        let got = cat.load(&net, false).expect("a whole mods.json every time");
                        assert_eq!(got["mods"].as_array().map(Vec::len), Some(400));
                    }
                })
            })
            .collect();
        writer.join().unwrap();
        for r in readers {
            r.join().unwrap();
        }
        std::fs::remove_dir_all(&ud).unwrap();
    }
}
