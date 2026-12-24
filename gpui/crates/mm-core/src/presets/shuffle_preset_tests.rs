//! Shuffle lists in a preset (shuffle_preset.rs): saved, applied, and asked about when the Presets
//! screen says which preset you are in.

use super::*;
use crate::presets_service::{apply_preset, preset_state};
use crate::shuffle_state::{set_member, set_switch};
use serde_json::json;

const AXE: &str = "hero:item:axe:";
const COURIER: &str = "slot:courier";
const WEATHER: &str = "slot:weather";

struct Stand {
    dir: std::path::PathBuf,
    settings: Settings,
    library: Library,
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn look(id: &str) -> Value {
    json!({ "id": id, "hero": "item:axe:", "name": id, "at": 0,
            "picks": [{ "slot": "item:axe:head", "itemId": id, "name": id }] })
}

fn put_on(library: &mut Library, slot: &str, item: &str) -> Result<(), String> {
    crate::schema_cosmetics::pick_cosmetic(library, slot, item, Some(item), None, "").map(|_| ())
}

impl Stand {
    fn new() -> Stand {
        let dir = std::env::temp_dir().join(format!("mm-shuffle-preset-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut settings, library) = (Settings::new(&dir), Library::new(&dir));
        settings.set("itemLooks", json!([look("1"), look("2"), look("3")])).unwrap();
        Stand { dir, settings, library }
    }
    fn pick(&mut self, slot: &str, item: &str) {
        put_on(&mut self.library, slot, item).unwrap();
    }
    fn on(&self, slot: &str) -> String {
        worn_by(self.library.list(), &group_of_slot(slot))
    }
    fn list(&mut self, group: &str, on: bool, ids: &[&str]) {
        let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        set_member(&mut self.settings, self.library.list(), group, &ids, true).unwrap();
        set_switch(&mut self.settings, self.library.list(), group, on).unwrap();
    }
    fn groups(&mut self) -> Value {
        shown(&current_groups(&mut self.settings, self.library.list()))
    }
    /// as presets:save does
    fn save(&mut self, name: &str) -> Value {
        self.library.save_preset(&json!(name), None).unwrap();
        let id = self.library.list_presets().iter().find(|p| p["name"] == name).unwrap()["id"].clone();
        keep_lists(&mut self.settings, &mut self.library, &id).unwrap();
        self.library.get_preset(&id).unwrap().clone()
    }
    /// as presets:apply does, with a build that is written
    fn apply(&mut self, preset: &Value, looks: bool) {
        let inst = crate::installer::Installer::new(None, "russian");
        let mut pick =
            |lib: &mut Library, p: &Value| put_on(lib, p["slot"].as_str().unwrap(), p["itemId"].as_str().unwrap());
        let out = apply_preset(&mut self.library, &inst, Some(&mut self.settings), preset, looks, &mut pick).unwrap();
        assert_eq!(out.errors, Vec::<String>::new());
        if out.looks {
            apply_lists(&mut self.settings, &self.library, preset).unwrap();
        }
    }
    fn state(&self, preset: &Value) -> Value {
        preset_state(&self.library, Some(&self.settings), preset).unwrap()
    }
}

fn listed(ids: &[&str], on: bool) -> Value {
    json!({ "ids": ids, "on": on })
}

#[test]
fn a_preset_saves_every_list_with_its_switch_and_brings_each_back() {
    let mut s = Stand::new();
    s.pick("courier", "10");
    s.pick("weather", "20");
    s.list(COURIER, true, &["10", "11"]);
    s.list(WEATHER, false, &["20", "21"]);
    let preset = s.save("Both");
    let lists = json!({ COURIER: listed(&["10", "11"], true), WEATHER: listed(&["20", "21"], false) });
    assert_eq!(preset["shuffle"], lists, "and not what each wore, which is this machine's");
    s.list(COURIER, false, &["12"]);
    s.pick("weather", "21");
    s.list(WEATHER, true, &["22"]);
    s.apply(&preset, true);
    assert_eq!((s.groups(), s.on("weather")), (lists, "20".into()));
}

#[test]
fn a_look_with_no_list_keeps_the_list_off_and_what_the_preset_does_not_name_loses_it() {
    let mut s = Stand::new();
    s.pick("courier", "10");
    s.pick("item:axe:head", "1");
    let preset = s.save("No lists");
    s.list(COURIER, true, &["10", "11"]);
    s.list(AXE, true, &["1", "2"]);
    s.pick("weather", "20");
    s.list(WEATHER, true, &["20", "21"]);
    s.apply(&preset, true);
    assert_eq!(s.groups(), json!({ COURIER: listed(&["10", "11"], false), AXE: listed(&["1", "2"], false) }));
    assert_eq!(s.on("weather"), "", "and its look goes off, as it always has");
    s.apply(&json!({ "id": "bare", "name": "Bare", "mods": [], "picks": [] }), true);
    assert_eq!(s.groups(), json!({}));
}

#[test]
fn a_list_saved_with_no_look_on_is_still_the_presets() {
    let mut s = Stand::new();
    s.list(COURIER, false, &["10", "11"]);
    let preset = s.save("Ready");
    s.list(COURIER, false, &["12"]);
    s.apply(&preset, true);
    assert_eq!(s.groups(), json!({ COURIER: listed(&["10", "11"], false) }));
}

#[test]
fn a_preset_from_before_looks_and_one_with_the_looks_blocked_touch_no_list() {
    let mut s = Stand::new();
    s.pick("weather", "20");
    let preset = s.save("Weather only");
    s.pick("courier", "10");
    s.list(COURIER, true, &["10", "11"]);
    let lists = s.groups();
    s.apply(&preset, false);
    assert_eq!(s.groups(), lists);
    let mut old = preset;
    old.as_object_mut().unwrap().shift_remove("picks");
    old.as_object_mut().unwrap().shift_remove("shuffle");
    s.apply(&old, true);
    assert_eq!(s.groups(), lists);
}

#[test]
fn a_received_preset_has_no_lists_and_switches_off_what_was_on() {
    let mut s = Stand::new();
    s.pick("courier", "10");
    s.list(COURIER, true, &["10", "11"]);
    let picks = json!([{ "slot": "courier", "itemId": "12", "name": "12", "effectId": "" }]);
    s.apply(&json!({ "id": "r", "name": "From a friend", "mods": [], "picks": picks }), true);
    assert_eq!((s.groups(), s.on("courier")), (json!({ COURIER: listed(&["10", "11"], false) }), "12".into()));
}

#[test]
fn a_preset_stays_the_one_you_are_in_while_its_shuffle_changes_the_look() {
    let mut s = Stand::new();
    s.pick("courier", "10");
    s.pick("item:axe:head", "1");
    s.list(COURIER, true, &["10", "11"]);
    s.list(AXE, true, &["1", "2"]);
    let preset = s.save("Shuffling");
    assert_eq!(s.state(&preset), json!("active"));
    // a roll: another look on, and the list told that this is what it wears now
    s.pick("courier", "11");
    s.list(COURIER, true, &[]);
    s.pick("item:axe:head", "2");
    s.list(AXE, true, &[]);
    assert_eq!(s.state(&preset), json!("active"));
}

#[test]
fn a_list_changed_a_switch_flipped_or_a_shuffle_it_did_not_save_means_it_is_not() {
    let mut s = Stand::new();
    s.pick("courier", "10");
    s.pick("weather", "20");
    s.list(COURIER, true, &["10", "11"]);
    let preset = s.save("Couriers");
    s.list(COURIER, true, &["12"]);
    assert_eq!(s.state(&preset), Value::Null, "another look in the list");
    let again = s.save("Couriers");
    s.list(COURIER, false, &[]);
    assert_eq!(s.state(&again), Value::Null, "the switch flipped");
    s.list(COURIER, true, &[]);
    assert_eq!(s.state(&again), json!("active"));
    s.list(WEATHER, true, &["20", "21"]);
    assert_eq!(s.state(&again), Value::Null, "a shuffle the preset did not save");
    s.list(WEATHER, false, &[]);
    assert_eq!(s.state(&again), json!("active"), "a list that shuffles nothing is not asked about");
}

#[test]
fn a_saved_look_deleted_since_drops_out_and_the_preset_is_still_the_one_you_are_in() {
    let mut s = Stand::new();
    s.pick("item:axe:head", "1");
    s.list(AXE, true, &["1", "2", "3"]);
    let preset = s.save("Axe");
    s.settings.set("itemLooks", json!([look("1"), look("2")])).unwrap();
    s.pick("item:axe:head", "3");
    s.apply(&preset, true);
    assert_eq!(s.groups(), json!({ AXE: listed(&["1", "2"], true) }));
    assert_eq!((s.on("item:axe:head"), s.state(&preset)), ("item:axe:head|1||".into(), json!("active")));
    // with every one of them deleted nothing shuffles the hero, so what they wear counts again
    s.settings.set("itemLooks", json!([])).unwrap();
    s.apply(&preset, true);
    // the reading that finds a list emptied still says so, and does not keep it
    assert_eq!(s.groups(), json!({ AXE: listed(&[], false) }));
    assert_eq!((s.groups(), s.state(&preset)), (json!({}), json!("active")));
    s.pick("item:axe:head", "3");
    assert_eq!(s.state(&preset), json!("changed"));
}

/// The file the app builds out of the looks is no mod of a preset: each build names it anew, so a
/// preset that kept it was "1 not installed" from the next change on, for its owner and everyone else.
#[test]
fn the_file_built_out_of_the_looks_is_not_one_of_a_presets_mods() {
    let mut s = Stand::new();
    s.pick("item:axe:head", "1");
    let pak = s
        .library
        .add(&json!({ "name": "Предметы героев: 1", "categoryId": "imported", "files": [] }), None)
        .unwrap();
    s.library.update(&pak["id"], &json!({ "generated": { "itemFiles": true, "picks": 1 } }), None).unwrap();
    let mut preset = s.save("Looks");
    assert_eq!(preset["mods"], json!([]));
    assert_eq!(s.state(&preset), "active");
    // one saved by an older version still names it
    preset["mods"] = json!([{ "categoryId": "imported", "name": "Hero items: 5", "styleLabel": null, "fp": null },
        { "categoryId": "imported", "name": "Hero items: gold", "styleLabel": null, "fp": null }]);
    let members = s.library.preset_members(Some(&preset)).unwrap();
    assert_eq!(members.len(), 1, "and a mod of the user's own stays");
    // switched off in My mods, it comes back with the looks
    s.library.set_enabled(&pak["id"], false, None).unwrap();
    s.apply(&preset, true);
    assert_eq!(s.library.find(&pak["id"]).unwrap()["enabled"], true);
}
