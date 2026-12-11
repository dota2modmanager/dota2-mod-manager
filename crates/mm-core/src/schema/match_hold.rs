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

use std::collections::HashSet;

use serde_json::Value;

use crate::schema_build::is_item_pick;
use crate::settings::Settings;

/// Maximum heroes in a "Plan to play as" list.
pub const MAX_PLAN_HEROES: usize = 5;

/// Whether match mode is on (settings matchMode).
pub fn on(settings: &Settings) -> bool {
    settings.get("matchMode").is_some_and(crate::js::truthy)
}

/// The heroes stored as the active narrowing, regardless of `matchMode`: the planned hero list
/// (`matchPlanHeroes`, up to 5) or Restart & play's single `matchHero` (also a fallback for an
/// unmigrated single-hero plan).
pub fn stored_targets(settings: &Settings) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = settings.get("matchPlanHeroes").and_then(Value::as_array) {
        for h in arr.iter().filter_map(Value::as_str).map(|s| short(s.trim())).filter(|h| !h.is_empty()) {
            if !out.iter().any(|x| x == h) {
                out.push(h.to_string());
                if out.len() == MAX_PLAN_HEROES {
                    break;
                }
            }
        }
    }
    if !out.is_empty() {
        return out;
    }
    settings
        .get("matchHero")
        .and_then(Value::as_str)
        .map(|s| short(s.trim()))
        .filter(|h| !h.is_empty())
        .map(|h| vec![h.to_string()])
        .unwrap_or_default()
}

/// The heroes the build is narrowed to: up to 5 planned heroes, or Restart & play's single hero.
/// Empty with match mode off, or on with no hero applied: every pick goes in.
pub fn targets(settings: &Settings) -> Vec<String> {
    if !on(settings) {
        return Vec::new();
    }
    stored_targets(settings)
}

/// The first hero the build is narrowed to, if any.
pub fn target(settings: &Settings) -> Option<String> {
    targets(settings).into_iter().next()
}

/// When a plan is active and "Everyone else in stock looks, my dressed heroes too"
/// (`matchPlanStockOthers`) is on, returns the planned heroes to leave out of `stock_look`.
/// None otherwise (match mode off, switch off, no active plan, or Restart & play).
pub fn plan_stock_excluded(settings: &Settings) -> Option<HashSet<String>> {
    if !on(settings)
        || !settings.get("matchPlanned").is_some_and(crate::js::truthy)
        || !settings.get("matchPlanStockOthers").is_some_and(crate::js::truthy)
    {
        return None;
    }
    let heroes = stored_targets(settings);
    (!heroes.is_empty()).then(|| heroes.into_iter().collect())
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

/// Whether match mode leaves this record out of the build, for the `targets` above.
/// Empty `targets` means no narrowing (every pick goes in).
pub fn held(rec: &Value, targets: &[&str]) -> bool {
    if targets.is_empty() {
        return false;
    }
    if !is_item_pick(rec) || rec.get("enabled") == Some(&Value::Bool(false)) {
        return false;
    }
    let heroes = slot_heroes(rec.get("slot").and_then(Value::as_str).unwrap_or(""));
    !heroes.is_empty() && !heroes.iter().any(|h| targets.contains(h))
}

/// How many of these records a restart for `hero` would leave out: the looks of every other hero that
/// are on. None of them means the build the game has is already the one the restart would make.
pub fn held_count(records: &[Value], hero: &str) -> usize {
    let hero = short(hero);
    records.iter().filter(|r| held(r, &[hero])).count()
}

/// The records as a build sees them: the held picks off, and marked.
pub fn as_built(records: &[Value], settings: &Settings) -> Vec<Value> {
    let kept = targets(settings);
    let refs: Vec<&str> = kept.iter().map(String::as_str).collect();
    records
        .iter()
        .map(|r| {
            let mut copy = r.clone();
            if held(r, &refs) {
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
        let luna = ["luna"];
        let mine = pick("item:luna:head");
        let shared = pick("item:luna+axe:weapon");
        let other = pick("item:axe:head");
        let courier = pick("item::courier");
        let hud = json!({ "categoryId": "cosmetic", "slot": "hud", "itemId": "2" });
        let a_mod = json!({ "categoryId": "imported", "name": "DR_Arc" });
        // no hero applied (match mode off, or on outside a match): every pick goes in
        for r in [&mine, &shared, &other, &courier, &hud, &a_mod] {
            assert!(!held(r, &[]), "{r}");
        }
        assert!(!held(&mine, &luna), "the hero played");
        assert!(!held(&shared, &luna), "an item of hers that another hero shares");
        assert!(held(&other, &luna));
        for r in [&courier, &hud, &a_mod] {
            assert!(!held(r, &luna), "{r}: dresses no hero");
        }
        let off_pick = json!({ "categoryId": "cosmetic", "slot": "item:axe:head", "itemId": "1", "enabled": false });
        assert!(!held(&off_pick, &luna), "a pick taken off is off already");
        assert_eq!(held_count(&[mine, shared, other, courier, hud, a_mod, off_pick], "npc_dota_hero_luna"), 1);
    }

    #[test]
    fn plan_with_three_heroes_keeps_exactly_those_heroes_looks() {
        let dir = std::env::temp_dir().join(format!("mm-hold-multi-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::new(&dir);
        settings.set("matchMode", json!(true)).unwrap();
        settings.set("matchPlanned", json!(true)).unwrap();
        settings.set("matchPlanHeroes", json!(["luna", "axe", "lina"])).unwrap();
        let records = vec![
            pick("item:luna:head"),
            pick("item:axe:weapon"),
            pick("item:lina:shoulder"),
            pick("item:pudge:head"),
            pick("item:invoker:cape"),
            pick("item:pudge+axe:weapon"),
            pick("item::courier"),
        ];
        let built = as_built(&records, &settings);
        // the 3 planned heroes, a slot shared with one of them, and a non-hero item stay enabled
        for i in [0, 1, 2, 5, 6] {
            assert_eq!(built[i], records[i], "index {i} should stay enabled");
        }
        // every other hero is held back
        for i in [3, 4] {
            assert_eq!((built[i]["enabled"].clone(), built[i]["heldForMatch"].clone()), (json!(false), json!(true)));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plan_stock_excluded_returns_planned_heroes_only_when_switch_and_plan_are_on() {
        let dir = std::env::temp_dir().join(format!("mm-hold-stock-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::new(&dir);
        settings.set("matchMode", json!(true)).unwrap();
        settings.set("matchPlanned", json!(true)).unwrap();
        settings.set("matchPlanHeroes", json!(["luna", "axe", "lina"])).unwrap();
        assert_eq!(plan_stock_excluded(&settings), None, "default off");
        settings.set("matchPlanStockOthers", json!(true)).unwrap();
        assert_eq!(plan_stock_excluded(&settings), Some(HashSet::from(["luna".into(), "axe".into(), "lina".into()])));
        // Restart & play (not a plan) does not activate plan_stock_excluded
        settings.set("matchPlanned", json!(false)).unwrap();
        assert_eq!(plan_stock_excluded(&settings), None);
        // match mode off does not activate it
        settings.set("matchPlanned", json!(true)).unwrap();
        settings.set("matchMode", json!(false)).unwrap();
        assert_eq!(plan_stock_excluded(&settings), None);
        let _ = std::fs::remove_dir_all(dir);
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
