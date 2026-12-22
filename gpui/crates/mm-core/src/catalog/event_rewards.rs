//! The event's rewards: the manifest on the project's own CDN (the R2 bucket preview_cache.rs
//! mirrors pictures from), the mods it names, and their archives. The manifest is small and public,
//! fetched at most every ten minutes and kept on disk, so a window opened offline still shows the
//! rewards it saw last. Only files served by that host under /events/ are taken; an entry naming
//! any other place is skipped whole.
//!
//! An archive is held to the manifest's own sha256 and size, with no published-list waiver
//! (net_fetch.rs): these bytes have one source, so a mismatch is a corrupt file, not a stale list.
//! The install itself is the catalog's (owner_event.rs hands it to mods:install), so the slots,
//! the write jail and the transaction are the ones every mod goes through.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::i18n::t;
use crate::installer::Installer;
use crate::net_fetch::{DownloadOptions, Net};
use crate::remote_config::Clock;

/// The manifest's home: the project's bucket, under /events/.
pub const MANIFEST_URL: &str = "https://cdn.dota2modmanager.com/events/winter/manifest.json";
const CACHE_FILE: &str = "event-rewards.json";
const TTL_MS: f64 = 10.0 * 60.0 * 1000.0;
const TIMEOUT_MS: u64 = 15_000;

/// Only the project's own host under /events/ serves a reward's file or preview. The prefix ends
/// at the path, so a look-alike host or a userinfo trick does not pass it.
fn allowed_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let prefix = format!("{}events/", crate::preview_cache::MIRROR);
    lower.strip_prefix(&prefix).is_some_and(|rest| !rest.is_empty())
}

fn text(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// An id or a category: a name, never a path.
fn slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// One manifest entry, kept whole only when it can be installed: an id, both names it may have,
/// a category, a file and a preview on the allowed host, a size and a sha256 to hold it to.
fn clean(m: &Value) -> Option<Value> {
    let id = text(m.get("id"))?;
    if !slug(id) {
        return None;
    }
    let name = m.get("name")?;
    let en = text(name.get("en"))?;
    let kind = text(m.get("kind"))?;
    if !slug(kind) {
        return None;
    }
    let file = text(m.get("file")).filter(|f| allowed_url(f))?;
    let sha = text(m.get("sha256"))?.to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let size = m.get("size")?.as_f64().filter(|n| n.is_finite() && *n > 0.0)?;
    let mut out = json!({
        "id": id, "name": { "en": en }, "kind": kind, "file": file,
        "preview": text(m.get("preview")).filter(|p| allowed_url(p)),
        "size": crate::js::json_number(size), "sha256": sha,
    });
    if let Some(ru) = text(name.get("ru")) {
        out["name"]["ru"] = json!(ru);
    }
    if let Some(hero) = text(m.get("hero")).filter(|h| slug(h)) {
        out["hero"] = json!(hero);
    }
    // which mark or prize the entry pays; an entry without one is kept but never shown
    if let Some(slot) = text(m.get("slot")).filter(|s| slug(s)) {
        out["slot"] = json!(slot);
    }
    Some(out)
}

/// The entries a manifest text yields; None when it is not a manifest at all.
pub fn parse(text: &str) -> Option<Vec<Value>> {
    let v: Value = serde_json::from_str(text).ok()?;
    let mods = v.get("mods")?.as_array()?;
    Some(mods.iter().filter_map(clean).collect())
}

#[derive(Default)]
struct State {
    entries: Option<Vec<Value>>,
    /// the last attempt, success or failure: a host that cannot be reached waits its turn too
    at: Option<f64>,
}

/// The manifest for this app: `manifest` the entries, `list` what the window is handed.
pub struct EventRewards {
    cache_file: PathBuf,
    url: String,
    now: Clock,
    state: Mutex<State>,
    /// one fetch at a time, off the owner's lock (a fetch can take seconds)
    turn: Mutex<()>,
}

impl EventRewards {
    pub fn new(user_data: &Path, url: Option<&str>, now: Clock) -> EventRewards {
        EventRewards {
            cache_file: user_data.join(CACHE_FILE),
            url: url.unwrap_or(MANIFEST_URL).into(),
            now,
            state: Mutex::new(State::default()),
            turn: Mutex::new(()),
        }
    }

    /// The answer kept from the last attempt while it is fresh: the entries, or the failure.
    fn fresh(&self, now: f64) -> Option<Result<Vec<Value>, String>> {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let at = st.at?;
        if now - at >= TTL_MS {
            return None;
        }
        Some(match &st.entries {
            Some(e) => Ok(e.clone()),
            None => Err(t("Награды недоступны без сети", &[])),
        })
    }

    pub fn manifest(&self, net: &Net) -> Result<Vec<Value>, String> {
        if let Some(answer) = self.fresh((self.now)()) {
            return answer;
        }
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let now = (self.now)();
        if let Some(answer) = self.fresh(now) {
            return answer;
        }
        let fetched = net
            .direct("GET", &self.url, &[], None, TIMEOUT_MS)
            .ok()
            .filter(|(status, _)| (200..300).contains(status))
            .and_then(|(_, body)| String::from_utf8(body).ok())
            .and_then(|text| parse(&text).map(|entries| (text, entries)));
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.at = Some(now);
        match fetched {
            Some((text, entries)) => {
                // a cache we cannot write is still a manifest we can use now
                let _ = crate::atomic_file::write_file_atomic(&self.cache_file, text.as_bytes());
                st.entries = Some(entries.clone());
                Ok(entries)
            }
            None => {
                // offline: the last good copy from disk, or nothing to show
                let cached = std::fs::read_to_string(&self.cache_file).ok().and_then(|t| parse(&t));
                st.entries = cached.clone();
                cached.ok_or_else(|| t("Награды недоступны без сети", &[]))
            }
        }
    }

    /// Test only: entries kept as if the manifest had just answered, so an owner test can install
    /// a reward whose archive a local host serves (the CDN check stands where parse applies it).
    #[cfg(test)]
    pub fn seed(&self, entries: Vec<Value>) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.entries = Some(entries);
        st.at = Some((self.now)());
    }

    /// The entries as the window takes them: no file address and no hash, those are the core's.
    pub fn list(&self, net: &Net) -> Result<Vec<Value>, String> {
        Ok(self
            .manifest(net)?
            .iter()
            .map(|e| {
                let mut o = json!({ "id": e["id"], "name": e["name"], "kind": e["kind"], "preview": e["preview"], "size": e["size"] });
                if let Some(hero) = e.get("hero") {
                    o["hero"] = hero.clone();
                }
                if let Some(slot) = e.get("slot") {
                    o["slot"] = slot.clone();
                }
                o
            })
            .collect())
    }
}

/// Bring one reward's archive into the download cache, to the manifest's own sha256 and size.
/// `entry` is one `parse` kept, so its file is on the allowed host. A cached copy that still hashes
/// to the manifest's sha is taken as is: a reinstall after a delete never leaves the disk.
pub fn fetch(net: &Net, inst: &Installer, entry: &Value, progress: &mut dyn FnMut(Value)) -> Result<PathBuf, String> {
    let kind = entry.get("kind").map(crate::js::string).unwrap_or_default();
    let file = entry.get("file").map(crate::js::string).unwrap_or_default();
    let sha = entry.get("sha256").map(crate::js::string).unwrap_or_default();
    let size = entry.get("size").and_then(Value::as_f64).unwrap_or(0.0) as u64;
    let name = entry.get("name").and_then(|n| n.get("en")).map(crate::js::string).unwrap_or_default();
    let (dest, key, _) = inst.download_target(&kind, &file);
    if let Ok(meta) = std::fs::metadata(&dest) {
        if meta.len() == size && crate::net_fetch::sha256_file(&dest).ok().as_deref() == Some(sha.as_str()) {
            return Ok(dest);
        }
        // a copy cut short or replaced upstream is not a cached copy
        let _ = std::fs::remove_file(&dest);
    }
    let mut on_progress = |loaded: u64, total: u64| {
        progress(json!({ "type": "download", "label": name, "loaded": loaded, "total": total }));
    };
    let opts = DownloadOptions {
        on_progress: Some(&mut on_progress),
        expect_sha256: Some(sha.clone()),
        // the manifest is the only source of this hash: no origin waiver on a mismatch
        from_published_list: false,
        log: None,
    };
    match net.download_file(&file, &dest, opts) {
        Ok(d) if d.bytes == size => {
            inst.remember_download(
                &key,
                json!({ "size": d.bytes, "sha256": d.sha256, "at": crate::js::json_number(crate::net_fetch::now_ms()) }),
            );
            Ok(dest)
        }
        Ok(_) => {
            let _ = std::fs::remove_file(&dest);
            Err(t("Файл награды повреждён", &[]))
        }
        Err(e) if e.checksum => Err(t("Файл награды повреждён", &[])),
        Err(e) => Err(t("Не удалось скачать {0}: {1}", &[json!(name), json!(e.message)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    /// A host on a local port that answers every GET with the same body, and counts the asks.
    fn fake_host(path: &str, body: Vec<u8>) -> (String, Arc<AtomicU64>) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}{path}", server.local_addr().unwrap());
        let asked = Arc::new(AtomicU64::new(0));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                // the whole request before answering: closing with unread bytes makes Windows
                // reset the connection, and the client loses the answer it was owed (event_gift.rs)
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = sock.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                seen.fetch_add(1, Ordering::SeqCst);
                let _ = sock.write_all(
                    format!("HTTP/1.1 200 X\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes(),
                );
                let _ = sock.write_all(&body);
            }
        });
        (url, asked)
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(bytes);
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn entry(file: &str, sha: &str, size: u64) -> Value {
        json!({ "id": "reward-one", "name": { "en": "Reward One" }, "kind": "wards",
                "file": file, "preview": Value::Null, "size": size, "sha256": sha })
    }

    const GOOD: &str = "https://cdn.dota2modmanager.com/events/winter/reward-one.zip";

    #[test]
    fn a_manifest_keeps_only_entries_on_the_projects_own_events_host() {
        let text = json!({ "event": "winter", "mods": [
            { "id": "a", "name": { "en": "A", "ru": "А" }, "kind": "wards", "slot": "5000", "file": GOOD,
              "preview": "https://cdn.dota2modmanager.com/events/winter/a.webp", "size": 3, "sha256": "a".repeat(64) },
            // another host, however close the name
            { "id": "b", "name": { "en": "B" }, "kind": "wards", "file": "https://cdn.dota2modmanager.com.evil/events/x.zip", "size": 3, "sha256": "a".repeat(64) },
            // the right host, but not /events/
            { "id": "c", "name": { "en": "C" }, "kind": "wards", "file": "https://cdn.dota2modmanager.com/assets/x.zip", "size": 3, "sha256": "a".repeat(64) },
            // a userinfo trick, and plain http
            { "id": "d", "name": { "en": "D" }, "kind": "wards", "file": "https://evil@cdn.dota2modmanager.com/events/x.zip", "size": 3, "sha256": "a".repeat(64) },
            { "id": "e", "name": { "en": "E" }, "kind": "wards", "file": "http://cdn.dota2modmanager.com/events/x.zip", "size": 3, "sha256": "a".repeat(64) },
            // no hash to hold the bytes to
            { "id": "f", "name": { "en": "F" }, "kind": "wards", "file": GOOD, "size": 3 },
        ] })
        .to_string();
        let entries = parse(&text).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["id"], json!("a"));
        assert_eq!(entries[0]["name"]["ru"], json!("А"));
        assert_eq!(entries[0]["preview"], json!("https://cdn.dota2modmanager.com/events/winter/a.webp"));
        assert_eq!(entries[0]["slot"], json!("5000"));
        // a preview from anywhere else is dropped, the entry stays; no slot, no slot field
        let text = json!({ "mods": [ { "id": "a", "name": { "en": "A" }, "kind": "wards", "file": GOOD,
            "preview": "https://elsewhere.example/a.webp", "size": 3, "sha256": "a".repeat(64) } ] })
        .to_string();
        assert_eq!(parse(&text).unwrap()[0]["preview"], Value::Null);
        assert!(parse(&text).unwrap()[0].get("slot").is_none());
        assert!(parse("not json").is_none());
        assert!(parse("{}").is_none());
    }

    #[test]
    fn the_manifest_is_fetched_once_per_ttl_and_served_from_disk_offline() {
        let ud = std::env::temp_dir().join(format!("mm-event-rewards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ud);
        let body = json!({ "mods": [ { "id": "a", "name": { "en": "A" }, "kind": "wards",
            "file": GOOD, "size": 3, "sha256": "a".repeat(64) } ] })
        .to_string();
        let (url, asked) = fake_host("/manifest.json", body.into_bytes());
        let clock = Arc::new(AtomicU64::new(0));
        let tick = clock.clone();
        let rewards = EventRewards::new(&ud, Some(&url), Box::new(move || tick.load(Ordering::SeqCst) as f64));
        let net = Net::new(|| 0.0);
        assert_eq!(rewards.manifest(&net).unwrap().len(), 1);
        assert_eq!(rewards.manifest(&net).unwrap().len(), 1);
        assert_eq!(asked.load(Ordering::SeqCst), 1, "the second call within the TTL does not ask again");
        // past the TTL the host is asked again; a host that is gone is answered from the disk copy
        clock.store(TTL_MS as u64 + 1, Ordering::SeqCst);
        let offline = EventRewards::new(
            &ud,
            Some("http://127.0.0.1:1/manifest.json"),
            Box::new(move || clock.load(Ordering::SeqCst) as f64),
        );
        assert_eq!(offline.manifest(&net).unwrap()[0]["id"], json!("a"));
        // with no copy at all the failure is an answer, and it waits its turn like a success
        let empty = std::env::temp_dir().join(format!("mm-event-rewards-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty);
        let none = EventRewards::new(&empty, Some("http://127.0.0.1:1/manifest.json"), Box::new(|| 0.0));
        assert!(none.manifest(&net).is_err());
        assert!(none.fresh(0.0).is_some(), "a failure is not retried on every call");
        let _ = std::fs::remove_dir_all(&ud);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn an_archive_is_held_to_the_manifests_sha256_and_size() {
        let ud = std::env::temp_dir().join(format!("mm-event-rewards-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ud);
        let inst = Installer::new(None, "").with_user_data(&ud);
        let net = Net::new(|| 0.0);
        let bytes: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        let sha = sha256(&bytes);
        let (url, _) = fake_host("/reward-one.zip", bytes.clone());
        let mut quiet = |_: Value| {};

        // the right bytes land in the download cache, under the entry's kind
        let good = entry(&url, &sha, bytes.len() as u64);
        let local = fetch(&net, &inst, &good, &mut quiet).unwrap();
        assert_eq!(std::fs::read(&local).unwrap(), bytes);
        assert!(local.starts_with(inst.downloads_dir().join("wards")));
        // a second fetch of the same file name takes the cached copy without asking any host
        let (dead, asked) = fake_host("/reward-one.zip", bytes.clone());
        let again = entry(&dead, &sha, bytes.len() as u64);
        let cached = fetch(&net, &inst, &again, &mut quiet).unwrap();
        assert_eq!(cached, local);
        assert_eq!(asked.load(Ordering::SeqCst), 0);

        // bytes that hash differently are a corrupt file, not an install
        let (bad_url, _) = fake_host("/reward-bad.zip", b"wrong bytes".to_vec());
        let bad = entry(&bad_url, &sha, bytes.len() as u64);
        let err = fetch(&net, &inst, &bad, &mut quiet).unwrap_err();
        assert_eq!(err, t("Файл награды повреждён", &[]));
        // the right hash but the wrong size is corrupt too
        let (small_url, _) = fake_host("/reward-small.zip", bytes.clone());
        let small = entry(&small_url, &sha, bytes.len() as u64 + 1);
        let err = fetch(&net, &inst, &small, &mut quiet).unwrap_err();
        assert_eq!(err, t("Файл награды повреждён", &[]));
        let _ = std::fs::remove_dir_all(&ud);
    }

    /// The window's list carries no file address and no hash: those stay in the core.
    #[test]
    fn the_window_list_is_the_manifest_without_the_download_details() {
        let ud = std::env::temp_dir().join(format!("mm-event-rewards-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ud);
        let body = json!({ "mods": [ { "id": "a", "name": { "en": "A", "ru": "А" }, "kind": "hero", "hero": "x", "slot": "80000",
            "file": GOOD, "preview": "https://cdn.dota2modmanager.com/events/winter/a.webp", "size": 3, "sha256": "a".repeat(64) } ] }).to_string();
        let (url, _) = fake_host("/manifest.json", body.into_bytes());
        let rewards = EventRewards::new(&ud, Some(&url), Box::new(|| 0.0));
        let net = Net::new(|| 0.0);
        let list = rewards.list(&net).unwrap();
        assert_eq!(list[0]["id"], json!("a"));
        assert_eq!(list[0]["hero"], json!("x"));
        assert_eq!(list[0]["slot"], json!("80000"));
        assert_eq!(list[0]["name"]["ru"], json!("А"));
        assert!(list[0].get("file").is_none());
        assert!(list[0].get("sha256").is_none());
        let _ = std::fs::remove_dir_all(&ud);
    }

    /// Two askers of one manifest share the fetch: the second takes the answer the first kept.
    #[test]
    fn concurrent_calls_fetch_once() {
        let ud = std::env::temp_dir().join(format!("mm-event-rewards-turn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ud);
        let body = json!({ "mods": [] }).to_string();
        let (url, asked) = fake_host("/manifest.json", body.into_bytes());
        let rewards = Arc::new(EventRewards::new(&ud, Some(&url), Box::new(|| 0.0)));
        let net = Arc::new(Net::new(|| 0.0));
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (r, n) = (rewards.clone(), net.clone());
                std::thread::spawn(move || r.manifest(&n).unwrap())
            })
            .collect();
        for r in readers {
            r.join().unwrap();
        }
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&ud);
    }
}
