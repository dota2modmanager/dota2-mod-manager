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

/// What runs in a test at a point the code marks (`MatchWatch::gap`).
#[derive(Clone)]
pub(super) struct Hook(pub(super) Arc<dyn Fn() + Send + Sync>);
impl std::fmt::Debug for Hook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hook")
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

/// A report as Dota sends it for most of hero selection: the number of the hero picked, 0 before the
/// pick, and no name.
fn numbered(token: &str, number: i64) -> Value {
    let mut r = report(token, "", "DOTA_GAMERULES_STATE_HERO_SELECTION");
    r["hero"] = json!({ "id": number, "name": "" });
    r
}

/// The game's own scripts of three heroes, which say their numbers, in place of the fixture's empty pak.
fn with_hero_scripts(f: &Fixture) {
    let script = |hero: &str, number: u32| {
        let text = format!("\"HeroID\"\t\t\"{number}\"");
        crate::vpk::entry_at(&format!("scripts/npc/heroes/npc_dota_hero_{hero}.txt"), text.into_bytes().into())
    };
    let pak = crate::vpk::build(&[script("luna", 48), script("lina", 25), script("axe", 2)]);
    std::fs::write(f.game.join("dota").join("pak01_dir.vpk"), pak).unwrap();
}

/// Wait up to five seconds for `cond`.
fn wait_for(what: &str, cond: impl Fn() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !cond() {
        assert!(std::time::Instant::now() < until, "gave up waiting for {what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The count once no more arrive: a heavily loaded machine delivers the events of one report late.
fn settled_events(told: &Told, channel: &str) -> usize {
    let mut last = events(told, channel);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let now = events(told, channel);
        if now == last {
            return now;
        }
        last = now;
    }
}

fn events(told: &Told, channel: &str) -> usize {
    told.events.lock().unwrap().iter().filter(|(c, _)| c == channel).count()
}

fn pick(slot: &str) -> Value {
    json!({ "id": slot, "name": slot, "categoryId": "cosmetic", "slot": slot, "itemId": "1", "enabled": true, "files": [] })
}

#[test]
fn switching_it_on_builds_nothing_and_off_under_a_running_dota_waits_for_it_to_close() {
    let running = Arc::new(AtomicBool::new(true));
    let f = fixture(running.clone());
    let (o, told) = (&f.o, &f.told);
    let before = listing(&f.game);
    let answered = set_enabled(o, true);
    assert_eq!(
        (answered["on"].clone(), answered["pending"].clone()),
        (json!(true), json!(false)),
        "nothing is held back"
    );
    assert_eq!(builds_asked(o), 0);
    // the file for Dota is the one thing written, and it is no pak
    let after = listing(&f.game);
    assert_eq!(after.len(), before.len() + 1, "only the file for Dota was added");
    assert!(after.iter().any(|(p, _)| p.ends_with(crate::gsi::FILE_NAME)));
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(false)), "no build is owed");
    assert!(crate::match_hold::on(&o.core().settings));
    // switched off with no hero narrowing the build: still nothing to build
    set_enabled(o, false);
    assert_eq!(builds_asked(o), 0);
    assert_eq!(listing(&f.game), before, "and the file is gone again");
    // switched off while a hero narrows the build under a running Dota: the looks come back when it closes
    set_enabled(o, true);
    set_applied(o, Some("luna"));
    let answered = set_enabled(o, false);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(false), json!(true)));
    assert_eq!(answered["applied"], json!("luna"), "the running game still has her build: the pauses stay");
    assert_eq!(builds_asked(o), 0, "no build was asked for under a running game");
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(true)), "the next Play or start builds it");
    // Dota closes: the build it waited for is asked for, once
    running.store(false, Ordering::SeqCst);
    on_running(o, false);
    assert_eq!(builds_asked(o), 1);
    let after = state(o, false);
    assert_eq!(
        (after["pending"].clone(), after["applied"].clone()),
        (json!(false), Value::Null),
        "and they go with the game"
    );
    on_running(o, false);
    assert_eq!(builds_asked(o), 1, "a second close has nothing owed");
    let last = told.events.lock().unwrap().iter().rev().find(|(c, _)| c == "match:changed").cloned().unwrap();
    assert_eq!(
        (last.1["on"].clone(), last.1["pending"].clone(), last.1["seen"].clone()),
        (json!(false), json!(false), json!(true))
    );
}

#[test]
fn with_dota_closed_a_build_is_asked_for_only_when_a_hero_was_narrowing_it() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let answered = set_enabled(&f.o, true);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(true), json!(false)));
    assert_eq!(builds_asked(&f.o), 0, "on: every look is on already");
    set_enabled(&f.o, false);
    assert_eq!(builds_asked(&f.o), 0, "off, with no hero: nothing changed");
    assert!(!crate::match_hold::on(&f.o.core().settings));
    set_enabled(&f.o, true);
    set_applied(&f.o, Some("luna"));
    set_enabled(&f.o, false);
    assert_eq!(builds_asked(&f.o), 1, "off, with a hero narrowing the build: every look is built again");
    assert_eq!(applied(&f.o), None);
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
    let told = settled_events(&f.told, "match:changed");
    for _ in 0..4 {
        post(p, &draft);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    // one of the first report's may still be on its way on a busy machine, four of these may not
    assert!(events(&f.told, "match:changed") <= told + 1);
    // a new phase is
    post(p, &report(&token_of(o), "luna", "DOTA_GAMERULES_STATE_STRATEGY_TIME"));
    wait_for("the next phase", || state(o, false)["phase"] == json!("DOTA_GAMERULES_STATE_STRATEGY_TIME"));
    // and what Dota said ends with it
    on_running(o, false);
    assert_eq!(state(o, false)["heard"], json!(false));
}

#[test]
fn a_hero_dota_gives_only_the_number_of_is_named_while_the_others_still_pick() {
    let f = fixture(Arc::new(AtomicBool::new(true)));
    let o = &f.o;
    with_hero_scripts(&f);
    set_enabled(o, true);
    let (p, token) = (port(o), token_of(o));
    post(p, &numbered(&token, 0));
    wait_for("the report", || state(o, false)["heard"] == json!(true));
    assert_eq!(state(o, false)["heroId"], Value::Null, "nobody is picked yet");
    post(p, &numbered(&token, 48));
    wait_for("the pick", || state(o, false)["heroId"] == json!("luna"));
    let s = state(o, false);
    assert_eq!(s["heroName"], json!("Luna"));
    assert_eq!(s["phase"], json!("DOTA_GAMERULES_STATE_HERO_SELECTION"), "strategy time has not come");
    // Dota says the same every few seconds: no news, and the hero stays
    let told = settled_events(&f.told, "match:changed");
    post(p, &numbered(&token, 48));
    assert_eq!(settled_events(&f.told, "match:changed"), told);
    assert_eq!(state(o, false)["heroId"], json!("luna"));
    // a number the game's files do not know is a hero without a name, as before
    post(p, &numbered(&token, 999));
    wait_for("the unknown number", || state(o, false)["heroId"].is_null());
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
fn a_failed_retry_is_not_followed_by_another_at_once() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let game = f.game.to_string_lossy().into_owned();
    f.o.core().settings.set("dotaGamePath", json!("")).unwrap();
    assert!(set_enabled(&f.o, true)["error"].is_string());
    // the first refresh from the dialog tries again and fails the same way
    assert!(state(&f.o, true)["error"].is_string());
    assert!(f.o.core().match_watch.retry_at.is_some(), "the next try waits");
    // the cause goes away at once, but the dialog's next refresh, seconds later, must not try yet
    f.o.core().settings.set("dotaGamePath", json!(game)).unwrap();
    assert!(state(&f.o, true)["error"].is_string(), "too soon to try again");
    assert!(cfg(&f.game).is_none());
    // once the wait is over it does
    f.o.core().match_watch.retry_at = Some(0.0);
    assert_eq!(state(&f.o, true)["error"], Value::Null);
    assert!(cfg(&f.game).is_some());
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
fn removing_everything_takes_the_file_out_stops_the_listener_and_turns_the_mode_off() {
    let f = fixture(Arc::new(AtomicBool::new(false)));
    let o = &f.o;
    set_enabled(o, true);
    o.settled();
    assert!(cfg(&f.game).is_some());
    // a plan and the note of one that ended are match mode's, and go with it
    {
        let mut c = o.core();
        let _ = c.settings.set("matchPlanned", json!(true));
        let _ = c.settings.set("matchPlanEnded", json!("luna"));
    }
    let told = events(&f.told, "match:changed");
    let answered = o.invoke("mods:removeEverything", &[]).unwrap().unwrap();
    assert_eq!(answered["ok"], json!(true), "{answered}");
    assert_eq!(o.core().settings.get("matchPlanned"), Some(&json!(false)));
    assert_eq!(o.core().settings.get("matchPlanEnded"), Some(&Value::Null));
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

#[path = "owner_match_restart_tests.rs"]
mod restart;

#[path = "owner_match_plan_tests.rs"]
mod planned;

#[path = "owner_match_notify_tests.rs"]
mod heads_up;

#[path = "owner_match_shuffle_tests.rs"]
mod shuffled;
