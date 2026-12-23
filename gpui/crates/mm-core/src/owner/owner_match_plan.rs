//! "Plan to play as": the player names up to 5 heroes before Dota starts, and the game is built with
//! those heroes' looks and no other hero's, so a restart in the middle of the draft is not needed,
//! and a Dota that reports nothing can still be narrowed. It uses the same hold Restart & play uses
//! (`matchPlanHeroes` / `matchHero`, schema/match_hold.rs), set by hand and built here, with Dota
//! closed, behind the same gate: Play and installs wait while it builds.
//!
//! It ends the way a hero from Restart & play does: the player clears it, match mode goes off, Dota
//! closes, or the app starts with no Dota running (owner_match.rs). Where Dota's close or the app's
//! start ends it, the heroes are kept as `matchPlanEnded`, so the pill says the plan is over until
//! the player chooses again, or presses Play. Dota started from Steam does not say anything about it.

use super::*;
use crate::match_hold::MAX_PLAN_HEROES;
use crate::settings::Settings;

/// The hero as the build names it (luna, not npc_dota_hero_luna), or None for what is no hero's id.
fn clean(hero: &str) -> Option<String> {
    let hero = hero.trim().strip_prefix("npc_dota_hero_").unwrap_or_else(|| hero.trim());
    let fits = !hero.is_empty()
        && hero.len() <= 48
        && hero.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    fits.then(|| hero.to_string())
}

/// Entry from IPC (`match:plan`): accepts null/empty to clear, a single hero id, or a list of up to 5.
pub fn plan_arg(o: &Owner, v: &Value) -> Value {
    match v {
        Value::Null => plan(o, &[]),
        Value::String(s) => plan(o, &[s.as_str()]),
        Value::Array(arr) => {
            let mut list = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(s) = item.as_str() else {
                    return answer(Err(t("Неизвестный герой", &[])));
                };
                list.push(s);
            }
            plan(o, &list)
        }
        _ => answer(Err(t("Неизвестный герой", &[]))),
    }
}

/// Plan up to 5 heroes, or with an empty slice clear the plan. The answer is the first step; the
/// build runs on its own thread and the pill follows it in `step`.
pub fn plan(o: &Owner, heroes: &[&str]) -> Value {
    let serial = o.core().match_watch.serial.clone();
    let _serial = serial.lock().unwrap_or_else(|e| e.into_inner());
    if !is_on(o) {
        return answer(Err(t("Матч-режим выключен", &[])));
    }
    let mut cleaned: Vec<String> = Vec::with_capacity(heroes.len());
    for raw in heroes {
        let Some(id) = clean(raw) else {
            return answer(Err(t("Неизвестный герой", &[])));
        };
        if !cleaned.contains(&id) {
            cleaned.push(id);
        }
    }
    if cleaned.len() > MAX_PLAN_HEROES {
        return answer(Err(t("Можно выбрать не больше {0} героев", &[json!(MAX_PLAN_HEROES)])));
    }
    // the game holds its paks open while it runs: heroes are chosen with Dota closed
    if (o.opts.dota_running)() {
        return answer(Err(t("Dota открыта: выбери героя, когда закроешь её", &[])));
    }
    let (before, was_planned) = {
        let mut c = o.core();
        let before = crate::match_hold::stored_targets(&c.settings);
        let was_planned = c.settings.get("matchPlanned").is_some_and(crate::js::truthy);
        // a restart or another plan is under way, or this is the exact plan already active
        if c.match_watch.step.is_some() || (before == cleaned && (cleaned.is_empty() || was_planned)) {
            drop(c);
            return answer(Ok(state(o, false)));
        }
        // the check of the step and the claim of it are one lock: two quick clicks cannot both pass
        c.match_watch.step = Some("planning");
        c.match_watch.owed = false;
        disarm_revert(&mut c.match_watch);
        let _ = c.settings.set("matchHero", Value::Null);
        let _ = c.settings.set("matchPlanHeroes", json!(cleaned));
        let _ = c.settings.set("matchPlanned", json!(!cleaned.is_empty()));
        let _ = c.settings.set("matchBuilding", json!(!cleaned.is_empty()));
        let _ = c.settings.set("matchPlanEnded", Value::Null);
        (before, was_planned)
    };
    let label = if cleaned.is_empty() { "no hero".to_string() } else { cleaned.join(", ") };
    o.diag(&format!("match mode: plan to play as {label}"));
    // told before the build can finish: the answer is the first step, and the pill follows the rest
    let told = tell(o);
    let me = o.me.clone();
    let _ = crate::owner::core_watch::spawn_named("match-plan", move || {
        if let Some(o) = me.upgrade() {
            build(&o, &cleaned, before, was_planned);
        }
    });
    answer(Ok(told))
}

/// The build for the plan. A Dota that was started meanwhile keeps its paks, so nothing is written
/// and the plan stays what it was.
pub(super) fn build(o: &Owner, heroes: &[String], before: Vec<String>, was_planned: bool) {
    if (o.opts.dota_running)() {
        o.diag("match mode: Dota started before the plan was built, the plan stays as it was");
        let mut c = o.core();
        if was_planned {
            let _ = c.settings.set("matchHero", Value::Null);
            let _ = c.settings.set("matchPlanHeroes", json!(before));
            let _ = c.settings.set("matchPlanned", json!(!before.is_empty()));
        } else {
            let _ = c.settings.set("matchHero", before.first().map_or(Value::Null, |h| json!(h)));
            let _ = c.settings.set("matchPlanHeroes", json!([]));
            let _ = c.settings.set("matchPlanned", json!(false));
        }
        let _ = c.settings.set("matchBuilding", json!(false));
        drop(c);
        set_step(o, None);
        return;
    }
    // false: the build ran too long, and the plan was let go with the step
    if build_for_restart(o, heroes, "planning") {
        set_step(o, None);
    }
}

/// The dialog's switch: while a plan is active, everyone else wears stock looks, including heroes
/// the player dresses (schema_service.rs `stock_look_inputs`). Rebuilds when a plan is active.
pub fn set_stock_others(o: &Owner, on: bool) -> Value {
    let serial = o.core().match_watch.serial.clone();
    let _serial = serial.lock().unwrap_or_else(|e| e.into_inner());
    let active_plan = {
        let mut c = o.core();
        let was = c.settings.get("matchPlanStockOthers").is_some_and(crate::js::truthy);
        if c.match_watch.step.is_some() || was == on {
            drop(c);
            return answer(Ok(state(o, false)));
        }
        let _ = c.settings.set("matchPlanStockOthers", json!(on));
        crate::match_hold::on(&c.settings)
            && c.settings.get("matchPlanned").is_some_and(crate::js::truthy)
            && !crate::match_hold::stored_targets(&c.settings).is_empty()
    };
    o.diag(&format!("match mode: stock looks on others while planned {}", if on { "on" } else { "off" }));
    if active_plan {
        rebuild(o);
    }
    answer(Ok(tell(o)))
}

/// The answer to Play and to a second Restart & play while one is under way: Dota is closed and
/// started again by the app, and a second start, or a pak written meanwhile, would collide with it.
/// A plan's build (plan.rs) holds the same gate, with its own words: no Dota is being restarted then.
pub fn restarting(o: &Owner) -> Option<Value> {
    let step = o.core().match_watch.step?;
    if step == "planning" {
        return Some(json!({ "error": t("Строится образ героя: подожди, пока он закончится", &[]) }));
    }
    // closed for a moment only: the install list waits as it does for an open game (pages/queue.rs)
    Some(json!({ "error": t("Идёт перезапуск Dota: подожди, пока он закончится", &[]), "gameOpen": true }))
}

/// The heroes a Restart & play is for. Pressing Force close is the same restart again, so what it
/// was for stays; and planned heroes stay while Dota reports none, where a hero a restart applied
/// before goes back to every hero's looks. Once Dota names a hero, Restart & play narrows to that
/// single `matchHero`, replacing any plan.
pub(super) fn restart_heroes(
    settings: &mut Settings,
    reported: Option<String>,
    kept: &[String],
    forced: bool,
) -> Vec<String> {
    let planned = settings.get("matchPlanned").is_some_and(crate::js::truthy);
    let (heroes, keep_plan) = match reported {
        Some(h) => (vec![h], false),
        None if planned && !kept.is_empty() => (kept.to_vec(), true),
        None if forced => (kept.to_vec(), false),
        None => (Vec::new(), false),
    };
    if keep_plan {
        let _ = settings.set("matchHero", Value::Null);
        let _ = settings.set("matchPlanHeroes", json!(heroes));
        let _ = settings.set("matchPlanned", json!(true));
    } else {
        let _ = settings.set("matchHero", heroes.first().map_or(Value::Null, |h| json!(h)));
        let _ = settings.set("matchPlanHeroes", json!([]));
        let _ = settings.set("matchPlanned", json!(false));
    }
    if !heroes.is_empty() {
        let _ = settings.set("matchPlanEnded", Value::Null);
    }
    heroes
}

/// The heroes whose plan ended when Dota closed (accepts both legacy string and list).
pub(super) fn ended_heroes(settings: &Settings) -> Vec<String> {
    match settings.get("matchPlanEnded") {
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        Some(Value::Array(arr)) => {
            arr.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(String::from).collect()
        }
        _ => Vec::new(),
    }
}

/// Plan fields added to what the pill and the dialog draw from.
pub(super) fn in_state(mut state: Value, settings: &Settings) -> Value {
    let heroes = crate::match_hold::stored_targets(settings);
    let names: Vec<String> = heroes.iter().map(|h| crate::hero_names::display_name(h)).collect();
    let ended = ended_heroes(settings);
    let ended_names: Vec<String> = ended.iter().map(|h| crate::hero_names::display_name(h)).collect();
    state["appliedHeroes"] = json!(heroes);
    state["appliedNames"] = json!(names);
    state["planned"] = json!(settings.get("matchPlanned").is_some_and(crate::js::truthy));
    state["planEndedHeroes"] = json!(ended);
    state["planEndedNames"] = json!(ended_names);
    state["planStockOthers"] = json!(settings.get("matchPlanStockOthers").is_some_and(crate::js::truthy));
    state["schemaPatch"] = json!(settings.get("schemaPatch").is_some_and(crate::js::truthy));
    state
}

/// The heroes' looks came off because Dota closed, or was not running when the app started: kept so
/// the pill can say so. Not said with match mode off, which has nothing to say about a hero.
pub(super) fn ended(o: &Owner, heroes: &[String]) {
    let mut c = o.core();
    let _ = c.settings.set("matchPlanned", json!(false));
    if crate::match_hold::on(&c.settings) && !heroes.is_empty() {
        let val = if heroes.len() == 1 { json!(heroes[0]) } else { json!(heroes) };
        let _ = c.settings.set("matchPlanEnded", val);
    }
}

/// Match mode went off, or everything the app put into the game was removed: no plan, nothing ended.
pub(super) fn forget(settings: &mut Settings) {
    let _ = settings.set("matchPlanned", json!(false));
    let _ = settings.set("matchPlanEnded", Value::Null);
}

/// Play was pressed from the app: the player has seen that the plan ended, whether or not they plan
/// again first (a plan clears it too).
pub fn played(o: &Owner) {
    let had = o.core().settings.get("matchPlanEnded").is_some_and(|v| !v.is_null());
    if had {
        let _ = o.core().settings.set("matchPlanEnded", Value::Null);
        tell(o);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hero_is_named_the_way_the_build_names_it() {
        assert_eq!(clean("luna").as_deref(), Some("luna"));
        assert_eq!(clean("npc_dota_hero_luna").as_deref(), Some("luna"));
        assert_eq!(clean(" npc_dota_hero_abyssal_underlord ").as_deref(), Some("abyssal_underlord"));
        for bad in ["", "npc_dota_hero_", "Luna", "lu na", "../luna", "luna/", &"a".repeat(49)] {
            assert_eq!(clean(bad), None, "{bad:?}");
        }
    }
}
