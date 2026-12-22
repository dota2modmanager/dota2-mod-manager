//! What a preset keeps of the shuffle, and what applying one does to it (presets_service.rs).
//!
//! A preset saves every list with its switch, a category's and a hero's. Applied, a category or hero
//! with a saved list gets both back; one the preset has a look for and no list has its shuffle
//! switched off and keeps the list it had; one the preset says nothing about loses its list. A preset
//! saved before presets kept looks changes no looks and touches no list. Shared files and links carry
//! none of it.

use std::collections::HashSet;

use serde_json::Value;

use crate::library::Library;
use crate::settings::Settings;
use crate::shuffle_state::{
    current_groups, group_of_slot, groups_in, groups_now, read_groups, shown, without_deleted, worn_by, write_groups,
    Group, Groups, KEY,
};

fn picks(preset: &Value) -> Option<&Vec<Value>> {
    preset.get("picks").and_then(Value::as_array)
}

fn slot(pick: &Value) -> &str {
    pick.get("slot").and_then(Value::as_str).unwrap_or("")
}

/// The lists as a preset saves them: every category and hero that has one, with its switch.
fn to_save(settings: &mut Settings, library: &Library) -> Value {
    let mut groups = current_groups(settings, library.list());
    groups.retain(|_, g| !g.ids.is_empty());
    shown(&groups)
}

/// The lists as they are now, kept in a preset that was just saved.
pub fn keep_lists(settings: &mut Settings, library: &mut Library, preset_id: &Value) -> std::io::Result<()> {
    let lists = to_save(settings, library);
    library.update_preset(preset_id, &serde_json::json!({ KEY: lists }), None).map(|_| ())
}

/// What a preset saved, without what is no list and without any saved look deleted since.
fn saved_by(settings: &Settings, preset: &Value) -> Groups {
    let mut out = groups_in(preset.get(KEY));
    for (id, g) in &mut out {
        g.ids = without_deleted(settings, id, std::mem::take(&mut g.ids));
    }
    out.retain(|_, g| !g.ids.is_empty());
    out
}

/// The lists and switches set to what the preset says. Called once its looks are on.
pub fn apply_lists(settings: &mut Settings, library: &Library, preset: &Value) -> Result<(), String> {
    let Some(picks) = picks(preset) else { return Ok(()) };
    let mut next = saved_by(settings, preset);
    for (id, g) in &mut next {
        g.last = g.on.then(|| worn_by(library.list(), id));
    }
    let named: HashSet<String> = picks.iter().map(|p| group_of_slot(slot(p))).collect();
    // read as kept: the preset's looks have just gone on, and against them every shuffle looks
    // changed by hand
    for (id, g) in read_groups(settings) {
        if !next.contains_key(&id) && named.contains(&id) {
            next.insert(id, Group { ids: g.ids, on: false, last: None });
        }
    }
    write_groups(settings, &next)
}

/// Whether the lists and switches are as this preset saved them, and nothing it did not save is
/// shuffling.
pub fn lists_are_as(settings: &Settings, library: &Library, preset: &Value) -> bool {
    let saved = saved_by(settings, preset);
    let (now, _) = groups_now(settings, library.list());
    let same = |a: &[String], b: &[String]| {
        a.len() == b.len() && a.iter().collect::<HashSet<_>>() == b.iter().collect::<HashSet<_>>()
    };
    saved.iter().all(|(id, g)| now.get(id).is_some_and(|n| n.on == g.on && same(&n.ids, &g.ids)))
        && now.iter().all(|(id, g)| !g.on || saved.contains_key(id))
}

/// The groups the preset leaves to the shuffle: which of their looks is on says nothing about
/// whether the preset is.
pub fn rotating(settings: &Settings, preset: &Value) -> HashSet<String> {
    saved_by(settings, preset).into_iter().filter(|(_, g)| g.on).map(|(id, _)| id).collect()
}

#[cfg(test)]
#[path = "shuffle_preset_tests.rs"]
mod tests;
