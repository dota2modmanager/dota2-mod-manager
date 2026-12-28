//! A pick for a slot whose stock item has no model (Planetfall's head), under the item table.
//!
//! Valve's server knows the stock item alone, and there that wearable has no model. The table gave it
//! the pick's own, which held only until the player came back to the match: from then on Dota drew
//! ERROR in its place. So the piece goes where it goes without the table (item_files.rs): into the
//! hero's body, and its line in the table keeps no model, as the stock one.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use crate::item_builder::{item_visuals, set_scalar_field, set_visuals_block};
use crate::item_files::{arcana_level, pick_parts, unplaced_into, Unplaced};
use crate::kv::{self, latin1, KvError};
use crate::schema_build::{Built, TablePatch};
use crate::vpk::entry_at;

/// The visuals without the lines of what went into the body: the effects `gone` (lowercase) and the
/// second models.
fn without_sewn(visuals: &[u8], gone: &HashSet<String>) -> Result<Vec<u8>, KvError> {
    let mut out = visuals.to_vec();
    for c in kv::children(visuals, kv::block_bounds(visuals, 0)?)?.iter().rev() {
        let Some(body) = c.body else { continue };
        let fields = kv::children(visuals, body)?;
        let field = |key: &str| {
            let hit = fields.iter().find(|f| f.key.eq_ignore_ascii_case(key.as_bytes()));
            hit.and_then(|f| f.value).map(|v| latin1(v).to_lowercase())
        };
        let sewn = match field("type").as_deref() {
            Some("particle_create") => field("modifier").is_some_and(|m| gone.contains(&m)),
            Some("additional_wearable") => true,
            _ => false,
        };
        if sewn {
            out.drain(c.start..c.end);
        }
    }
    Ok(out)
}

/// The level of the arcana each hero wears.
fn levels_of(list: &[TablePatch]) -> Result<IndexMap<String, f64>, KvError> {
    let mut levels: IndexMap<String, f64> = IndexMap::new();
    for patch in list.iter().filter(|p| p.item == Some(true)) {
        let level = arcana_level(&patch.block)?;
        if level > 0.0 {
            for hero in crate::item_builder_slots::item_heroes(&patch.block, 0)? {
                let worn = levels.entry(hero).or_default();
                *worn = worn.max(level);
            }
        }
    }
    Ok(levels)
}

/// The picks of `built` with no stock path put into the bodies of their heroes. One that does not go
/// in whole, effects and second models with it, stays a wearable of its own.
pub fn put_in_bodies(built: &mut Built, table: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(), String> {
    let e = |x: KvError| x.to_string();
    let levels = levels_of(&built.list).map_err(e)?;
    for i in 0..built.list.len() {
        let patch = &built.list[i];
        if patch.item != Some(true) || patch.unplaced != Some(true) {
            continue;
        }
        let heroes = crate::item_builder_slots::item_heroes(&patch.block, 0).map_err(e)?;
        let level = heroes.iter().filter_map(|h| levels.get(h)).fold(0.0, |a: f64, b| a.max(*b));
        let parts = pick_parts(&patch.block, None, true, level).map_err(e)?;
        let pick = Unplaced {
            block: patch.block.clone(),
            id: patch.id.clone(),
            source: patch.source.clone(),
            skin: parts.skin,
            systems: parts.systems.clone(),
            added: patch.added.iter().flatten().map(|s| s.to_lowercase()).collect(),
            extras: parts.extras,
            refit: patch.refit.clone(),
        };
        let files: HashMap<String, Vec<u8>> = {
            // the picks' own files are over the bases'
            let mine = built.list.iter().flat_map(|p| p.assets.iter().flatten());
            let mut files = HashMap::new();
            for en in mine.chain(&built.beneath) {
                files.entry(en.path().to_lowercase()).or_insert_with(|| en.data.to_vec());
            }
            files
        };
        let made = |at: &str| files.get(at).cloned();
        let Some((at, body, copies, with_fx, with_extras)) = unplaced_into(&pick, &levels, Some(table), &made, read)?
        else {
            continue;
        };
        if !with_extras || !(with_fx || pick.systems.is_empty()) {
            continue;
        }
        let gone = pick.systems.iter().map(|s| s.to_lowercase()).collect();
        let mut block = set_scalar_field(&pick.block, "model_player", "").map_err(e)?;
        for (key, _) in crate::schema::item_fields(&pick.block, 0).map_err(e)? {
            if key.strip_prefix("model_player").is_some_and(|n| n.parse::<u8>().is_ok()) {
                block = set_scalar_field(&block, &key, "").map_err(e)?;
            }
        }
        if let Some(visuals) = item_visuals(&block, 0).map_err(e)? {
            block = set_visuals_block(&block, &without_sewn(&visuals, &gone).map_err(e)?).map_err(e)?;
        }
        // a body of another form is among the copies
        let again: HashSet<String> = copies.iter().map(|(p, _)| p.to_lowercase()).chain([at.to_lowercase()]).collect();
        for p in built.list.iter_mut() {
            if let Some(assets) = &mut p.assets {
                assets.retain(|en| !again.contains(&en.path().to_lowercase()));
            }
        }
        built.beneath.retain(|en| !again.contains(&en.path().to_lowercase()));
        let patch = &mut built.list[i];
        patch.block = block;
        patch.unplaced = Some(false);
        let assets = patch.assets.get_or_insert_with(Vec::new);
        assets.extend(copies.into_iter().map(|(p, d)| entry_at(&p, d.into())));
        assets.push(entry_at(&at, body.into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MM_TEST_PAK01: the game's pak01_dir.vpk. Planetfall with its head, as the table's build
    /// makes them: the head is in the body, and the table leaves its slot as bare as the stock one.
    #[test]
    fn planetfalls_head_is_in_the_body_and_its_slot_has_no_model() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let pak = std::path::PathBuf::from(pak);
        let game = pak.parent().unwrap().parent().unwrap();
        let ix = crate::vpk::Index::open(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let rec = |slot: &str, id: &str| {
            serde_json::json!({ "categoryId": "cosmetic", "slot": format!("item:earthshaker:{slot}"), "itemId": id, "name": id, "enabled": true })
        };
        let recs = [rec("hero_base", "12692"), rec("head", "34382")];
        let mut built = crate::schema_build::TableBuild::new()
            .build(&text, game, &recs, &mut |_, _| {}, &mut |_| {})
            .unwrap();
        let at = "models/heroes/earthshaker/earthshaker.vmdl_c";
        let bodies = |b: &Built| -> Vec<usize> {
            let mine = b.list.iter().flat_map(|p| p.assets.iter().flatten()).chain(&b.beneath);
            mine.filter(|en| en.path().eq_ignore_ascii_case(at)).map(|en| en.data.len()).collect()
        };
        let before = bodies(&built);
        assert_eq!(built.list.iter().filter(|p| p.unplaced == Some(true)).count(), 1);
        put_in_bodies(&mut built, &text, &read).unwrap();
        let after = bodies(&built);
        assert_eq!(after.len(), 1);
        assert!(after[0] > before[0], "{before:?} {after:?}");
        let head = built.list.iter().find(|p| p.item_id.as_deref() == Some("34382")).unwrap();
        let fields = crate::schema::item_fields(&head.block, 0).unwrap();
        assert!(fields.iter().filter(|(k, _)| k == "model_player").all(|(_, v)| v.is_empty()), "{fields:?}");
        assert!(!built.list.iter().any(|p| p.unplaced == Some(true)));
    }

    /// The same of Night Stalker's head and arms (Dread of Night), whose night body is another
    /// model: at night the table named files the server does not know, and they turned into ERROR.
    #[test]
    fn night_stalkers_head_and_arms_are_in_both_his_bodies() {
        let Ok(pak) = std::env::var("MM_TEST_PAK01") else { return };
        let pak = std::path::PathBuf::from(pak);
        let ix = crate::vpk::Index::open(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let rec = |slot: &str, id: &str| {
            serde_json::json!({ "categoryId": "cosmetic", "slot": format!("item:night_stalker:{slot}"), "itemId": id, "name": id, "enabled": true })
        };
        let recs = [rec("head", "28431"), rec("arms", "32606")];
        let game = pak.parent().unwrap().parent().unwrap();
        let mut built = crate::schema_build::TableBuild::new()
            .build(&text, game, &recs, &mut |_, _| {}, &mut |_| {})
            .unwrap();
        put_in_bodies(&mut built, &text, &read).unwrap();
        for at in ["models/heroes/nightstalker/nightstalker.vmdl_c", "models/heroes/nightstalker/nightstalker_night.vmdl_c"] {
            let mine: Vec<_> = built.list.iter().flat_map(|p| p.assets.iter().flatten()).filter(|en| en.path() == at).collect();
            assert_eq!(mine.len(), 1, "{at}");
            let meshes = |m: &[u8]| {
                let ctrl = crate::kv3::read(crate::resource::data(m, "CTRL", 0).unwrap()).unwrap();
                match ctrl.root.get("embedded_meshes").map(|n| &n.value) {
                    Some(crate::kv3::Value::Array { items, .. }) => items.len(),
                    _ => 0,
                }
            };
            assert!(meshes(&mine[0].data) >= meshes(&read(at).unwrap()) + 2, "{at}");
        }
        for p in built.list.iter().filter(|p| p.item == Some(true)) {
            let fields = crate::schema::item_fields(&p.block, 0).unwrap();
            assert!(fields.iter().filter(|(k, _)| k.starts_with("model_player")).all(|(_, v)| v.is_empty()), "{fields:?}");
        }
    }
}
