//! Valve's resource compiler as the app finds and runs it: found in the game
//! or picked in Settings, under Wine off Windows, and the copy of the Workshop Tools kept for when
//! Steam takes them away. The other studios compile through [`compile`].

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::i18n::t;
use crate::owner::{Core, Owner, R};
use crate::resource_compiler::ResourceCompiler;
use crate::wine::RunProcess;
use crate::workshop_tools::ToolsKeeper;

pub const CHANNELS: &[&str] = &[
    "compiler:state",
    "compiler:browse",
    "compiler:forget",
    "compiler:check",
    "compiler:keep",
    "compiler:removeKept",
    "compiler:prepare",
];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    let _ = args;
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel)))
}

/// The compiler as Settings has it now.
pub fn compiler(c: &Core) -> ResourceCompiler {
    let chosen = c.settings.get("resourceCompilerPath").filter(|v| crate::js::truthy(v)).map(crate::js::string);
    let mut rc = ResourceCompiler::new(&c.user_data, c.game(), chosen.map(PathBuf::from));
    rc.valve_first = c.settings.get("compilerValve").is_some_and(|v| v.as_bool() == Some(true));
    if rc.needs_wine {
        let var = |k: &str| std::env::var(k).ok();
        rc.wine = crate::wine::find_wine(
            &var("PATH").unwrap_or_default(),
            &var("HOME").unwrap_or_default(),
            var("XDG_DATA_HOME").as_deref(),
        );
    }
    rc
}

/// Linux keeps its tools, because Steam takes them away when the game goes back to the native build.
/// Windows has them in its game already; macOS has no Workshop Tools at all, so there is nothing to
/// keep and nothing to offer to pick.
pub fn keeper(c: &Core) -> Option<ToolsKeeper> {
    cfg!(target_os = "linux").then(|| ToolsKeeper::new(&c.user_data.join("workshop-tools"), c.game()))
}

fn state(o: &Owner) -> Value {
    let c = o.core();
    let k = keeper(&c);
    let mut lines = Vec::new();
    let s = compiler(&c).state(k.as_ref(), &mut |m| lines.push(m));
    drop(c);
    for l in lines {
        o.diag(&l);
    }
    s
}

/// The compiler's state for the support report, its paths without the home folder.
pub fn state_for_report(o: &Owner) -> Value {
    crate::owner_support::redact_compiler(state(o))
}

/// The tools copied, with the bar counting it; whether it copied.
fn keep_tools(o: &Owner, force: bool) -> Result<bool, String> {
    let Some(k) = keeper(&o.core()) else { return Ok(false) };
    let label = t("Копия Workshop Tools", &[]);
    let mut lines = Vec::new();
    let r = k.keep(
        force,
        &mut |done, total| o.progress(json!({ "type": "count", "label": label, "done": done, "total": total })),
        &mut |m| lines.push(m),
    );
    for l in lines {
        o.diag(&l);
    }
    match &r {
        Ok(true) => o.progress(json!({ "type": "done", "label": label })),
        Ok(false) => {}
        Err(e) => {
            o.diag(&format!("workshop tools: no copy kept: {e}"));
            o.progress(json!({ "type": "error", "label": label, "message": e }));
        }
    }
    r
}

fn answer(o: &Owner, channel: &str) -> Value {
    match channel {
        "compiler:state" => state(o),
        "compiler:browse" => {
            let res = o.shell.request(
                "dialog.open",
                vec![json!({
                    "title": t("Выбери resourcecompiler.exe в папке game/bin/win64 игры с Workshop Tools", &[]),
                    "properties": ["openFile"],
                    "filters": [{ "name": "resourcecompiler.exe", "extensions": ["exe"] }],
                })],
            );
            let res = match res {
                Ok(r) => r,
                Err(e) => return json!({ "error": e }),
            };
            let first = res.get("filePaths").and_then(Value::as_array).and_then(|a| a.first()).map(crate::js::string);
            let Some(exe) = first.filter(|f| !f.is_empty() && res.get("canceled") != Some(&Value::Bool(true))) else {
                return Value::Null;
            };
            if crate::resource_compiler::install_of(Some(std::path::Path::new(&exe))).is_none() {
                return json!({ "error": t("Это не resourcecompiler.exe из папки game/bin/win64 установленной Dota 2", &[]) });
            }
            if let Err(e) = o.core().settings.set("resourceCompilerPath", json!(exe)) {
                return json!({ "error": e.to_string() });
            }
            o.diag(&format!("compiler: picked {exe}"));
            json!({ "ok": true, "state": state(o) })
        }
        "compiler:forget" => {
            if let Err(e) = o.core().settings.set("resourceCompilerPath", Value::Null) {
                return json!({ "error": e.to_string() });
            }
            json!({ "ok": true, "state": state(o) })
        }
        "compiler:check" => compiler_check(o, &mut crate::run_process::run),
        "compiler:keep" => match keep_tools(o, true) {
            Ok(_) => json!({ "ok": true, "state": state(o) }),
            Err(e) => json!({ "error": e, "state": state(o) }),
        },
        "compiler:removeKept" => {
            if let Some(k) = keeper(&o.core()) {
                let _ = k.remove();
            }
            json!({ "ok": true, "state": state(o) })
        }
        "compiler:prepare" => {
            compiler_prepare(o, |rc, k, log| rc.prepare(k.as_ref(), &mut crate::run_process::run, log).map(|_| ()))
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

/// compiler:check, run so the window is not held behind the compiler: the check reads the compiler
/// and its keeper under the core, runs the empty-model compile with the core let go (the long part,
/// [`crate::owner_tools::compiled_turn`]), and re-reads the state Settings shows under the core again.
/// `run` is the process runner the compile uses; the channel passes the real one, a test a stand-in
/// that blocks to prove the core is free meanwhile. The kept-tools copy is made after the turn, off
/// the core (keep_tools takes it only to read the keeper), so it never deadlocks the finish phase.
pub(crate) fn compiler_check(o: &Owner, run: RunProcess) -> Value {
    let label = t("Проверка компилятора", &[]);
    let r = crate::owner_tools::compiled_turn(
        o,
        |c, _log| Ok((compiler(c), keeper(c))),
        |(rc, k), log| {
            let steps: Vec<&str> = if rc.needs_wine { vec!["wine", "compile"] } else { vec!["compile"] };
            o.progress(json!({ "type": "count", "label": label, "done": 0, "total": steps.len() }));
            let result = rc.check(
                k.as_ref(),
                run,
                &mut |step| {
                    let what = if step == "wine" { t("подготовка Wine", &[]) } else { t("сборка пустой модели", &[]) };
                    let done = steps.iter().position(|s| *s == step).map_or(-1, |i| i as i64);
                    o.progress(json!({ "type": "count", "label": format!("{label}: {what}"), "done": done, "total": steps.len() }));
                },
                log,
            );
            Ok(result)
        },
        |c, result, log| {
            let ok = result.get("ok") == Some(&Value::Bool(true));
            let message = result.get("message").filter(|m| crate::js::truthy(m)).cloned().unwrap_or(json!(""));
            o.progress(if ok {
                json!({ "type": "done", "label": label })
            } else {
                json!({ "type": "error", "label": label, "message": message })
            });
            let now = compiler(c).state(keeper(c).as_ref(), log);
            Ok(if ok {
                json!({ "ok": true, "state": now })
            } else {
                json!({ "error": result.get("message").cloned().unwrap_or(Value::Null), "state": now })
            })
        },
    );
    let answer = r.unwrap_or_else(|e| json!({ "error": e }));
    if answer.get("ok") == Some(&Value::Bool(true))
        && answer.get("state").and_then(|s| s.get("source")).and_then(Value::as_str) == Some("game")
    {
        let _ = keep_tools(o, false);
    }
    answer
}

/// compiler:prepare, run so the window is not held behind Wine's prefix setup: it reads the
/// compiler and its keeper under the core, runs [`ResourceCompiler::prepare`] with the core let
/// go under [`crate::owner_tools::compiled_turn`], and re-reads Settings' state under the core
/// again. `prep` is the off-lock step; the channel passes [`ResourceCompiler::prepare`], a test
/// blocks inside it to prove the core is free meanwhile.
pub(crate) fn compiler_prepare(
    o: &Owner,
    prep: impl FnOnce(ResourceCompiler, Option<ToolsKeeper>, &mut dyn FnMut(String)) -> Result<(), String>,
) -> Value {
    let r = crate::owner_tools::compiled_turn(
        o,
        |c, _log| Ok((compiler(c), keeper(c))),
        |(rc, k), log| Ok(prep(rc, k, log)),
        |c, result, log| {
            let now = compiler(c).state(keeper(c).as_ref(), log);
            Ok(match result {
                Ok(()) => json!({ "ok": true, "state": now }),
                Err(e) => {
                    log(format!("compiler: not ready: {e}"));
                    json!({ "error": e, "state": now })
                }
            })
        },
    );
    r.unwrap_or_else(|e| json!({ "error": e }))
}

// compiler:check runs its empty-model compile through `compiled_turn`: prepare under the core, the
// compile with it let go, the state re-read under it again. The channel hardcodes run_process::run,
// so the blocking stand-in runner is injected here at compiler_check, as owner_rebuild_tests injects
// it into rebuild_later. Elsewhere the compiler needs Wine, which a CI runner has not.
#[cfg(all(test, windows))]
mod compiler_compile_tests {
    use super::*;
    use crate::owner::{Options, Shell};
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

    /// An owner over a sandbox game with an empty pak01, a gameinfo.gi and a stand-in compiler.
    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("mm-compiler-{}", uuid::Uuid::new_v4().simple()));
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
        Fixture { o, root }
    }

    #[test]
    fn the_core_is_free_while_the_compiler_check_compiles() {
        let f = fixture();
        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // the check's compile runner: blocks until the test lets go, standing in for the empty model
        let mut run = move |_: &str, _: &[String], _: Option<&std::path::Path>, _: &[(String, String)], _: u64| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            Ok((0, String::new()))
        };

        let o = f.o.clone();
        let worker = std::thread::spawn(move || compiler_check(&o, &mut run));

        // wait until the compile is blocking
        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "the compiler check never reached the compile");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while the check compiles: the old channel held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "compiler:check held the core across the compile");
        // the one compile turn is held, so no install or rebuild compiles beside the check
        assert!(crate::owner_tools::COMPILE_TURN.try_lock().is_err(), "the compile turn was not held");

        tx.send(()).unwrap();
        let answer = worker.join().unwrap();
        // the stand-in compiler made no file, so the check fails, but it still answers with the state
        assert!(answer.get("state").is_some(), "the check answered without the compiler state");
        f.o.settled();
    }

    #[test]
    fn the_core_is_free_while_compiler_prepare_runs() {
        let f = fixture();
        let entered = Arc::new(AtomicBool::new(false));
        let seen = entered.clone();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // the prepare runner: blocks until the test lets go, standing in for wineboot --init
        let mut run = move |_: &str, _: &[String], _: Option<&std::path::Path>, _: &[(String, String)], _: u64| {
            seen.store(true, Ordering::SeqCst);
            let _ = rx.recv();
            Ok((0, String::new()))
        };

        let o = f.o.clone();
        let worker = std::thread::spawn(move || {
            compiler_prepare(&o, |mut rc, k, log| {
                // force the Wine prefix path so prepare calls `run` on Windows too
                rc.needs_wine = true;
                rc.wine = Some(PathBuf::from("wine"));
                rc.prepare(k.as_ref(), &mut run, log).map(|_| ())
            })
        });

        let until = Instant::now() + Duration::from_secs(10);
        while !entered.load(Ordering::SeqCst) {
            assert!(Instant::now() < until, "compiler:prepare never reached its runner");
            std::thread::sleep(Duration::from_millis(5));
        }

        // the core is free while prepare runs: the old channel held it here and this failed
        assert!(f.o.core.try_lock().is_ok(), "compiler:prepare held the core across prepare");
        // the one compile turn is held, so no compile runs beside prefix setup
        assert!(crate::owner_tools::COMPILE_TURN.try_lock().is_err(), "the compile turn was not held");

        tx.send(()).unwrap();
        let answer = worker.join().unwrap();
        assert!(answer.get("state").is_some(), "compiler:prepare answered without the compiler state");
        f.o.settled();
    }
}
