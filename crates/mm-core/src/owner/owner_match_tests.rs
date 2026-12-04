//! Match mode against a Dota that runs and one that does not (owner_match.rs): a pak is never
//! written under a running game, what Dota reports is taken in, the file for Dota comes and goes
//! with the switch, and Restart & play closes, builds and starts in that order. No test closes a
//! real game (the close is a stand-in) or takes a port the app or Dota may hold (the system picks).

use super::*;
use crate::owner::{Options, Shell};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// What stands in for closing Dota (`MatchWatch::closer`).
#[derive(Clone)]
pub(super) struct Closer(pub(super) Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>);
impl std::fmt::Debug for Closer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Closer")
    }
}

#[derive(Default)]
struct Told {
    events: Mutex<Vec<(String, Value)>>,
    requests: Mutex<Vec<(String, Vec<Value>)>>,
}
impl Shell for Told {
    fn event(&self, channel: &str, args: Vec<Value>) {
        self.events.lock().unwrap().push((channel.to_string(), args.into_iter().next().unwrap_or(Value::Null)));
    }
    fn request(&self, method: &str, args: Vec<Value>) -> Result<Value, String> {
        self.requests.lock().unwrap().push((method.to_string(), args));
        Ok(Value::Null)
    }
}

struct Fixture {
    o: Arc<Owner>,
    told: Arc<Told>,
    game: std::path::PathBuf,
    root: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.o.settled();
        stop(&self.o);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// An owner over a game folder with nothing in it, and a Dota that runs while `running` says so.
fn fixture_with(running: Arc<AtomicBool>, settings: Value) -> Fixture {
    let root = std::env::temp_dir().join(format!("mm-owner-match-{}", uuid::Uuid::new_v4().simple()));
    let (ud, game) = (root.join("ud"), root.join("game"));
    std::fs::create_dir_all(game.join("dota")).unwrap();
    // what the start's upkeep takes for a Dota install; without it the path is cleared
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
    std::fs::create_dir_all(&ud).unwrap();
    let mut s = settings;
    s["dotaGamePath"] = json!(game.to_string_lossy());
    std::fs::write(ud.join("settings.json"), s.to_string()).unwrap();
    let told = Arc::new(Told::default());
    let o = Owner::start(
        Options {
            user_data: ud.clone(),
            app_version: "9.9.9".into(),
            app_root: ud.clone(),
            downloads: ud.clone(),
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(move || running.load(Ordering::SeqCst)),
            now: crate::net_fetch::now_ms,
        },
        told.clone(),
    );
    Fixture { o, told, game, root }
}

fn fixture(running: Arc<AtomicBool>) -> Fixture {
    fixture_with(running, json!({}))
}

/// Every file under `dir` with its size, for telling that nothing was written.
fn listing(dir: &std::path::Path) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = std::fs::read_dir(dir)
        .map(|d| d.flatten().collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .flat_map(|e| {
            let p = e.path();
            if p.is_dir() {
                listing(&p)
            } else {
                vec![(p.to_string_lossy().into_owned(), e.metadata().map_or(0, |m| m.len()))]
            }
        })
        .collect();
    out.sort();
    out
}

fn builds_asked(o: &Owner) -> u64 {
    o.builds.lock().unwrap().generation
}

fn cfg(game: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(crate::gsi::cfg_path(game)).ok()
}

fn port(o: &Owner) -> u16 {
    o.core().match_watch.port.expect("a listener runs")
}

fn token_of(o: &Owner) -> String {
    o.core().settings.get("matchModeToken").and_then(Value::as_str).unwrap().to_string()
}

/// A post as Dota sends it, to the port the listener got; the answer's first line.
fn post(port: u16, body: &Value) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let text = body.to_string();
    write!(
        s,
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",
        text.len()
    )
    .unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    answer.lines().next().unwrap_or("").to_string()
}

fn report(token: &str, hero: &str, phase: &str) -> Value {
    json!({
        "provider": { "name": "Dota 2", "appid": 570 },
        "map": { "matchid": "8012345678", "game_state": phase },
        "hero": { "id": 48, "name": format!("npc_dota_hero_{hero}") },
        "auth": { "token": token }
    })
}

/// Wait up to five seconds for `cond`.
fn wait_for(what: &str, cond: impl Fn() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !cond() {
        assert!(std::time::Instant::now() < until, "gave up waiting for {what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn events(told: &Told, channel: &str) -> usize {
    told.events.lock().unwrap().iter().filter(|(c, _)| c == channel).count()
}

fn pick(slot: &str) -> Value {
    json!({ "id": slot, "name": slot, "categoryId": "cosmetic", "slot": slot, "itemId": "1", "enabled": true, "files": [] })
}

#[test]
fn the_switch_is_kept_and_the_build_waits_while_dota_runs() {
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running.clone());
    let (o, told) = (&f.o, &f.told);
    let before = listing(&f.game);
    let answered = set_enabled(o, true);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(true), json!(true)));
    assert_eq!(builds_asked(o), 0, "no build was asked for under a running game");
    // the file for Dota is the one thing written, and it is no pak
    let after = listing(&f.game);
    assert_eq!(after.len(), before.len() + 1, "only the file for Dota was added");
    assert!(after.iter().any(|(p, _)| p.ends_with(crate::gsi::FILE_NAME)));
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(true)), "the next Play or start builds it");
    assert!(crate::match_hold::on(&o.core().settings));
    // switched back before Dota closed: still nothing, and one build when it does
    set_enabled(o, false);
    assert_eq!(builds_asked(o), 0);
    assert_eq!(listing(&f.game), before, "and the file is gone again");
    // Dota closes: the build it waited for is asked for, once
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(builds_asked(o), 1);
    assert_eq!(state(o, false)["pending"], json!(false));
    on_running(o, false);
    assert_eq!(builds_asked(o), 1, "a second close has nothing owed");
    let last = told.events.lock().unwrap().iter().rev().find(|(c, _)| c == "match:changed").cloned().unwrap();
    assert_eq!(
        (last.1["on"].clone(), last.1["pending"].clone(), last.1["seen"].clone()),
        (json!(false), json!(false), json!(true))
    );
}

#[test]
fn with_dota_closed_the_build_is_asked_for_at_once() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let answered = set_enabled(&f.o, true);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(true), json!(false)));
    assert_eq!(builds_asked(&f.o), 1);
    set_enabled(&f.o, false);
    assert_eq!(builds_asked(&f.o), 2);
    assert!(!crate::match_hold::on(&f.o.core().settings));
}

#[test]
fn dota_opening_owes_nothing_and_changes_nothing() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    on_running(&f.o, true);
    assert_eq!(builds_asked(&f.o), 0);
    assert_eq!(events(&f.told, "match:changed"), 0);
}

#[test]
fn the_dialog_is_seen_once_the_mode_has_been_turned_on_and_stays_seen() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    assert_eq!(state(o, false)["seen"], json!(false), "a fresh install has not seen it");
    assert_eq!(set_enabled(o, false)["seen"], json!(false), "turning it off first is not turning it on");
    assert_eq!(set_enabled(o, true)["seen"], json!(true));
    assert_eq!(o.core().settings.get("matchNoticeSeen"), Some(&json!(true)));
    assert_eq!(set_enabled(o, false)["seen"], json!(true), "and it stays seen once it is off again");
}

#[test]
fn the_file_names_the_port_the_listener_got_and_goes_with_the_switch() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    let on = set_enabled(o, true);
    assert_eq!((on["listening"].clone(), on["error"].clone()), (json!(true), Value::Null));
    let text = cfg(&f.game).expect("the file is written");
    assert!(text.contains(&format!("http://127.0.0.1:{}/", port(o))), "it names the port the listener got");
    assert!(text.contains(&token_of(o)));
    assert!(!text.contains("\"player\""), "never the player's section");
    let bound = port(o);
    let off = set_enabled(o, false);
    assert_eq!(off["listening"], json!(false));
    assert!(cfg(&f.game).is_none(), "switched off, the file is taken out");
    assert!(f.game.join("dota").join("cfg").join("gamestate_integration").is_dir(), "the folder stays");
    assert!(std::net::TcpListener::bind(("127.0.0.1", bound)).is_ok(), "and the port is let go of before it answers");
    assert_eq!(o.core().settings.get("matchMode"), Some(&json!(false)));
}

#[test]
fn a_report_with_the_token_names_the_hero_and_one_without_is_not_dotas() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    set_enabled(o, true);
    let p = port(o);
    // somebody else on this machine posting to the port
    assert!(post(p, &report("not-the-token", "axe", "DOTA_GAMERULES_STATE_HERO_SELECTION")).contains("200"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(state(o, false)["heard"], json!(false));
    let draft = report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION");
    assert!(post(p, &draft).contains("200"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    let s = state(o, false);
    assert_eq!((s["heroId"].clone(), s["heroName"].clone()), (json!("luna"), json!("Luna")));
    assert_eq!(s["phase"], json!("DOTA_GAMERULES_STATE_HERO_SELECTION"));
    // the same match said again is not news (the first report's event is told just after it is kept)
    wait_for("the first report's event", || events(&f.told, "match:changed") >= 1);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let told = events(&f.told, "match:changed");
    post(p, &draft);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(events(&f.told, "match:changed"), told);
    // a new phase is
    post(p, &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_STRATEGY_TIME"));
    wait_for("the next phase", || state(o, false)["phase"] == json!("DOTA_GAMERULES_STATE_STRATEGY_TIME"));
    // and what Dota said ends with it
    on_running(o, false);
    assert_eq!(state(o, false)["heard"], json!(false));
}

#[test]
fn a_file_written_under_a_running_dota_is_owed_a_restart_until_dota_reads_it() {
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running);
    let o = &f.o;
    let on = set_enabled(o, true);
    assert_eq!(on["restart"], json!(true), "Dota reads the file only when it starts");
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    assert_eq!(state(o, false)["restart"], json!(false), "a report at all means it read the file");
}

#[test]
fn a_game_folder_that_is_not_set_still_turns_it_on_and_the_pill_says_why() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    f.o.core().settings.set("dotaGamePath", json!("")).unwrap();
    let on = set_enabled(&f.o, true);
    assert_eq!(on["on"], json!(true), "the looks are paused all the same");
    assert!(on["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert_eq!(on["listening"], json!(false));
    assert!(cfg(&f.game).is_none());
}

#[test]
fn a_setup_that_failed_is_tried_again_when_the_dialog_refreshes_and_the_warning_clears() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let game = f.game.to_string_lossy().into_owned();
    f.o.core().settings.set("dotaGamePath", json!("")).unwrap();
    assert!(set_enabled(&f.o, true)["error"].is_string());
    // the cause goes away: only a refresh from the dialog looks again
    f.o.core().settings.set("dotaGamePath", json!(game)).unwrap();
    assert!(state(&f.o, false)["error"].is_string(), "a plain state read does not retry");
    assert!(cfg(&f.game).is_none());
    let again = state(&f.o, true);
    assert_eq!((again["error"].clone(), again["listening"].clone()), (Value::Null, json!(true)));
    assert!(cfg(&f.game).unwrap().contains(&format!(":{}/", port(&f.o))), "the file is written with the port it got");
    // nothing more to try once it works: the same listener stays
    let kept = port(&f.o);
    state(&f.o, true);
    assert_eq!(port(&f.o), kept);
}

#[test]
fn a_failed_setup_is_not_retried_with_match_mode_off() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    f.o.core().match_watch.error = Some("left over".into());
    state(&f.o, true);
    assert!(f.o.core().match_watch.stop.is_none() && cfg(&f.game).is_none());
}

#[test]
fn two_switches_at_once_open_one_listener_and_the_file_names_it() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let o = f.o.clone();
            std::thread::spawn(move || set_enabled(&o, true))
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let o = &f.o;
    wait_for("the file", || cfg(&f.game).is_some());
    assert!(cfg(&f.game).unwrap().contains(&format!(":{}/", port(o))), "the file names the one listener there is");
    assert!(o.core().match_watch.stop.is_some() && !o.core().match_watch.opening);
}

#[test]
fn when_dota_closes_any_other_way_the_heros_looks_come_off() {
    let running = Arc::new(AtomicBool::new(false));
    let f = fixture(running.clone());
    let o = &f.o;
    set_enabled(o, true);
    o.settled();
    set_applied(o, Some("luna"));
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    let before = builds_asked(o);
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(applied(o), None, "nobody is left in the player's looks");
    assert_eq!(builds_asked(o), before + 1, "and the build goes back to none");
    assert!(crate::match_hold::on(&o.core().settings), "match mode itself stays on");
}

#[test]
fn a_hero_left_over_from_a_match_is_let_go_at_the_apps_start() {
    let f = fixture_with(
        Arc::new(AtomicBool::new(false)),
        json!({ "matchMode": true, "matchHero": "luna", "matchNoticeSeen": true }),
    );
    start(&f.o);
    assert_eq!(applied(&f.o), None);
    assert_eq!(builds_asked(&f.o), 1);
    assert!(cfg(&f.game).is_some() && f.o.core().match_watch.stop.is_some(), "the listener and the file are back");
}

#[test]
fn a_hero_stays_at_the_apps_start_while_dota_still_runs() {
    let f = fixture_with(
        Arc::new(AtomicBool::new(true)),
        json!({ "matchMode": true, "matchHero": "luna", "matchNoticeSeen": true }),
    );
    start(&f.o);
    assert_eq!(applied(&f.o).as_deref(), Some("luna"));
    assert_eq!(builds_asked(&f.o), 0);
}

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
    assert_eq!(t, Some(Some("luna".to_string())), "the build is for her");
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
fn restart_and_play_with_no_hero_reported_builds_the_pause_of_every_hero() {
    let (f, _running, asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    set_applied(o, Some("axe"));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(applied(o), None);
    assert_eq!(crate::match_hold::target(&o.core().settings), Some(None));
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
    assert_eq!(crate::match_hold::target(&o.core().settings), Some(None), "every hero is held again");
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

/// A restart for luna from a match she was reported in, run to the end of the sequence; Dota is not
/// running yet.
fn restarted_from_a_match() -> (Fixture, Arc<AtomicBool>) {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    (f, running)
}

#[test]
fn the_whole_restart_is_timed_from_the_confirmation_to_the_match_joined_again() {
    let (f, running) = restarted_from_a_match();
    let o = &f.o;
    let under_way = state(o, false);
    assert!(under_way["restartAt"].is_number(), "counted while it runs");
    assert!(under_way["lastRestart"].is_null());
    // the new Dota is seen, and sits on its menu: a report with no match in it does not end the cycle
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    assert!(state(o, false)["restartAt"].is_number(), "Dota being there is not the match joined");
    let menu = json!({ "provider": { "name": "Dota 2", "appid": 570 }, "auth": { "token": token_of(o) } });
    post(port(o), &menu);
    std::thread::sleep(Duration::from_millis(300));
    assert!(state(o, false)["restartAt"].is_number());
    // the player reconnects
    std::thread::sleep(Duration::from_millis(50));
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"));
    wait_for("the match to be joined", || state(o, false)["restartAt"].is_null());
    let done = state(o, false)["lastRestart"].clone();
    assert_eq!(done["result"], json!("done"));
    assert!(done["ms"].as_f64().is_some_and(|ms| ms >= 350.0), "the whole time, not the build's: {done}");
    // a later report changes nothing
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_POST_GAME"));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(state(o, false)["lastRestart"], done);
}

#[test]
fn a_restart_with_no_match_to_return_to_is_over_when_dota_is_there() {
    let (f, running, _asked) = restart_fixture(true);
    let o = &f.o;
    set_enabled(o, true);
    restart(o, false);
    wait_for("the restart", || step_of(o).is_null() && builds_asked(o) > 0);
    assert!(state(o, false)["restartAt"].is_number());
    running.store(true, Ordering::SeqCst);
    on_running(o, true);
    let s = state(o, false);
    assert!(s["restartAt"].is_null());
    assert_eq!(s["lastRestart"]["result"], json!("done"));
}

#[test]
fn a_restart_that_does_not_finish_is_remembered_as_it_ended() {
    // Dota never starts
    let (f, _running, _asked) = restart_fixture(true);
    let o = &f.o;
    o.core().match_watch.revert_ms = Some(300);
    set_enabled(o, true);
    post(port(o), &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_HERO_SELECTION"));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    restart(o, false);
    wait_for("the give up", || state(o, false)["lastRestart"]["result"] == json!("noStart"));
    assert!(state(o, false)["restartAt"].is_null());

    // Dota starts and closes again before the match is joined
    let (f2, running2) = restarted_from_a_match();
    running2.store(true, Ordering::SeqCst);
    on_running(&f2.o, true);
    running2.store(false, Ordering::SeqCst);
    on_running(&f2.o, false);
    assert_eq!(state(&f2.o, false)["lastRestart"]["result"], json!("unfinished"));

    // switched off while it is under way
    let (f4, _r4) = restarted_from_a_match();
    set_enabled(&f4.o, false);
    assert_eq!(state(&f4.o, false)["lastRestart"]["result"], json!("unfinished"));

    // a Dota that is never back in a match is not counted for ever
    let (f5, _r5) = restarted_from_a_match();
    f5.o.core().match_watch.cycle.as_mut().unwrap().at = ((f5.o.opts.now)() - CYCLE_MAX_MS) - 1_000.0;
    let s = state(&f5.o, false);
    assert!(s["restartAt"].is_null());
    assert_eq!(s["lastRestart"]["result"], json!("unfinished"));
}

#[test]
fn force_close_keeps_the_start_of_the_cycle_and_a_new_press_begins_another() {
    let (f, _running) = stuck_at_force_close(30_000);
    let o = &f.o;
    let first = state(o, false)["restartAt"].as_f64().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    restart(o, true);
    wait_for("the end of it", || step_of(o).is_null() && builds_asked(o) > 0);
    assert_eq!(state(o, false)["restartAt"].as_f64(), Some(first), "the same cycle");
    // pressed again with the first not over: that one is let go and this is a new one
    std::thread::sleep(Duration::from_millis(30));
    restart(o, false);
    let s = state(o, false);
    assert!(s["restartAt"].as_f64().unwrap() > first);
    assert_eq!(s["lastRestart"]["result"], json!("unfinished"));
}

#[test]
fn nothing_is_installed_or_started_while_a_restart_runs() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    assert!(o.blocked("install").is_none(), "closed Dota, no restart: nothing in the way");
    assert!(restarting(o).is_none());
    for step in ["closing", "force", "building", "starting"] {
        o.core().match_watch.step = Some(step);
        let stop = o.blocked("install").unwrap_or_else(|| panic!("an install is refused while {step}"));
        assert!(stop["error"].as_str().is_some_and(|e| !e.is_empty()));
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

#[test]
fn removing_everything_takes_the_file_out_stops_the_listener_and_turns_the_mode_off() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    set_enabled(o, true);
    o.settled();
    assert!(cfg(&f.game).is_some());
    let told = events(&f.told, "match:changed");
    let answered = o.invoke("mods:removeEverything", &[]).unwrap().unwrap();
    assert_eq!(answered["ok"], json!(true), "{answered}");
    assert!(cfg(&f.game).is_none(), "the file for Dota went with the rest");
    assert_eq!(
        o.core().settings.get("matchMode"),
        Some(&json!(false)),
        "or it would be written back at the next start"
    );
    assert!(o.core().match_watch.stop.is_none(), "its listener is gone");
    assert!(events(&f.told, "match:changed") > told, "and the window was told");
    assert_eq!(state(o, false)["on"], json!(false));
}

#[test]
fn the_uninstaller_takes_the_file_out_whether_or_not_the_mods_go() {
    for mods in [true, false] {
        let f = fixture(Arc::new(AtomicBool::new(false)));
        let o = &f.o;
        set_enabled(o, true);
        o.settled();
        assert!(cfg(&f.game).is_some());
        {
            let mut c = o.core();
            let crate::owner::Core { installer, library, settings, schema, .. } = &mut *c;
            let errors = crate::uninstall::run(installer, library, settings, schema, false, mods, &|_| {});
            assert!(errors.is_empty(), "{errors:?}");
        }
        assert!(cfg(&f.game).is_none(), "mods: {mods}");
        assert_eq!(o.core().settings.get("matchMode"), Some(&json!(false)));
    }
}

#[test]
fn the_uninstall_runs_own_start_opens_no_listener() {
    // the shell calls `start` only outside an uninstall run (src-tauri backend.rs): an owner that
    // was only created, as the uninstaller's is, writes no file and binds no port
    let f = fixture_with(Arc::new(AtomicBool::new(false)), json!({ "matchMode": true }));
    assert!(cfg(&f.game).is_none(), "an owner that was only started writes nothing until `start` runs");
    assert!(f.o.core().match_watch.stop.is_none());
}
