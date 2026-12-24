//! The heads-up notification (owner_match_notify.rs): when it is due, that it is told once a match, and
//! that a Dota that closed for good starts the count again. The rule for whether Restart & play is on
//! offer is the status bar's (renderer/shell/match-pill.ts); each of its cases is pinned here, so a
//! change to one without the other shows. The fixtures and helpers are the parent's
//! (owner_match_tests.rs); the shell is a stand-in that writes down what it was asked, and no test shows
//! a real notification.

use super::super::notify::{handle, wanted, Facts};
use super::*;

const DRAFT: &str = "DOTA_GAMERULES_STATE_HERO_SELECTION";
const STRATEGY: &str = "DOTA_GAMERULES_STATE_STRATEGY_TIME";
const PLAYING: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";

/// A pick in the draft, with another hero's looks on, that the heads-up is due for.
fn due() -> Facts<'static> {
    Facts {
        on: true,
        notify: true,
        running: true,
        step: None,
        phase: Some(DRAFT),
        hero: Some("luna"),
        applied: &[],
        pending: false,
        others: 2,
        told: false,
    }
}

#[test]
fn it_is_due_for_a_hero_picked_in_the_draft_whose_restart_the_pill_offers() {
    assert!(wanted(&due()));
    assert!(wanted(&Facts { phase: Some(STRATEGY), ..due() }), "strategy time is still the draft");
}

#[test]
fn it_waits_for_the_switch_and_for_a_running_dota_with_match_mode_on() {
    assert!(!wanted(&Facts { on: false, ..due() }), "match mode is off");
    assert!(
        !wanted(&Facts { notify: false, ..due() }),
        "the heads-up is off, which it is until the player turns it on"
    );
    assert!(!wanted(&Facts { running: false, ..due() }), "no Dota, no report to speak of");
}

#[test]
fn it_is_for_the_draft_only_and_for_a_named_hero() {
    for phase in [None, Some(PLAYING), Some("DOTA_GAMERULES_STATE_PRE_GAME"), Some("DOTA_GAMERULES_STATE_POST_GAME")] {
        assert!(!wanted(&Facts { phase, ..due() }), "no heads-up in {phase:?}: a restart then costs game time");
    }
    assert!(!wanted(&Facts { hero: None, ..due() }));
}

#[test]
fn it_is_not_for_a_match_it_was_told_for_nor_while_a_restart_runs() {
    assert!(!wanted(&Facts { told: true, ..due() }));
    for step in ["closing", "force", "building", "starting"] {
        assert!(!wanted(&Facts { step: Some(step), ..due() }), "Restart & play is at {step}: the pill is busy");
    }
}

#[test]
fn it_follows_the_pills_rule_for_what_a_restart_would_change() {
    // the game has this hero's looks (alone or in a multi-hero plan): the pill says it is done
    assert!(!wanted(&Facts { applied: &["luna"], others: 0, ..due() }));
    assert!(!wanted(&Facts { applied: &["luna"], ..due() }));
    assert!(!wanted(&Facts { applied: &["axe", "luna", "lina"], ..due() }));
    // the same hero, but the pause is still owed until Dota closes: the pill offers it again
    assert!(wanted(&Facts { applied: &["luna"], pending: true, ..due() }));
    // no other hero's looks to pause and none of a hero's in the game: "no restart needed"
    assert!(!wanted(&Facts { others: 0, ..due() }));
    // nothing else to pause, but another hero's looks are what the game has: a restart takes them off
    assert!(wanted(&Facts { others: 0, applied: &["axe"], ..due() }));
    assert!(wanted(&Facts { others: 0, applied: &["axe", "lina"], ..due() }));
    // nothing to pause, nothing applied, a build owed: the pill offers the restart
    assert!(wanted(&Facts { others: 0, pending: true, ..due() }));
}

fn notified(told: &Told) -> usize {
    told.requests.lock().unwrap().iter().filter(|(m, _)| m == "app.notify").count()
}

fn match_mode_with(settings: Value) -> Fixture {
    let mut s = json!({ "matchMode": true, "matchNoticeSeen": true });
    s.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    let f = fixture_with(Arc::new(AtomicBool::new(true)), s);
    // another hero's looks are on: what a restart for luna would pause
    f.o.core().library.push_record(pick("item:axe:head"), None).unwrap();
    start(&f.o);
    f
}

fn named(match_id: &str, hero: &str, phase: &str, token: &str) -> Value {
    let mut r = report(token, hero, phase);
    r["map"]["matchid"] = json!(match_id);
    r
}

/// Post a report and wait until the app has taken it in.
fn say(f: &Fixture, r: &Value, until: impl Fn(&Value) -> bool) {
    assert!(post(port(&f.o), r).contains("200"));
    wait_for("the report", || until(&state(&f.o, false)));
}

#[test]
fn a_hero_named_in_the_draft_is_told_with_the_hero_and_not_again_for_the_same_match() {
    let f = match_mode_with(json!({ "matchNotify": true }));
    let token = token_of(&f.o);
    say(&f, &named("111", "luna", DRAFT, &token), |s| s["heroId"] == json!("luna"));
    wait_for("the heads-up", || notified(&f.told) == 1);
    {
        let asked = f.told.requests.lock().unwrap();
        let (_, args) = asked.iter().find(|(m, _)| m == "app.notify").unwrap();
        assert!(args[1].as_str().unwrap().contains("Luna"), "it names the hero: {args:?}");
    }
    // the draft moves on and Dota says it again: the same match
    say(&f, &named("111", "luna", STRATEGY, &token), |s| s["phase"] == json!(STRATEGY));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(notified(&f.told), 1, "once a match");
    // a new match is a new heads-up
    say(&f, &named("222", "luna", DRAFT, &token), |s| s["phase"] == json!(DRAFT));
    wait_for("the next match's heads-up", || notified(&f.told) == 2);
}

#[test]
fn a_hero_given_by_number_is_told_at_the_pick_and_not_again_when_strategy_time_names_him() {
    let f = match_mode_with(json!({ "matchNotify": true }));
    with_hero_scripts(&f);
    let token = token_of(&f.o);
    say(&f, &numbered(&token, 0), |s| s["phase"] == json!(DRAFT));
    say(&f, &numbered(&token, 48), |s| s["heroId"] == json!("luna"));
    wait_for("the heads-up", || notified(&f.told) == 1);
    // both teams picked her: she is out, the player picks another, and the one on screen is renamed
    say(&f, &numbered(&token, 0), |s| s["heroId"].is_null());
    say(&f, &numbered(&token, 25), |s| s["heroId"] == json!("lina"));
    wait_for("the new name", || renamed(&f.told).len() == 1);
    assert!(renamed(&f.told)[0].contains("Lina"));
    say(&f, &report(&token, "lina", STRATEGY), |s| s["phase"] == json!(STRATEGY));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!((notified(&f.told), renamed(&f.told).len()), (1, 1), "strategy time says nothing new");
}

#[test]
fn nothing_is_shown_with_the_switch_off_or_after_the_draft() {
    let off = match_mode_with(json!({}));
    say(&off, &named("111", "luna", DRAFT, &token_of(&off.o)), |s| s["heroId"] == json!("luna"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(notified(&off.told), 0, "off until the player turns it on, even with match mode on");

    let late = match_mode_with(json!({ "matchNotify": true }));
    say(&late, &named("111", "luna", PLAYING, &token_of(&late.o)), |s| s["heroId"] == json!("luna"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(notified(&late.told), 0, "a hero named after the draft is the pill's to say");
}

#[test]
fn nothing_is_shown_for_a_hero_the_game_already_has() {
    let f = match_mode_with(json!({ "matchNotify": true, "matchHero": "luna" }));
    say(&f, &named("111", "luna", DRAFT, &token_of(&f.o)), |s| s["heroId"] == json!("luna"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(notified(&f.told), 0, "the restart already happened: the pill ticks the hero");
}

#[test]
fn restart_and_plays_own_close_keeps_the_match_told_and_any_other_close_starts_over() {
    let f = match_mode_with(json!({ "matchNotify": true }));
    let (o, token) = (&f.o, token_of(&f.o));
    say(&f, &named("111", "luna", DRAFT, &token), |s| s["heroId"] == json!("luna"));
    wait_for("the heads-up", || notified(&f.told) == 1);
    assert!(o.core().match_watch.heads_up.told.is_some());
    // the restart closes Dota itself: the player comes back to the same match and is not told again
    o.core().match_watch.own_close = true;
    on_running(o, false);
    assert!(o.core().match_watch.heads_up.told.is_some(), "the restart's close is not the match ending");
    // Dota closed on its own, a crash or a quit: whatever comes next is a new game for the heads-up
    on_running(o, false);
    assert!(o.core().match_watch.heads_up.told.is_none());
}

#[test]
fn the_switch_is_told_in_the_state_and_kept_in_the_settings() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    assert_eq!(state(o, false)["notify"], json!(false), "off until the player turns it on");
    let on = handle(o, "match:setNotify", &[json!(true)]).unwrap().unwrap();
    assert_eq!(on["notify"], json!(true));
    assert_eq!(o.core().settings.get("matchNotify"), Some(&json!(true)));
    assert!(events(&f.told, "match:changed") >= 1, "the window is told, so its switch follows");
    // the choice outlives match mode being turned off and on
    set_enabled(o, true);
    set_enabled(o, false);
    assert_eq!(state(o, false)["notify"], json!(true));
    assert_eq!(handle(o, "match:setNotify", &[json!(false)]).unwrap().unwrap()["notify"], json!(false));
}

fn hidden(told: &Told) -> usize {
    told.requests.lock().unwrap().iter().filter(|(m, _)| m == "app.notifyHide").count()
}

/// A heads-up on screen for match 111, named in strategy time.
fn up() -> (Fixture, String) {
    let f = match_mode_with(json!({ "matchNotify": true }));
    let token = token_of(&f.o);
    say(&f, &named("111", "luna", STRATEGY, &token), |s| s["heroId"] == json!("luna"));
    wait_for("the heads-up", || notified(&f.told) == 1);
    (f, token)
}

fn phase(f: &Fixture, token: &str, phase: &str) {
    say(f, &named("111", "luna", phase, token), |s| s["phase"] == json!(phase));
}

#[test]
fn it_stays_until_a_little_after_the_player_spawns() {
    let (f, token) = up();
    phase(&f, &token, "DOTA_GAMERULES_STATE_TEAM_SHOWCASE");
    phase(&f, &token, "DOTA_GAMERULES_STATE_WAIT_FOR_MAP_TO_LOAD");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(hidden(&f.told), 0, "still on screen between the draft and the spawn");
    phase(&f, &token, "DOTA_GAMERULES_STATE_PRE_GAME");
    wait_for("taken down after the spawn", || hidden(&f.told) == 1);
}

#[test]
fn leaving_the_match_takes_it_down_at_once() {
    let (f, token) = up();
    say(&f, &json!({ "auth": { "token": token } }), |s| s["phase"] == Value::Null);
    wait_for("taken down", || hidden(&f.told) == 1);
}

#[test]
fn a_mode_that_never_reports_the_spawn_is_covered_by_the_limit() {
    let (f, _) = up();
    wait_for("the limit", || hidden(&f.told) == 1);
}

#[test]
fn switching_it_or_match_mode_off_takes_it_down() {
    let (f, _) = up();
    handle(&f.o, "match:setNotify", &[json!(false)]);
    assert_eq!(hidden(&f.told), 1);
    let (g, _) = up();
    set_enabled(&g.o, false);
    assert_eq!(hidden(&g.told), 1);
}

#[test]
fn its_button_presses_restart_and_play_a_click_only_shows_it_and_neither_imports_anything() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    crate::owner_links::take(&f.o, Some("d2mm://restart-and-play/"));
    crate::owner_links::take(&f.o, Some("d2mm://show-restart"));
    let pressed: Vec<Value> = f
        .told
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|(c, _)| c == "match:focus-restart")
        .map(|(_, v)| v.clone())
        .collect();
    assert_eq!(pressed, [json!(true), json!(false)]);
    assert_eq!(events(&f.told, "preset-link"), 0);
}

fn renamed(told: &Told) -> Vec<String> {
    let asked = told.requests.lock().unwrap();
    asked.iter().filter(|(m, _)| m == "app.notifyUpdate").map(|(_, a)| a[0].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_swap_renames_the_one_on_screen_and_shows_no_second_one() {
    let (f, token) = up();
    say(&f, &named("111", "lina", STRATEGY, &token), |s| s["heroId"] == json!("lina"));
    wait_for("the new name", || renamed(&f.told).len() == 1);
    assert!(renamed(&f.told)[0].contains("Lina"));
    assert_eq!((notified(&f.told), hidden(&f.told)), (1, 0));
}

#[test]
fn a_swap_to_a_hero_with_nothing_to_restart_for_takes_it_down() {
    // axe's looks are the only ones on: a restart for axe would pause nothing
    let (f, token) = up();
    say(&f, &named("111", "axe", STRATEGY, &token), |s| s["heroId"] == json!("axe"));
    wait_for("taken down", || hidden(&f.told) == 1);
    assert!(renamed(&f.told).is_empty());
}
