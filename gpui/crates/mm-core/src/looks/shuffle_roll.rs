//! One roll: every group that is shuffling gets another look from its list (shuffle_state.rs). Only
//! the library is changed here; writing the game is the caller's, once for all of them.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::library::Library;
use crate::settings::Settings;
use crate::shuffle_state::{
    current_groups, hero_of_group, is_worn, picks_of, saved_looks, signature_of, slot_of_group, worn_by, write_groups,
    Group,
};

/// The game's own item table (schema_service.rs vanilla).
pub type Table = Result<Arc<(Vec<u8>, String)>, String>;

/// What a roll is handed.
pub struct Roll<'a> {
    pub settings: &'a mut Settings,
    pub library: &'a mut Library,
    pub table: &'a mut dyn FnMut() -> Table,
    pub log: &'a mut dyn FnMut(String),
    /// 0 to n-1; a test hands its own
    pub random: &'a mut dyn FnMut(usize) -> usize,
}

/// 0 to n-1, each as likely.
pub fn random(n: usize) -> usize {
    // the low half of a v4 id is 62 random bits under two fixed ones, which only shift the remainder
    (uuid::Uuid::new_v4().as_u128() as u64 % n.max(1) as u64) as usize
}

/// Another look on every group that is shuffling and can be, or with `only` on that one alone.
/// Answers how many changed.
pub fn roll_all(d: &mut Roll, only: Option<&str>) -> Result<usize, String> {
    let mut groups = current_groups(d.settings, d.library.list());
    let mut rolled = 0;
    for (id, group) in &mut groups {
        if !group.on || only.is_some_and(|o| o != id) {
            continue;
        }
        let r = match (slot_of_group(id), hero_of_group(id)) {
            (Some(slot), _) => roll_slot(d, id, slot, group),
            (_, Some(hero)) => roll_hero(d, id, hero, group),
            _ => Ok(false),
        };
        match r {
            Ok(changed) => rolled += usize::from(changed),
            Err(e) => (d.log)(format!("shuffle: {id} was not rolled: {e}")),
        }
    }
    write_groups(d.settings, &groups)?;
    Ok(rolled)
}

fn roll_slot(d: &mut Roll, id: &str, slot: &str, group: &mut Group) -> Result<bool, String> {
    let table_on = d.settings.get("schemaPatch") == Some(&Value::Bool(true));
    if !table_on && !crate::schema::goes_as_files(slot) {
        (d.log)(format!("shuffle: {id} skipped, the item table is off"));
        return Ok(false);
    }
    let items = crate::schema::items_of(&(d.table)()?.0).map_err(|e| e.to_string())?;
    let names: std::collections::HashMap<String, String> =
        crate::schema::cosmetic_options(&items, slot).into_iter().collect();
    // a game that lists nothing for the category could not be read: the list is not emptied over that
    if names.is_empty() {
        (d.log)(format!("shuffle: {id} skipped, the game lists no looks for it"));
        return Ok(false);
    }
    let had = group.ids.len();
    group.ids.retain(|x| names.contains_key(x));
    if group.ids.len() != had {
        (d.log)(format!("shuffle: {id} dropped {} look(s) the game no longer has", had - group.ids.len()));
    }
    if group.ids.len() < 2 {
        (d.log)(format!("shuffle: {id} skipped, fewer than two looks in the list"));
        return Ok(false);
    }
    let worn = worn_by(d.library.list(), id);
    let shown = |x: &&String| table_on || crate::schema::item_goes_as_files(slot, &names[*x]);
    let pool: Vec<&String> = group.ids.iter().filter(|x| **x != worn).filter(shown).collect();
    if pool.is_empty() {
        (d.log)(format!("shuffle: {id} skipped, its other looks need the item table"));
        return Ok(false);
    }
    let next = pool[(d.random)(pool.len())].clone();
    put_on(d.library, slot, &next, &names[&next])?;
    group.last = Some(next);
    Ok(true)
}

fn roll_hero(d: &mut Roll, id: &str, hero: &str, group: &mut Group) -> Result<bool, String> {
    // nothing equipped is nothing to leave out: a hero stripped by hand has had their shuffle switched off
    let worn = worn_by(d.library.list(), id);
    let looks: Vec<Vec<Value>> = saved_looks(d.settings)
        .iter()
        .filter(|l| l.get("hero").and_then(Value::as_str) == Some(hero))
        .filter(|l| l.get("id").and_then(Value::as_str).is_some_and(|i| group.ids.iter().any(|x| x == i)))
        .map(|l| picks_of(l, hero))
        // a look with nothing of this hero's in it would be worn as taking everything off
        .filter(|picks| !picks.is_empty())
        .collect();
    if looks.len() < 2 {
        (d.log)(format!("shuffle: {id} skipped, fewer than two looks in the list"));
        return Ok(false);
    }
    let mut pool: Vec<Vec<Value>> = looks.into_iter().filter(|picks| signature_of(picks) != worn).collect();
    if pool.is_empty() {
        (d.log)(format!("shuffle: {id} skipped, every look in the list is the one equipped"));
        return Ok(false);
    }
    let next = Value::Array(pool.swap_remove((d.random)(pool.len())));
    let table = &mut *d.table;
    crate::schema_cosmetics::wear_look(d.library, hero, &next, || table().map(|b| b.0.clone()))?;
    group.last = Some(worn_by(d.library.list(), id));
    Ok(true)
}

/// The category's one row is rewritten. Picked like any other look, every look a shuffle landed on
/// would stay in My mods as a row switched off.
fn put_on(library: &mut Library, slot: &str, item: &str, name: &str) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let of_slot = |r: &&Value| {
        r.get("categoryId").and_then(Value::as_str) == Some("cosmetic")
            && r.get("slot").and_then(Value::as_str) == Some(slot)
    };
    let Some(live) = library.list().iter().filter(of_slot).find(|r| is_worn(r)).map(|r| r["id"].clone()) else {
        crate::schema_cosmetics::pick_cosmetic(library, slot, item, Some(name), None, "")?;
        return Ok(());
    };
    // a row switched off for the same look would now be that look twice
    let twice: Vec<Value> = library
        .list()
        .iter()
        .filter(of_slot)
        .filter(|r| r["id"] != live && r.get("itemId").map(crate::js::string).as_deref() == Some(item))
        .map(|r| r["id"].clone())
        .collect();
    for id in twice {
        library.remove_record(&id, None).map_err(io)?;
    }
    library.update(&live, &json!({ "name": name, "itemId": item }), None).map_err(io)?;
    library.drop_fields(&live, &["effectId", "targetItemId"], None).map_err(io)?;
    Ok(())
}
