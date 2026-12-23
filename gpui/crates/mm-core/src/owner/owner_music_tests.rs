//! music:install lets the core go while Valve's compiler builds the songs: a compile that blocks
//! proves the window's other channels are not held behind a build that can take an hour. No test
//! touches a real game or runs a real compiler — the runner is a stand-in that blocks, and the
//! compiler is an empty file found by its path.

// elsewhere the compiler runs through Wine, which a CI runner has not, and the build stops before
// the stand-in runner is reached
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
        let root = std::env::temp_dir().join(format!("mm-music-{}", uuid::Uuid::new_v4().simple()));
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

    /// The window plays a song from the core's copy, so keeping one answers where that copy is.
    #[test]
    fn a_kept_song_says_where_its_file_is() {
        use base64::Engine;
        let f = fixture();
        let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&[1, 0, 2, 0]);
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&176_400u32.to_le_bytes());
        wav.extend_from_slice(&[4, 0, 16, 0]);
        wav.extend_from_slice(b"data\x04\0\0\0\0\0\0\0");
        let sent = json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(&wav) });
        let r = crate::owner::owner_music::handle(&f.o, "music:keep", &[sent]).unwrap().unwrap();
        let file = r["file"].as_str().unwrap_or_else(|| panic!("no file: {r}"));
        assert_eq!(std::fs::read(file).unwrap(), wav);
        let songs = crate::own_music_service::OwnMusic::new(&f.ud, None);
        assert_eq!(songs.file_of("../settings"), None);
        assert_eq!(songs.file_of(&"b".repeat(40)), None);
    }

    #[test]
    fn the_core_is_free_while_music_compiles() {
        let f = fixture();
        // a song kept for the build, so the compile is reached
        let id = "a".repeat(40);
        let store = f.ud.join("own-music");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join(format!("{id}.wav")), b"RIFF0000WAVEfmt ").unwrap();
        let songs = vec![json!({ "id": id, "name": "s", "role": "calm" })];
        let places = crate::own_music_service::Places { menu: true, game: true };

        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // the compile's runner: blocks until the test lets go, standing in for an hour-long build
        let mut run_low = move |_: &str, _: &[String], _: Option<&std::path::Path>, _: &[(String, String)], _: u64| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            Ok((0, String::new()))
        };

        let o = f.o.clone();
        let worker = std::thread::spawn(move || {
            crate::owner::owner_music::install(&o, &songs, places, &mut run_low);
        });

        // wait until the compile is blocking
        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "the install never reached the compile");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while the compile blocks: the old code held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "music:install held the core across the compile");

        tx.send(()).unwrap();
        worker.join().unwrap();
    }
}
