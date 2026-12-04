//! Match mode's hold on the item builder's picks (owner/owner_match.rs). Outside a match every look is
//! on, as with match mode off. Once the player has restarted for the hero they are in a match with,
//! the game gets that hero's looks and no other hero's, so every other player on a hero keeps the
//! cosmetics they chose. When Dota closes, every look comes back.
//!
//! The library is not changed. A paused pick stays on in it, and its tick and the hero's looks say so;
//! only the copy of the records a build works from has it off, marked `heldForMatch` so the build
//! keeps what it made of it (schema_build.rs) and the hero's next match is quick to build. Turning
//! match mode off builds every pick again, and nothing has to be put back.
//!
//! A look that dresses no hero (a courier, wards, the HUD, the weather) is never held.

use serde_json::Value;

use crate::schema_build::is_item_pick;
use crate::settings::Settings;

/// Whether match mode is on (settings matchMode).
pub fn on(settings: &Settings) -> bool {
    settings.get("matchMode").is_some_and(crate::js::truthy)
}

/// The hero the build is narrowed to, once the player has restarted for one: Some("luna") keeps her
/// looks and no other hero's. None with match mode off, or on with no hero applied: every pick goes in.
pub fn target(settings: &Settings) -> Option<String> {
    if !on(settings) {
        return None;
    }
    settings.get("matchHero").and_then(Value::as_str).map(short).filter(|h| !h.is_empty()).map(String::from)
}

fn short(hero: &str) -> &str {
    hero.strip_prefix("npc_dota_hero_").unwrap_or(hero)
}

/// The heroes a builder slot dresses: item:luna:head is luna's, item:axe+lina:weapon both's, and a
/// slot of no hero (item::courier, hud) nobody's.
pub fn slot_heroes(slot: &str) -> Vec<&str> {
    let Some((heroes, _)) = slot.strip_prefix("item:").and_then(|r| r.split_once(':')) else { return Vec::new() };
    heroes.split('+').map(short).filter(|h| !h.is_empty()).collect()
}

/// Whether match mode leaves this record out of the build, for the `target` above.
pub fn held(rec: &Value, target: Option<&str>) -> bool {
    let Some(hero) = target else { return false };
    if !is_item_pick(rec) || rec.get("enabled") == Some(&Value::Bool(false)) {
        return false;
    }
    let heroes = slot_heroes(rec.get("slot").and_then(Value::as_str).unwrap_or(""));
    !heroes.is_empty() && !heroes.contains(&hero)
}

/// How many of these records a restart for `hero` would leave out: the looks of every other hero that
/// are on. None of them means the build the game has is already the one the restart would make.
pub fn held_count(records: &[Value], hero: &str) -> usize {
    let hero = short(hero);
    records.iter().filter(|r| held(r, Some(hero))).count()
}

/// The records as a build sees them: the held picks off, and marked.
pub fn as_built(records: &[Value], settings: &Settings) -> Vec<Value> {
    let target = target(settings);
    records
        .iter()
        .map(|r| {
            let mut copy = r.clone();
            if held(r, target.as_deref()) {
                copy["enabled"] = Value::Bool(false);
                copy["heldForMatch"] = Value::Bool(true);
            }
            copy
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pick(slot: &str) -> Value {
        json!({ "categoryId": "cosmetic", "slot": slot, "itemId": "1" })
    }

    #[test]
    fn a_slot_names_its_heroes_in_either_form() {
        assert_eq!(slot_heroes("item:luna:head"), vec!["luna"]);
        assert_eq!(slot_heroes("item:axe+lina:weapon"), vec!["axe", "lina"]);
        assert_eq!(slot_heroes("item:npc_dota_hero_axe:head"), vec!["axe"]);
        assert!(slot_heroes("item::courier").is_empty());
        assert!(slot_heroes("items").is_empty());
        assert!(slot_heroes("hud").is_empty());
    }

    #[test]
    fn off_and_resting_hold_nothing_and_a_match_holds_all_but_one() {
        let luna = Some("luna");
        let mine = pick("item:luna:head");
        let shared = pick("item:luna+axe:weapon");
        let other = pick("item:axe:head");
        let courier = pick("item::courier");
        let hud = json!({ "categoryId": "cosmetic", "slot": "hud", "itemId": "2" });
        let a_mod = json!({ "categoryId": "imported", "name": "DR_Arc" });
        // no hero applied (match mode off, or on outside a match): every pick goes in
        for r in [&mine, &shared, &other, &courier, &hud, &a_mod] {
            assert!(!held(r, None), "{r}");
        }
        assert!(!held(&mine, luna), "the hero played");
        assert!(!held(&shared, luna), "an item of hers that another hero shares");
        assert!(held(&other, luna));
        for r in [&courier, &hud, &a_mod] {
            assert!(!held(r, luna), "{r}: dresses no hero");
        }
        let off_pick = json!({ "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "1", "enabled": false });
        assert!(!held(&off_pick, luna), "a pick taken off is off already");
        assert_eq!(held_count(&[mine, shared, other, courier, hud, a_mod, off_pick], "npc_dota_hero_luna"), 1);
    }

    #[test]
    fn the_build_sees_held_picks_off_and_the_library_keeps_them_on() {
        let dir = std::env::temp_dir().join(format!("mm-hold-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::new(&dir);
        settings.set("matchMode", json!(true)).unwrap();
        let records = vec![pick("item:luna:head"), pick("item:axe:head"), pick("item::courier")];
        assert_eq!(as_built(&records, &settings), records, "on, with no match: every look goes in");
        settings.set("matchHero", json!("npc_dota_hero_luna")).unwrap();
        let built = as_built(&records, &settings);
        assert_eq!(built[2], records[2], "a look of no hero is built as ever");
        assert_eq!(records[1].get("enabled"), None, "the library's records are not touched");
        assert_eq!(built[0], records[0], "the hero played goes in");
        assert_eq!((built[1]["enabled"].clone(), built[1]["heldForMatch"].clone()), (json!(false), json!(true)));
        settings.set("matchMode", json!(false)).unwrap();
        assert_eq!(as_built(&records, &settings), records, "off, with a hero still named, holds nothing");
        let _ = std::fs::remove_dir_all(dir);
    }
}
