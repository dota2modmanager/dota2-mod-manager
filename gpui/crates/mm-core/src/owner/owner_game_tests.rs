//! arcana:install and map:install let the core go while the pak is built: recolouring hundreds of
//! files or reading the 50 MB item table takes seconds, and holding the lock froze every other
//! channel. No test touches a real game — the build step blocks on a channel over a sandbox tree.

use crate::owner::{Options, Owner, Shell};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Told;
impl Shell for Told {
    fn event(&self, _: &str, _: Vec<Value>) {}
    fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

struct Fixture {
    o: Arc<Owner>,
    root: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.o.settled();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// An owner over a sandbox game with an empty pak01 and gameinfo.gi.
fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("mm-{tag}-{}", uuid::Uuid::new_v4().simple()));
    let (ud, game) = (root.join("ud"), root.join("game"));
    std::fs::create_dir_all(game.join("dota")).unwrap();
    std::fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
    std::fs::create_dir_all(&ud).unwrap();
    std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string()).unwrap();
    let o = Owner::start(
        Options {
            user_data: ud.clone(),
            app_version: "9.9.9".into(),
            app_root: ud.clone(),
            downloads: ud.clone(),
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(|| false),
            now: crate::net_fetch::now_ms,
        },
        Arc::new(Told),
    );
    Fixture { o, root }
}

#[test]
fn the_core_is_free_while_arcana_builds() {
    let f = fixture("arcana");
    let entered = Arc::new(AtomicBool::new(false));
    let seen = entered.clone();
    let (tx, rx) = std::sync::mpsc::channel::<()>();

    let o = f.o.clone();
    let worker = std::thread::spawn(move || {
        let (set, color, mode) = (json!("terrorblade-arcana"), json!([255, 60, 40]), json!("recolor"));
        super::arcana_install(&o, (&set, &color, &mode), move |_plan, _log| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            Ok(crate::vpk::build(&[]))
        })
    });

    let until = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < until, "arcana:install never reached the build");
        std::thread::sleep(Duration::from_millis(5));
    }

    // the core is free while the arcana builds: the old channel held it here and this failed
    assert!(f.o.core.try_lock().is_ok(), "arcana:install held the core across the build");

    tx.send(()).unwrap();
    let answer = worker.join().unwrap();
    assert_eq!(answer["ok"], json!(true), "arcana:install failed: {answer}");
    f.o.settled();
    let c = f.o.core();
    assert!(
        c.library.list().iter().any(|r| r["generated"]["set"] == json!("terrorblade-arcana")),
        "the arcana install never landed"
    );
}

#[test]
fn the_core_is_free_while_map_looks_build() {
    let f = fixture("map-looks");
    let entered = Arc::new(AtomicBool::new(false));
    let seen = entered.clone();
    let (tx, rx) = std::sync::mpsc::channel::<()>();

    let o = f.o.clone();
    let worker = std::thread::spawn(move || {
        let (kind, radiant, dire) = (json!("trees"), json!("winter"), Value::Null);
        super::map_install(&o, (&kind, &radiant, &dire), move |svc, args, log| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            svc.build_install(args, log)
        })
    });

    let until = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < until, "map:install never reached the build");
        std::thread::sleep(Duration::from_millis(5));
    }

    // the core is free while map looks build: the old channel held it here and this failed
    assert!(f.o.core.try_lock().is_ok(), "map:install held the core across the build");

    tx.send(()).unwrap();
    let answer = worker.join().unwrap();
    assert_eq!(answer["ok"], json!(true), "map:install failed: {answer}");
    f.o.settled();
    let c = f.o.core();
    assert!(
        c.library.list().iter().any(|r| r["generated"]["map"] == json!("trees")),
        "the map look install never landed"
    );
}
