//! Several slots of a hero put on at once: the others stay, an empty item takes a pick off, and a
//! replacement the game cannot take changes nothing.

use super::*;

const HERO: &str = "item:axe:";

struct Scratch(std::path::PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn library(name: &str) -> (Scratch, Library) {
    let dir = std::env::temp_dir().join(format!("mm-pick-many-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lib = Library::new(&dir);
    (Scratch(dir), lib)
}

fn no_table() -> Result<Vec<u8>, String> {
    panic!("read the table with nothing to replace")
}

fn worn(lib: &Library, slot: &str) -> Option<String> {
    cosmetic_record_for(lib, slot).map(|r| crate::js::string(&r["itemId"]))
}

#[test]
fn the_slots_named_change_and_the_others_stay() {
    let (dir, mut lib) = library("change");
    pick_cosmetic(&mut lib, "item:axe:head", "200", Some("Horned Helm"), None, "").unwrap();
    pick_cosmetic(&mut lib, "item:axe:belt", "400", Some("Belt"), None, "").unwrap();
    pick_cosmetic(&mut lib, "item:axe:armor", "500", Some("Armor"), None, "").unwrap();
    let picks = json!([
        { "slot": "item:axe:head", "itemId": "201", "name": "Iron Helm" },
        { "slot": "item:axe:weapon", "itemId": "300" },
        { "slot": "item:axe:belt", "itemId": "" },
    ]);
    assert_eq!(pick_many(&mut lib, HERO, &picks, &Value::Null, no_table).unwrap(), (3, 3));
    assert_eq!(worn(&lib, "item:axe:head").as_deref(), Some("201"));
    assert_eq!(worn(&lib, "item:axe:weapon").as_deref(), Some("300"));
    assert_eq!(worn(&lib, "item:axe:armor").as_deref(), Some("500"), "a slot nobody named changed");
    assert_eq!(worn(&lib, "item:axe:belt"), None);
    // taken off is gone, swapped out is kept switched off
    assert!(!lib.list().iter().any(|r| r["itemId"] == "400"));
    assert!(lib.list().iter().any(|r| r["itemId"] == "200" && r["enabled"] == false));
    // a pick with no name goes by its id
    assert_eq!(cosmetic_record_for(&lib, "item:axe:weapon").unwrap()["name"], "300");
    // and all of it reached the file
    let read = Library::new(&dir.0);
    assert_eq!(worn(&read, "item:axe:head").as_deref(), Some("201"));
    assert_eq!(worn(&read, "item:axe:belt"), None);
}

#[test]
fn a_pick_that_is_not_the_heros_is_skipped_and_counted() {
    let (_dir, mut lib) = library("skip");
    let picks = json!([
        { "slot": "item:axe:head", "itemId": "200" },
        { "slot": "item:pudge:head", "itemId": "200" },
        { "slot": "item:axe:", "itemId": "200" },
        { "slot": "item:axe:weapon", "itemId": "../x" },
        { "slot": "item:axe:belt" },
        null,
    ]);
    assert_eq!(pick_many(&mut lib, HERO, &picks, &Value::Null, no_table).unwrap(), (1, 6));
    assert_eq!(lib.list().len(), 1);
}

#[test]
fn a_refused_replacement_leaves_the_hero_as_it_was() {
    let (_dir, mut lib) = library("refused");
    let picks = json!([
        { "slot": "item:axe:weapon", "itemId": "300" },
        { "slot": "item:axe:head", "itemId": "200", "targetItemId": "999" },
    ]);
    let table = || Ok(br#""items_game" { "items" { } }"#.to_vec());
    assert!(pick_many(&mut lib, HERO, &picks, &Value::Null, table).is_err());
    assert!(lib.list().is_empty(), "a slot changed before the targets were checked");
}

#[test]
fn a_slot_taken_off_has_no_target_to_check() {
    let (_dir, mut lib) = library("off");
    let picks = json!([{ "slot": "item:axe:head", "itemId": "", "targetItemId": "201" }]);
    assert_eq!(pick_many(&mut lib, HERO, &picks, &Value::Null, no_table).unwrap(), (1, 1));
}

#[test]
fn a_hero_that_is_not_one_is_refused() {
    let (_dir, mut lib) = library("hero");
    for hero in ["", "item:", "item::", "item:axe", "item:Axe:", "weather"] {
        assert!(pick_many(&mut lib, hero, &json!([]), &Value::Null, no_table).is_err(), "{hero} passed");
    }
    assert!(pick_many(&mut lib, HERO, &json!({}), &Value::Null, no_table).is_err());
    // two heroes sharing their items are one prefix
    assert_eq!(pick_many(&mut lib, "item:axe+pudge:", &json!([]), &Value::Null, no_table).unwrap(), (0, 0));
}

#[test]
fn a_changed_set_goes_on_as_chosen_and_takes_off_what_it_is_not_worn_with() {
    let (_dir, mut lib) = library("set");
    pick_cosmetic(&mut lib, "item:axe:head", "200", Some("Helm"), Some(&json!("fire")), "").unwrap();
    pick_cosmetic(&mut lib, "item:axe:head_persona_1", "900", Some("Young Helm"), None, "").unwrap();
    // the set is 200, 300 and 400: the helm is on, the belt was swapped for the player's 401
    let set = json!([
        { "slot": "item:axe:head", "itemId": "200" },
        { "slot": "item:axe:weapon", "itemId": "300" },
        { "slot": "item:axe:belt", "itemId": "400" },
    ]);
    let picks = json!([
        { "slot": "item:axe:weapon", "itemId": "300", "name": "Axe", "effectId": "style-1" },
        { "slot": "item:axe:belt", "itemId": "401", "name": "Belt" },
    ]);
    assert_eq!(pick_many(&mut lib, HERO, &picks, &set, no_table).unwrap(), (2, 2));
    let head = cosmetic_record_for(&lib, "item:axe:head").unwrap();
    assert_eq!((head["itemId"].as_str(), head["effectId"].as_str()), (Some("200"), Some("fire")));
    assert_eq!(worn(&lib, "item:axe:belt").as_deref(), Some("401"));
    assert_eq!(worn(&lib, "item:axe:head_persona_1"), None);
    let weapon = cosmetic_record_for(&lib, "item:axe:weapon").unwrap();
    assert_eq!((weapon["effectId"].as_str(), weapon.get(SET_PIECE).is_some()), (Some("style-1"), true));
    // the player's own choice is theirs to keep
    assert!(cosmetic_record_for(&lib, "item:axe:belt").unwrap().get(SET_PIECE).is_none());
}
