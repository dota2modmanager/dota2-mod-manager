//! The rebuild a Dota update leaves (owner/mod.rs `rebuild_later`) runs off the core's lock: a
//! compile that blocks proves the window's channels are not held behind it, and the gated install
//! channels are told why. No test touches a real game or runs a real compiler — the runner is a
//! stand-in that blocks, and the compiler is an empty file found by its path.

use super::*;
use crate::library::Library;
use serde_json::json;

// elsewhere the compiler runs through Wine, which a CI runner has not, and the build stops before
// the stand-in runner is reached
#[cfg(windows)]
mod held {
    use super::super::*;
    use crate::owner::{Options, Shell};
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
        ud: std::path::PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.o.settled();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// An owner over a sandbox game with an empty pak01, a gameinfo.gi and a stand-in compiler.
    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("mm-rebuild-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::create_dir_all(game.join("bin").join("win64")).unwrap();
        std::fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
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
        Fixture { o, root, ud }
    }

    /// A music record owed a rebuild (its rule is older than the service's), with its song kept.
    fn owe_music(f: &Fixture) -> String {
        let id = "a".repeat(40);
        let store = f.ud.join("own-music");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join(format!("{id}.wav")), b"RIFF0000WAVEfmt ").unwrap();
        let mut c = f.o.core();
        let made = c.library.add(&json!({ "name": "music", "categoryId": "backgrounds", "files": [] }), None).unwrap();
        c.library
            .update(
                &made["id"],
                &json!({ "generated": {
                    "music": true, "songs": [{ "id": id, "name": "s", "role": "calm" }],
                    "menu": true, "game": true, "rule": 0
                } }),
                None,
            )
            .unwrap();
        crate::js::string(&made["id"])
    }

    #[test]
    fn the_core_is_free_while_a_rebuild_compiles_and_installs_are_gated() {
        let f = fixture();
        let rec = owe_music(&f);

        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // the compile's runner: blocks until the test lets go, standing in for an hour-long music build
        let mut run_low = move |_: &str, _: &[String], _: Option<&std::path::Path>, _: &[(String, String)], _: u64| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            Ok((0, String::new()))
        };

        let o = f.o.clone();
        let worker = std::thread::spawn(move || {
            let mut lines = Vec::new();
            o.rebuild_later(&[rec], &mut |m| lines.push(m), &mut crate::run_process::run, &mut run_low);
        });

        // wait until the compile is blocking
        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "the rebuild never reached the compile");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while the compile blocks: the old code held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "the rebuild held the core across the compile");
        // a gated install channel is told why, instead of waiting on the lock
        let stop = f.o.blocked("install").expect("install gated during the rebuild");
        assert_eq!(stop["rebuilding"], json!(true));

        tx.send(()).unwrap();
        worker.join().unwrap();
        f.o.settled();
        // the gate is down once the rebuild is done (Dota is closed, no feature switched off)
        assert!(f.o.blocked("install").is_none());
    }

    #[test]
    fn merge_writes_a_result_whose_record_is_unchanged() {
        let ud = std::env::temp_dir().join(format!("mm-merge-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let mut real = Library::new(&ud);
        let made = real.add(&json!({ "name": "a", "files": [] }), None).unwrap();
        let id = made["id"].clone();
        let before = real.list().to_vec();
        let mut rebuilt = real.clone();
        rebuilt.update(&id, &json!({ "name": "a2" }), None).unwrap();
        merge_library(&mut real, &before, &rebuilt);
        assert_eq!(real.find(&id).unwrap()["name"], json!("a2"));
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn merge_drops_a_result_whose_record_changed_beside_the_rebuild() {
        let ud = std::env::temp_dir().join(format!("mm-merge-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let mut real = Library::new(&ud);
        let made = real.add(&json!({ "name": "a", "files": [] }), None).unwrap();
        let id = made["id"].clone();
        let before = real.list().to_vec();
        let mut rebuilt = real.clone();
        rebuilt.update(&id, &json!({ "name": "a2" }), None).unwrap();
        // beside the rebuild, the real record changed: its result is dropped, the change kept
        real.update(&id, &json!({ "name": "a3" }), None).unwrap();
        merge_library(&mut real, &before, &rebuilt);
        assert_eq!(real.find(&id).unwrap()["name"], json!("a3"));
        let _ = std::fs::remove_dir_all(ud);
    }
}
