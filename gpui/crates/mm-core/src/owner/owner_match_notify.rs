//! The heads-up of match mode (owner_match.rs): a system notification when Dota names the player's
//! hero in the draft and Restart & play would change what the game has, for a player who has Dota in
//! front of them and the app behind it. It restarts nothing by itself: its button opens `RESTART_LINK`,
//! which brings the app forward and presses Restart & play there, so the app asks as it always does; a
//! click on the rest of it opens `SHOW_LINK`, which only puts that button in focus (owner_links.rs).
//!
//! It is off until the player turns it on (settings matchNotify, a switch in the match mode dialog),
//! shows once per match, and appears only in hero selection and strategy time: a restart later costs
//! game time. Whether Restart & play is on offer is the status bar's own rule
//! (renderer/shell/match-pill.ts pillModel): a notification for a restart the pill does not offer would
//! send the player to a button that is not there.
//!
//! It stays until a little after the player spawns, and is taken down sooner if the match is left, Dota
//! closes, a restart starts or it is switched off. A mode that reports none of that is covered by a
//! limit. Only Windows can be told to take it down (src-tauri/src/toast_windows.rs).

use serde_json::{json, Value};

use super::*;

pub const CHANNELS: &[&str] = &["match:setNotify"];

/// What the notification's button opens: the app comes forward and presses its Restart & play.
pub const RESTART_LINK: &str = "d2mm://restart-and-play";
/// What a click elsewhere on it opens, easier to do by accident: forward, with the button in focus.
pub const SHOW_LINK: &str = "d2mm://show-restart";

/// How long it stays after the player spawns (or the horn, where no spawn is reported).
const LINGER_MS: u64 = if cfg!(test) { 200 } else { 20_000 };
/// The longest it stays, for a mode whose reports never say the player spawned.
const MAX_MS: u64 = if cfg!(test) { 3000 } else { 3 * 60 * 1000 };

/// What is kept of the heads-up between reports.
#[derive(Debug, Default)]
pub(super) struct Memory {
    /// the match it was shown for (its id, empty when Dota sends none), until Dota closes
    pub told: Option<String>,
    /// the number of the one on screen, so a late timer cannot take down a newer one
    pub up: Option<u64>,
    /// the hero it names, for a swap
    hero: String,
    /// the player spawned: its last seconds are running
    ending: bool,
    count: u64,
}

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(set(o, crate::js::truthy(&arg(args, 0)))))
}

/// The phases a hero is picked and changed in. A hero named later, or by an app that started in the
/// middle of a game, shows nothing here: the pill still says it.
const DRAFT: [&str; 2] = ["DOTA_GAMERULES_STATE_HERO_SELECTION", "DOTA_GAMERULES_STATE_STRATEGY_TIME"];

/// What decides whether the heads-up is shown.
pub(super) struct Facts<'a> {
    /// match mode is on
    pub on: bool,
    /// the player turned the heads-up on (settings matchNotify)
    pub notify: bool,
    /// Dota is running
    pub running: bool,
    /// where Restart & play is, if it runs
    pub step: Option<&'a str>,
    /// `map.game_state` of the last report
    pub phase: Option<&'a str>,
    /// the hero Dota named, as the builder's slots go by it: luna
    pub hero: Option<&'a str>,
    /// the heroes whose looks the game is built with (settings matchPlanHeroes / matchHero)
    pub applied: &'a [&'a str],
    /// a build waits for Dota to close
    pub pending: bool,
    /// the picks of every other hero that are on: what a restart for this hero would pause
    pub others: usize,
    /// this match was told already
    pub told: bool,
}

/// The status bar's rule for offering Restart & play for this hero, as match-pill.ts has it.
fn offered(hero: &str, applied: &[&str], pending: bool, others: usize) -> bool {
    // the game has this hero's looks (alone or as part of a plan)
    let has_it = applied.contains(&hero) && !pending;
    // no other hero's looks to pause, and none of a hero's still in the game: it is right as it is
    let nothing_to_change = others == 0 && applied.is_empty() && !pending;
    !has_it && !nothing_to_change
}

/// Whether the heads-up is shown now: the pill's rule, with the draft, the switch and the once-a-match
/// on top.
pub(super) fn wanted(f: &Facts) -> bool {
    let Some(hero) = f.hero else { return false };
    let in_draft = f.phase.is_some_and(|p| DRAFT.contains(&p));
    let due = f.on && f.notify && f.running && f.step.is_none() && in_draft && !f.told;
    due && offered(hero, f.applied, f.pending, f.others)
}

/// A swap while it is on screen: it is renamed where it is, not shown again. A new hero with nothing to
/// restart for takes it down.
fn rename(o: &Owner) {
    let (hero, offer) = {
        let mut c = o.core();
        let w = &c.match_watch;
        let Some(hero) = w.last.as_ref().and_then(Report::short_hero).map(String::from) else { return };
        if w.heads_up.up.is_none() || w.heads_up.hero == hero {
            return;
        }
        let applied = crate::match_hold::stored_targets(&c.settings);
        let applied_refs: Vec<&str> = applied.iter().map(String::as_str).collect();
        let others = crate::match_hold::held_count(c.library.list(), &hero);
        let offer = offered(&hero, &applied_refs, w.owed, others);
        c.match_watch.heads_up.hero.clone_from(&hero);
        (hero, offer)
    };
    if !offer {
        hide(o);
    } else if let Err(e) = o.shell.request("app.notifyUpdate", vec![json!(words(&hero))]) {
        o.diag(&format!("match: heads-up not renamed for {hero}: {e}"));
    }
}

/// What a report means for the one on screen.
fn follow(o: &Owner) {
    let (id, gone) = {
        let mut c = o.core();
        let w = &mut c.match_watch;
        let Some(id) = w.heads_up.up else { return };
        let phase = w.last.as_ref().and_then(|l| l.phase.as_deref());
        let key = w.last.as_ref().and_then(|l| l.match_id.clone()).unwrap_or_default();
        // out of the match, in another one, or past its end
        let gone = phase.is_none_or(|p| p.ends_with("POST_GAME")) || w.heads_up.told.as_ref() != Some(&key);
        let spawned = phase.is_some_and(|p| p.ends_with("PRE_GAME") || p.ends_with("GAME_IN_PROGRESS"));
        if !gone && (!spawned || std::mem::replace(&mut w.heads_up.ending, true)) {
            return;
        }
        (id, gone)
    };
    if gone {
        hide(o);
    } else {
        hide_after(o, id, LINGER_MS);
    }
}

fn hide_after(o: &Owner, id: u64, ms: u64) {
    let me = o.me.clone();
    let _ = crate::owner::core_watch::spawn_named("match-notify-hide", move || {
        std::thread::sleep(Duration::from_millis(ms));
        if let Some(o) = me.upgrade() {
            let still = o.core().match_watch.heads_up.up == Some(id);
            if still {
                hide(&o);
            }
        }
    });
}

/// The one on screen taken down, if there is one.
pub(super) fn hide(o: &Owner) {
    if o.core().match_watch.heads_up.up.take().is_some() {
        let _ = o.shell.request("app.notifyHide", vec![]);
    }
}

/// The window is about to be told of a change: a restart under way, or match mode switched off, leaves
/// nothing for the heads-up to offer.
pub(super) fn settle(o: &Owner) {
    let moot = {
        let c = o.core();
        c.match_watch.step.is_some() || !crate::match_hold::on(&c.settings)
    };
    if moot {
        hide(o);
    }
}

/// A report changed something: the heads-up is shown if it is due, and not again for this match.
/// The match is the report's id; a game that sends none is one match until Dota closes.
pub(super) fn consider(o: &Owner) {
    follow(o);
    rename(o);
    let running = (o.opts.dota_running)();
    let (hero, id) = {
        let mut c = o.core();
        let w = &c.match_watch;
        let Some(last) = w.last.as_ref() else { return };
        let key = last.match_id.clone().unwrap_or_default();
        let hero = last.short_hero().map(String::from);
        let applied = crate::match_hold::stored_targets(&c.settings);
        let applied_refs: Vec<&str> = applied.iter().map(String::as_str).collect();
        let others = hero.as_deref().map_or(0, |h| crate::match_hold::held_count(c.library.list(), h));
        let facts = Facts {
            on: crate::match_hold::on(&c.settings),
            notify: c.settings.get("matchNotify").is_some_and(crate::js::truthy),
            running,
            step: w.step,
            phase: last.phase.as_deref(),
            hero: hero.as_deref(),
            applied: &applied_refs,
            pending: w.owed,
            others,
            told: w.heads_up.told.as_deref() == Some(key.as_str()),
        };
        if !wanted(&facts) {
            return;
        }
        // told whether or not the player sees it: with the app in front the pill is in view, and a
        // notification that came a minute later would be about a hero already on the screen
        let memory = &mut c.match_watch.heads_up;
        memory.told = Some(key);
        memory.count += 1;
        memory.up = Some(memory.count);
        memory.ending = false;
        memory.hero = hero.clone().unwrap_or_default();
        (hero.unwrap_or_default(), memory.count)
    };
    // off the listener's thread: the shell asks the window, and the next post waits for the loop
    let me = o.me.clone();
    let _ = crate::owner::core_watch::spawn_named("match-notify-show", move || {
        if let Some(o) = me.upgrade() {
            show(&o, &hero, id);
        }
    });
}

/// What the notification says of this hero.
fn words(hero: &str) -> String {
    let name = crate::hero_names::display_name(hero);
    t("Выбран герой {0}. Открой приложение и нажми «Перезапустить и играть».", &[json!(name)])
}

/// The notification, as the shell shows it (src-tauri/src/backend.rs `app.notify`).
fn show(o: &Owner, hero: &str, id: u64) {
    let title = t("Матч-режим", &[]);
    let body = words(hero);
    let button = t("Перезапустить и играть", &[]);
    match o
        .shell
        .request("app.notify", vec![json!(title), json!(body), json!(button), json!(RESTART_LINK), json!(SHOW_LINK)])
    {
        // the shell answers false when the app is in front of the player
        Ok(Value::Bool(false)) => {
            o.core().match_watch.heads_up.up = None;
            o.diag(&format!("match: heads-up for {hero} not shown, the app is in front"));
        }
        Ok(_) => {
            o.diag(&format!("match: heads-up for {hero} sent"));
            // a report may have ended it while it was on its way to the screen
            let still = o.core().match_watch.heads_up.up == Some(id);
            if still {
                hide_after(o, id, MAX_MS);
            } else {
                let _ = o.shell.request("app.notifyHide", vec![]);
            }
        }
        Err(e) => o.diag(&format!("match: heads-up for {hero} failed: {e}")),
    }
}

/// The switch, added to what the pill and the dialog draw from.
pub(super) fn in_state(mut state: Value, settings: &crate::settings::Settings) -> Value {
    state["notify"] = json!(settings.get("matchNotify").is_some_and(crate::js::truthy));
    state
}

/// Dota closed for good, not for Restart & play (whose own close keeps the memory, since the player comes
/// back to the same match): the next match is a new one, even if it has no id.
pub(super) fn forget(o: &Owner) {
    hide(o);
    o.core().match_watch.heads_up.told = None;
}

/// The dialog's switch for the heads-up. Turning it on in the middle of a draft shows nothing at
/// once: the player has the window in front of them, and the pill says the same.
fn set(o: &Owner, on: bool) -> Value {
    let _ = o.core().settings.set("matchNotify", json!(on));
    o.diag(&format!("match: heads-up {}", if on { "on" } else { "off" }));
    if !on {
        hide(o);
    }
    tell(o)
}
