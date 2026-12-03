//! Match mode's switch against a Dota that runs and one that does not (owner_match.rs): a pak is
//! never written under a running game, and what the switch asked for is built once it closes.

use super::*;
use crate::owner::{Options, Shell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Told(Mutex<Vec<(String, Value)>>);
impl Shell for Told {
    fn event(&self, channel: &str, args: Vec<Value>) {
        self.0.lock().unwrap().push((channel.to_string(), args.into_iter().next().unwrap_or(Value::Null)));
    }
    fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

/// An owner over a game folder with nothing in it, and a Dota that runs while `running` says so.
fn owner(running: Arc<AtomicBool>) -> (Arc<Owner>, Arc<Told>, std::path::PathBuf, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("mm-owner-match-{}", uuid::Uuid::new_v4().simple()));
    let (ud, game) = (root.join("ud"), root.join("game"));
    std::fs::create_dir_all(game.join("dota")).unwrap();
    std::fs::create_dir_all(&ud).unwrap();
    std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string()).unwrap();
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
    (o, told, ud, game)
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

#[test]
fn the_switch_is_kept_and_the_build_waits_while_dota_runs() {
    let running = Arc::new(AtomicBool::new(true));
    let (o, told, ud, game) = owner(running.clone());
    let before = listing(&game);
    let answered = set_enabled(&o, true);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(true), json!(true)));
    assert_eq!(builds_asked(&o), 0, "no build was asked for under a running game");
    assert_eq!(listing(&game), before, "and nothing in the game folder was written");
    assert_eq!(o.core().settings.get("schemaPending"), Some(&json!(true)), "the next Play or start builds it");
    assert!(crate::match_hold::on(&o.core().settings));
    // switched back before Dota closed: still nothing, and one build when it does
    set_enabled(&o, false);
    assert_eq!(builds_asked(&o), 0);
    assert_eq!(listing(&game), before);
    // Dota closes: the build it waited for is asked for, once
    running.store(false, Ordering::SeqCst);
    on_running(&o, false);
    assert_eq!(builds_asked(&o), 1);
    assert_eq!(state(&o)["pending"], json!(false));
    on_running(&o, false);
    assert_eq!(builds_asked(&o), 1, "a second close has nothing owed");
    let last = told.0.lock().unwrap().iter().rev().find(|(c, _)| c == "match:changed").cloned().unwrap();
    assert_eq!(last.1, json!({ "on": false, "pending": false, "seen": true }));
    o.settled();
    drop(o);
    let _ = std::fs::remove_dir_all(ud.parent().unwrap());
}

#[test]
fn with_dota_closed_the_build_is_asked_for_at_once() {
    let (o, _told, ud, _game) = owner(Arc::new(AtomicBool::new(false)));
    let answered = set_enabled(&o, true);
    assert_eq!((answered["on"].clone(), answered["pending"].clone()), (json!(true), json!(false)));
    assert_eq!(builds_asked(&o), 1);
    set_enabled(&o, false);
    assert_eq!(builds_asked(&o), 2);
    assert!(!crate::match_hold::on(&o.core().settings));
    o.settled();
    drop(o);
    let _ = std::fs::remove_dir_all(ud.parent().unwrap());
}

#[test]
fn dota_opening_owes_nothing_and_changes_nothing() {
    let (o, told, ud, _game) = owner(Arc::new(AtomicBool::new(false)));
    on_running(&o, true);
    assert_eq!(builds_asked(&o), 0);
    assert!(told.0.lock().unwrap().iter().all(|(c, _)| c != "match:changed"));
    drop(o);
    let _ = std::fs::remove_dir_all(ud.parent().unwrap());
}

#[test]
fn the_dialog_is_seen_once_the_mode_has_been_turned_on_and_stays_seen() {
    let (o, _told, ud, _game) = owner(Arc::new(AtomicBool::new(false)));
    assert_eq!(state(&o)["seen"], json!(false), "a fresh install has not seen it");
    assert_eq!(set_enabled(&o, false)["seen"], json!(false), "turning it off first is not turning it on");
    assert_eq!(set_enabled(&o, true)["seen"], json!(true));
    assert_eq!(o.core().settings.get("matchNoticeSeen"), Some(&json!(true)));
    assert_eq!(set_enabled(&o, false)["seen"], json!(true), "and it stays seen once it is off again");
    o.settled();
    drop(o);
    let _ = std::fs::remove_dir_all(ud.parent().unwrap());
}
