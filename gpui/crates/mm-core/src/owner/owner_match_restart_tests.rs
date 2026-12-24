//! Restart & play against a Dota that runs and one that does not (owner_match.rs): what it closes,
//! builds and starts and in which order, the hero it trusts and when it lets go of it, the two quick
//! presses and the gaps around Force close, the builds that fail or hang. The fixtures and helpers are
//! the parent's (owner_match_tests.rs); the close is a stand-in here too, and no test touches a real game.

use super::*;

#[test]
fn a_hero_whose_restart_was_cut_short_is_not_trusted_at_the_apps_start() {
    // the app quit while the build ran: matchHero says luna, the pak says nothing of her
    let f = fixture_with(
        Arc::new(AtomicBool::new(true)),
        json!({ "matchMode": true, "matchHero": "luna", "matchBuilding": true, "matchNoticeSeen": true }),
    );
    start(&f.o);
    assert_eq!(applied(&f.o), None, "the pill must not tick a hero the game does not have");
    let s = state(&f.o, false);
    assert_eq!(
        (s["applied"].clone(), s["pending"].clone()),
        (Value::Null, json!(true)),
        "the pause is owed until Dota closes"
    );
    assert_eq!(f.o.core().settings.get("matchBuilding"), Some(&json!(false)));
    assert_eq!(builds_asked(&f.o), 0, "nothing is written under the running Dota");
    // with Dota closed the build is for no hero, at once
    let g = fixture_with(
        Arc::new(AtomicBool::new(false)),
        json!({ "matchMode": true, "matchHero": "luna", "matchBuilding": true, "matchNoticeSeen": true }),
    );
    start(&g.o);
    assert_eq!(applied(&g.o), None);
    wait_for("the build", || builds_asked(&g.o) > 0);
}

#[test]
fn the_hero_is_marked_until_its_build_is_done() {
    let (f, running) = stuck_at_force_close(30_000);
    let o = &f.o;
    assert_eq!(o.core().settings.get("matchBuilding"), Some(&json!(true)), "pressed, not built: Dota did not close");
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert_eq!(o.core().settings.get("matchBuilding"), Some(&json!(false)), "built: the hero is the game's now");
    // and an app that starts now, with Dota running again, trusts her
    running.store(true, Ordering::SeqCst);
    start(o);
    assert_eq!(applied(o).as_deref(), Some("luna"));
}

#[test]
fn a_restart_in_hero_selection_is_for_the_hero_dota_gave_only_the_number_of() {
    let (f, _running, _asked) = restart_fixture(true);
    let o = &f.o;
    with_hero_scripts(&f);
    set_enabled(o, true);
    post(port(o), &numbered(&token_of(o), 48));
    wait_for("the pick", || state(o, false)["heroId"] == json!("luna"));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"));
}

#[test]
fn a_build_that_fails_does_not_leave_the_hero_ticked() {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    // a look the fixture's game cannot build: the build answers with an error
    o.core().library.push_record(pick("item:luna:head"), None).unwrap();
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && started_through_steam(&f) > 0);
    assert_eq!(applied(o), None, "her looks are not in the game");
    assert_eq!(o.core().settings.get("matchBuilding"), Some(&json!(false)));
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(true)), "the build is owed");
    assert!(o.core().match_watch.owed);
    // Dota is started all the same
    assert!(!running.load(Ordering::SeqCst));
    assert_eq!(started_through_steam(&f), 1);
}

/// Restart & play in a fixture whose Dota is open and whose close is a stand-in: it records how it
/// was asked and, unless it is told not to, closes Dota the way the game watch will see.
fn restart_fixture(closes: bool) -> (Fixture, Arc<AtomicBool>, Arc<Mutex<Vec<bool>>>) {
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running.clone());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (r, a) = (running.clone(), asked.clone());
    f.o.core().match_watch.closer = Some(Closer(Arc::new(move |force| {
        a.lock().unwrap().push(force);
        if closes || force {
            r.store(false, Ordering::SeqCst);
        }
        Ok(())
    })));
    (f, running, asked)
}

fn step_of(o: &Owner) -> Value {
    state(o, false)["step"].clone()
}

#[test]
fn restart_and_play_closes_builds_the_hero_and_starts_dota_and_is_no_crash() {
    let (f, running, asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    assert_eq!(builds_asked(o), 0, "switched on under a running Dota: nothing built yet");
    // a Dota that Play started a few seconds ago, and the hero it posted
    crate::owner_watch::launched(o);
    crate::owner_watch::turn(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    // luna has a look on, axe has one too: only luna's goes in
    {
        let mut c = o.core();
        c.library.push_record(pick("item:luna:head"), None).unwrap();
        c.library.push_record(pick("item:axe:head"), None).unwrap();
    }
    assert_eq!(state(o, false)["looks"], json!(1));
    // the fixture's game has no files to build a look from, and a build that fails lets the hero go
    // (below): the restart that is meant to succeed builds with no picks in the way
    for id in ["item:luna:head", "item:axe:head"] {
        o.core().library.remove_record(&json!(id), None).unwrap();
    }

    let answered = restart(o, false);
    assert_eq!(answered["step"], json!("closing"), "the answer is the first step, the rest runs on its own");
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);

    assert_eq!(*asked.lock().unwrap(), vec![false], "Dota was asked to close, once, and not forced");
    assert_eq!(applied(o).as_deref(), Some("luna"));
    let t = crate::match_hold::target(&o.core().settings);
    assert_eq!(t, Some("luna".to_string()), "the build is for her");
    let started = f.told.requests.lock().unwrap().iter().filter(|(m, _)| m == "shell.openExternal").count();
    assert_eq!(started, 1, "Dota was started through Play's own link");
    let plain = f.told.requests.lock().unwrap().iter().any(|(_, a)| a[0].as_str() == Some("steam://rungameid/570"));
    assert!(plain, "the plain link, whatever Steam's launch options hold");
    let built = f.told.events.lock().unwrap().iter().find(|(c, _)| c == "match:built").cloned().unwrap();
    assert_eq!((built.1["heroId"].clone(), built.1["heroName"].clone()), (json!("luna"), json!("Luna")));

    // the game watch only now tells of the close the restart made: no crash, and the match did not end
    crate::owner_watch::turn(o, false);
    assert_eq!(events(&f.told, "game:quickExit"), 0, "a close the app asked for is not a crash");
    assert_eq!(applied(o).as_deref(), Some("luna"), "and it is not Dota closing on its own: her looks stay");
    // the Dota the restart started closes later, on its own: now the looks come off
    let before = builds_asked(o);
    running.store(true, Ordering::SeqCst);
    crate::owner_watch::turn(o, true);
    running.store(false, Ordering::SeqCst);
    crate::owner_watch::turn(o, false);
    assert_eq!(applied(o), None);
    assert_eq!(builds_asked(o), before + 1);
}

#[test]
fn restart_and_play_with_no_hero_reported_only_restarts_dota_when_nothing_is_owed() {
    let (f, _running, asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && started_through_steam(&f) > 0);
    assert_eq!(builds_asked(o), 0, "every look is on, and the game has them: nothing to build");
    assert_eq!(*asked.lock().unwrap(), vec![false], "Dota was closed and started again, which is the point");
    assert_eq!(applied(o), None);
}

#[test]
fn restart_and_play_with_no_hero_after_one_narrowed_the_build_widens_it_again() {
    let (f, _running, asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    set_applied(o, Some("axe"));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o), None);
    assert_eq!(crate::match_hold::target(&o.core().settings), None, "every look is built again");
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn a_dota_that_does_not_close_is_offered_force_close_and_the_hero_stays() {
    let (f, running, asked) = restart_fixture(false);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the offer to end it", || step_of(o) == json!("force"));
    assert!(running.load(Ordering::SeqCst), "Dota is still open");
    assert_eq!(builds_asked(o), 0, "nothing is built under a game that is still open");
    // Force close is the same restart again, for the same hero
    restart(o, true);
    wait_for("the end of it", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(*asked.lock().unwrap(), vec![false, true]);
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert!(!running.load(Ordering::SeqCst));
}

#[test]
fn a_second_press_while_the_restart_is_closing_or_building_changes_nothing() {
    let (f, _running, asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    for step in ["closing", "building", "starting"] {
        o.core().match_watch.step = Some(step);
        let answered = restart(o, false);
        assert_eq!(answered["step"], json!(step), "still the same step");
    }
    assert!(asked.lock().unwrap().is_empty(), "Dota was not asked to close again");
    assert_eq!(builds_asked(o), 0);
    o.core().match_watch.step = None;
}

#[test]
fn switching_match_mode_off_while_force_close_is_offered_gives_the_restart_up() {
    let (f, running, _asked) = restart_fixture(false);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the offer to end it", || step_of(o) == json!("force"));
    // switching it on again is not a way out of it
    assert_eq!(set_enabled(o, true)["step"], json!("force"));
    let answered = set_enabled(o, false);
    assert_eq!((answered["on"].clone(), answered["step"].clone()), (json!(false), Value::Null));
    assert_eq!(applied(o), None);
    assert!(running.load(Ordering::SeqCst), "Dota is still open: nothing was closed or built under it");
    assert!(cfg(&f.game).is_none());
    // and Dota closing later is an ordinary close, with nothing left to put back
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(applied(o), None);
}

fn started_through_steam(f: &Fixture) -> usize {
    f.told.requests.lock().unwrap().iter().filter(|(m, _)| m == "shell.openExternal").count()
}

/// A restart for luna that is stuck at Force close, with her look on.
fn stuck_at_force_close(wait_ms: u64) -> (Fixture, Arc<AtomicBool>) {
    let (f, running, _asked) = restart_fixture(false);
    let o = &f.o;
    o.core().match_watch.revert_ms = Some(wait_ms);
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the offer to end it", || step_of(o) == json!("force"));
    (f, running)
}

#[test]
fn dota_closing_late_while_force_close_is_offered_finishes_the_restart() {
    let (f, running) = stuck_at_force_close(30_000);
    let o = &f.o;
    assert_eq!(started_through_steam(&f), 0);
    // the frozen Dota is let go of, and acts on the close it was asked for
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    wait_for("the restart to go on", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"), "the hero stays");
    assert_eq!(started_through_steam(&f), 1, "and Dota is started, as for a close in time");
    assert_eq!(events(&f.told, "game:quickExit"), 0);
}

#[test]
fn a_dota_that_never_starts_is_given_up_and_the_looks_go_back_to_paused() {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    o.core().match_watch.revert_ms = Some(300);
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    let waiting = state(o, false);
    assert!(
        waiting["revertAt"].as_f64().is_some_and(|at| at > waiting["now"].as_f64().unwrap()),
        "the wait is counted"
    );
    assert_eq!(applied(o).as_deref(), Some("luna"));
    // Dota never shows up
    let before = builds_asked(o);
    wait_for("the hero to be let go", || applied(o).is_none());
    assert!(state(o, false)["revertAt"].is_null());
    wait_for("the build for no hero", || builds_asked(o) > before);
    assert_eq!(crate::match_hold::target(&o.core().settings), None, "every look is built again");
    assert!(!running.load(Ordering::SeqCst));
}

#[test]
fn a_dota_that_starts_in_time_keeps_the_hero_and_ends_the_wait() {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    o.core().match_watch.revert_ms = Some(400);
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && state(o, false)["revertAt"].is_number());
    // the process is there, window or not
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    assert!(state(o, false)["revertAt"].is_null());
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(applied(o).as_deref(), Some("luna"), "the wait is over, nothing lets her go");
}

#[test]
fn the_dialog_is_told_when_force_close_is_offered() {
    let (f, _running) = stuck_at_force_close(30_000);
    let o = &f.o;
    // the wait for Dota to close, counted to the moment Force close is offered, and only while closing
    {
        let mut c = o.core();
        c.match_watch.step = Some("closing");
        c.match_watch.close_until = Some(1_000_005.0);
    }
    assert_eq!(state(o, false)["closeAt"], json!(1_000_005.0));
    o.core().match_watch.step = Some("building");
    assert!(state(o, false)["closeAt"].is_null());
}

/// A fixture whose Dota is open and closes `after_ms` after it is asked to, recording each ask.
fn slow_closing_fixture(after_ms: u64) -> (Fixture, Arc<AtomicBool>, Arc<Mutex<Vec<bool>>>) {
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running.clone());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (r, a) = (running.clone(), asked.clone());
    f.o.core().match_watch.closer = Some(Closer(Arc::new(move |force| {
        a.lock().unwrap().push(force);
        std::thread::sleep(Duration::from_millis(after_ms));
        r.store(false, Ordering::SeqCst);
        Ok(())
    })));
    (f, running, asked)
}

#[test]
fn switched_off_under_a_running_dota_the_hero_stays_until_it_closes_and_then_goes() {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && started_through_steam(&f) > 0);
    // the Dota the restart started is up
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    let off = set_enabled(o, false);
    assert_eq!(
        (off["on"].clone(), off["applied"].clone(), off["pending"].clone()),
        (json!(false), json!("luna"), json!(true))
    );
    assert_eq!(o.core().settings.get("matchMode"), Some(&json!(false)));
    // the app starts again meanwhile: the game still has her build
    start(o);
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert!(state(o, false)["pending"] == json!(true));
    let before = builds_asked(o);
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(applied(o), None, "the game that had her build is gone");
    assert_eq!(builds_asked(o), before + 1, "and every look is built again");
    assert_eq!(state(o, false)["pending"], json!(false));
}

#[test]
fn switched_off_while_a_restart_never_built_the_hero_is_not_kept() {
    let (f, running) = stuck_at_force_close(30_000);
    let o = &f.o;
    assert!(running.load(Ordering::SeqCst), "Dota would not close, and the hero's build never ran");
    let off = set_enabled(o, false);
    assert_eq!(off["applied"], Value::Null, "no pauses for looks that were never in the game");
}

#[test]
fn an_app_that_starts_with_match_mode_off_and_a_hero_left_lets_it_go_when_no_dota_runs() {
    let f = fixture_with(Arc::new(AtomicBool::new(false)), json!({ "matchMode": false, "matchHero": "luna" }));
    start(&f.o);
    assert_eq!(applied(&f.o), None);
    wait_for("the build", || builds_asked(&f.o) > 0);
}

#[test]
fn quick_presses_start_one_restart_and_not_several() {
    let (f, _running, asked) = slow_closing_fixture(200);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    let gate = Arc::new(std::sync::Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (o, gate) = (f.o.clone(), gate.clone());
            std::thread::spawn(move || {
                gate.wait();
                restart(&o, false)
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    wait_for("the one restart", || step_of(o).is_null() && started_through_steam(&f) > 0);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(asked.lock().unwrap().len(), 1, "Dota was asked to close once");
    assert_eq!(started_through_steam(&f), 1, "and started once");
    assert_eq!(builds_asked(o), 1, "and built once");
}

#[test]
fn the_switch_and_the_restart_never_run_in_each_others_middle() {
    for _ in 0..4 {
        let (f, _running, asked) = slow_closing_fixture(50);
        let o = &f.o;
        set_enabled(o, true);
        post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
        wait_for("the report", || state(o, false)["heard"] == json!(true));
        let gate = Arc::new(std::sync::Barrier::new(2));
        let (a, b) = (f.o.clone(), f.o.clone());
        let (ga, gb) = (gate.clone(), gate.clone());
        let press = std::thread::spawn(move || {
            ga.wait();
            restart(&a, false)
        });
        let off = std::thread::spawn(move || {
            gb.wait();
            set_enabled(&b, false)
        });
        press.join().unwrap();
        off.join().unwrap();
        wait_for("the restart to end", || step_of(o).is_null());
        std::thread::sleep(Duration::from_millis(150));
        // either the switch went first (nothing was restarted), or the restart did (and the switch was
        // refused under it): never a restart that went on for a mode that is off
        let on = crate::match_hold::on(&o.core().settings);
        if !on {
            assert!(
                asked.lock().unwrap().is_empty() || applied(o).is_none(),
                "a hero left applied with match mode off"
            );
        }
        assert!(asked.lock().unwrap().len() <= 1);
    }
}

#[test]
fn a_build_that_hangs_ends_the_restart_and_frees_play() {
    let (f, running, asked) = restart_fixture(true);
    let o = &f.o;
    o.core().match_watch.build_ms = Some(300);
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    // a build that cannot start: the turn it waits for is held, as a hung build would hold it
    let hung = o.build_turn.lock().unwrap();
    restart(o, false);
    wait_for("the restart to be given up", || step_of(o).is_null());
    assert_eq!(*asked.lock().unwrap(), vec![false], "Dota was closed");
    assert!(!running.load(Ordering::SeqCst));
    assert_eq!(started_through_steam(&f), 0, "and not started under a build that may still be writing");
    assert_eq!(applied(o), None, "the hero's looks are let go");
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(true)), "the build is owed");
    assert!(restarting(o).is_none(), "Play and installs are no longer refused");
    drop(hung);
}

#[test]
fn only_one_caller_can_move_out_of_the_force_step() {
    let (f, _running) = stuck_at_force_close(30_000);
    let o = &f.o;
    let gate = Arc::new(std::sync::Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (o, gate) = (f.o.clone(), gate.clone());
            std::thread::spawn(move || {
                gate.wait();
                take_force(&o)
            })
        })
        .collect();
    let winners = handles.into_iter().map(|h| h.join().unwrap()).filter(|won| *won).count();
    assert_eq!(winners, 1);
    assert_eq!(step_of(o), json!("building"));
}

#[test]
fn a_dota_that_goes_as_force_close_is_offered_is_not_left_waiting() {
    // Dota never closes when asked; it is gone in the moment between the app giving up and offering Force
    // close, which the game watch would take for the app's own close and let pass
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running.clone());
    let o = &f.o;
    f.o.core().match_watch.closer = Some(Closer(Arc::new(|_| Ok(()))));
    let r = running.clone();
    f.o.core().match_watch.gap = Some(Hook(Arc::new(move || r.store(false, Ordering::SeqCst))));
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    // no close is ever told to on_running here: the sequence's own look at Dota is what finishes it
    wait_for("the restart to finish", || step_of(o).is_null() && started_through_steam(&f) > 0);
    assert_eq!(applied(o).as_deref(), Some("luna"));
    assert_eq!(started_through_steam(&f), 1);
}

#[test]
fn nothing_is_installed_or_started_while_a_restart_runs() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    assert!(o.blocked("install").is_none(), "closed Dota, no restart: nothing in the way");
    assert!(restarting(o).is_none());
    for step in ["closing", "force", "building", "starting", "planning"] {
        o.core().match_watch.step = Some(step);
        let stop = o.blocked("install").unwrap_or_else(|| panic!("an install is refused while {step}"));
        assert!(stop["error"].as_str().is_some_and(|e| !e.is_empty()));
        assert_eq!(stop["gameOpen"] == true, step != "planning", "the install list waits for the restart: {step}");
        assert!(o.blocked("toggle").is_some());
        let play = o.invoke("game:launch", &[]).unwrap().unwrap();
        assert!(play["error"].is_string(), "Play is refused while {step}");
    }
    assert!(f.told.requests.lock().unwrap().iter().all(|(m, _)| m != "shell.openExternal"), "no start went out");
    o.core().match_watch.step = None;
    assert!(o.blocked("install").is_none());
    // and a switch pressed during a restart changes nothing
    o.core().match_watch.step = Some("building");
    let answered = set_enabled(o, true);
    assert_eq!(answered["on"], json!(false));
    o.core().match_watch.step = None;
}
