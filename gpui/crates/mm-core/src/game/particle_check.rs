//! The particle functions the current game still has (report M8M75J). A compiled particle
//! instantiates its initializers, operators and renderers by class name; a patch can take a class
//! away (C_INIT_RandomLifeTime was one), and a particle that still names it stays invisible or
//! crashes the game that loads it. The class names in the game's own particles say what is still
//! there: an enabled mod whose particles name one outside that set is marked, and the mark goes
//! into the early-exit suspects the window reads. The app's own generated paks are not marked:
//! an old one is rebuilt by its generator (generated_pak.rs), not left to the player to switch off.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde_json::{json, Value};

use crate::library::Library;

/// The factory lists of a compiled particle: each item names the class it instantiates.
const LISTS: [&str; 7] = [
    "m_Renderers",
    "m_Operators",
    "m_Initializers",
    "m_Emitters",
    "m_ForceGenerators",
    "m_Constraints",
    "m_PreEmissionOperators",
];

/// A scan that read fewer of the game's own particles than this is not trusted: an empty or
/// mid-update pak01 would flag every mod against a partial set, and the next pass looks again.
const MIN_VANILLA: usize = 1000;

fn is_particle(path: &str) -> bool {
    path.to_lowercase().ends_with(".vpcf_c")
}

/// The class names a compiled particle's functions instantiate; None when the bytes are not a
/// particle the readers know.
pub fn classes_in(file: &[u8]) -> Option<Vec<String>> {
    let data = crate::resource::data(file, "DATA", 0).ok()?;
    let kv = crate::kv3::read(data).ok()?;
    let mut out: Vec<String> = Vec::new();
    for list in LISTS {
        for f in kv.root.get(list).map(crate::kv3::Node::items).unwrap_or(&[]) {
            if let Some(c) = f.get("_class").and_then(crate::kv3::Node::as_str) {
                if !out.iter().any(|have| have == c) {
                    out.push(c.to_string());
                }
            }
        }
    }
    Some(out)
}

/// The particle's classes that `known` does not hold; None when the bytes are not a particle.
fn missing(file: &[u8], known: &HashSet<String>) -> Option<Vec<String>> {
    Some(classes_in(file)?.into_iter().filter(|c| !known.contains(c)).collect())
}

/// The game's own particles' classes, and how many particles read.
fn scan_vanilla(game: &Path) -> Option<(HashSet<String>, usize)> {
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok()?;
    let (mut classes, mut read) = (HashSet::new(), 0);
    for p in ix.paths() {
        let low = p.to_lowercase();
        if !low.starts_with("particles/") || !low.ends_with(".vpcf_c") {
            continue;
        }
        if let Ok(Some(data)) = ix.read(p) {
            if let Some(found) = classes_in(&data) {
                read += 1;
                classes.extend(found);
            }
        }
    }
    Some((classes, read))
}

/// The set of particle classes the game on disk has, cached by the game's build like terrain_age
/// caches by its map: the scan reads every particle the game has, so it runs once per patch.
pub struct ParticleCheck {
    pub game: Option<PathBuf>,
    pub store_file: Option<PathBuf>,
}

impl ParticleCheck {
    /// The classes the current build has; None with no game to read or a scan not trusted.
    pub fn known(&self) -> Option<HashSet<String>> {
        let game = self.game.as_deref()?;
        let build = crate::patch_watch::game_stamp(Some(game))?;
        if let Some(set) = self.cached(&build) {
            return Some(set);
        }
        let (classes, read) = scan_vanilla(game)?;
        if read < MIN_VANILLA {
            return None;
        }
        self.save(&build, &classes);
        Some(classes)
    }

    fn cached(&self, build: &str) -> Option<HashSet<String>> {
        let store = self.load();
        if store.get("build").and_then(Value::as_str) != Some(build) {
            return None;
        }
        Some(store.get("classes")?.as_array()?.iter().map(crate::js::string).collect())
    }

    fn load(&self) -> serde_json::Map<String, Value> {
        self.store_file
            .as_ref()
            .and_then(|f| fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    fn save(&self, build: &str, classes: &HashSet<String>) {
        if let Some(f) = &self.store_file {
            let mut sorted: Vec<&String> = classes.iter().collect();
            sorted.sort();
            // next time, if it does not go now
            let _ = fs::write(f, crate::js::stringify(&json!({ "build": build, "classes": sorted }), " "));
        }
    }
}

/// By record id, for each enabled mod the player put on whose compiled particles name a class the
/// game no longer has: the file and the classes. The app's own generated paks are left out.
pub fn flag_records(records: &[Value], lang: &Path, known: &HashSet<String>) -> IndexMap<String, Value> {
    let dir_vpk = regex::Regex::new(r"(?i)_dir\.vpk$").expect("a fixed pattern");
    let mut out = IndexMap::new();
    for rec in records {
        if rec.get("enabled") == Some(&Value::Bool(false)) || crate::js::truthy(&rec["generated"]) {
            continue;
        }
        let id = rec.get("id").map(crate::js::string).unwrap_or_default();
        let mut found: Vec<Value> = Vec::new();
        for f in crate::overlays::files_of(rec.get("files").unwrap_or(&Value::Null)) {
            if f.root != "lang" || !dir_vpk.is_match(&f.rel_path) {
                continue;
            }
            let Ok(ix) = crate::vpk_shared::shared_index(&lang.join(&f.rel_path)) else { continue };
            for p in ix.paths() {
                if !is_particle(p) {
                    continue;
                }
                let Ok(Some(data)) = ix.read(p) else { continue };
                let Some(gone) = missing(&data, known) else { continue };
                if !gone.is_empty() {
                    found.push(json!({ "file": p, "classes": gone }));
                }
            }
        }
        if !found.is_empty() {
            out.insert(id, json!(found));
        }
    }
    out
}

/// The library's marks brought in step with what was found: a flagged record carries its files
/// and classes, a clean one loses the mark. The names of the newly flagged, for the log.
pub fn mark(lib: &mut Library, flags: &IndexMap<String, Value>) -> Vec<String> {
    let mut newly = Vec::new();
    for rec in lib.list().to_vec() {
        let id = rec.get("id").cloned().unwrap_or(Value::Null);
        let key = crate::js::string(&id);
        let had = rec.get("staleParticles").filter(|v| crate::js::truthy(v));
        match (flags.get(&key), had) {
            (Some(f), Some(h)) if *f == *h => {}
            (Some(f), _) => {
                let _ = lib.update(&id, &json!({ "staleParticles": f }), None);
                if had.is_none() {
                    let name = rec.get("name").map(crate::js::string).unwrap_or_default();
                    newly.push(if name.is_empty() { key } else { name });
                }
            }
            (None, Some(_)) => {
                let _ = lib.drop_fields(&id, &["staleParticles"], None);
            }
            (None, None) => {}
        }
    }
    newly
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::{Block, Node, Value as Kv};

    fn list(names: &[&str]) -> Node {
        let items = names
            .iter()
            .map(|n| {
                let mut m = indexmap::IndexMap::new();
                m.insert("_class".into(), Node::new(Kv::Str((*n).into())));
                Node::new(Kv::Object(m.into()))
            })
            .collect();
        Node::new(Kv::Array { items, element: None, ty: 8 })
    }

    /// A compiled particle's bytes, with these initializers and operators in it.
    fn particle(initializers: &[&str], operators: &[&str]) -> Vec<u8> {
        let mut root = indexmap::IndexMap::new();
        root.insert("m_Initializers".into(), list(initializers));
        root.insert("m_Operators".into(), list(operators));
        let data = crate::kv3::write(&Block::made(Node::new(Kv::Object(root.into())))).unwrap();
        crate::resource::made(&[("DATA", data)])
    }

    #[test]
    fn a_particles_classes_are_read_out_of_its_factory_lists() {
        let file = particle(&["C_INIT_RandomLifeTime", "C_INIT_Known"], &["C_OP_Known", "C_OP_Known"]);
        // the factory lists in order, each class once
        assert_eq!(
            classes_in(&file),
            Some(vec!["C_OP_Known".into(), "C_INIT_RandomLifeTime".into(), "C_INIT_Known".into()])
        );
        assert_eq!(classes_in(b"not a particle"), None);
    }

    /// A game folder with a pak01 of `count` particles, all knowing C_INIT_Known, and a steam.inf.
    fn made_game(dir: &Path, build: &str, count: usize) -> PathBuf {
        let game = dir.join("game");
        fs::create_dir_all(game.join("dota")).unwrap();
        fs::write(game.join("dota").join("steam.inf"), format!("ClientVersion={build}\n")).unwrap();
        let entries: Vec<_> = (0..count)
            .map(|i| crate::vpk::entry_at(&format!("particles/p{i}.vpcf_c"), particle(&["C_INIT_Known"], &[]).into()))
            .collect();
        fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&entries)).unwrap();
        game
    }

    #[test]
    fn the_class_set_is_scanned_once_per_build_and_trusts_no_small_pak() {
        let ud = std::env::temp_dir().join(format!("mm-particles-{}", uuid::Uuid::new_v4().simple()));
        let store = ud.join("particle-classes.json");

        // a pak01 too small to trust: no set, and nothing cached
        let small = made_game(&ud.join("small"), "100", 5);
        let check = ParticleCheck { game: Some(small.clone()), store_file: Some(store.clone()) };
        assert!(check.known().is_none());
        assert!(!store.exists());

        // the full scan: the game's classes, cached under the build
        let game = made_game(&ud.join("full"), "100", MIN_VANILLA);
        let check = ParticleCheck { game: Some(game.clone()), store_file: Some(store.clone()) };
        let known = check.known().unwrap();
        assert!(known.contains("C_INIT_Known"));
        assert!(store.exists());
        // the scan is not run again: the set comes from the cache even with the pak gone
        fs::remove_file(game.join("dota").join("pak01_dir.vpk")).unwrap();
        assert_eq!(check.known().unwrap(), known);
        // another build is another scan
        fs::write(game.join("dota").join("steam.inf"), "ClientVersion=101\n").unwrap();
        assert!(check.known().is_none(), "no pak01 to scan for the new build");

        let _ = fs::remove_dir_all(&ud);
    }

    #[test]
    fn a_mod_with_a_gone_class_is_marked_and_a_clean_one_is_not() {
        let ud = std::env::temp_dir().join(format!("mm-particle-marks-{}", uuid::Uuid::new_v4().simple()));
        let game = made_game(&ud.join("game"), "100", MIN_VANILLA);
        let inst = crate::installer::Installer::new(Some(game.clone()), "russian");
        let lang = inst.lang_folder().unwrap();
        fs::create_dir_all(&lang).unwrap();
        let pak = crate::vpk::build(&[
            crate::vpk::entry_at(
                "particles/bad.vpcf_c",
                particle(&["C_INIT_RandomLifeTime", "C_INIT_Known"], &[]).into(),
            ),
            crate::vpk::entry_at("particles/good.vpcf_c", particle(&["C_INIT_Known"], &["C_OP_Known"]).into()),
            crate::vpk::entry_at("panorama/layout/play.vxml_c", b"layout".to_vec().into()),
        ]);
        fs::write(lang.join("pak02_dir.vpk"), &pak).unwrap();

        let mut lib = crate::library::Library::new(&ud);
        let rec = json!({ "name": "Bad", "categoryId": "imported", "files": [{ "root": "lang", "relPath": "pak02_dir.vpk" }] });
        let id = lib.add(&rec, None).unwrap()["id"].clone();
        let off = lib.add(&rec, None).unwrap()["id"].clone();
        lib.set_enabled(&off, false, None).unwrap();
        let own = lib.add(&rec, None).unwrap()["id"].clone();
        lib.update(&own, &json!({ "generated": { "music": true } }), None).unwrap();

        let known: HashSet<String> = ["C_INIT_Known", "C_OP_Known"].into_iter().map(str::to_string).collect();
        let flags = flag_records(lib.list(), &lang, &known);
        assert_eq!(flags.len(), 1, "only the enabled mod of the player is flagged");
        assert_eq!(
            flags[&crate::js::string(&id)],
            json!([{ "file": "particles/bad.vpcf_c", "classes": ["C_INIT_RandomLifeTime"] }])
        );

        assert_eq!(mark(&mut lib, &flags), vec!["Bad".to_string()]);
        assert_eq!(lib.find(&id).unwrap()["staleParticles"], flags[&crate::js::string(&id)]);
        // a second pass with the same findings changes nothing
        assert!(mark(&mut lib, &flags).is_empty());
        // the mod rebuilt or off: the mark goes
        assert!(mark(&mut lib, &IndexMap::new()).is_empty());
        assert!(lib.find(&id).unwrap().get("staleParticles").is_none());

        let _ = fs::remove_dir_all(&ud);
    }
}
