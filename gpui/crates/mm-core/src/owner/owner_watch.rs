//! Whether Dota is open, asked of the system every few seconds and told to the window when it
//! changes, and Dota closing seconds after Play (game/game_watch.rs). The logic is in
//! game_watch.rs; this is its loop over the owner's state, on a thread of its own that ends with
//! the owner.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::game_watch::{tell, CrashWatch, GameWatch};
use crate::owner::Owner;

/// The two watches the owner keeps between the loop's turns.
#[derive(Debug, Default)]
pub struct Watches {
    pub game: GameWatch,
    pub crash: CrashWatch,
    /// time in Dota with mods on, for the profile (app/usage_stats.rs)
    pub play: crate::usage_stats::PlayClock,
    /// what Dota said in its own message box, while this run lasts (game/fatal_error.rs)
    pub said: Option<String>,
    /// a build of the item table put off until Dota has read the one there
    pub table_owed: bool,
}

/// Whether a build of the item table has to wait: Dota is loading. One replaced under it stops the
/// game with "Failed to initialize event schema" (4GXRPZ, 5W6DV2, RSPYXN, 3YCDZJ).
pub fn table_in_use(o: &Owner, c: &crate::owner::Core) -> bool {
    c.watches.crash.loading((o.opts.dota_running)(), (o.opts.now)())
}

/// One turn: the system's answer taken in, what the window is to be told, and when to ask again.
pub fn turn(o: &Owner, open: bool) -> u64 {
    let now = (o.opts.now)();
    let mut lines = Vec::new();
    // The master switch is a look at the mods folder: asked only while Dota is or was just open, and
    // before the core is taken. A disk the game keeps busy can take long to answer, and every
    // channel of the window would wait with it.
    let folder = {
        let c = o.core();
        if open || c.watches.play.running() {
            c.installer.lang_folder().ok()
        } else {
            None
        }
    };
    let master_on = folder.is_some_and(|f| !crate::installer_folder::master_off_in(&f));
    let (told, wait, played, hunt) = {
        let mut c = o.core();
        let c = &mut *c;
        let mods = c.library.list().to_vec();
        let before = c.settings.get("lastGoodGameAt").and_then(Value::as_f64);
        let mut last_good = before;
        let started = c.watches.crash.started();
        let unanswered = c.watches.crash.never_came(open, now);
        let mut fell_late = false;
        let mut told =
            tell(&mut c.watches.game, &mut c.watches.crash, open, now, &mut last_good, &mods, &mut |l| lines.push(l));
        // a look at a hero and out again is over within the minute too: only a run that left a dump
        // or Dota's own message is told of, and a hunt learns nothing from any other. The dumps
        // are known on Windows; elsewhere the time is all there is
        if cfg!(windows) && c.watches.said.is_none() {
            let game = c.game();
            let steam = crate::steam::steam_install_root().map(std::path::PathBuf::from);
            let fell_since = |t: f64| {
                game.as_deref().is_some_and(|g| crate::game_watch::left_a_dump(g, steam.as_deref(), t, now))
            };
            told.retain(|(ch, exit)| {
                // the seconds are rounded
                let since = now - exit["seconds"].as_f64().unwrap_or(0.) * 1000. - 1000.;
                let fell = *ch != "game:quickExit" || fell_since(since);
                if !fell {
                    lines.push("no crash dump: the player closed it".into());
                }
                fell
            });
            // later than that the window says nothing: Dota also falls as it closes. A report should
            if let Some(at) = started.filter(|at| !open && now - at >= c.watches.crash.quick_ms && fell_since(*at)) {
                lines.push(format!("Dota left a crash dump, {} min after its start", ((now - at) / 60_000.0) as u64));
                fell_late = now - at < crate::game_watch::LATE_MS;
                if fell_late {
                    last_good = before;
                }
            }
        }
        // the verdict for a hunt in flight: a quick exit, or a crash soon after it, blames the half
        // that stayed on, any other run of a minute or more clears it (owner_bisect.rs)
        if unanswered {
            // an update under way was told of at Play (steam_appstate.rs)
            let busy = crate::steam_appstate::launch_warning(c.game().as_deref()).is_some();
            lines.push(format!("Dota did not start after Play{}", if busy { ": Steam is updating it" } else { "" }));
            if !busy {
                told.push(("game:notStarted", Value::Null));
            }
        }
        let mut hunt = if fell_late || told.iter().any(|(ch, _)| *ch == "game:quickExit") {
            Some(true)
        } else if last_good != before {
            Some(false)
        } else {
            None
        };
        // files other programs put into the mod folder, named for the banner: with no new mods to
        // point at they are the first suspects of a quick exit (report A7GHVM: 10 foreign vpks;
        // YPA6JR: an 80 MB pak10 beside 0 mods of the app)
        if let Some((_, exit)) = told.iter_mut().find(|(ch, _)| *ch == "game:quickExit") {
            let known = c.library.known_files().unwrap_or_default();
            let foreign: Vec<String> = c
                .installer
                .external_files(&known, false)
                .unwrap_or_default()
                .iter()
                .filter(|f| f.enabled)
                .map(|f| f.file_name.clone().unwrap_or_else(|| f.key.clone()))
                .collect();
            if !foreign.is_empty() {
                exit["foreignPaks"] = json!(foreign);
                lines.push(format!("foreign files loaded beside the mods: {}", foreign.join(", ")));
            }
        }
        let with_mods = master_on && !crate::usage_stats::enabled_mods(&mods).is_empty();
        let played = c.watches.play.tick(open, with_mods, now);
        if last_good != before {
            let _ = c.settings.set("lastGoodGameAt", last_good.map_or(Value::Null, crate::js::json_number));
        }
        // Dota named the file that stopped it: that says more than the time or a hunt can, and it
        // counts however long the game had run (a player's profile opened an hour in)
        if let Some((_, open)) = told.first() {
            let said = c.watches.said.take().filter(|_| *open == Value::Bool(false));
            if let Some(said) = said {
                let lang = c.installer.lang_folder().ok();
                let fatal = crate::fatal_error::explain(&said, lang.as_deref(), &mods, &|p, m| c.installer.pack_member_file(p, m));
                lines.push(format!("Dota said: {said}"));
                // gone from the game's folder: the copy kept at the last patch lets Dota start
                if fatal["broken"] == "gameinfo.gi" {
                    let file = c.game().map(|g| g.join("dota").join("gameinfo.gi"));
                    if file.is_some_and(|f| crate::patcher::rescue(&f, Some(&c.schema.backup_dir))) {
                        lines.push("gameinfo.gi put back from the copy".into());
                    }
                }
                if told.iter().all(|(ch, _)| *ch != "game:quickExit") {
                    told.push(("game:quickExit", json!({ "seconds": 0, "suspects": [] })));
                }
                let exit = &mut told.last_mut().unwrap().1;
                // a file with a known owner takes the place of the guesses, and of a hunt's step
                let owned = |k: &str| fatal[k].as_array().is_some_and(|l| !l.is_empty());
                if owned("suspects") || owned("foreignPaks") || !fatal["broken"].is_null() {
                    exit["suspects"] = fatal["suspects"].clone();
                    exit["foreignPaks"] = fatal["foreignPaks"].clone();
                    hunt = None;
                }
                exit["fatal"] = fatal;
            }
        }
        (told, c.watches.game.wait_ms(), played, hunt)
    };
    for l in lines {
        o.diag(&l);
    }
    for (channel, value) in told {
        // a number for the statistics; which mods were on goes with the day's ping (app/telemetry.rs)
        if channel == "game:quickExit" && o.telemetry_on.load(std::sync::atomic::Ordering::SeqCst) {
            o.telemetry.count("crash:dota");
        }
        // Dota has just written its voice language: put right before anything is built or started
        if channel == "game:running" && value == Value::Bool(false) {
            o.keep_mod_folder();
            // and the inventory, with what was put on in it
            if !o.build_owed() {
                o.follow_worn();
            }
        }
        // match mode builds what it waited for once Dota has closed (owner_match.rs)
        if channel == "game:running" {
            crate::owner_match::on_running(o, value == Value::Bool(true));
        }
        o.shell.event(channel, vec![value]);
    }
    // after the quick-exit event: the hunt's own step lands as "game:bisect" and takes the bar over
    if let Some(crashed) = hunt {
        crate::owner_bisect::outcome(o, crashed);
    }
    if let Some(ms) = played {
        crate::owner_profile::count(o, crate::usage_stats::Event::Played { ms });
    }
    // what was put off while Dota loaded; once it has closed, `build_owed` above may have taken it
    let owed = {
        let mut c = o.core();
        let over = c.watches.table_owed && !c.watches.crash.loading(open, now);
        c.watches.table_owed &= !over;
        over && c.settings.get("schemaPending").is_some_and(crate::js::truthy)
    };
    if owed && !o.building() {
        drop(o.refresh_schema_in_background());
    }
    wait
}

/// The loop, started once the window is up; it ends when the owner is gone.
pub fn start(o: &Arc<Owner>) {
    let weak = Arc::downgrade(o);
    let _ = crate::owner::core_watch::spawn_named("game-watch", move || loop {
        let Some(o) = weak.upgrade() else { break };
        let open = (o.opts.dota_running)();
        let wait = turn(&o, open);
        // after the turn: it forgets what an earlier run said when a new one starts
        if let Some(said) = open.then(crate::fatal_error::on_screen).flatten() {
            o.core().watches.said = Some(said);
        }
        drop(o);
        std::thread::sleep(std::time::Duration::from_millis(wait));
    });
}

/// The patch watcher (owner/mod.rs): from the build the last start saw, a
/// patch landing while the app is open is repaired at once. With safe mode off the search path
/// belongs in the game, so Steam's file check taking it out counts as a patch too.
pub fn start_patch(o: &Arc<Owner>) {
    let (w1, w2, w3, w4) = (Arc::downgrade(o), Arc::downgrade(o), Arc::downgrade(o), Arc::downgrade(o));
    let watcher = crate::patch_watch::PatchWatcher::new(
        Box::new(move || w1.upgrade().and_then(|o| o.core().game())),
        Box::new(move |e| {
            if let Some(o) = w2.upgrade() {
                crate::owner_game::repair_after_patch(&o, serde_json::to_value(e).map_err(|e| e.to_string())?);
            }
            Ok(())
        }),
        Box::new(move || {
            // with the mods switched off our search path is out of the game on purpose
            w3.upgrade().is_some_and(|o| {
                let c = o.core();
                c.settings.get("schemaPatch") == Some(&Value::Bool(true))
                    && !c.installer.master_is_off().unwrap_or(false)
            })
        }),
        Box::new(move |m| {
            if let Some(o) = w4.upgrade() {
                o.diag(m);
            }
        }),
        None,
    );
    if o.patch_watcher.set(watcher.clone()).is_err() {
        return;
    }
    let stamp = o.core().settings.get("gameStamp").and_then(Value::as_str).map(str::to_string);
    watcher.start(stamp);
    // a game patched while the app was closed, and mods put on after the patch that changed their
    // files (game/stale_interface.rs, looks/background_fit.rs, game/particle_check.rs): the
    // catalog's comparison is fetched, so off the start's thread
    let weak = Arc::downgrade(o);
    let _ = crate::owner::core_watch::spawn_named("stale-carry", move || {
        if let Some(o) = weak.upgrade() {
            let marks = crate::owner_mods::patch_marks(&o, true);
            crate::owner_game::carry_stale_mods(&o, marks);
            crate::owner_game::fit_background(&o);
            crate::owner_game::check_particles(&o);
        }
    });
}

/// A page loaded afresh has not heard the answer yet: the next turn tells it.
pub fn page_loaded(o: &Owner) {
    o.core().watches.game.start();
}

/// Play was pressed: a close within the minute after it is a crash worth naming.
pub fn launched(o: &Owner) {
    let now = (o.opts.now)();
    o.core().watches.crash.launched(now);
    // and the pill's note that a plan ended has been seen
    crate::owner_match::plan::played(o);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    static NOW: AtomicU64 = AtomicU64::new(1_800_000_000_000);
    fn now() -> f64 {
        NOW.load(Ordering::SeqCst) as f64
    }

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

    #[test]
    fn the_window_hears_of_dota_once_per_change_and_of_a_crash_after_play() {
        let ud = std::env::temp_dir().join(format!("mm-owner-watch-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let game = ud.join("game");
        let bin = game.join("bin").join("win64");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string()).unwrap();
        // a dump Dota writes at the clock's now
        let dump = |name: &str| {
            let f = std::fs::File::create(bin.join(name)).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(NOW.load(Ordering::SeqCst))).unwrap();
        };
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
                dota_running: Box::new(|| false),
                now,
            },
            told.clone(),
        );
        let take = || std::mem::take(&mut *told.0.lock().unwrap());
        take();
        assert_eq!(turn(&o, false), 5000);
        assert_eq!(take(), vec![("game:running".to_string(), json!(false))]);
        turn(&o, false);
        assert!(take().is_empty(), "nothing new, nothing told");
        page_loaded(&o);
        turn(&o, false);
        assert_eq!(take().len(), 1, "a fresh page is told again");
        // looked at a hero and closed by hand: no dump but an earlier crash's, nothing to tell of
        #[cfg(windows)]
        {
            dump("dota2_2026_1210_103141_0_accessviolation.mdmp");
            NOW.fetch_add(60_000, Ordering::SeqCst);
            launched(&o);
            turn(&o, true);
            NOW.fetch_add(20_000, Ordering::SeqCst);
            turn(&o, false);
            assert!(take().iter().all(|(ch, _)| ch == "game:running"), "closing Dota is not a crash");
        }
        // Play that no Dota answered is told of once, and not when one was open or came
        for (dota, told) in [(false, true), (true, false)] {
            launched(&o);
            turn(&o, dota);
            NOW.fetch_add(130_000, Ordering::SeqCst);
            take();
            turn(&o, dota);
            assert_eq!(take().iter().any(|(ch, _)| ch == "game:notStarted"), told);
            turn(&o, false);
            assert!(take().iter().all(|(ch, _)| ch == "game:running"));
        }
        launched(&o);
        assert_eq!(turn(&o, true), 1000);
        NOW.fetch_add(5_000, Ordering::SeqCst);
        dump("dota2_2026_1211_134624_0_accessviolation.mdmp");
        turn(&o, false);
        let got = take();
        assert_eq!(got[0], ("game:running".to_string(), json!(true)));
        assert_eq!(got[1], ("game:running".to_string(), json!(false)));
        assert_eq!(got[2].0, "game:quickExit");
        assert_eq!(got[2].1["seconds"], json!(5));
        // Dota's own message goes with the exit, and one late in a game is told of as well
        launched(&o);
        turn(&o, true);
        o.core().watches.said = Some("FATAL ERROR: Failed to load rendersystemdx11.dll, which is".into());
        NOW.fetch_add(3_600_000, Ordering::SeqCst);
        take();
        turn(&o, false);
        let got = take();
        assert_eq!(got[1].0, "game:quickExit");
        assert_eq!(got[1].1["fatal"]["broken"], json!("rendersystemdx11.dll"));
        assert!(o.core().watches.said.is_none(), "told once");
        // a full game afterwards is the last good one
        turn(&o, true);
        NOW.fetch_add(120_000, Ordering::SeqCst);
        turn(&o, false);
        assert_eq!(o.core().settings.get("lastGoodGameAt"), Some(&crate::js::json_number(now())));
        // a crash in the second minute blames the mods a hunt left on; one much later, as Dota
        // closes, clears them
        for i in 0..4 {
            o.core().library.add(&json!({ "name": format!("Mod {i}"), "files": [] }), None).unwrap();
        }
        #[cfg(windows)]
        for (ran, blamed) in [(75_000, true), (600_000, false)] {
            let ids: Vec<Value> = o.core().library.list().iter().map(|m| m["id"].clone()).collect();
            assert_eq!(ids.len(), 4);
            o.invoke("game:bisectStart", &[]).unwrap().unwrap();
            let good = o.core().settings.get("lastGoodGameAt").cloned();
            launched(&o);
            turn(&o, true);
            NOW.fetch_add(ran, Ordering::SeqCst);
            dump(&format!("dota2_{ran}_accessviolation.mdmp"));
            turn(&o, false);
            assert_eq!(o.core().settings.get("lastGoodGameAt").cloned() == good, blamed);
            let pool = o.core().settings.get("bisect").unwrap()["pool"].clone();
            assert_eq!(pool, if blamed { json!(ids[..2]) } else { json!(ids[2..]) }, "after {ran} ms");
            // the step's own thread is done with the library before the next hunt
            let step = || o.invoke("game:bisectState", &[]).unwrap().unwrap();
            for _ in 0..500 {
                if take().iter().any(|(ch, _)| ch == "game:bisect") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(step()["state"]["step"], json!(2));
            o.invoke("game:bisectRestore", &[]).unwrap().unwrap();
        }
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    /// Reports KHCEVX, THJEGE and F9DPC4: the app was started beside an open Dota, or stayed in the
    /// tray over a few games, and the English voice Dota wrote on exit kept every mod out.
    #[test]
    fn an_english_voice_is_put_right_when_dota_closes_and_before_play() {
        let ud = std::env::temp_dir().join(format!("mm-owner-voice-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        let boot = game.join("dota").join("cfg").join("boot.vcfg");
        std::fs::create_dir_all(boot.parent().unwrap()).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        let english = "\"boot\"\n{\n\t\"UILanguage\"\t\t\"russian\"\n\t\"AudioLanguage\"\t\t\"english\"\n}\n";
        let voice = || crate::gamelang::boot_languages(Some(&game)).unwrap().1.unwrap();
        std::fs::write(&boot, english).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
        let runs = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let asked = runs.clone();
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(move || asked.load(Ordering::SeqCst)),
                now,
            },
            Arc::new(Told::default()),
        );
        turn(&o, true);
        assert_eq!(voice(), "english", "nothing is written under an open game");
        runs.store(false, Ordering::SeqCst);
        turn(&o, false);
        assert_eq!(voice(), "russian", "put right once Dota has closed");
        // a game the watcher did not see end
        std::fs::write(&boot, english).unwrap();
        crate::owner_app::launch(&o);
        assert_eq!(voice(), "russian", "put right before Play");
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn a_patch_landing_while_the_app_is_open_is_repaired_and_a_new_folder_is_watched() {
        let ud = std::env::temp_dir().join(format!("mm-owner-patch-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        std::fs::write(
            game.join("dota").join("steam.inf"),
            "ClientVersion=100
",
        )
        .unwrap();
        let settings = json!({ "dotaGamePath": game.to_string_lossy(), "gameStamp": "100:?" });
        std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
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
                dota_running: Box::new(|| false),
                now,
            },
            told.clone(),
        );
        start_patch(&o);
        let w = o.patch_watcher.get().unwrap().clone();
        assert_eq!(w.current().as_deref(), Some("100:?"));
        o.take_log();
        w.check();
        assert!(!o.take_log().iter().any(|l| l.contains("game changed")), "the same build is no patch");
        std::fs::write(
            game.join("dota").join("steam.inf"),
            "ClientVersion=101
",
        )
        .unwrap();
        w.check();
        let log = o.take_log();
        assert!(log.iter().any(|l| l.contains("game changed: 100:? -> 101:?")), "{log:?}");
        assert_eq!(w.current().as_deref(), Some("101:?"));
        // another folder picked: the watcher takes its build as the current one
        let other = ud.join("other");
        std::fs::create_dir_all(other.join("dota")).unwrap();
        std::fs::write(
            other.join("dota").join("steam.inf"),
            "ClientVersion=7
",
        )
        .unwrap();
        o.core().settings.set("dotaGamePath", json!(other.to_string_lossy())).unwrap();
        o.rearm_patch_watch();
        assert_eq!(w.current().as_deref(), Some("7:?"));
        w.stop();
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    /// Dota updated while the app was closed and the item table is owed a build: the start builds
    /// it behind the window. The answer that asked for it used to be dropped, and the table stayed
    /// a patch behind until the user changed something.
    #[test]
    fn a_table_owed_a_build_at_start_is_built_in_the_background() {
        let ud = std::env::temp_dir().join(format!("mm-owner-owed-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        let dota = game.join("dota");
        std::fs::create_dir_all(&dota).unwrap();
        let gameinfo = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\tdota\n\t\t\tMod\t\tdota\n\t\t}\n\t}\n}\n";
        std::fs::write(dota.join("gameinfo.gi"), gameinfo).unwrap();
        std::fs::write(
            dota.join("gameinfo_branchspecific.gi"),
            "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t570\r\n\t}\r\n}\r\n",
        )
        .unwrap();
        let table: crate::vpk::Bytes = b"\"items_game\"\n{\n}\n".to_vec().into();
        let pak = crate::vpk::build(&[crate::vpk::entry_at(crate::schema::SCHEMA_REL, table)]);
        std::fs::write(dota.join("pak01_dir.vpk"), pak).unwrap();
        let settings = json!({
            "dotaGamePath": game.to_string_lossy(), "schemaPatch": true, "schemaPending": true,
            "gameStamp": crate::patch_watch::game_stamp(Some(&game)),
        });
        std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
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
                now,
            },
            Arc::new(Told::default()),
        );
        o.settled();
        let pending = || o.core().settings.get("schemaPending").cloned();
        assert_eq!(pending(), Some(json!(false)), "{:?}", o.take_log());
        // Dota held the files during a build (report 4YRTN2): it is made once it lets go of them
        turn(&o, true);
        o.core().settings.set("schemaPending", json!(true)).unwrap();
        turn(&o, true);
        o.settled();
        assert_eq!(pending(), Some(json!(true)), "not while Dota is open");
        turn(&o, false);
        o.settled();
        assert_eq!(pending(), Some(json!(false)), "{:?}", o.take_log());
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    /// Reports 4GXRPZ, 5W6DV2, RSPYXN and 3YCDZJ: "Failed to initialize event schema". Play asked for a
    /// build and did not wait for it, and a build at the app's start wrote over the table of a Dota
    /// that was loading.
    #[test]
    fn dota_never_loads_a_table_that_is_being_replaced() {
        use std::sync::atomic::AtomicBool;
        static OPEN: AtomicBool = AtomicBool::new(false);
        static CLOCK: AtomicU64 = AtomicU64::new(1_800_000_000_000);
        /// Steam: what the table's state was when Dota was asked for.
        #[derive(Default)]
        struct Steam(Mutex<Option<std::sync::Weak<Owner>>>, Mutex<Vec<Value>>);
        impl Shell for Steam {
            fn event(&self, _: &str, _: Vec<Value>) {}
            fn request(&self, method: &str, _: Vec<Value>) -> Result<Value, String> {
                if method == "shell.openExternal" {
                    let o = self.0.lock().unwrap().as_ref().and_then(|w| w.upgrade()).unwrap();
                    self.1.lock().unwrap().push(o.core().settings.get("schemaPending").cloned().unwrap_or(Value::Null));
                }
                Ok(Value::Null)
            }
        }
        let ud = std::env::temp_dir().join(format!("mm-owner-loading-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        let dota = game.join("dota");
        std::fs::create_dir_all(&dota).unwrap();
        let gameinfo = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\tdota\n\t\t\tMod\t\tdota\n\t\t}\n\t}\n}\n";
        std::fs::write(dota.join("gameinfo.gi"), gameinfo).unwrap();
        let branch = "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t570\r\n\t}\r\n}\r\n";
        std::fs::write(dota.join("gameinfo_branchspecific.gi"), branch).unwrap();
        let table: crate::vpk::Bytes = b"\"items_game\"\n{\n}\n".to_vec().into();
        let pak = crate::vpk::build(&[crate::vpk::entry_at(crate::schema::SCHEMA_REL, table)]);
        std::fs::write(dota.join("pak01_dir.vpk"), pak).unwrap();
        let settings = json!({
            "dotaGamePath": game.to_string_lossy(), "schemaPatch": true,
            "gameStamp": crate::patch_watch::game_stamp(Some(&game)),
        });
        std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
        let steam = Arc::new(Steam::default());
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| OPEN.load(Ordering::SeqCst)),
                now: || CLOCK.load(Ordering::SeqCst) as f64,
            },
            steam.clone(),
        );
        *steam.0.lock().unwrap() = Some(Arc::downgrade(&o));
        o.settled();
        let pending = || o.core().settings.get("schemaPending").cloned();
        let owe = || o.core().settings.set("schemaPending", json!(true)).unwrap();

        // Play repairs what is owed, and Steam is asked only once it is written
        owe();
        crate::owner_app::launch(&o);
        assert_eq!(*steam.1.lock().unwrap(), [json!(false)], "{:?}", o.take_log());

        // on its way, and then loading: a build leaves the table alone
        for open in [false, true] {
            OPEN.store(open, Ordering::SeqCst);
            turn(&o, open);
            assert_eq!(o.refresh_schema_in_background().recv().unwrap()["putOff"], json!(true), "open: {open}");
            o.settled();
            assert_eq!(pending(), Some(json!(true)));
        }
        // still loading, then done with its files
        CLOCK.fetch_add(crate::game_watch::LOADING_MS as u64 - 1000, Ordering::SeqCst);
        turn(&o, true);
        o.settled();
        assert_eq!(pending(), Some(json!(true)));
        CLOCK.fetch_add(1000, Ordering::SeqCst);
        turn(&o, true);
        o.settled();
        assert_eq!(pending(), Some(json!(false)), "{:?}", o.take_log());

        // a Dota that closes while it loads is not waited for
        OPEN.store(false, Ordering::SeqCst);
        turn(&o, false);
        OPEN.store(true, Ordering::SeqCst);
        turn(&o, true);
        drop(o.refresh_schema_in_background().recv());
        OPEN.store(false, Ordering::SeqCst);
        turn(&o, false);
        o.settled();
        assert_eq!(pending(), Some(json!(false)), "{:?}", o.take_log());
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    /// 7.42 (2026-11-18): a catalog HUD that put back the old layout stopped Dota at start with
    /// "Unable to load layout file hud/hud_reborn.xml", and people had to find the mod by hand. Now
    /// a patch that changes a layout a mod replaces switches that mod off and says so, while a mod
    /// whose pictures the patch changed stays on with its mark.
    #[test]
    fn a_patch_that_changes_a_layout_a_mod_replaces_switches_the_mod_off() {
        let ud = std::env::temp_dir().join(format!("mm-owner-hudoff-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        let dota = game.join("dota");
        std::fs::create_dir_all(&dota).unwrap();
        let gameinfo = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\tdota\n\t\t\tMod\t\tdota\n\t\t}\n\t}\n}\n";
        std::fs::write(dota.join("gameinfo.gi"), gameinfo).unwrap();
        std::fs::write(
            dota.join("gameinfo_branchspecific.gi"),
            "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t570\r\n\t}\r\n}\r\n",
        )
        .unwrap();
        const LAYOUT: &str = "panorama/layout/hud/hud_reborn.vxml_c";
        const PICTURE: &str = "panorama/images/hud/reborn/minimap_bg_psd.vtex_c";
        let pak = |layout: &[u8]| {
            let table: crate::vpk::Bytes = b"\"items_game\"\n{\n}\n".to_vec().into();
            crate::vpk::build(&[
                crate::vpk::entry_at(crate::schema::SCHEMA_REL, table),
                crate::vpk::entry_at(LAYOUT, layout.to_vec().into()),
                crate::vpk::entry_at(PICTURE, layout.to_vec().into()),
            ])
        };
        std::fs::write(dota.join("pak01_dir.vpk"), pak(b"before")).unwrap();
        let settings =
            json!({ "dotaGamePath": game.to_string_lossy(), "gameStamp": crate::patch_watch::game_stamp(Some(&game)) });
        std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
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
                dota_running: Box::new(|| false),
                now,
            },
            told.clone(),
        );
        // two catalog mods: a HUD over the layout, and a minimap picture
        let (hud, picture) = {
            let mut c = o.core();
            let folder = c.installer.lang_folder().unwrap();
            std::fs::create_dir_all(&folder).unwrap();
            let mut ids = Vec::new();
            for (pak_name, name, path) in
                [("pak61_dir.vpk", "Old HUD", LAYOUT), ("pak62_dir.vpk", "Old minimap", PICTURE)]
            {
                std::fs::write(
                    folder.join(pak_name),
                    crate::vpk::build(&[crate::vpk::entry_at(path, b"old".to_vec().into())]),
                )
                .unwrap();
                let rec = json!({ "name": name, "files": [{ "root": "lang", "relPath": pak_name }] });
                ids.push(crate::js::string(&c.library.add(&rec, None).unwrap()["id"]));
            }
            // and a map of one's own, which lives beside pak01 as the game's does
            std::fs::create_dir_all(folder.join("maps")).unwrap();
            std::fs::write(folder.join("maps").join("dota.vpk"), b"my map").unwrap();
            let rec = json!({ "name": "My map", "files": [{ "root": "lang", "relPath": "maps/dota.vpk" }] });
            let made = c.library.add(&rec, None).unwrap();
            c.library.update(&made["id"], &json!({ "generated": { "map": ["ground:emerald"] } }), None).unwrap();
            (ids[0].clone(), ids[1].clone())
        };
        std::fs::create_dir_all(dota.join("maps")).unwrap();
        std::fs::write(dota.join("maps").join("dota.vpk"), b"the map before").unwrap();
        // the first look takes note of the game as it is
        crate::owner_game::repair_after_patch(&o, json!("manual"));
        o.take_log();
        told.0.lock().unwrap().clear();
        // the update changes both files, and the map
        std::fs::write(dota.join("pak01_dir.vpk"), pak(b"after the patch")).unwrap();
        std::fs::write(dota.join("maps").join("dota.vpk"), b"the map after the patch").unwrap();
        crate::owner_game::repair_after_patch(&o, json!("manual"));
        let log = o.take_log();
        let sent: Vec<Value> =
            told.0.lock().unwrap().iter().filter(|(ch, _)| ch == "patch-repair").map(|(_, v)| v.clone()).collect();
        assert_eq!(sent.len(), 1, "{sent:?} {log:?}");
        assert_eq!(sent[0]["touched"]["off"], json!(["Old HUD"]), "{sent:?} {log:?}");
        assert!(log.iter().any(|l| l.contains("the game's map changed") && l.contains("built again on it")), "{log:?}");
        {
            let c = o.core();
            let on = |id: &str| {
                c.library.list().iter().find(|r| crate::js::string(&r["id"]) == id).map(|r| r["enabled"].clone())
            };
            assert_eq!(on(&hud), Some(json!(false)), "the HUD is off");
            assert_ne!(on(&picture), Some(json!(false)), "the picture stays on");
            let folder = c.installer.lang_folder().unwrap();
            assert!(!folder.join("pak61_dir.vpk").is_file(), "the HUD's pak left the game's folder");
            assert!(folder.join("pak62_dir.vpk").is_file(), "the picture's pak is still there");
        }
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }

    /// A Dota update that reaches a mod the app built out of the game's files: the mod is built
    /// again rather than reported, and keeps no mark. Without the rebuild handed to the repair it
    /// stayed marked and named in the banner, and nothing built it again.
    #[test]
    fn a_patch_reaching_a_mod_the_app_built_builds_it_again_and_leaves_no_mark() {
        let ud = std::env::temp_dir().join(format!("mm-owner-rebuilt-{}", uuid::Uuid::new_v4().simple()));
        let game = ud.join("game");
        let dota = game.join("dota");
        std::fs::create_dir_all(&dota).unwrap();
        let gameinfo = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\tdota\n\t\t\tMod\t\tdota\n\t\t}\n\t}\n}\n";
        std::fs::write(dota.join("gameinfo.gi"), gameinfo).unwrap();
        std::fs::write(
            dota.join("gameinfo_branchspecific.gi"),
            "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t570\r\n\t}\r\n}\r\n",
        )
        .unwrap();
        const LAYOUT: &str = "panorama/layout/hud/hud.vxml_c";
        let pak = |layout: &[u8]| {
            let table: crate::vpk::Bytes = b"\"items_game\"\n{\n}\n".to_vec().into();
            crate::vpk::build(&[
                crate::vpk::entry_at(crate::schema::SCHEMA_REL, table),
                crate::vpk::entry_at(LAYOUT, layout.to_vec().into()),
            ])
        };
        std::fs::write(dota.join("pak01_dir.vpk"), pak(b"before")).unwrap();
        let settings =
            json!({ "dotaGamePath": game.to_string_lossy(), "gameStamp": crate::patch_watch::game_stamp(Some(&game)) });
        std::fs::write(ud.join("settings.json"), settings.to_string()).unwrap();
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
                dota_running: Box::new(|| false),
                now,
            },
            told.clone(),
        );
        // the HUD layout the app built: its own pak in the language folder, over the game's layout
        let id = {
            let mut c = o.core();
            let folder = c.installer.lang_folder().unwrap();
            std::fs::create_dir_all(&folder).unwrap();
            let mine = crate::vpk::build(&[crate::vpk::entry_at(LAYOUT, b"ours".to_vec().into())]);
            std::fs::write(folder.join("pak60_dir.vpk"), mine).unwrap();
            let rec = json!({ "name": "HUD layout", "files": [{ "root": "lang", "relPath": "pak60_dir.vpk" }] });
            let made = c.library.add(&rec, None).unwrap();
            c.library.update(&made["id"], &json!({ "generated": { "hud": 1.2 } }), None).unwrap();
            crate::js::string(&made["id"])
        };
        // the first look takes note of the game as it is
        crate::owner_game::repair_after_patch(&o, json!("manual"));
        o.take_log();
        told.0.lock().unwrap().clear();
        // the update: the layout the mod replaces is a different file now
        std::fs::write(dota.join("pak01_dir.vpk"), pak(b"after the patch")).unwrap();
        crate::owner_game::repair_after_patch(&o, json!("manual"));
        let mut log = o.take_log();
        assert!(log.iter().any(|l| l.contains("reached 1 mod(s): HUD layout")), "{log:?}");
        let sent: Vec<Value> =
            told.0.lock().unwrap().iter().filter(|(ch, _)| ch == "patch-repair").map(|(_, v)| v.clone()).collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].get("touched").is_none(), "a mod built again is not in the banner: {sent:?}");
        let marks = {
            let c = o.core();
            let mods = crate::update_impact::impact_mods(c.library.list(), &|r| {
                c.installer.lang_file_on_disk(r).unwrap_or_default()
            });
            c.impact().marked(&mods)
        };
        assert!(!marks.contains_key(&id), "{marks:?}");
        // the build itself runs behind the repair
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !log.iter().any(|l| l.starts_with("hud layout:")) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
            log.extend(o.take_log());
        }
        assert!(log.iter().any(|l| l.starts_with("hud layout:")), "the layout was built again: {log:?}");
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }
}
