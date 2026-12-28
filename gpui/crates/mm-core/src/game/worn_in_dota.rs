//! What the player has put on their heroes in Dota itself, read out of the copy of the inventory the
//! game keeps beside its files (`dota/cache_<account>_1.soc`, a CMsgSOCacheSubscribed). Nothing is
//! asked of Steam, and nothing read here leaves the computer.
//!
//! A bought item is drawn from its own files, so a pick made over the hero's stock item, or a set
//! that replaces his stock models, is not seen while one is worn. The items in the way are named by
//! [`replaced`], and the build writes the player's look over them (item_builder_everyone.rs).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::item_builder_assets::{compiled_asset_path, hero_model_path};
use crate::item_builder_slots::{canonical_hero_id, is_persona_slot, item_heroes, item_slot_id, slot_of};
use crate::kv::KvError;
use crate::schema::{items_of, SchemaItem};

/// An item worn by some hero, and the style chosen for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worn {
    pub item: u32,
    pub style: u32,
}

/// A field of a protobuf message.
enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut out = 0u64;
    for shift in (0..64).step_by(7) {
        let (&first, rest) = b.split_first()?;
        *b = rest;
        out |= u64::from(first & 0x7f) << shift;
        if first & 0x80 == 0 {
            return Some(out);
        }
    }
    None
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, rest) = b.split_at_checked(n)?;
    *b = rest;
    Some(head)
}

/// The fields of a message in their order; None for bytes that are not one.
fn message(mut b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let key = varint(&mut b)?;
        let field = match key & 7 {
            0 => Field::Number(varint(&mut b)?),
            1 => Field::Bytes(take(&mut b, 8)?),
            2 => {
                let n = usize::try_from(varint(&mut b)?).ok()?;
                Field::Bytes(take(&mut b, n)?)
            }
            5 => Field::Bytes(take(&mut b, 4)?),
            _ => return None,
        };
        out.push((key >> 3, field));
    }
    Some(out)
}

fn number(fields: &[(u64, Field)], id: u64) -> Option<u64> {
    fields.iter().find_map(|(f, v)| match v {
        Field::Number(n) if *f == id => Some(*n),
        _ => None,
    })
}

fn inner<'a>(fields: &'a [(u64, Field<'a>)], id: u64) -> impl Iterator<Item = &'a [u8]> {
    fields.iter().filter_map(move |(f, v)| match v {
        Field::Bytes(b) if *f == id => Some(*b),
        _ => None,
    })
}

/// The kind of object an item of the inventory is (CSOEconItem).
const ECON_ITEM: u64 = 1;
/// The slot number an item taken off can be left with.
const NO_SLOT: u64 = 0xffff;

/// The items somebody wears out of the bytes of a cache file.
fn worn_in(file: &[u8]) -> Option<Vec<Worn>> {
    let mut out: Vec<Worn> = Vec::new();
    let file = message(file)?;
    for subscribed in inner(&file, 2) {
        let subscribed = message(subscribed)?;
        for kind in inner(&subscribed, 4) {
            let kind = message(kind)?;
            if number(&kind, 1) != Some(ECON_ITEM) {
                continue;
            }
            for item in inner(&kind, 2) {
                let item = message(item)?;
                let on = inner(&item, 18)
                    .filter_map(message)
                    .any(|e| number(&e, 1).unwrap_or(0) > 0 && number(&e, 2).unwrap_or(0) != NO_SLOT);
                let Some(id) = number(&item, 4).filter(|_| on).and_then(|n| u32::try_from(n).ok()) else { continue };
                let style = number(&item, 15).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
                if !out.iter().any(|w| w.item == id) {
                    out.push(Worn { item: id, style });
                }
            }
        }
    }
    out.sort_by_key(|w| w.item);
    Some(out)
}

/// The inventory's copy of whoever Steam has signed in, else the one written last.
fn cache_file(game: &Path) -> Option<PathBuf> {
    let dir = game.join("dota");
    if let Some(own) = crate::gamelang::signed_in_account(game).map(|id| dir.join(format!("cache_{id}_1.soc"))) {
        if own.is_file() {
            return Some(own);
        }
    }
    crate::js::dir_names(&dir)
        .into_iter()
        .filter(|n| n.starts_with("cache_") && n.ends_with("_1.soc"))
        .map(|n| dir.join(n))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
}

/// What the player's heroes wear in Dota as the game last wrote it down; none for a player who has
/// not started it here, or a file this cannot read.
pub fn read(game: &Path) -> Vec<Worn> {
    cache_file(game).and_then(|p| std::fs::read(p).ok()).and_then(|b| worn_in(&b)).unwrap_or_default()
}

/// The worn items as the library's own records of picks, one a slot, marked `inDota`.
pub fn records(text: &[u8], worn: &[Worn]) -> Result<Vec<Value>, KvError> {
    if worn.is_empty() {
        return Ok(vec![]);
    }
    let items = items_of(text)?;
    let mut out = Vec::new();
    for w in worn {
        let id = w.item.to_string();
        let Some(item) = items.iter().find(|i| i.id == id && i.prefab != "default_item") else { continue };
        let heroes = item_heroes(text, item.start)?;
        let slot = slot_of(item);
        if heroes.is_empty() || slot.is_empty() {
            continue;
        }
        let heroes: Vec<String> = heroes.iter().map(|h| canonical_hero_id(h)).collect();
        out.push(json!({
            "categoryId": "cosmetic",
            "slot": item_slot_id(&heroes, &slot),
            "itemId": id,
            "effectId": if w.style > 0 { format!("style-{}", w.style) } else { String::new() },
            "name": crate::schema::to_utf8(&item.name),
            "inDota": true,
        }));
    }
    Ok(out)
}

/// The name of the bought cursor set the player has on. Dota draws it out of a folder of its own
/// (resource/cursor/workshop/...), so a set put over the game's plain one is likely not seen.
pub fn cursor_set(text: &[u8], worn: &[Worn]) -> Result<Option<String>, KvError> {
    let items = items_of(text)?;
    let set = |w: &Worn| {
        let id = w.item.to_string();
        items.iter().find(|i| i.id == id && i.prefab == "cursor_pack" && !i.baseitem)
    };
    Ok(worn.iter().find_map(set).map(|i| crate::schema::to_utf8(&i.name)))
}

fn text_of<'a>(r: &'a Value, key: &str) -> &'a str {
    r[key].as_str().unwrap_or("")
}

/// The hero and the slot of a builder slot's id: `item:axe:weapon`.
fn hero_and_slot(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("item:")?.split_once(':')
}

/// The worn items the player's own look goes in place of: those in a slot something is picked for,
/// those whose stock model a mod replaces, and all of a hero whose body a mod or a picked persona
/// replaces. A hero in a bought persona is left alone: his plain slots are not on him.
pub fn replaced(
    text: &[u8],
    worn: &[Value],
    library: &[Value],
    in_mods: &dyn Fn(&str) -> bool,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<HashSet<String>, KvError> {
    let picks: HashSet<&str> = library
        .iter()
        .filter(|r| {
            text_of(r, "categoryId") == "cosmetic"
                && r["enabled"] != Value::Bool(false)
                && !text_of(r, "itemId").is_empty()
                && text_of(r, "targetItemId").is_empty()
                && !crate::schema_build::is_pictures_pick(r)
        })
        .map(|r| text_of(r, "slot"))
        .collect();
    let items = items_of(text)?;
    let persona = |hero: &str| format!("item:{hero}:persona_selector");
    let stock_in_mods = |hero: &str, slot: &str| -> Result<bool, KvError> {
        let fits = |i: &&SchemaItem| i.prefab == "default_item" && !i.model.is_empty() && slot_of(i) == slot;
        for i in items.iter().filter(fits) {
            if in_mods(&compiled_asset_path(&i.model).to_lowercase())
                && item_heroes(text, i.start)?.iter().any(|h| h.strip_prefix("npc_dota_hero_") == Some(hero))
            {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let body_in_mods = |hero: &str| {
        hero_model_path(read, &format!("npc_dota_hero_{hero}"))
            .is_ok_and(|m| in_mods(&compiled_asset_path(&m).to_lowercase()))
    };
    let mut out = HashSet::new();
    for w in worn {
        let id = text_of(w, "slot");
        let Some((hero, slot)) = hero_and_slot(id) else { continue };
        let selector = persona(hero);
        if is_persona_slot(slot) || worn.iter().any(|o| text_of(o, "slot") == selector) {
            continue;
        }
        if picks.contains(id) || picks.contains(selector.as_str()) || body_in_mods(hero) || stock_in_mods(hero, slot)? {
            out.insert(text_of(w, "itemId").to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn varint_of(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while v > 0x7f {
            out.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
        out
    }

    fn num(field: u64, v: u64) -> Vec<u8> {
        [varint_of(field << 3), varint_of(v)].concat()
    }

    fn sub(field: u64, inside: Vec<u8>) -> Vec<u8> {
        [varint_of(field << 3 | 2), varint_of(inside.len() as u64), inside].concat()
    }

    pub(crate) fn item(def: u64, style: u64, on: &[(u64, u64)]) -> Vec<u8> {
        let mut out = [num(1, 9_000_000_000), num(4, def), num(15, style)].concat();
        for (hero, slot) in on {
            out.extend(sub(18, [num(1, *hero), num(2, *slot)].concat()));
        }
        out
    }

    /// An inventory written the way Dota writes it.
    pub(crate) fn soc(items: &[Vec<u8>]) -> Vec<u8> {
        let mut econ = num(1, ECON_ITEM);
        for i in items {
            econ.extend(sub(2, i.clone()));
        }
        let other = [num(1, 7), sub(2, vec![0xff; 3])].concat();
        [num(1, 4), sub(2, [sub(4, econ), sub(4, other)].concat()), num(3, 10)].concat()
    }

    #[test]
    fn the_worn_items_come_out_of_the_games_own_copy_of_the_inventory() {
        let file = soc(&[item(200, 2, &[(2, 0)]), item(201, 0, &[]), item(27078, 0, &[(9, 10)]), item(202, 0, &[(2, NO_SLOT)])]);
        assert_eq!(worn_in(&file).unwrap(), [Worn { item: 200, style: 2 }, Worn { item: 27078, style: 0 }]);
        assert!(worn_in(b"\xff\xff\xff not a cache").is_none());
    }

    #[test]
    fn a_bought_cursor_set_is_named_and_the_games_own_is_not() {
        let one = |id: u32, base: &str| {
            format!("\"{id}\"\n{{\n\"name\" \"Set {id}\"\n\"prefab\" \"cursor_pack\"\n{base}}}\n")
        };
        let table = format!("\"items_game\"\n{{\n\"items\"\n{{\n{}{}}}\n}}\n", one(202, "\"baseitem\" \"1\"\n"), one(10540, ""));
        let on = |item| Worn { item, style: 0 };
        assert_eq!(cursor_set(table.as_bytes(), &[on(5), on(202), on(10540)]).unwrap().as_deref(), Some("Set 10540"));
        assert_eq!(cursor_set(table.as_bytes(), &[on(5), on(202)]).unwrap(), None);
    }

    #[test]
    fn what_is_picked_or_modded_takes_the_place_of_the_worn_item() {
        let one = |id: &str, slot: &str, prefab: &str, model: &str| {
            format!(
                "\"{id}\"\n{{\n\"name\" \"Item {id}\"\n\"prefab\" \"{prefab}\"\n\"item_slot\" \"{slot}\"\n\"model_player\" \"{model}\"\n\
                 \"used_by_heroes\"\n{{\n\"npc_dota_hero_axe\" \"1\"\n}}\n}}\n"
            )
        };
        let table = format!(
            "\"items_game\"\n{{\n\"items\"\n{{\n{}{}{}{}}}\n}}\n",
            one("1", "weapon", "default_item", "models/heroes/axe/axe_weapon.vmdl"),
            one("2", "head", "default_item", "models/heroes/axe/axe_head.vmdl"),
            one("10", "weapon", "wearable", "models/items/axe/ten.vmdl"),
            one("11", "head", "wearable", "models/items/axe/eleven.vmdl"),
        );
        let text = table.as_bytes();
        let worn = records(text, &[Worn { item: 1, style: 0 }, Worn { item: 10, style: 1 }, Worn { item: 11, style: 0 }]).unwrap();
        let slots: Vec<_> = worn.iter().map(|w| (text_of(w, "slot"), text_of(w, "effectId"))).collect();
        assert_eq!(slots, [("item:axe:weapon", "style-1"), ("item:axe:head", "")]);

        let read = |p: &str| {
            (p == "scripts/npc/heroes/npc_dota_hero_axe.txt")
                .then(|| b"\"Model\" \"models/heroes/axe/axe.vmdl\"\n".to_vec())
        };
        let over = |library: &[Value], modded: &str| {
            let mut ids: Vec<String> =
                replaced(text, &worn, library, &|p| p == modded, &read).unwrap().into_iter().collect();
            ids.sort();
            ids
        };
        let pick = |more: Value| {
            let mut p = json!({ "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "11" });
            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            p
        };
        assert!(over(&[], "").is_empty());
        assert_eq!(over(&[pick(json!({}))], ""), ["11"], "the worn item itself picked, for its effects");
        assert!(over(&[pick(json!({ "enabled": false }))], "").is_empty());
        assert!(over(&[pick(json!({ "targetItemId": "12" }))], "").is_empty(), "that pick goes elsewhere");
        assert_eq!(over(&[], "models/heroes/axe/axe_weapon.vmdl_c"), ["10"]);
        assert_eq!(over(&[], "models/heroes/axe/axe.vmdl_c"), ["10", "11"], "another body, another hero");
    }
}
