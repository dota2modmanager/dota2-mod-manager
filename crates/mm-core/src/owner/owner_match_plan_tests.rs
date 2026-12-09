//! "Plan to play as" (owner_match_plan.rs): a hero chosen with Dota closed is built for at once, the
//! gate that holds Play and installs holds meanwhile, and the plan ends the way a hero from Restart &
//! play does, with a note that it ended. The fixtures and helpers are the parent's
//! (owner_match_tests.rs); no test starts or closes a real game.

use super::*;

fn step_now(o: &Owner) -> Value {
    state(o, false)["step"].clone()
}

/// An owner with match mode on and a Dota that runs while the flag says so.
fn on_fixture(running: bool) -> (Fixture, Arc<AtomicBool>) {
    let running = Arc::new(AtomicBool::new(running));
    let f = fixture(running.clone());
    set_enabled(&f.o, true);
    (f, running)
}

fn setting(o: &Owner, key: &str) -> Value {
    o.core().settings.get(key).cloned().unwrap_or(Value::Null)
}

fn started_dota(f: &Fixture) -> bool {
    f.told.requests.lock().unwrap().iter().any(|(m, _)| m == "shell.openExternal")
}

/// Dota opens and closes, as the game watch tells it.
fn dota_runs_and_closes(o: &Owner, running: &AtomicBool) {
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
}

#[test]
fn a_hero_planned_with_dota_closed_is_built_for_at_once_and_no_dota_is_started() {
    let (f, _running) = on_fixture(false);
    let o = &f.o;
    let answered = plan::plan(o, Some("npc_dota_hero_luna"));
    assert_eq!(answered["step"], json!("planning"), "the answer is the first step, the build runs on its own");
    wait_for("the build", || step_now(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"), "named the way the build names it");
    assert_eq!(crate::match_hold::target(&o.core().settings), Some("luna".to_string()));
    assert_eq!(setting(o, "matchPlanned"), json!(true));
    assert_eq!(setting(o, "matchBuilding"), json!(false), "built: the hero is the game's now");
    let s = state(o, false);
    assert_eq!((s["applied"].clone(), s["appliedName"].clone()), (json!("luna"), json!("Luna")));
    assert!(!started_dota(&f), "choosing a hero starts nothing");
    // the same hero again builds nothing more
    let built = builds_asked(o);
    plan::plan(o, Some("luna"));
    assert_eq!(builds_asked(o), built);
}

#[test]
fn clearing_the_plan_builds_every_hero_again_and_says_nothing_ended() {
    let (f, _running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    let built = builds_asked(o);
    plan::plan(o, None);
    wait_for("the build", || step_now(o).is_null() && builds_asked(o) > built);
    assert_eq!(applied(o), None);
    assert_eq!(crate::match_hold::target(&o.core().settings), None, "every look is built again");
    assert_eq!((setting(o, "matchPlanned"), setting(o, "matchPlanEnded")), (json!(false), Value::Null));
    assert_eq!(state(o, false)["planEnded"], Value::Null, "the player cleared it: nothing to tell");
}

#[test]
fn a_plan_is_refused_with_dota_open_with_match_mode_off_and_for_what_is_no_hero() {
    let (f, running) = on_fixture(true);
    let o = &f.o;
    let answered = plan::plan(o, Some("luna"));
    assert!(answered["error"].is_string(), "Dota holds its paks open");
    assert_eq!((applied(o), builds_asked(o)), (None, 0));
    running.store(false, Ordering::SeqCst);
    for bad in ["", "Luna Moon", "../luna"] {
        assert!(plan::plan(o, Some(bad))["error"].is_string(), "{bad:?}");
    }
    assert_eq!(applied(o), None);
    set_enabled(o, false);
    assert!(plan::plan(o, Some("luna"))["error"].is_string(), "match mode is off");
    assert_eq!(applied(o), None);
}

#[test]
fn play_installs_and_a_second_plan_wait_while_a_plan_builds() {
    let (f, _running) = on_fixture(false);
    let o = &f.o;
    // a build that cannot start: the turn it waits for is held, as a slow build would hold it
    let slow = o.build_turn.lock().unwrap();
    plan::plan(o, Some("luna"));
    assert_eq!(step_now(o), json!("planning"));
    assert!(restarting(o).is_some_and(|e| e["error"].is_string()));
    assert!(o.blocked("install").is_some(), "installs wait");
    assert!(o.invoke("game:launch", &[]).unwrap().unwrap()["error"].is_string(), "Play waits");
    assert!(!started_dota(&f));
    // a second choice meanwhile changes nothing
    plan::plan(o, Some("axe"));
    assert_eq!(applied(o).as_deref(), Some("luna"));
    drop(slow);
    wait_for("the build", || step_now(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert!(restarting(o).is_none() && o.blocked("install").is_none());
}

#[test]
fn a_plan_whose_build_hangs_is_given_up_and_frees_play() {
    let (f, _running) = on_fixture(false);
    let o = &f.o;
    o.core().match_watch.build_ms = Some(300);
    let hung = o.build_turn.lock().unwrap();
    plan::plan(o, Some("luna"));
    wait_for("the plan to be given up", || step_now(o).is_null());
    assert_eq!(applied(o), None, "her looks never went in");
    assert_eq!(setting(o, "matchBuilding"), json!(false));
    assert_eq!(setting(o, "schemaPending"), json!(true), "the build is owed");
    assert!(restarting(o).is_none());
    drop(hung);
}

#[test]
fn a_dota_started_before_the_build_began_leaves_the_plan_as_it_was() {
    let (f, running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    let built = builds_asked(o);
    // Dota started between the click and the build: nothing may be written under it
    running.store(true, Ordering::SeqCst);
    plan::build(o, Some("axe"), Some("luna".to_string()));
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert_eq!((setting(o, "matchPlanned"), setting(o, "matchBuilding")), (json!(true), json!(false)));
    assert_eq!(builds_asked(o), built, "no pak was asked for");
    assert!(step_now(o).is_null());
}

#[test]
fn dota_closing_ends_the_plan_and_the_note_stays_until_the_player_chooses_or_presses_play() {
    let (f, running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    let built = builds_asked(o);
    dota_runs_and_closes(o, &running);
    assert_eq!(applied(o), None, "her looks come off with the game that had them");
    assert_eq!(builds_asked(o), built + 1, "every look is built again");
    let s = state(o, false);
    assert_eq!((s["planEnded"].clone(), s["planEndedName"].clone()), (json!("luna"), json!("Luna")));
    assert_eq!(setting(o, "matchPlanned"), json!(false));
    // a Dota started from Steam says nothing about it, whether or not the app was told
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    assert_eq!(state(o, false)["planEnded"], json!("luna"));
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(state(o, false)["planEnded"], json!("luna"), "and a plain close does not clear it");
    // Play from the app does: the real button's channel, through which Dota is started (a stand-in here)
    running.store(false, Ordering::SeqCst);
    let play = o.invoke("game:launch", &[]).unwrap().unwrap();
    assert_eq!(play["ok"], json!(true), "{play}");
    assert!(started_dota(&f));
    assert_eq!(state(o, false)["planEnded"], Value::Null);
}

#[test]
fn choosing_again_clears_the_note_that_a_plan_ended() {
    let (f, running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    dota_runs_and_closes(o, &running);
    wait_for("the build", || step_now(o).is_null());
    assert_eq!(state(o, false)["planEnded"], json!("luna"));
    plan::plan(o, Some("axe"));
    assert_eq!(state(o, false)["planEnded"], Value::Null, "chosen again, before the build is done");
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    assert_eq!(applied(o).as_deref(), Some("axe"));
}

#[test]
fn a_hero_from_restart_and_play_ends_with_the_same_note() {
    let (f, running) = on_fixture(false);
    let o = &f.o;
    // what Restart & play leaves: a hero the game has, not planned by hand
    set_applied(o, Some("axe"));
    dota_runs_and_closes(o, &running);
    assert_eq!(state(o, false)["planEnded"], json!("axe"));
}

#[test]
fn a_plan_left_over_at_the_apps_start_ends_with_the_note_unless_dota_still_runs() {
    let on = json!({ "matchMode": true, "matchNoticeSeen": true, "matchHero": "luna", "matchPlanned": true });
    let closed = fixture_with(Arc::new(AtomicBool::new(false)), on.clone());
    start(&closed.o);
    assert_eq!(applied(&closed.o), None);
    assert_eq!(state(&closed.o, false)["planEnded"], json!("luna"), "the app was shut when the game closed");
    wait_for("the build", || builds_asked(&closed.o) > 0);
    let open = fixture_with(Arc::new(AtomicBool::new(true)), on);
    start(&open.o);
    assert_eq!(applied(&open.o).as_deref(), Some("luna"), "that game still has her");
    assert_eq!(state(&open.o, false)["planEnded"], Value::Null);
}

#[test]
fn a_restart_that_was_cut_short_or_failed_leaves_no_note() {
    let cut = json!({ "matchMode": true, "matchNoticeSeen": true, "matchHero": "luna", "matchPlanned": true, "matchBuilding": true });
    let f = fixture_with(Arc::new(AtomicBool::new(false)), cut);
    start(&f.o);
    assert_eq!(applied(&f.o), None);
    assert_eq!(state(&f.o, false)["planEnded"], Value::Null, "her looks were never in the game");
}

#[test]
fn switching_match_mode_off_forgets_the_plan_and_the_note() {
    let (f, running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    let built = builds_asked(o);
    set_enabled(o, false);
    assert_eq!((applied(o), setting(o, "matchPlanned")), (None, json!(false)));
    wait_for("every look to be built again", || builds_asked(o) > built);
    // a note that was waiting goes too, and none is made while match mode is off
    set_enabled(o, true);
    set_applied(o, Some("axe"));
    dota_runs_and_closes(o, &running);
    assert_eq!(state(o, false)["planEnded"], json!("axe"));
    set_enabled(o, false);
    assert_eq!(setting(o, "matchPlanEnded"), Value::Null);
    set_applied(o, Some("axe"));
    dota_runs_and_closes(o, &running);
    assert_eq!(setting(o, "matchPlanEnded"), Value::Null, "match mode is off: nothing to say");
}

#[test]
fn a_hero_let_go_is_no_longer_a_plan() {
    let (f, _running) = on_fixture(false);
    let o = &f.o;
    plan::plan(o, Some("luna"));
    wait_for("the plan", || step_now(o).is_null() && applied(o).is_some());
    assert_eq!(setting(o, "matchPlanned"), json!(true));
    set_applied(o, None);
    assert_eq!(setting(o, "matchPlanned"), json!(false));
}

#[test]
fn restart_and_play_keeps_a_planned_hero_when_dota_reports_none() {
    let (f, _running) = on_fixture(true);
    let o = &f.o;
    // planned with Dota closed, then Dota started and has said nothing (a silent one)
    {
        let mut c = o.core();
        let _ = c.settings.set("matchHero", json!("axe"));
        let _ = c.settings.set("matchPlanned", json!(true));
    }
    let hero = plan::restart_hero(&mut o.core().settings, None, Some("axe".into()), false);
    assert_eq!(hero.as_deref(), Some("axe"), "her plan is not swapped for every hero's looks");
    assert_eq!(setting(o, "matchPlanned"), json!(true));
}

#[test]
fn restart_and_play_for_another_hero_replaces_the_plan() {
    let (f, _running) = on_fixture(true);
    let o = &f.o;
    {
        let mut c = o.core();
        let _ = c.settings.set("matchHero", json!("axe"));
        let _ = c.settings.set("matchPlanned", json!(true));
        let _ = c.settings.set("matchPlanEnded", json!("luna"));
    }
    let hero = plan::restart_hero(&mut o.core().settings, Some("luna".into()), Some("axe".into()), false);
    assert_eq!(hero.as_deref(), Some("luna"), "Dota named another hero");
    assert_eq!((setting(o, "matchPlanned"), setting(o, "matchPlanEnded")), (json!(false), Value::Null));
}

#[test]
fn restart_and_play_with_no_plan_still_goes_back_to_every_hero_when_dota_reports_none() {
    let (f, _running) = on_fixture(true);
    let o = &f.o;
    let _ = o.core().settings.set("matchHero", json!("axe"));
    let hero = plan::restart_hero(&mut o.core().settings, None, Some("axe".into()), false);
    assert_eq!(hero, None, "a hero a restart applied is not kept without a report");
}
