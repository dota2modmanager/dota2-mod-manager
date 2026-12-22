//! decor:install (the map of one's own) lets the core go while the ground's pictures compile: a
//! compile that blocks proves the window's other channels are not held behind the compiler. No test
//! touches a real game or runs a real compiler — the ground's compile is a stand-in that blocks,
//! and the compiler is an empty file found by its path.

// elsewhere the compiler runs through Wine, which a CI runner has not, and the build stops before
// the stand-in compile is reached
#[cfg(windows)]
mod held {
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

    /// An owner over a sandbox game with an empty pak01 and map, a gameinfo.gi and a stand-in
    /// compiler.
    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("mm-decor-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota").join("maps")).unwrap();
        std::fs::create_dir_all(game.join("bin").join("win64")).unwrap();
        std::fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        std::fs::write(game.join("dota").join("maps").join("dota.vpk"), crate::vpk::build(&[])).unwrap();
        std::fs::write(game.join("bin").join("win64").join("resourcecompiler.exe"), b"").unwrap();
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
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
    fn the_core_is_free_while_the_map_ground_compiles() {
        let f = fixture();
        // the map of one's own with the ground in polygons: "facets:small" fourth arg "map"
        let args = vec![json!([]), Value::Null, json!("small"), json!("map")];

        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let o = f.o.clone();
        let worker = std::thread::spawn(move || {
            // the ground's compile, off the lock: blocks until the test lets go
            crate::owner::owner_studios::decor_install(&o, &args, |_g, _log| {
                seen.store(true, Ordering::SeqCst);
                let _ = rx.recv();
                Ok(vec![])
            });
        });

        // wait until the compile is blocking
        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "the install never reached the compile");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while the compile blocks: the old code held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "decor:install held the core across the compile");

        tx.send(()).unwrap();
        worker.join().unwrap();
    }
}
