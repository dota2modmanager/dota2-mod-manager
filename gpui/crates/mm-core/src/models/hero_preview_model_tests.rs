//! What hero_preview::model exports: a model of the game, never a path out of models/.

use super::*;
use std::cell::RefCell;

struct Asked(RefCell<Vec<String>>);
impl Exporter for Asked {
    fn glbs(&self, models: &[String], _: &Clips, _: bool) -> IndexMap<String, Option<PathBuf>> {
        self.0.borrow_mut().extend(models.iter().cloned());
        models.iter().map(|m| (m.clone(), None)).collect()
    }
    fn sprites(&self, _: &[String]) -> Option<IndexMap<String, Option<Vec<u8>>>> {
        None
    }
}

#[test]
fn a_worn_piece_is_exported_and_a_path_out_of_models_is_not() {
    let asked = Asked(RefCell::new(vec![]));
    for f in [
        "models/heroes/mars/mars_lower_debut.vmdl",
        "models/props_tree/tree_oak.vmdl",
        "models/../cfg/autoexec.vmdl",
        "models/heroes/./x.vmdl",
        "materials/x.vmdl",
    ] {
        assert!(model(&asked, f).unwrap().is_none());
    }
    assert_eq!(*asked.0.borrow(), ["models/heroes/mars/mars_lower_debut.vmdl", "models/props_tree/tree_oak.vmdl"]);
}

/// Tiny grows through four forms. The stock items have no model, and a set's are his body in one
/// form each: the slot on show tells which form stands, and only that form's item is the body.
#[test]
fn a_hero_with_several_forms_stands_in_the_one_on_show() {
    let item = |id: &str, name: &str, prefab: &str, slot: &str, more: &str| {
        format!(
            r#""{id}" {{ "name" "{name}" "prefab" "{prefab}" "item_slot" "{slot}" {more} "used_by_heroes" {{ "npc_dota_hero_tiny" "1" }} }}"#
        )
    };
    let body = |form: u64| {
        format!(
            r#""visuals" {{ "asset_modifier" {{ "type" "entity_model" "asset" "npc_dota_hero_tiny_variant_{form}" "modifier" "models/items/tiny/set_{form}.vmdl" }} }}"#
        )
    };
    let table = [
        item("1", "Shoulder", "default_item", "shoulder", ""),
        item("2", "Belt", "default_item", "belt", ""),
        item("11", "Set Shoulder", "wearable", "shoulder", &body(0)),
        item("12", "Set Belt", "wearable", "belt", &body(1)),
    ];
    let table = format!("\"items_game\"\n{{\n\"items\"\n{{\n{}\n}}\n}}", table.join("\n"));
    let script =
        b"\"npc_dota_hero_tiny\"\n{\n\t\"Model\"\t\"models/tiny_01.vmdl\"\n\t\"Model1\"\t\"models/tiny_02.vmdl\"\n}\n";
    let read = |p: &str| (p == "scripts/npc/heroes/npc_dota_hero_tiny.txt").then(|| script.to_vec());
    let game = Game { read: &read, has: &|_| false, paths: &Vec::new };

    let slots = crate::item_builder_slots::item_slots(table.as_bytes()).unwrap();
    let form = |slot: &str| slots.iter().find(|s| s.equip_slot == slot).unwrap().form;
    assert_eq!((form("shoulder"), form("belt")), (None, Some(1)));

    let worn = |shown: Option<u64>, items: bool| {
        let mut slots = vec![
            json!({ "slot": "item:tiny:shoulder", "stock": "1" }),
            json!({ "slot": "item:tiny:belt", "stock": "2" }),
        ];
        if items {
            slots[0]["tryOn"] = json!({ "itemId": "11", "effectId": "" });
            slots[1]["tryOn"] = json!({ "itemId": "12", "effectId": "" });
        }
        if let Some(form) = shown {
            slots[1]["form"] = json!(form);
        }
        plan(table.as_bytes(), &game, &[], "tiny", &slots, &|_| {}).unwrap().body
    };
    assert_eq!(worn(None, false), "models/tiny_01.vmdl");
    assert_eq!(worn(Some(1), false), "models/tiny_02.vmdl");
    assert_eq!(worn(None, true), "models/items/tiny/set_0.vmdl");
    assert_eq!(worn(Some(1), true), "models/items/tiny/set_1.vmdl");
}

/// Lina's Calavera head paints her face, and the head itself stays in its first set. Under an arcana
/// the body's sets are the arcana's styles, so the head leaves them alone.
#[test]
fn a_head_that_names_no_model_paints_the_heros_body() {
    let skin = r#""asset_modifier" { "type" "model_skin" "skin" "2" }"#;
    let body = r#""asset_modifier" { "type" "entity_model" "asset" "npc_dota_hero_lina" "modifier" "models/arcana.vmdl" }"#;
    let item = |id: &str, prefab: &str, slot: &str, model: &str, visuals: &str| {
        format!(
            r#""{id}" {{ "name" "{id}" "prefab" "{prefab}" "item_slot" "{slot}" "model_player" "{model}" "visuals" {{ {visuals} }} "used_by_heroes" {{ "npc_dota_hero_lina" "1" }} }}"#
        )
    };
    let table = [
        item("1", "default_item", "head", "models/head.vmdl", ""),
        item("2", "default_item", "belt", "models/belt.vmdl", ""),
        item("11", "wearable", "head", "models/skull.vmdl", &format!(r#""skin" "0" {skin}"#)),
        item("12", "wearable", "belt", "models/arcana_belt.vmdl", body),
    ];
    let table = format!("\"items_game\"\n{{\n\"items\"\n{{\n{}\n}}\n}}", table.join("\n"));
    let script = b"\"npc_dota_hero_lina\"\n{\n\t\"Model\"\t\"models/lina.vmdl\"\n}\n";
    let read = |p: &str| (p == "scripts/npc/heroes/npc_dota_hero_lina.txt").then(|| script.to_vec());
    let game = Game { read: &read, has: &|_| false, paths: &Vec::new };
    let worn = |slot: &str, stock: &str, id: &str| {
        json!({ "slot": format!("item:lina:{slot}"), "stock": stock, "tryOn": { "itemId": id, "effectId": "" } })
    };
    let body_skin = |slots: &[Value]| plan(table.as_bytes(), &game, &[], "lina", slots, &|_| {}).unwrap().body_skin;
    assert_eq!(body_skin(&[worn("head", "1", "11")]), 2.0);
    assert_eq!(body_skin(&[worn("head", "1", "11"), worn("belt", "2", "12")]), 0.0);
}
