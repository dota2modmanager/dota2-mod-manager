//! Catalog mods a Dota update reached after they were uploaded, said in the mod's window before
//! anybody installs one (the cards say nothing: most such mods keep working). The pre-patch pill in My mods (game/update_impact.rs) says the same of an
//! installed mod, from the player's own disk; this says it of every catalog mod, from the
//! repository's comparison of each Dota build with the one before it.
//!
//! `patch-impact.json` on the catalog-data branch (tools/ops/patch-impact.mjs) holds, per recent
//! build, which catalog mods replace files that build changed or removed. It holds no verdict:
//! whether the mod is older than the build is decided here, against the date the catalog gives
//! the mod's upload. An author who rebuilds after the patch clears the mark the moment the catalog
//! has the new file, with nothing to wait for on this side.
//!
//! Whole-map terrains are not in it: their file is the map, not a set of Valve's paths, and
//! terrain_age.rs marks them by the map's own date.
//!
//! Network: one small file, fetched once per session and kept in userData. Offline, the copy
//! kept last time answers; with none, nothing is said.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

/// Where the comparison is published: the branch the catalog job commits to.
pub const PI_URL: &str =
    "https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/catalog-data/patch-impact.json";

/// The format this reads. A file of another one is ignored, as if there were none.
const FORMAT: i64 = 1;

pub struct PatchImpact {
    pub file: PathBuf,
}

impl PatchImpact {
    pub fn new(user_data: &Path) -> PatchImpact {
        // update-impact.json beside it is the player's own note (game/update_impact.rs)
        PatchImpact { file: user_data.join("catalog-patch-impact.json") }
    }

    /// The copy kept last time, when it is one this reads.
    pub fn load(&self) -> Option<Value> {
        let v: Value = serde_json::from_str(&fs::read_to_string(&self.file).ok()?).ok()?;
        valid(&v).then_some(v)
    }

    /// Fetched text, checked and kept. An answer this cannot read leaves the old copy in place.
    pub fn store(&self, text: &str) -> Result<Value, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !valid(&v) {
            return Err("patch-impact.json: not a format this version reads".into());
        }
        if let Some(d) = self.file.parent() {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        fs::write(&self.file, text).map_err(|e| e.to_string())?;
        Ok(v)
    }
}

fn valid(v: &Value) -> bool {
    v.get("format").and_then(Value::as_i64) == Some(FORMAT) && v.get("builds").is_some_and(Value::is_array)
}

/// One mod's row in a build: how many of its files the build changed and removed, and of the
/// changed, how many were Panorama layouts or scripts and how many models.
#[derive(Debug, Clone, Copy, Default)]
struct Reach {
    changed: i64,
    removed: i64,
    layout: i64,
    models: i64,
}

impl Reach {
    fn join(&mut self, o: Reach) {
        self.changed = self.changed.max(o.changed);
        self.removed = self.removed.max(o.removed);
        self.layout = self.layout.max(o.layout);
        self.models = self.models.max(o.models);
    }

    /// How bad an old copy of these files is, worst first: a layout or script of an older game is
    /// what stopped Dota at start after 7.42 (looks/hud_repatch.rs), and a model of an older game
    /// can lose animations the new one has. The rest (styles, pictures, materials, sounds, files
    /// Valve no longer ships) is usually invisible, and the card says nothing of it.
    fn level(&self) -> u8 {
        if self.layout > 0 {
            2
        } else if self.models > 0 {
            1
        } else {
            0
        }
    }
}

const LEVELS: [&str; 3] = ["minor", "models", "layout"];

/// A build as the file has it: its number, when it shipped, and each mod it reached.
struct Build {
    build: i64,
    at_ms: i64,
    mods: Vec<(String, String, Option<String>, Reach)>,
}

fn builds(impact: &Value) -> Vec<Build> {
    let mut out: Vec<Build> = impact
        .get("builds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let build = b.get("build")?.as_i64()?;
            let at = b.get("date")?.as_str()?.parse::<jiff::Timestamp>().ok()?;
            let mods = b
                .get("mods")?
                .as_array()?
                .iter()
                .filter_map(|m| {
                    let m = m.as_array()?;
                    let text = |i: usize| m.get(i).and_then(Value::as_str).map(str::to_string);
                    let n = |i: usize| m.get(i).and_then(Value::as_i64).unwrap_or(0).max(0);
                    let reach = Reach { changed: n(3), removed: n(4), layout: n(5), models: n(6) };
                    Some((text(0)?, text(1)?, text(2).filter(|s| !s.is_empty()), reach))
                })
                .collect();
            Some(Build { build, at_ms: at.as_millisecond(), mods })
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.build));
    out
}

/// Every mod of a category, flat or in groups, as mods.json has them.
fn mods_of(data: &Value) -> Vec<&Value> {
    match data {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o
            .get("groups")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|g| g.get("mods").and_then(Value::as_array).into_iter().flatten())
            .collect(),
        _ => Vec::new(),
    }
}

/// The key a card knows a mod by (renderer/core/keys.ts, with no look).
fn card_key(cat: &str, name: &str) -> String {
    format!("{cat}|{name}|")
}

/**
 * The marks, by card key: for every catalog mod uploaded before a build that reached its files,
 * the worst such build (`level`: "layout", "models" or "minor"; the newest of equals), how many of
 * the mod's files it changed and removed (the most of any look), the looks it reached, and how
 * many builds since the upload reached the mod.
 *
 * A mod with no upload date in the catalog is never marked: there is nothing to hold the build
 * against, and a wrong "may break" on a working mod costs its author players.
 */
pub fn marks(mods_data: &Value, impact: &Value) -> Value {
    let builds = builds(impact);
    // (category, name) -> per build, newest first: (build, at, reach, looks)
    type PerBuild = (i64, i64, Reach, Vec<String>);
    let mut reached: IndexMap<(String, String), Vec<PerBuild>> = IndexMap::new();
    for b in &builds {
        for (cat, name, look, r) in &b.mods {
            let list = reached.entry((cat.clone(), name.clone())).or_default();
            if list.last().is_none_or(|l| l.0 != b.build) {
                list.push((b.build, b.at_ms, Reach::default(), Vec::new()));
            }
            let l = list.last_mut().expect("pushed above");
            l.2.join(*r);
            if let Some(look) = look {
                l.3.push(look.clone());
            }
        }
    }
    let mut out = Map::new();
    let Some(cats) = mods_data.as_object() else { return Value::Object(out) };
    for (cat, data) in cats {
        for m in mods_of(data) {
            let Some(name) = m.get("name").and_then(Value::as_str) else { continue };
            let Some(list) = reached.get(&(cat.clone(), name.to_string())) else { continue };
            let Some(up_s) = m.pointer("/meta/date").and_then(Value::as_f64).filter(|d| *d > 0.0) else { continue };
            let up_ms = (up_s * 1000.0) as i64;
            let after: Vec<_> = list.iter().filter(|b| b.1 > up_ms).collect();
            // the worst level, and of those the newest build
            let Some(worst) = after.iter().max_by_key(|b| (b.2.level(), b.0)) else { continue };
            out.insert(
                card_key(cat, name),
                json!({
                    "level": LEVELS[usize::from(worst.2.level())],
                    "build": worst.0,
                    "date": worst.1,
                    "uploaded": up_ms,
                    "changed": worst.2.changed,
                    "removed": worst.2.removed,
                    "layout": worst.2.layout,
                    "models": worst.2.models,
                    "looks": worst.3,
                    "builds": after.len(),
                }),
            );
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400.0;
    // 2026-11-20T12:00:00Z
    const BUILD_AT: f64 = 1_795_176_000.0;

    fn impact() -> Value {
        json!({ "format": 1, "last": { "build": 6990, "sha": "x" }, "builds": [
            { "build": 6990, "date": "2026-11-20T12:00:00Z", "mods": [
                ["huds", "Old HUD", null, 14, 2, 0, 0],
                ["heroes", "Fire Lina", "Fire", 3, 0, 0, 1],
                ["heroes", "Fire Lina", "Ice", 5, 1, 0, 0],
                ["huds", "Rebuilt HUD", null, 9, 0],
                ["huds", "Undated", null, 1, 0],
            ]},
            { "build": 6950, "date": "2026-10-01T12:00:00Z", "mods": [
                ["huds", "Old HUD", null, 4, 0, 3, 0],
            ]},
        ]})
    }

    fn catalog() -> Value {
        json!({
            "huds": [
                { "name": "Old HUD", "meta": { "date": BUILD_AT - 90.0 * DAY } },
                { "name": "Rebuilt HUD", "meta": { "date": BUILD_AT + DAY } },
                { "name": "Undated" },
                { "name": "Untouched", "meta": { "date": BUILD_AT - DAY } },
            ],
            "heroes": { "groups": [{ "name": "Lina", "mods": [
                { "name": "Fire Lina", "meta": { "date": BUILD_AT - DAY } },
            ]}]},
        })
    }

    #[test]
    fn an_older_mod_is_marked_with_the_worst_build_that_reached_it() {
        let m = marks(&catalog(), &impact());
        let old = &m["huds|Old HUD|"];
        // 6950 changed three of its layouts; 6990, newer, only its styles: the layouts are the news
        assert_eq!(old["level"], "layout");
        assert_eq!(old["build"], 6950);
        assert_eq!(old["changed"], 4);
        assert_eq!(old["layout"], 3);
        assert_eq!(old["builds"], 2, "both builds came after its upload");
        assert_eq!(old["uploaded"], ((BUILD_AT - 90.0 * DAY) * 1000.0) as i64);
    }

    #[test]
    fn of_equal_builds_the_newest_is_named() {
        let mut i = impact();
        i["builds"][1]["mods"][0] = json!(["huds", "Old HUD", null, 4, 0, 0, 0]);
        let old = &marks(&catalog(), &i)["huds|Old HUD|"];
        assert_eq!(old["level"], "minor");
        assert_eq!(old["build"], 6990);
        assert_eq!(old["changed"], 14);
        assert_eq!(old["removed"], 2);
    }

    #[test]
    fn a_file_of_the_first_shape_reads_as_minor() {
        let i = json!({ "format": 1, "builds": [{ "build": 6990, "date": "2026-11-20T12:00:00Z",
            "mods": [["huds", "Old HUD", null, 2, 0]] }]});
        assert_eq!(marks(&catalog(), &i)["huds|Old HUD|"]["level"], "minor");
    }

    #[test]
    fn a_mod_uploaded_after_the_build_is_not_marked() {
        let m = marks(&catalog(), &impact());
        assert!(m.get("huds|Rebuilt HUD|").is_none());
        assert!(m.get("huds|Untouched|").is_none());
    }

    #[test]
    fn a_mod_with_no_upload_date_is_never_marked() {
        assert!(marks(&catalog(), &impact()).get("huds|Undated|").is_none());
    }

    #[test]
    fn looks_of_one_mod_join_into_one_mark_in_a_grouped_category() {
        let m = marks(&catalog(), &impact());
        let lina = &m["heroes|Fire Lina|"];
        assert_eq!(lina["changed"], 5, "the most of any look");
        assert_eq!(lina["removed"], 1);
        assert_eq!(lina["level"], "models", "one look's model is enough");
        assert_eq!(lina["looks"], json!(["Fire", "Ice"]));
        assert_eq!(lina["builds"], 1);
    }

    #[test]
    fn a_file_of_another_format_marks_nothing() {
        let mut other = impact();
        other["format"] = json!(2);
        let dir = std::env::temp_dir().join(format!("mm-patch-impact-{}", uuid::Uuid::new_v4().simple()));
        let store = PatchImpact::new(&dir);
        assert!(store.store(&other.to_string()).is_err());
        assert!(store.load().is_none(), "nothing was kept");
        let kept = store.store(&impact().to_string()).unwrap();
        assert_eq!(kept, impact());
        assert_eq!(store.load(), Some(impact()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_it_cannot_read_are_skipped_not_fatal() {
        let bad = json!({ "format": 1, "builds": [
            { "build": "x", "date": "2026-11-20T12:00:00Z", "mods": [] },
            { "build": 6991, "date": "not a date", "mods": [["huds", "Old HUD", null, 1, 0]] },
            { "build": 6992, "date": "2026-11-21T12:00:00Z", "mods": [["huds"], 7, ["huds", "Old HUD", null, "?", 1]] },
        ]});
        let m = marks(&catalog(), &bad);
        assert_eq!(m["huds|Old HUD|"]["build"], 6992);
        assert_eq!(m["huds|Old HUD|"]["changed"], 0);
        assert_eq!(m["huds|Old HUD|"]["removed"], 1);
    }
}
