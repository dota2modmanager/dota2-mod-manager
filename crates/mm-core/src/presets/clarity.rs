//! The Clarity profile: one press for a weak computer or a clean picture, and one press back.
//!
//! It is not a preset, on purpose. A preset is the whole state: applying one switches off every
//! mod it does not name, so a "lighter game" preset would take the player's HUD, courier and
//! announcer with it. This one adds to what is there and keeps a note of exactly what it added,
//! so going back undoes that and nothing else.
//!
//! What it puts on: the catalog's optimization mods that the low-end players download most, the
//! plain shader, and Optimization (map_decor.rs) at its last level of detail, "minimal" in
//! renderer/catalog/decor/levels.ts: everything the map can lose short of its look. The dusk and
//! the dark are a look, not a cost, and the trees keep their shape: the map window decides those.
//!
//! What it leaves alone: Dota's own video settings. video.txt is the game's, rewritten by it on
//! exit, and the app only reads it (video_settings.rs); the window shows which of them cost the
//! most instead.
//!
//! The note is user_data/clarity.json. Going back trusts it only as far as My mods still agrees:
//! a mod the profile installed and the player has removed since is not looked for, and an
//! Optimization the player has set by hand since is left as they set it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// The catalog mods it puts on, by category and name. Picked from the catalog's download counts
/// (2026-11-29): the optimization mods are the most taken per mod in the whole catalog.
pub const MODS: [(&str, &str); 3] = [
    ("optimization", "No Unnecessary Models"),
    ("optimization", "No Unnecessary Map Effects"),
    ("shaders", "Simple Minify Shader"),
];

/// Optimization's groups at its "minimal" level (levels.ts, test/opt-levels.test.ts).
pub const GROUPS: [&str; 12] = [
    "critters",
    "grass",
    "stains",
    "rocks",
    "waterfalls",
    "river",
    "mapFx",
    "rays",
    "fires",
    "courierFx",
    "eventFx",
    "weather",
];

/// Categories where two mods on at once fight over the same files: the profile's own steps aside
/// for the player's rather than win by its slot.
const ONE_AT_A_TIME: [&str; 1] = ["shaders"];

pub fn file(user_data: &Path) -> PathBuf {
    user_data.join("clarity.json")
}

/// A bundled mod as My mods has it now.
#[derive(Debug, Clone, PartialEq)]
pub enum Have {
    Absent,
    /// installed and switched off: its record's id
    Off(String),
    On,
    /// inside the shared pack (owner_packs.rs): it is there, and the pack is not the profile's to touch
    Packed,
}

impl Have {
    pub fn word(&self) -> &'static str {
        match self {
            Have::Absent => "absent",
            Have::Off(_) => "off",
            Have::On => "on",
            Have::Packed => "packed",
        }
    }
}

fn on(rec: &Value) -> bool {
    rec.get("enabled") != Some(&Value::Bool(false))
}

fn id(rec: &Value) -> Option<String> {
    rec.get("id").and_then(Value::as_str).map(str::to_string)
}

/// A library record found by its catalog key, and whether the shared pack holds it, as Have.
pub fn have(rec: Option<&Value>, packed: bool) -> Have {
    match rec {
        Some(r) if on(r) => Have::On,
        Some(r) => id(r).map_or(Have::On, Have::Off),
        None if packed => Have::Packed,
        None => Have::Absent,
    }
}

/// Another mod of a one-at-a-time category that is on now, by name: the bundled one waits for it.
pub fn taken_by(lib: &[Value], category: &str, name: &str) -> Option<String> {
    if !ONE_AT_A_TIME.contains(&category) {
        return None;
    }
    lib.iter()
        .filter(|r| r.get("categoryId").and_then(Value::as_str) == Some(category) && on(r))
        .filter(|r| r.get("name").and_then(Value::as_str) != Some(name))
        .find_map(|r| r.get("name").and_then(Value::as_str).map(str::to_string))
}

/// Optimization's record in My mods (map_decor.rs keeps one): its id, its groups, on or off.
pub fn decor_record(lib: &[Value]) -> Option<(String, Vec<String>, bool)> {
    let rec = lib.iter().find(|r| r.get("generated").and_then(|g| g.get("decor")).is_some_and(Value::is_array))?;
    let groups = rec["generated"]["decor"].as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
    Some((id(rec)?, groups, on(rec)))
}

/// The groups Optimization should take with the profile on: what it took before, and the
/// profile's, each once, in the window's order. None when it already takes them all and is on.
pub fn decor_target(now: Option<(&[String], bool)>) -> Option<Vec<String>> {
    let had: BTreeSet<&str> = now.map(|(g, _)| g.iter().map(String::as_str).collect()).unwrap_or_default();
    let enabled = now.is_some_and(|(_, e)| e);
    if enabled && GROUPS.iter().all(|g| had.contains(g)) {
        return None;
    }
    let want: Vec<String> = crate::map_optimize::GROUPS
        .iter()
        .filter(|g| had.contains(*g) || GROUPS.contains(g))
        .map(|g| g.to_string())
        .collect();
    Some(want)
}

fn same_groups(a: &[String], b: &[String]) -> bool {
    a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

/// The note of what the profile changed. `decor.before` is Optimization as it was (null: there was
/// none), `decor.after` the groups the profile left it with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub at: f64,
    pub installed: Vec<String>,
    pub switched_on: Vec<String>,
    pub decor: Option<DecorChange>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecorChange {
    pub before: Option<(Vec<String>, bool)>,
    pub after: Vec<String>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

impl Note {
    pub fn is_empty(&self) -> bool {
        self.installed.is_empty() && self.switched_on.is_empty() && self.decor.is_none()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "at": crate::js::json_number(self.at),
            "installed": self.installed,
            "switchedOn": self.switched_on,
            "decor": self.decor.as_ref().map(|d| json!({
                "before": d.before.as_ref().map(|(g, e)| json!({ "groups": g, "enabled": e })),
                "after": d.after,
            })),
        })
    }

    /// A note as written; anything else (another version, a hand-edited file) is no note, and the
    /// profile then reads as not applied rather than going back on a guess.
    pub fn of_json(v: &Value) -> Option<Note> {
        if v.get("version").and_then(Value::as_f64) != Some(1.0) {
            return None;
        }
        let decor = v.get("decor").filter(|d| d.is_object()).map(|d| DecorChange {
            before: d
                .get("before")
                .filter(|b| b.is_object())
                .map(|b| (strings(b.get("groups")), b.get("enabled") != Some(&Value::Bool(false)))),
            after: strings(d.get("after")),
        });
        Some(Note {
            at: v.get("at").and_then(Value::as_f64).unwrap_or(0.0),
            installed: strings(v.get("installed")),
            switched_on: strings(v.get("switchedOn")),
            decor,
        })
    }

    pub fn read(user_data: &Path) -> Option<Note> {
        let text = std::fs::read_to_string(file(user_data)).ok()?;
        Note::of_json(&serde_json::from_str(&text).ok()?)
    }

    pub fn write(&self, user_data: &Path) -> Result<(), String> {
        let f = file(user_data);
        if self.is_empty() {
            return match std::fs::remove_file(&f) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        crate::patcher::write_atomic(&f, crate::js::stringify(&self.to_json(), "  ").as_bytes())
    }
}

/// One step of going back.
#[derive(Debug, Clone, PartialEq)]
pub enum Back {
    Remove(String),
    SwitchOff(String),
    /// Optimization put back to the groups it had, switched off again when it was off
    Decor {
        groups: Vec<String>,
        enabled: bool,
    },
    /// Optimization removed: there was none before the profile
    DecorRemove(String),
}

/// What going back does, from the note and My mods as they are now. The second list is what it
/// leaves, by the record's id or "decor": changed by the player since.
pub fn going_back(note: &Note, lib: &[Value]) -> (Vec<Back>, Vec<String>) {
    let find = |id: &str| lib.iter().find(|r| r.get("id").and_then(Value::as_str) == Some(id));
    let mut steps = Vec::new();
    let mut left = Vec::new();
    for i in &note.installed {
        if find(i).is_some() {
            steps.push(Back::Remove(i.clone()));
        }
    }
    for i in &note.switched_on {
        match find(i) {
            Some(r) if on(r) => steps.push(Back::SwitchOff(i.clone())),
            Some(_) => {}
            None => {}
        }
    }
    if let Some(d) = &note.decor {
        match decor_record(lib) {
            Some((rid, now, _)) if same_groups(&now, &d.after) => match &d.before {
                // a record of only the dark look (from before it moved to the map) has nothing
                // Optimization can be put back to: decor:install refuses it, so the profile's goes
                Some((groups, enabled)) if groups.iter().any(|g| !crate::map_make::LOOKS.contains(&g.as_str())) => {
                    steps.push(Back::Decor { groups: groups.clone(), enabled: *enabled })
                }
                _ => steps.push(Back::DecorRemove(rid)),
            },
            // set by hand since, or removed: the player's now
            Some(_) => left.push("decor".into()),
            None => {}
        }
    }
    (steps, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: &str, cat: &str, name: &str, enabled: bool) -> Value {
        json!({ "id": id, "categoryId": cat, "name": name, "enabled": enabled })
    }

    fn decor(id: &str, groups: &[&str], enabled: bool) -> Value {
        json!({ "id": id, "categoryId": "optimization", "name": "Оптимизация", "enabled": enabled,
            "generated": { "decor": groups } })
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_groups_are_the_minimal_level_and_a_known_group_each() {
        assert!(GROUPS.iter().all(|g| crate::map_optimize::GROUPS.contains(g)));
        assert!(!GROUPS.iter().any(|g| crate::map_make::LOOKS.contains(g)), "the dark look is the map window's");
        assert!(!GROUPS.contains(&"trees") && !GROUPS.contains(&"treesSimple"), "the trees keep their shape");
    }

    #[test]
    fn a_mod_reads_as_absent_off_on_or_packed() {
        assert_eq!(have(None, false), Have::Absent);
        assert_eq!(have(None, true), Have::Packed);
        assert_eq!(have(Some(&rec("a", "shaders", "x", true)), false), Have::On);
        assert_eq!(have(Some(&rec("a", "shaders", "x", false)), false), Have::Off("a".into()));
    }

    #[test]
    fn the_plain_shader_waits_for_another_shader_that_is_on() {
        let lib = vec![rec("1", "shaders", "Wave Purple", true), rec("2", "shaders", "Cartoon Shader", false)];
        assert_eq!(taken_by(&lib, "shaders", "Simple Minify Shader").as_deref(), Some("Wave Purple"));
        assert_eq!(taken_by(&lib[1..], "shaders", "Simple Minify Shader"), None, "an off one is no obstacle");
        assert_eq!(taken_by(&lib, "optimization", "No Unnecessary Models"), None, "optimization mods stack");
    }

    #[test]
    fn optimization_keeps_what_it_took_and_adds_the_profiles_groups() {
        let all = decor_target(None).unwrap();
        assert_eq!(all, s(&GROUPS), "none before: the minimal level, in the window's order");
        let with_trees = decor_target(Some((&s(&["treesSimple", "dark"]), true))).unwrap();
        assert!(with_trees.contains(&"treesSimple".into()) && with_trees.contains(&"dark".into()));
        assert_eq!(with_trees.len(), GROUPS.len() + 2);
        assert_eq!(decor_target(Some((&s(&GROUPS), true))), None, "all of them already, and on");
        assert_eq!(decor_target(Some((&s(&GROUPS), false))), Some(s(&GROUPS)), "off: put on again");
    }

    #[test]
    fn a_note_survives_the_file_and_a_foreign_one_is_no_note() {
        let note = Note {
            at: 5.0,
            installed: s(&["a"]),
            switched_on: s(&["b"]),
            decor: Some(DecorChange { before: Some((s(&["grass"]), false)), after: s(&GROUPS) }),
        };
        assert_eq!(Note::of_json(&note.to_json()), Some(note.clone()));
        let none = Note { decor: Some(DecorChange { before: None, after: s(&["grass"]) }), ..Note::default() };
        assert_eq!(Note::of_json(&none.to_json()), Some(none));
        assert_eq!(Note::of_json(&json!({ "version": 2 })), None);
        assert_eq!(Note::of_json(&json!("x")), None);

        let dir = std::env::temp_dir().join(format!("mm-clarity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        note.write(&dir).unwrap();
        assert_eq!(Note::read(&dir), Some(note));
        Note::default().write(&dir).unwrap();
        assert!(!file(&dir).exists(), "an empty note is no file");
        Note::default().write(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn going_back_undoes_what_the_profile_did_and_nothing_since() {
        let note = Note {
            at: 1.0,
            installed: s(&["new", "gone"]),
            switched_on: s(&["was-off", "off-again"]),
            decor: Some(DecorChange { before: None, after: s(&GROUPS) }),
        };
        let lib = vec![
            rec("new", "optimization", "No Unnecessary Models", true),
            rec("was-off", "shaders", "Simple Minify Shader", true),
            rec("off-again", "optimization", "No Unnecessary Map Effects", false),
            decor("d", &GROUPS, true),
        ];
        let (steps, left) = going_back(&note, &lib);
        assert_eq!(
            steps,
            vec![Back::Remove("new".into()), Back::SwitchOff("was-off".into()), Back::DecorRemove("d".into())]
        );
        assert!(left.is_empty());
    }

    #[test]
    fn optimization_goes_back_to_its_groups_unless_the_player_changed_it() {
        let before = Some((s(&["grass", "dark"]), false));
        let note = Note { decor: Some(DecorChange { before: before.clone(), after: s(&GROUPS) }), ..Note::default() };
        let mut reversed: Vec<&str> = GROUPS.to_vec();
        reversed.reverse();
        let (steps, _) = going_back(&note, &[decor("d", &reversed, true)]);
        assert_eq!(steps, vec![Back::Decor { groups: s(&["grass", "dark"]), enabled: false }], "order does not matter");
        let (steps, left) = going_back(&note, &[decor("d", &["grass"], true)]);
        assert!(steps.is_empty());
        assert_eq!(left, vec!["decor".to_string()]);
        let (steps, left) = going_back(&note, &[]);
        assert!(steps.is_empty() && left.is_empty(), "removed by the player: nothing to do");
    }

    #[test]
    fn optimization_of_only_the_dark_look_is_removed_rather_than_put_back() {
        // decor:install refuses a record of looks alone, so putting it back would fail every time
        let note = Note {
            decor: Some(DecorChange { before: Some((s(&["dark"]), true)), after: s(&GROUPS) }),
            ..Note::default()
        };
        let (steps, left) = going_back(&note, &[decor("d", &GROUPS, true)]);
        assert_eq!(steps, vec![Back::DecorRemove("d".into())]);
        assert!(left.is_empty());
    }
}
