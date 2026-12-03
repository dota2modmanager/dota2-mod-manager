//! Match mode's hold on the item builder's picks (owner/owner_match.rs). With match mode on, the
//! build takes none of the picks that dress a hero, so every other player on a hero keeps the
//! cosmetics they chose and not the player's.
//!
//! The library is not changed. A held pick stays on in it, and its tick and the hero's looks say so;
//! only the copy of the records a build works from has it off, marked `heldForMatch` so the build
//! keeps what it made of it (schema_build.rs) and turning match mode off is quick. Turning it off
//! builds every pick again, and nothing has to be put back.
//!
//! A look that dresses no hero (a courier, wards, the HUD, the weather) is never held.

use serde_json::Value;

use crate::schema_build::is_item_pick;
use crate::settings::Settings;

/// Whether match mode is on (settings matchMode).
pub fn on(settings: &Settings) -> bool {
    settings.get("matchMode").is_some_and(crate::js::truthy)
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

/// Whether match mode, when `on`, leaves this record out of the build.
pub fn held(rec: &Value, on: bool) -> bool {
    on && is_item_pick(rec)
        && rec.get("enabled") != Some(&Value::Bool(false))
        && !slot_heroes(rec.get("slot").and_then(Value::as_str).unwrap_or("")).is_empty()
}

/// The records as a build sees them: the held picks off, and marked.
pub fn as_built(records: &[Value], settings: &Settings) -> Vec<Value> {
    let on = on(settings);
    records
        .iter()
        .map(|r| {
            let mut copy = r.clone();
            if held(r, on) {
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
    fn on_holds_every_hero_look_and_nothing_else_and_off_holds_nothing() {
        let hero = pick("item:luna:head");
        let shared = pick("item:luna+axe:weapon");
        let courier = pick("item::courier");
        let hud = json!({ "categoryId": "cosmetic", "slot": "hud", "itemId": "2" });
        let a_mod = json!({ "categoryId": "imported", "name": "DR_Arc" });
        let off_pick = json!({ "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "1", "enabled": false });
        for r in [&hero, &shared, &courier, &hud, &a_mod, &off_pick] {
            assert!(!held(r, false), "{r}");
        }
        assert!(held(&hero, true) && held(&shared, true));
        for r in [&courier, &hud, &a_mod] {
            assert!(!held(r, true), "{r}: dresses no hero");
        }
        assert!(!held(&off_pick, true), "a pick taken off is off already");
    }

    #[test]
    fn the_build_sees_held_picks_off_and_the_library_keeps_them_on() {
        let dir = std::env::temp_dir().join(format!("mm-hold-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::new(&dir);
        settings.set("matchMode", json!(true)).unwrap();
        let records = vec![pick("item:luna:head"), pick("item::courier")];
        let built = as_built(&records, &settings);
        assert_eq!((built[0]["enabled"].clone(), built[0]["heldForMatch"].clone()), (json!(false), json!(true)));
        assert_eq!(built[1], records[1], "a look of no hero is built as ever");
        assert_eq!(records[0].get("enabled"), None, "the library's records are not touched");
        settings.set("matchMode", json!(false)).unwrap();
        assert_eq!(as_built(&records, &settings), records);
        let _ = std::fs::remove_dir_all(dir);
    }
}
