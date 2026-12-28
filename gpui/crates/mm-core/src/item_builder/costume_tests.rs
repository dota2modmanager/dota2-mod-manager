//! A costume with no model of its own that only changes the hero's material set (Magnus's
//! Diretide Shimmer Costume, reported 2026-11-16: worn in the builder, plain in the game).

use super::*;

const TABLE: &[u8] = br#""items_game"
{
    "items"
    {
        "100"
        {
            "name"  "Magnus Default Head"
            "prefab"  "default_item"
            "item_slot"  "head"
            "model_player"  "models/heroes/magnataur/magnataur_head.vmdl"
            "used_by_heroes" { "npc_dota_hero_magnataur" "1" }
        }
        "110"
        {
            "name"  "Magnus Default Weapon"
            "prefab"  "default_item"
            "item_slot"  "weapon"
            "model_player"  "models/heroes/magnataur/magnataur_weapon.vmdl"
            "used_by_heroes" { "npc_dota_hero_magnataur" "1" }
        }
        "18314"
        {
            "name"  "Magnus's Diretide Shimmer Costume"
            "prefab"  "wearable"
            "item_slot"  "costume"
            "used_by_heroes" { "npc_dota_hero_magnataur" "1" }
            "visuals"
            {
                "asset_modifier"
                {
                    "type"  "model_skin"
                    "skin"  "1"
                }
            }
        }
    }
}
"#;

#[test]
fn a_costume_that_only_changes_the_material_set_puts_the_hero_and_his_stock_items_in_it() {
    let p = item_effect_patch(TABLE, "18314", &[], Some("100"), None, None).unwrap();
    let copies = &p.assets.asset_copies;
    assert!(
        copies.iter().any(|c| matches!(c, AssetCopy::Hero { hero, from, skin: Some(1), .. }
            if hero == "npc_dota_hero_magnataur" && from.is_empty())),
        "the hero's own body in set 1: {copies:?}"
    );
    for stock in ["models/heroes/magnataur/magnataur_head.vmdl", "models/heroes/magnataur/magnataur_weapon.vmdl"] {
        assert!(
            copies.iter().any(|c| matches!(c, AssetCopy::Path { from, to, skin: Some(1), optional: Some(true), .. }
                if from == stock && to == stock)),
            "{stock} in set 1: {copies:?}"
        );
    }
}

#[test]
fn an_item_with_a_model_of_its_own_does_not_reskin_the_stock_items() {
    let table = std::str::from_utf8(TABLE).unwrap().replace(
        "\"item_slot\"  \"costume\"",
        "\"item_slot\"  \"head\"\n            \"model_player\"  \"models/items/magnataur/shimmer/head.vmdl\"",
    );
    let p = item_effect_patch(table.as_bytes(), "18314", &[], Some("100"), None, None).unwrap();
    assert!(!p.assets.asset_copies.iter().any(|c| matches!(c, AssetCopy::Hero { .. })), "{:?}", p.assets.asset_copies);
}

/// An arcana in the hero's base slot with no model (Voth Domosh, set 1) puts the body alone in its
/// set: the stock items' set 1 is another one (Legion Commander's are her Diretide colours).
#[test]
fn an_arcana_in_the_base_slot_leaves_the_stock_items_in_their_own_set() {
    let table = std::str::from_utf8(TABLE).unwrap().replace("\"item_slot\"  \"costume\"", "\"item_slot\"  \"hero_base\"");
    let p = item_effect_patch(table.as_bytes(), "18314", &[], Some("100"), None, None).unwrap();
    let copies = &p.assets.asset_copies;
    assert!(copies.iter().any(|c| matches!(c, AssetCopy::Hero { skin: Some(1), .. })), "{copies:?}");
    assert!(!copies.iter().any(|c| matches!(c, AssetCopy::Path { skin: Some(1), .. })), "{copies:?}");
}

/// HDCP92, 2026-12-27: the second look of the Alliance HUD could not be had. The game takes it from a
/// folder it names by the style of an item in the inventory.
#[test]
fn a_hud_in_another_style_brings_the_pictures_of_that_style() {
    let table = br#""items_game" { "items" {
        "1" { "name" "Default HUD" "prefab" "default_item" "item_slot" "hud_skin" }
        "2" { "name" "Alliance HUD" "prefab" "hud_skin" "item_slot" "hud_skin" "visuals" {
            "asset_modifier0" { "type" "hud_skin" "asset" "alliance" "modifier" "Alliance" }
            "styles" { "0" { "skin" "0" } "1" { "skin" "1" } } } }
    } }"#;
    let copies = |effects: &[String]| item_effect_patch(table, "2", effects, Some("1"), None, None).unwrap().assets.asset_copies;
    assert!(copies(&[]).is_empty());
    let made = copies(&["style-1".to_string()]);
    let folder = "resource/flash3/images/hud_skins/alliance/actionpanel";
    let (one, other) = (format!("{folder}/style1/portrait.png"), format!("{folder}/portrait.png"));
    assert!(made.iter().any(|c| matches!(c, AssetCopy::Path { from, to, .. } if *from == one && *to == other)), "{made:?}");
    let read = |p: &str| (p == one).then(|| b"SECOND".to_vec());
    let files = crate::item_builder_assets::game_asset_entries(&read, &made, &|_| false).unwrap();
    assert_eq!(files, [(other, b"SECOND".to_vec())], "a picture the style has not got stays the first one's");
}

/// King of Vipers wears set 2 in its first style and names 1 beside the styles; Griffin Knight's
/// first style is set 0 with a model_skin of 1 for the body. The model goes in, and the built block
/// says, the set of the style.
#[test]
fn an_item_is_worn_in_the_material_set_of_its_style() {
    let item = std::str::from_utf8(TABLE).unwrap().replace(
        "\"item_slot\"  \"costume\"",
        "\"item_slot\"  \"head\"\n            \"model_player\"  \"models/items/magnataur/shimmer/head.vmdl\"",
    );
    for (first, picked, skin) in [(2, None, 2), (0, None, 0), (2, Some("style-1"), 3)] {
        let styles = format!("\"styles\" {{ \"0\" {{ \"skin\" \"{first}\" }} \"1\" {{ \"skin\" \"3\" }} }}\n\"skin\" \"1\"\n");
        let table = item.replace("\"asset_modifier\"", &format!("{styles}\"asset_modifier\""));
        let effects: Vec<String> = picked.map(String::from).into_iter().collect();
        let p = item_effect_patch(table.as_bytes(), "18314", &effects, Some("100"), None, None).unwrap();
        let copy = &p.assets.asset_copies[0];
        let AssetCopy::Path { skin: worn, .. } = copy else { panic!("{copy:?}") };
        assert_eq!(worn.unwrap_or(0), skin, "the model of {first} {picked:?}");
        let parts = crate::item_files::pick_parts(&p.block, None, false, 0.0).unwrap();
        assert_eq!(parts.skin, skin as f64, "the block of {first} {picked:?}");
    }
}
