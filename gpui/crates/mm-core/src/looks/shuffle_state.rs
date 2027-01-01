//! The shuffle lists: which looks the player flagged, and whether they are being shuffled
//! (shuffle_roll.rs rolls them). One settings object (`shuffle`), by group: `slot:<slot>` is a
//! category of looks from the game, and `hero:item:axe:` is the looks saved for a hero in the Hero
//! builder. The 5.x versions wrote the same object, so its shape stays theirs.
//!
//! A group keeps what it wore when its shuffle was switched on or last rolled. A look put on or
//! taken off by hand since then, from any screen, leaves it wearing something else, and that is how
//! a hand pick turns the shuffle off without every screen that picks having to know about shuffling.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use crate::settings::Settings;

/// The settings key the lists are kept under.
pub const KEY: &str = "shuffle";
/// Whether a close of Dota rolls; off, only ReShuffle does. Anything but `false` is on: settings from
/// before the switch keep rolling.
pub const ON_CLOSE: &str = "shuffleOnClose";

pub fn rolls_on_close(settings: &Settings) -> bool {
    settings.get(ON_CLOSE) != Some(&Value::Bool(false))
}

/// One category's or one hero's list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    /// the flagged looks: the game's item ids for a category, the saved looks' own ids for a hero
    pub ids: Vec<String>,
    pub on: bool,
    /// what the group wore when the shuffle was switched on or last rolled
    pub last: Option<String>,
}

/// Every list there is, by group id.
pub type Groups = IndexMap<String, Group>;

fn is_name(s: &str, more: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || more.contains(c))
}

/// The category a group is for, or None when the id is no category's. The builder's slots are a
/// hero's, not one.
pub fn slot_of_group(group: &str) -> Option<&str> {
    group.strip_prefix("slot:").filter(|s| is_name(s, "") && *s != "items")
}

/// The prefix of the hero's slots a group is for ("item:axe:"), or None when the id is no hero's.
pub fn hero_of_group(group: &str) -> Option<&str> {
    let hero = group.strip_prefix("hero:")?;
    let name = hero.strip_prefix("item:")?.strip_suffix(':')?;
    is_name(name, "+").then_some(hero)
}

/// The group a look in this slot belongs to: its category's, or for a hero's item the hero's.
pub fn group_of_slot(slot: &str) -> String {
    match slot.rfind(':').filter(|_| slot.starts_with("item:")) {
        Some(end) => format!("hero:{}", &slot[..=end]),
        None => format!("slot:{slot}"),
    }
}

/// Whether this names a group there can be a list for.
pub fn is_group(group: &str) -> bool {
    slot_of_group(group).is_some() || hero_of_group(group).is_some()
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// A field as String() writes it, empty for one that is missing.
fn said(v: &Value, k: &str) -> String {
    v.get(k).filter(|x| crate::js::truthy(x)).map(crate::js::string).unwrap_or_default()
}

/// A hero's items as one string to compare, in whatever order they come.
pub fn signature_of<'a>(items: impl IntoIterator<Item = &'a Value>) -> String {
    let mut parts: Vec<String> = items
        .into_iter()
        .map(|p| {
            let effect = crate::schema_cosmetics::key_of(p.get("effectId"));
            [text(p, "slot"), &said(p, "itemId"), &effect, &said(p, "targetItemId")].join("|")
        })
        .collect();
    parts.sort();
    parts.join(";")
}

/// The picks of a saved look that are the hero's own.
pub fn picks_of(look: &Value, hero: &str) -> Vec<Value> {
    let picks = look.get("picks").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    picks.iter().filter(|p| text(p, "slot").starts_with(hero)).cloned().collect()
}

/// The looks saved in the Hero builder.
pub fn saved_looks(settings: &Settings) -> &[Value] {
    settings.get("itemLooks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Whether a record is a look that is on.
pub fn is_worn(r: &Value) -> bool {
    text(r, "categoryId") == "cosmetic" && r.get("enabled") != Some(&Value::Bool(false))
}

/// What the group wears now, as one string to compare; empty with nothing on.
pub fn worn_by(records: &[Value], group: &str) -> String {
    let mut on = records.iter().filter(|r| is_worn(r));
    if let Some(hero) = hero_of_group(group) {
        return signature_of(on.filter(|r| text(r, "slot").starts_with(hero) && !said(r, "itemId").is_empty()));
    }
    let Some(slot) = slot_of_group(group) else { return String::new() };
    on.find(|r| text(r, "slot") == slot).map(|r| said(r, "itemId")).unwrap_or_default()
}

/// The equipped look as the group's list knows looks: a category's item, or the saved look a hero
/// wears. Empty with nothing equipped, and on a hero whose outfit was never saved.
pub fn equipped_in(settings: &Settings, records: &[Value], group: &str) -> String {
    let worn = worn_by(records, group);
    let Some(hero) = hero_of_group(group).filter(|_| !worn.is_empty()) else { return worn };
    saved_looks(settings)
        .iter()
        .find(|l| text(l, "hero") == hero && signature_of(&picks_of(l, hero)) == worn)
        .map(|l| text(l, "id").to_string())
        .unwrap_or_default()
}

/// A list without the saved looks the player has deleted since. A category's list is the roll's to
/// check.
pub fn without_deleted(settings: &Settings, group: &str, ids: Vec<String>) -> Vec<String> {
    if hero_of_group(group).is_none() {
        return ids;
    }
    let saved: HashSet<&str> = saved_looks(settings).iter().map(|l| text(l, "id")).collect();
    ids.into_iter().filter(|x| saved.contains(x.as_str())).collect()
}

/// The ids with every one there once, in the order they first come.
fn once(ids: impl IntoIterator<Item = String>) -> Vec<String> {
    ids.into_iter().collect::<indexmap::IndexSet<String>>().into_iter().collect()
}

/// The lists as an object keeps them (the settings, or a preset), with anything a hand-edited file
/// got wrong left out.
pub fn groups_in(kept: Option<&Value>) -> Groups {
    let mut out = Groups::new();
    for (id, g) in kept.and_then(Value::as_object).into_iter().flatten() {
        let Some(ids) = g.get("ids").and_then(Value::as_array).filter(|_| is_group(id)) else { continue };
        let ids = once(ids.iter().filter_map(Value::as_str).filter(|x| !x.is_empty()).map(String::from));
        let last = g.get("last").and_then(Value::as_str).map(String::from);
        out.insert(id.clone(), Group { ids, on: g.get("on") == Some(&Value::Bool(true)), last });
    }
    out
}

/// The lists as the settings keep them.
pub fn read_groups(settings: &Settings) -> Groups {
    groups_in(settings.get(KEY))
}

/// The lists as given, kept. A group with no looks and no shuffle is not worth keeping.
pub fn write_groups(settings: &mut Settings, groups: &Groups) -> Result<(), String> {
    let mut out = Map::new();
    for (id, g) in groups.iter().filter(|(_, g)| !g.ids.is_empty() || g.on) {
        let mut kept = json!({ "ids": g.ids, "on": g.on });
        if let Some(last) = &g.last {
            kept["last"] = json!(last);
        }
        out.insert(id.clone(), kept);
    }
    settings.set(KEY, Value::Object(out)).map_err(|e| e.to_string())
}

/// The lists, with every shuffle off whose look was changed by hand since it was last ours, and
/// whether that is any different from what the settings keep.
pub fn groups_now(settings: &Settings, records: &[Value]) -> (Groups, bool) {
    let mut groups = read_groups(settings);
    let mut changed = false;
    for (id, g) in &mut groups {
        let had = g.ids.len();
        g.ids = without_deleted(settings, id, std::mem::take(&mut g.ids));
        changed |= g.ids.len() != had;
        if g.on && g.last.as_deref() != Some(worn_by(records, id).as_str()) {
            g.on = false;
            g.last = None;
            changed = true;
        }
    }
    (groups, changed)
}

/// [`groups_now`], kept: a shuffle found switched off by a hand pick stays off, even if the old look
/// goes back on.
pub fn current_groups(settings: &mut Settings, records: &[Value]) -> Groups {
    let (groups, changed) = groups_now(settings, records);
    if changed {
        // a file that cannot be written says so at the next change the player makes
        let _ = write_groups(settings, &groups);
    }
    groups
}

/// Looks into a group's list, or out of it: one from its card, or all of them at once.
pub fn set_member(
    settings: &mut Settings,
    records: &[Value],
    group: &str,
    ids: &[String],
    member: bool,
) -> Result<(), String> {
    let mut groups = current_groups(settings, records);
    let g = groups.entry(group.to_string()).or_default();
    let had = std::mem::take(&mut g.ids);
    g.ids = if member {
        once(had.into_iter().chain(ids.iter().cloned()))
    } else {
        let given: HashSet<&String> = ids.iter().collect();
        had.into_iter().filter(|x| !given.contains(x)).collect()
    };
    // the switch shows off with fewer than two looks: left on here, the next look flagged would
    // start it unasked
    if g.ids.len() < 2 {
        g.on = false;
        g.last = None;
    }
    write_groups(settings, &groups)
}

/// A group's shuffle switched on or off. The list stays either way.
pub fn set_switch(settings: &mut Settings, records: &[Value], group: &str, on: bool) -> Result<(), String> {
    let mut groups = current_groups(settings, records);
    let g = groups.entry(group.to_string()).or_default();
    g.on = on;
    g.last = on.then(|| worn_by(records, group));
    write_groups(settings, &groups)
}

/// The lists as the window and a preset have them: `{ "slot:courier": { ids, on } }`.
pub fn shown(groups: &Groups) -> Value {
    groups.iter().map(|(id, g)| (id.clone(), json!({ "ids": g.ids, "on": g.on }))).collect::<Map<_, _>>().into()
}
