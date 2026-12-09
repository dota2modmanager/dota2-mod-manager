//! "Plan to play as": the player names the hero before Dota starts, and the game is built with that
//! hero's looks and no other hero's, so a restart in the middle of the draft is not needed, and a
//! Dota that reports nothing can still be narrowed. It is the narrowing Restart & play makes
//! (`matchHero`, schema/match_hold.rs), set by hand and built here, with Dota closed, behind the
//! same gate: Play and installs wait while it builds.
//!
//! It ends the way a hero from Restart & play does: the player clears it, match mode goes off, Dota
//! closes, or the app starts with no Dota running (owner_match.rs). Where Dota's close or the app's
//! start ends it, the hero is kept as `matchPlanEnded`, so the pill says the plan is over until the
//! player chooses again, or presses Play. Dota started from Steam does not say anything about it.

use super::*;
use crate::settings::Settings;

/// The hero as the build names it (luna, not npc_dota_hero_luna), or None for what is no hero's id.
fn clean(hero: &str) -> Option<String> {
    let hero = hero.trim().strip_prefix("npc_dota_hero_").unwrap_or_else(|| hero.trim());
    let fits = !hero.is_empty()
        && hero.len() <= 48
        && hero.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    fits.then(|| hero.to_string())
}

/// Plan a hero, or with none clear the plan. The answer is the first step; the build runs on its own
/// thread and the pill follows it in `step`.
pub fn plan(o: &Owner, hero: Option<&str>) -> Value {
    let serial = o.core().match_watch.serial.clone();
    let _serial = serial.lock().unwrap_or_else(|e| e.into_inner());
    if !is_on(o) {
        return answer(Err(t("Матч-режим выключен", &[])));
    }
    let hero = match hero.map(clean) {
        Some(None) => return answer(Err(t("Неизвестный герой", &[]))),
        Some(some) => some,
        None => None,
    };
    // the game holds its paks open while it runs: a hero is chosen with Dota closed
    if (o.opts.dota_running)() {
        return answer(Err(t("Dota открыта: выбери героя, когда закроешь её", &[])));
    }
    let before = {
        let mut c = o.core();
        let before = c.settings.get("matchHero").and_then(Value::as_str).filter(|h| !h.is_empty()).map(String::from);
        // a restart or another plan is under way, or this is the hero the build is for already
        if c.match_watch.step.is_some() || before == hero {
            drop(c);
            return answer(Ok(state(o, false)));
        }
        // the check of the step and the claim of it are one lock: two quick clicks cannot both pass
        c.match_watch.step = Some("planning");
        c.match_watch.owed = false;
        disarm_revert(&mut c.match_watch);
        let _ = c.settings.set("matchHero", hero.as_deref().map_or(Value::Null, |h| json!(h)));
        let _ = c.settings.set("matchPlanned", json!(hero.is_some()));
        let _ = c.settings.set("matchBuilding", json!(hero.is_some()));
        let _ = c.settings.set("matchPlanEnded", Value::Null);
        before
    };
    o.diag(&format!("match mode: plan to play as {}", hero.as_deref().unwrap_or("no hero")));
    // told before the build can finish: the answer is the first step, and the pill follows the rest
    let told = tell(o);
    let me = o.me.clone();
    let _ = crate::owner::core_watch::spawn_named("match-plan", move || {
        if let Some(o) = me.upgrade() {
            build(&o, hero.as_deref(), before);
        }
    });
    answer(Ok(told))
}

/// The build for the plan. A Dota that was started meanwhile keeps its paks, so nothing is written
/// and the plan stays what it was.
pub(super) fn build(o: &Owner, hero: Option<&str>, before: Option<String>) {
    if (o.opts.dota_running)() {
        o.diag("match mode: Dota started before the plan was built, the plan stays as it was");
        let mut c = o.core();
        let _ = c.settings.set("matchHero", before.as_deref().map_or(Value::Null, |h| json!(h)));
        let _ = c.settings.set("matchPlanned", json!(before.is_some()));
        let _ = c.settings.set("matchBuilding", json!(false));
        drop(c);
        set_step(o, None);
        return;
    }
    // false: the build ran too long, and the plan was let go with the step
    if build_for_restart(o, hero, "planning") {
        set_step(o, None);
    }
}

/// The answer to Play and to a second Restart & play while one is under way: Dota is closed and
/// started again by the app, and a second start, or a pak written meanwhile, would collide with it.
/// A plan's build (plan.rs) holds the same gate, with its own words: no Dota is being restarted then.
pub fn restarting(o: &Owner) -> Option<Value> {
    let step = o.core().match_watch.step?;
    let error = if step == "planning" {
        t("Строится образ героя: подожди, пока он закончится", &[])
    } else {
        t("Идёт перезапуск Dota: подожди, пока он закончится", &[])
    };
    Some(json!({ "error": error }))
}

/// The hero a Restart & play is for. Pressing Force close is the same restart again, so the hero it
/// was for stays; and a hero the player planned stays while Dota reports none, where a hero a
/// restart applied before goes back to every hero's looks. Whatever the restart is for, the plan is
/// over once Dota names another hero, and the note that it ended is no longer needed.
pub(super) fn restart_hero(
    settings: &mut Settings,
    reported: Option<String>,
    kept: Option<String>,
    forced: bool,
) -> Option<String> {
    let planned = settings.get("matchPlanned").is_some_and(crate::js::truthy);
    let hero = if forced || planned { reported.or_else(|| kept.clone()) } else { reported };
    let _ = settings.set("matchPlanned", json!(planned && hero.is_some() && hero == kept));
    if hero.is_some() {
        let _ = settings.set("matchPlanEnded", Value::Null);
    }
    hero
}

/// The hero's looks came off because Dota closed, or was not running when the app started: kept so
/// the pill can say so. Not said with match mode off, which has nothing to say about a hero.
pub(super) fn ended(o: &Owner, hero: &str) {
    let mut c = o.core();
    let _ = c.settings.set("matchPlanned", json!(false));
    if crate::match_hold::on(&c.settings) {
        let _ = c.settings.set("matchPlanEnded", json!(hero));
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
