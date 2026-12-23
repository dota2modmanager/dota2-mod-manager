//! What the catalog's account service last answered, kept in userData with the time it was asked,
//! so a start and a mod opened again are not calls (service_rest.rs says what a call costs).
//!
//! One file per answer under `catalog-service/`. An answer about the signed-in person carries a
//! mark of the session it was given to and is read back only by the same one, and all of them are
//! wiped when that session ends. A file that does not read is a file that is not there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::service_rest::{within, DAY_MS};

/// The folder in userData.
pub const DIR: &str = "catalog-service";
/// Keys about the signed-in person start with this.
pub const MINE: &str = "mine-";
/// Keys of people's public pages start with this.
pub const PERSON: &str = "person-";
/// The signed-in person's own page holds the key their numbers are written with: never on disk.
pub const MINE_PAGE: &str = "mine-page";
/// How many people are kept; each page carries its picture.
const MAX_PEOPLE: usize = 200;

fn mark(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// The key of a person's page, by the name or handle it is asked by.
pub fn person_key(who: &str) -> String {
    format!("{PERSON}{}", mark(&who.trim().to_lowercase()))
}

/// Whose an answer is: a mark of the session, never the session itself.
pub fn session_mark(token: &str) -> String {
    mark(token)
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// the service's address: another one, set for a test, has answers of its own
    pub api: String,
    /// `session_mark` of whom it was given to, empty for what everybody may read
    pub who: String,
    pub at: f64,
    pub ttl: f64,
    pub value: Value,
}

impl Entry {
    pub fn fresh(&self, now: f64) -> bool {
        within(self.at, self.ttl, now)
    }

    fn read(file: &Path) -> Option<Entry> {
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        Some(Entry {
            api: v["api"].as_str()?.to_string(),
            who: v["who"].as_str()?.to_string(),
            at: v["at"].as_f64()?,
            ttl: v["ttl"].as_f64()?.min(DAY_MS),
            value: v.get_mut("value")?.take(),
        })
    }

    fn write(&self, file: &Path) {
        let text = json!({ "api": self.api, "who": self.who, "at": self.at, "ttl": self.ttl, "value": self.value });
        // an answer that cannot be kept still serves this run
        let _ = crate::atomic_file::write_file_atomic(file, text.to_string().as_bytes());
    }
}

pub struct Kept {
    dir: PathBuf,
    /// read or written in this run; the files change only under this lock
    mem: Mutex<HashMap<String, Entry>>,
}

impl Kept {
    pub fn new(dir: PathBuf) -> Kept {
        Kept { dir, mem: Mutex::new(HashMap::new()) }
    }

    fn mem(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.mem.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn file(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    fn find<'a>(&self, mem: &'a mut HashMap<String, Entry>, api: &str, who: &str, key: &str) -> Option<&'a mut Entry> {
        if !mem.contains_key(key) {
            mem.insert(key.to_string(), Entry::read(&self.file(key))?);
        }
        mem.get_mut(key).filter(|e| e.api == api && e.who == who)
    }

    /// The answer kept under a key, however old.
    pub fn get(&self, api: &str, who: &str, key: &str) -> Option<Entry> {
        self.find(&mut self.mem(), api, who, key).cloned()
    }

    /// Keep an answer. `still` is asked under the lock `wipe` takes: an answer that comes after its
    /// session ended is not put back.
    pub fn put(&self, key: &str, entry: Entry, still: impl FnOnce() -> bool) {
        let mut mem = self.mem();
        if !still() {
            return;
        }
        if key != MINE_PAGE {
            entry.write(&self.file(key));
        }
        mem.insert(key.to_string(), entry);
        if key.starts_with(PERSON) {
            self.prune(&mut mem);
        }
    }

    /// Change what is kept, leaving the time it was asked.
    pub fn edit(&self, api: &str, who: &str, key: &str, change: impl FnOnce(&mut Value)) {
        let mut mem = self.mem();
        let Some(e) = self.find(&mut mem, api, who, key) else { return };
        change(&mut e.value);
        if key != MINE_PAGE {
            e.write(&self.file(key));
        }
    }

    /// The files whose keys start with `prefix`.
    fn files(&self, prefix: &str) -> Vec<PathBuf> {
        let Ok(dir) = std::fs::read_dir(&self.dir) else { return vec![] };
        dir.flatten().filter(|f| f.file_name().to_string_lossy().starts_with(prefix)).map(|f| f.path()).collect()
    }

    /// Make everything whose key starts with `prefix` old: it is asked again when it is next wanted,
    /// and is still there if the service cannot be had then.
    pub fn expire(&self, prefix: &str) {
        let mut mem = self.mem();
        for f in self.files(prefix) {
            if let Some(key) = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) {
                if !mem.contains_key(key) {
                    if let Some(e) = Entry::read(&f) {
                        mem.insert(key.to_string(), e);
                    }
                }
            }
        }
        for (key, e) in mem.iter_mut().filter(|(k, _)| k.starts_with(prefix)) {
            e.ttl = -DAY_MS;
            if key != MINE_PAGE {
                e.write(&self.file(key));
            }
        }
    }

    /// Drop everything whose key starts with `prefix`; a whole key drops that one.
    pub fn wipe(&self, prefix: &str) {
        let mut mem = self.mem();
        mem.retain(|k, _| !k.starts_with(prefix));
        for f in self.files(prefix) {
            let _ = std::fs::remove_file(f);
        }
    }

    /// The people asked longest ago go first.
    fn prune(&self, mem: &mut HashMap<String, Entry>) {
        let mut files = self.files(PERSON);
        if files.len() <= MAX_PEOPLE {
            return;
        }
        files.sort_by_key(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
        for f in &files[..files.len() - MAX_PEOPLE] {
            if let Some(key) = f.file_stem().and_then(|s| s.to_str()) {
                mem.remove(key);
            }
            let _ = std::fs::remove_file(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(who: &str, value: Value) -> Entry {
        Entry { api: "https://a".into(), who: who.into(), at: 1000.0, ttl: 500.0, value }
    }

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("mm-kept-{}", uuid::Uuid::new_v4().simple()))
    }

    #[test]
    fn an_answer_is_read_back_by_the_next_run_and_only_for_whom_it_was() {
        let dir = temp();
        let k = Kept::new(dir.clone());
        k.put("counts", entry("", json!({ "n": 1 })), || true);
        k.edit("https://a", "", "counts", |v| v["n"] = json!(2));
        k.put("mine-marks", entry("bob", json!("b")), || true);
        k.put(MINE_PAGE, entry("bob", json!({ "statsKey": "s" })), || true);
        let k = Kept::new(dir.clone());
        let e = k.get("https://a", "", "counts").unwrap();
        assert_eq!((e.at, &e.value["n"]), (1000.0, &json!(2)));
        assert!(k.get("https://b", "", "counts").is_none(), "another service's");
        assert!(k.get("https://a", "alice", "mine-marks").is_none(), "another person's");
        assert!(k.get("https://a", "bob", MINE_PAGE).is_none(), "the page with the key is not on disk");
        k.expire(MINE);
        let old = Kept::new(dir.clone()).get("https://a", "bob", "mine-marks").unwrap();
        assert!(!old.fresh(1000.0) && old.value == "b", "old, and still there");
        k.wipe(MINE);
        assert!(k.get("https://a", "bob", "mine-marks").is_none());
        k.put("mine-marks", entry("bob", json!("late")), || false);
        assert!(Kept::new(dir.clone()).get("https://a", "bob", "mine-marks").is_none());
        std::fs::write(dir.join("counts.json"), "{\"api\":\"https://a\",").unwrap();
        assert!(Kept::new(dir.clone()).get("https://a", "", "counts").is_none(), "a broken file is no file");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_clock_moved_either_way_does_not_keep_an_answer_for_good() {
        let e = entry("", json!(1));
        assert!(e.fresh(1499.0) && !e.fresh(1500.0));
        assert!(e.fresh(0.0), "a small correction");
        assert!(!e.fresh(1000.0 - 2.0 * crate::service_rest::CLOCK_SLACK_MS));
    }

    #[test]
    fn people_are_kept_up_to_a_number() {
        let dir = temp();
        let k = Kept::new(dir.clone());
        for i in 0..MAX_PEOPLE + 3 {
            k.put(&person_key(&format!("p{i}")), entry("", json!(i)), || true);
        }
        assert_eq!(k.files(PERSON).len(), MAX_PEOPLE);
        assert_eq!(person_key(" HrDq "), person_key("hrdq"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
