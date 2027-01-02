//! Reading items_game.txt: the items section, one item's fields, the list the pickers show, the
//! free item of a slot, the game's own table out of its pak01.
//! The table is bytes (latin1 in the TypeScript), so a block found here splices back unchanged.

// The item table (items_game): reading, merging, building and deploying it, and undoing a build.
pub mod build_undo;
pub(crate) mod effects_on_models;
pub mod unplaced_in_table;
pub mod io_cube;
pub mod item_files;
pub mod item_files_service;
pub mod item_in_body;
pub mod item_replacement;
pub mod match_hold;
pub mod roshan_paint;
pub mod schema_build;
pub mod schema_cosmetics;
pub mod schema_deploy;
pub mod schema_harvest;
pub mod schema_merge;
pub mod schema_pick_many;
pub mod schema_service;
pub mod stock_files;
pub mod stock_portraits;

use std::collections::HashMap;
use std::path::Path;

use rayon::prelude::*;

use crate::kv::{self, block_bounds, each_child, each_child_with, latin1, Bounds, Braces, Child, Ends, KvError};
use crate::vpk;

/// Where the item table sits inside a VPK.
pub const SCHEMA_REL: &str = "scripts/items/items_game.txt";

/// Whether a pick of this slot works with the item table off, as files: a hero's items, the
/// announcers, whose lines are heard from the soundevents files alone (announcer_voice.rs), and the
/// units (couriers, wards, creeps, Roshan), whose models go under the plain ones' paths
/// (unit_look_files.rs).
pub fn goes_as_files(slot: &str) -> bool {
    slot == "items"
        || slot.starts_with("item:")
        || matches!(slot, "announcer" | "mega_kills")
        || crate::unit_look_files::is_unit_slot(slot)
}

/// [`goes_as_files`] for one item of the slot, by its name in the game's table: the pictures of the teams'
/// and casters' wallpapers are not in the game's files, Dota fetches them as it loads.
pub fn item_goes_as_files(slot: &str, name: &str) -> bool {
    let fetched = ["Team Wallpaper", "Community Wallpaper"].iter().any(|w| name.starts_with(w));
    goes_as_files(slot) && !(slot == "loading_screen" && fetched)
}

/// The slots with no free item of their own. Roshan is one of them: Default Roshan names "weapon"
/// as its slot, where every Roshan look goes by its prefab.
pub const OWNERLESS_SLOTS: [&str; 6] =
    ["multikill_banner", "tormentor", "roshan", "ancient", "map_effect", "emblem"];

/// An item as the pickers read it; field for field the TypeScript SchemaItem.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaItem {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub prefab: String,
    pub item_name: String,
    pub item_description: String,
    pub image: String,
    pub model: String,
    pub type_name: String,
    pub baseitem: bool,
    pub has_visuals: bool,
    pub bundle_items: Vec<String>,
    pub start: usize,
    pub end: usize,
}

fn is_digits(key: &[u8]) -> bool {
    !key.is_empty() && key.iter().all(u8::is_ascii_digit)
}

fn eq_lower(key: &[u8], word: &str) -> bool {
    key.eq_ignore_ascii_case(word.as_bytes())
}

/// The "items" section: every item definition sits directly under it.
pub fn items_section(text: &[u8]) -> kv::Result<Bounds> {
    items_section_with(text, Ends::Scan)
}

fn items_section_with(text: &[u8], ends: Ends<'_>) -> kv::Result<Bounds> {
    let root = ends.bounds(text, 0)?;
    let mut found = None;
    each_child_with(text, root, ends, |c| {
        if c.is_block() && eq_lower(c.key, "items") {
            found = c.body;
            return false;
        }
        true
    })?;
    found.ok_or(KvError::NoItems)
}

/// Direct scalar fields of an item block, keys lower-cased; a repeated key keeps the last value.
pub fn item_fields(text: &[u8], start: usize) -> kv::Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    each_child(text, block_bounds(text, start)?, |c| {
        if let Some(v) = c.value {
            let k = latin1(c.key).to_lowercase();
            let v = latin1(v);
            match out.iter_mut().find(|(key, _)| *key == k) {
                Some(slot) => slot.1 = v,
                None => out.push((k, v)),
            }
        }
        true
    })?;
    Ok(out)
}

/// How many numbered items the table lists.
pub fn count_items(text: &[u8]) -> kv::Result<usize> {
    let braces = Braces::new(text);
    let ends = Ends::Index(&braces);
    let section = items_section_with(text, ends)?;
    let mut n = 0;
    each_child_with(text, section, ends, |c| {
        if c.is_block() && is_digits(c.key) {
            n += 1;
        }
        true
    })?;
    Ok(n)
}

/// The scalar fields list_items reads, by position in `fields` below.
const LIST_FIELDS: [&str; 9] = [
    "name",
    "item_slot",
    "prefab",
    "item_name",
    "item_description",
    "image_inventory",
    "model_player",
    "item_type_name",
    "baseitem",
];

/// Every numbered item, as light records, in table order.
///
/// The braces are indexed once (kv::Braces) and the items read on every core: each item's block
/// is its own text, and the list comes back in table order whichever finished first.
pub fn list_items(text: &[u8]) -> kv::Result<Vec<SchemaItem>> {
    let braces = Braces::new(text);
    let ends = Ends::Index(&braces);
    let section = items_section_with(text, ends)?;
    let mut items: Vec<Child<'_>> = Vec::with_capacity(32_000);
    each_child_with(text, section, ends, |c| {
        if c.is_block() && is_digits(c.key) {
            items.push(c);
        }
        true
    })?;
    items.par_iter().map(|c| read_item(text, c, ends)).collect()
}

fn read_item(text: &[u8], c: &Child<'_>, ends: Ends<'_>) -> kv::Result<SchemaItem> {
    let body = c.block_body()?;
    // the last value of a repeated key wins, as Map.set does in the TypeScript
    let mut fields: [Option<&[u8]>; 9] = [None; 9];
    let mut has_visuals = false;
    let mut bundle_items = Vec::new();
    each_child_with(text, body, ends, |f| {
        match (f.value, f.body) {
            (Some(v), _) => {
                if let Some(i) = LIST_FIELDS.iter().position(|k| eq_lower(f.key, k)) {
                    fields[i] = Some(v);
                }
            }
            (None, Some(b)) => {
                if eq_lower(f.key, "visuals") {
                    has_visuals = true;
                } else if eq_lower(f.key, "bundle") {
                    let _ = each_child_with(text, b, ends, |bi| {
                        if bi.value == Some(b"1") {
                            bundle_items.push(latin1(bi.key));
                        }
                        true
                    });
                }
            }
            _ => {}
        }
        true
    })?;
    let get = |i: usize| fields[i].map(latin1).unwrap_or_default();
    Ok(SchemaItem {
        id: latin1(c.key),
        name: get(0),
        slot: get(1),
        prefab: get(2),
        item_name: get(3),
        item_description: get(4),
        image: get(5),
        model: get(6),
        type_name: get(7),
        baseitem: fields[8] == Some(b"1"),
        has_visuals,
        bundle_items,
        start: c.start,
        end: c.end,
    })
}

/// Every item of a table, listed once per table.
pub fn items_of(text: &[u8]) -> kv::Result<std::sync::Arc<Vec<SchemaItem>>> {
    static SLOT: crate::memo::Slot<Vec<SchemaItem>> = std::sync::Mutex::new(None);
    crate::memo::per_text(&SLOT, text, list_items)
}

/// Where each item's block is, by id: asking `find_item` for a dozen of them reads the table a dozen
/// times. The first block wins, as there. Kept while the table is the same.
pub fn places_of(text: &[u8]) -> kv::Result<std::sync::Arc<HashMap<String, (usize, usize)>>> {
    static SLOT: crate::memo::Slot<HashMap<String, (usize, usize)>> = std::sync::Mutex::new(None);
    crate::memo::per_text(&SLOT, text, |text| {
        let items = items_of(text)?;
        let mut out = HashMap::with_capacity(items.len());
        for i in items.iter() {
            out.entry(i.id.clone()).or_insert((i.start, i.end));
        }
        Ok(out)
    })
}

/// One item definition by id, with its exact byte range.
pub fn find_item(text: &[u8], id: &str, section: Option<Bounds>) -> kv::Result<Option<(usize, usize)>> {
    let bounds = match section {
        Some(b) => b,
        None => items_section(text)?,
    };
    let mut hit = None;
    each_child(text, bounds, |c| {
        if c.is_block() && c.key == id.as_bytes() {
            hit = Some((c.start, c.end));
            return false;
        }
        true
    })?;
    Ok(hit)
}

/// A latin1 name as the person should read it: raw UTF-8 bytes decoded, if there are any.
pub fn to_utf8(s: &str) -> String {
    if s.chars().any(|c| ('\u{80}'..='\u{ff}').contains(&c)) {
        let bytes: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        s.to_string()
    }
}

fn slot_of(item: &SchemaItem) -> &str {
    if item.slot.is_empty() {
        &item.prefab
    } else {
        &item.slot
    }
}

/// A hero item's slot as the game reads it: no item_slot on a wearable means a weapon.
pub fn inferred_item_slot(item: &SchemaItem) -> String {
    if !item.slot.is_empty() {
        return item.slot.clone();
    }
    if item.prefab == "wearable" || item.prefab == "default_item" {
        "weapon".into()
    } else {
        String::new()
    }
}

/// The free base item of a slot.
pub fn base_item_for<'a>(items: &'a [SchemaItem], slot: &str) -> Option<&'a SchemaItem> {
    items.iter().find(|i| i.baseitem && slot_of(i) == slot)
}

/// What can be put on a slot's base item, by the schema's English name, A-Z.
pub fn cosmetic_options(items: &[SchemaItem], slot: &str) -> Vec<(String, String)> {
    let ownerless = OWNERLESS_SLOTS.contains(&slot);
    let mut out: Vec<(String, String)> = items
        .iter()
        .filter(|i| slot_of(i) == slot && !i.baseitem && (i.has_visuals || ownerless) && !i.name.is_empty())
        .map(|i| (i.id.clone(), to_utf8(&i.name)))
        .collect();
    // localeCompare, which is what the pickers sort by: an apostrophe comes before the letters
    out.sort_by(|a, b| crate::js::locale_compare(&a.1, &b.1));
    out
}

/// The game's own table out of its pak01, and the stamp that changes when an update replaces it.
pub fn read_game_schema(game_path: &Path) -> Result<(Vec<u8>, String), String> {
    let pak = game_path.join("dota").join("pak01_dir.vpk");
    if !pak.exists() {
        return Err(crate::i18n::t("Не найден {0}", &[serde_json::json!(pak.to_string_lossy())]));
    }
    let (data, crc) = vpk::read_entry_file(&pak, SCHEMA_REL)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| crate::i18n::t("items_game.txt не найден в pak01 игры", &[]))?;
    let stamp = format!("{}:{}", data.len(), crc);
    Ok((data, stamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[u8] = br#""items_game"
{
	"game_info" { "x" "1" }
	"items"
	{
		"default" { "name" "skip me" }
		"555"
		{
			"name"		"Default Weather"
			"prefab"		"weather"
			"baseitem"		"1"
		}
		"7000"
		{
			"name"		"Ash"
			"prefab"		"weather"
			"visuals" { }
			"bundle" { "7001" "1" "7002" "0" }
		}
	}
}"#;

    #[test]
    fn lists_numbered_items_with_their_ranges() {
        let items = list_items(TABLE).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Default Weather");
        assert!(items[0].baseitem);
        assert!(items[1].has_visuals);
        assert_eq!(items[1].bundle_items, ["7001"]);
        let block = &TABLE[items[1].start..items[1].end];
        assert!(block.starts_with(b"\"7000\"") && block.ends_with(b"}"));
        assert_eq!(count_items(TABLE).unwrap(), 2);
        assert_eq!(base_item_for(&items, "weather").unwrap().id, "555");
        assert_eq!(cosmetic_options(&items, "weather"), [("7000".to_string(), "Ash".to_string())]);
        assert_eq!(find_item(TABLE, "7000", None).unwrap(), Some((items[1].start, items[1].end)));
    }

    // Default Roshan as the game writes it, "weapon" and all; none of the others has a free item.
    const WORLD: &[u8] = br#""items_game"
{
	"items"
	{
		"801"
		{
			"name"		"Default Roshan"
			"prefab"		"roshan"
			"baseitem"		"1"
			"item_slot"		"weapon"
			"visuals" { "asset_modifier" { "modifier" "models/roshan.vmdl" } }
		}
		"900"
		{
			"name"		"Winter Roshan"
			"prefab"		"roshan"
			"visuals" { "asset_modifier" { "modifier" "models/winter.vmdl" } }
		}
		"950"
		{
			"name"		"Dragon Ancient"
			"prefab"		"ancient"
			"visuals" { "asset_modifier" { "modifier" "models/dragon.vmdl" } }
		}
		"960"
		{
			"name"		"Sunken Emblem"
			"prefab"		"emblem"
			"visuals" { "asset_modifier" { "modifier" "particles/emblem.vpcf" } }
		}
	}
}"#;

    /// HDCP92, 2026-12-27: the Alliance HUD came in its first look alone.
    #[test]
    fn a_look_is_built_in_the_style_picked() {
        let table = br#""items_game" { "items" {
            "597" { "name" "Default HUD" "prefab" "hud_skin" "baseitem" "1" }
            "10522" { "name" "Alliance HUD" "prefab" "hud_skin" "visuals" {
                "asset_modifier0" { "type" "hud_skin" "asset" "alliance" "modifier" "alliance" }
                "asset_modifier1" { "type" "particle" "asset" "a" "modifier" "of_the_second" "style" "1" }
                "styles" { "0" { "skin" "0" } "1" { "skin" "1" } } } }
        } }"#;
        let read = |p: &str| p.contains("/style1/portrait.png").then(|| b"SECOND".to_vec());
        let built = |style| {
            let look = crate::courier_models::LookPick { name: "HUD", slot: "hud_skin", item_id: "10522", style };
            crate::courier_models::look_patch(table, &read, &look, &mut |m| panic!("{m}")).unwrap().unwrap()
        };
        let (first, second) = (built(0), built(1));
        assert!(first.assets.is_empty() && latin1(&first.block).contains("\"style\" \"1\""));
        assert_eq!(second.id, "597");
        assert!(latin1(&second.block).contains("of_the_second") && !latin1(&second.block).contains("\"style\" \"1\""));
        let paths: Vec<String> = second.assets.iter().map(|e| e.path()).collect();
        assert_eq!(paths, ["resource/flash3/images/hud_skins/alliance/actionpanel/portrait.png"]);
        assert_eq!(latin1(&built(7).block), latin1(&first.block), "a style it has not got is its first");
    }

    #[test]
    fn a_look_in_a_slot_with_no_free_item_is_flagged_as_the_free_one() {
        let items = list_items(WORLD).unwrap();
        let looks = [
            ("roshan", "900", "Winter Roshan"),
            ("ancient", "950", "Dragon Ancient"),
            ("emblem", "960", "Sunken Emblem"),
        ];
        for (slot, id, name) in looks {
            assert!(base_item_for(&items, slot).is_none(), "{slot}");
            assert_eq!(cosmetic_options(&items, slot), [(id.to_string(), name.to_string())]);
            let look = crate::courier_models::LookPick { name, slot, item_id: id, style: 0 };
            let patch = crate::courier_models::look_patch(WORLD, &|_| None, &look, &mut |_| {}).unwrap().unwrap();
            // the look's own block, so Default Roshan is left as it is
            assert_eq!(patch.id, id);
            assert!(latin1(&patch.block).contains("\"baseitem\""), "{slot}");
        }
    }
}
