//! What the item builder's hero window chose on several of a hero's slots, put on with one press
//! and one write of the game. Follows src/schema-pick-many.ts. Unlike a saved look
//! (`schema_cosmetics::wear_look`), the hero's other slots keep what they have.

use serde_json::{json, Value};

use crate::i18n::t;
use crate::library::Library;
use crate::schema_cosmetics::{clear_for_set, cosmetic_record_for, pick_cosmetic, SET_PIECE};

fn is_hero_prefix(hero: &str) -> bool {
    hero.strip_prefix("item:")
        .and_then(|h| h.strip_suffix(':'))
        .is_some_and(|h| !h.is_empty() && h.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '+')))
}

/// A pick's slot and item, when it is one of this hero's: an empty item takes the slot's pick off.
fn pick_of_hero<'a>(hero: &str, p: &'a Value) -> Option<(&'a str, String)> {
    let slot = p.get("slot")?.as_str()?;
    let rest = slot.strip_prefix(hero)?;
    let item = crate::js::string(p.get("itemId")?);
    let fits = !rest.is_empty()
        && rest.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
        && item.chars().all(|c| c.is_ascii_digit());
    fits.then_some((slot, item))
}

/// Put every choice on its slot. Each replacement is checked before anything changes, so one the
/// game cannot take leaves the hero as it was; a slot that is not this hero's is skipped and
/// counted. `text` is read only when a pick replaces another item. (applied, picks).
///
/// `set` is the pieces of the set the choices came from, those worn already among them: what would
/// not go with the set comes off first, as when it is put on whole, and a piece new to the library
/// is marked as the set's.
pub fn pick_many(
    lib: &mut Library,
    hero: &str,
    picks: &Value,
    set: &Value,
    text: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(usize, usize), String> {
    let Some(list) = picks.as_array().filter(|_| is_hero_prefix(hero)) else {
        return Err(t("Образ не найден", &[]));
    };
    let wear: Vec<(&Value, &str, String)> =
        list.iter().filter_map(|p| pick_of_hero(hero, p).map(|(slot, item)| (p, slot, item))).collect();
    let target_of = |p: &Value, item: &str| {
        p.get("targetItemId").filter(|v| !item.is_empty() && !v.is_null() && v.as_str() != Some("")).cloned()
    };
    let table = if wear.iter().any(|(p, _, item)| target_of(p, item).is_some()) { Some(text()?) } else { None };
    let mut replacements = table.as_deref().map(crate::item_replacement::Replacements::new);
    let mut targets = Vec::with_capacity(wear.len());
    for (p, slot, item) in &wear {
        targets.push(match (replacements.as_mut(), target_of(p, item)) {
            (Some(r), Some(target)) => r.check(slot, item, Some(&target))?,
            _ => String::new(),
        });
    }
    let applied = wear.len();
    // the library's file is written once, however many slots there are
    let pieces: Vec<(&str, String)> = set.as_array().into_iter().flatten().filter_map(|p| pick_of_hero(hero, p)).collect();
    lib.batch(|lib| -> Result<(), String> {
        if !pieces.is_empty() {
            clear_for_set(lib, hero, &pieces)?;
        }
        for ((p, slot, item), target) in wear.iter().zip(&targets) {
            if item.is_empty() {
                // a pick has no files of its own: its row is all there is to take off
                if let Some(live) = cosmetic_record_for(lib, slot) {
                    lib.remove_record(&live["id"], None).map_err(|e| e.to_string())?;
                }
                continue;
            }
            let name = p.get("name").filter(|n| crate::js::truthy(n)).map(crate::js::string);
            let effect = p.get("effectId").filter(|e| crate::js::truthy(e)).cloned().unwrap_or(json!(""));
            let of_set = pieces.iter().any(|(s, i)| s == slot && i == item);
            let known = of_set.then(|| lib.list().iter().map(|r| crate::js::string(&r["id"])).collect::<Vec<_>>());
            let put = pick_cosmetic(lib, slot, item, name.as_deref(), Some(&effect), target)?;
            if let (Some(known), Some(r)) = (known, put) {
                if !known.contains(&crate::js::string(&r["id"])) {
                    lib.update(&r["id"], &json!({ SET_PIECE: true }), None).map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())??;
    Ok((applied, list.len()))
}

#[cfg(test)]
#[path = "schema_pick_many_tests.rs"]
mod tests;
