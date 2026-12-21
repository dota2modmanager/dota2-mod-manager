//! The hunt for the mod that closes Dota right after Play (game/game_watch.rs `Bisect`): a quick
//! exit with no new mods to point at offers to halve the mods that are on, and every run after
//! that narrows the pool until one mod is left. The state lives in settings ("bisect"), so the
//! hunt survives a restart of the app; the switching goes through mods:setEnabledMany's batch,
//! so the item table is rebuilt once per step, not once per mod.

use serde_json::{json, Value};

use crate::game_watch::{Bisect, BisectStep};
use crate::i18n::t;
use crate::owner::{Owner, R};

pub const CHANNELS: &[&str] = &["game:bisectStart", "game:bisectRestore", "game:bisectState"];

const KEY: &str = "bisect";
/// the window draws the hunt's bar from this event (renderer/shell/updates.ts)
const EVENT: &str = "game:bisect";

pub fn handle(o: &Owner, channel: &str, _args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "game:bisectStart" => start(o),
            "game:bisectRestore" => restore(o),
            "game:bisectState" => json!({ "state": kept(o).map(|b| decorate(o, &b)) }),
            other => return Err(format!("no handler for {other}")),
        })
    })
}

/// The hunt kept in settings, when its shape still reads as one.
fn kept(o: &Owner) -> Option<Bisect> {
    let v = o.core().settings.get(KEY).cloned();
    v.as_ref().and_then(Bisect::from_json)
}

/// What the window shows: counts of the step, and the culprit with its name when one is found.
fn decorate(o: &Owner, b: &Bisect) -> Value {
    let found = {
        let c = o.core();
        b.found().and_then(|id| {
            c.library
                .find(&Value::String(id.to_string()))
                .map(|rec| json!({ "id": id, "name": rec.get("name").cloned().unwrap_or(Value::Null) }))
        })
    };
    json!({
        "step": b.step(),
        "on": b.on().len(),
        "pool": b.pool().len(),
        "total": b.original().len(),
        "found": found,
    })
}

fn save(o: &Owner, next: Option<&Bisect>) {
    let v = next.map_or(Value::Null, Bisect::to_json);
    let mut c = o.core();
    let _ = c.settings.set(KEY, v);
}

/// The mods on right now, in library order: what a new hunt is over.
fn enabled_ids(o: &Owner) -> Vec<String> {
    let c = o.core();
    c.library
        .list()
        .iter()
        .filter(|r| r.get("enabled") != Some(&Value::Bool(false)))
        .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// One step's switches, off first: the mods that go off leave the game before the ones that come
/// back take their pak slots. The menu-background pak follows the mods like after any bulk switch.
fn apply(o: &Owner, step: &BisectStep) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    for (list, on) in [(&step.off, false), (&step.on, true)] {
        if list.is_empty() {
            continue;
        }
        let r = crate::owner_library::set_enabled_many(o, &json!(list), on);
        if let Some(e) = r.get("error").map(crate::js::string).filter(|e| !e.is_empty()) {
            errors.push(e);
        }
        if let Some(es) = r.get("errors").and_then(Value::as_array) {
            errors.extend(es.iter().map(crate::js::string));
        }
    }
    crate::owner_game::fit_background(o);
    errors
}

/// The window's copy of the state: its bar draws itself from this event, null once the hunt is over.
fn emit(o: &Owner) {
    let state = kept(o).map(|b| decorate(o, &b)).unwrap_or(Value::Null);
    o.shell.event(EVENT, vec![state]);
}

/// "Switch off half of the mods and try again": the hunt begins over the mods that are on.
fn start(o: &Owner) -> Value {
    if kept(o).is_some() {
        return json!({ "error": t("Поиск виновника уже идёт", &[]) });
    }
    if let Some(stop) = o.blocked("toggle") {
        return stop;
    }
    let Some((b, step)) = Bisect::start(enabled_ids(o)) else {
        return json!({ "error": t("Включено меньше двух модов: делить пополам нечего", &[]) });
    };
    // the state is saved before the switching: if the app dies mid-step, the hunt is still there
    // after a restart, and its next verdict narrows the same pool
    save(o, Some(&b));
    o.diag(&format!("bisect: hunt over {} mods; step 1 leaves {} on", b.original().len(), b.on().len()));
    let errors = apply(o, &step);
    emit(o);
    json!({ "ok": true, "state": decorate(o, &b), "errors": errors })
}

/// "Turn back on what you had": the hunt over, the mods it started with back on. With a culprit
/// found there is nothing to switch - its last step already restored everything else - and the
/// culprit itself stays off until the user switches it back on in the library.
fn restore(o: &Owner) -> Value {
    let Some(b) = kept(o) else {
        return json!({ "ok": true, "state": Value::Null });
    };
    if b.found().is_none() {
        if let Some(stop) = o.blocked("toggle") {
            return stop;
        }
        o.diag("bisect: hunt stopped, the mods it started with go back on");
        let errors = apply(o, &b.restore());
        save(o, None);
        emit(o);
        return json!({ "ok": true, "state": Value::Null, "errors": errors });
    }
    save(o, None);
    emit(o);
    json!({ "ok": true, "state": Value::Null })
}

/// The watch's verdict for a hunt in flight (owner_watch.rs): a quick exit or a session of a
/// minute or more. Runs the step off the watch's thread - switching mods can rebuild the item
/// table, and the watch's next system ask must not wait for that.
pub fn outcome(o: &Owner, crashed: bool) {
    let Some(b) = kept(o) else { return };
    if b.found().is_some() {
        // the hunt is over; only the user's buttons clear it
        return;
    }
    let (next, step) = b.outcome(crashed);
    // the state goes first: if the switching dies halfway, the next verdict continues from here
    save(o, next.as_ref());
    let Some(me) = o.me() else { return };
    let _ = super::core_watch::spawn_named("bisect-step", move || {
        let errors = apply(&me, &step);
        me.diag(&format!(
            "bisect: Dota {} the step's run; {} switched off, {} back on{}",
            if crashed { "closed early in" } else { "ran a minute or more after" },
            step.off.len(),
            step.on.len(),
            if errors.is_empty() { String::new() } else { format!(", {} error(s)", errors.len()) },
        ));
        emit(&me);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Told {
        events: Mutex<Vec<(String, Value)>>,
    }
    impl Shell for Told {
        fn event(&self, channel: &str, args: Vec<Value>) {
            self.events.lock().unwrap().push((channel.to_string(), args.into_iter().next().unwrap_or(Value::Null)));
        }
        fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    struct Fixture {
        o: Arc<Owner>,
        told: Arc<Told>,
        root: std::path::PathBuf,
        ids: Vec<String>,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.o.settled();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// An owner with no game folder and `n` mods in the library, all on, in order.
    fn fixture(n: usize) -> Fixture {
        let root = std::env::temp_dir().join(format!("mm-owner-bisect-{}", uuid::Uuid::new_v4().simple()));
        let ud = root.join("ud");
        std::fs::create_dir_all(&ud).unwrap();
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
                now: crate::net_fetch::now_ms,
            },
            told.clone(),
        );
        let ids = {
            let mut c = o.core();
            (1..=n)
                .map(|i| {
                    crate::js::string(
                        &c.library.add(&json!({ "name": format!("Mod {i}"), "files": [] }), None).unwrap()["id"],
                    )
                })
                .collect()
        };
        Fixture { o, told, root, ids }
    }

    fn enabled(f: &Fixture) -> Vec<bool> {
        let c = f.o.core();
        f.ids
            .iter()
            .map(|id| {
                c.library
                    .find(&Value::String(id.clone()))
                    .is_some_and(|r| r.get("enabled") != Some(&Value::Bool(false)))
            })
            .collect()
    }

    /// The nth (1-based) "game:bisect" event, waiting for the step's thread to have sent it.
    fn event(f: &Fixture, nth: usize) -> Value {
        for _ in 0..500 {
            let evs = f.told.events.lock().unwrap();
            let hit: Vec<Value> = evs.iter().filter(|(ch, _)| ch == EVENT).map(|(_, v)| v.clone()).collect();
            if hit.len() >= nth {
                return hit[nth - 1].clone();
            }
            drop(evs);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("no {nth} bisect event(s) came");
    }

    #[test]
    fn the_hunt_halves_the_mods_and_each_verdict_narrows_them() {
        let f = fixture(5);
        let r = f.o.invoke("game:bisectStart", &[]).unwrap().unwrap();
        let st = &r["state"];
        assert_eq!(st["step"], json!(1));
        assert_eq!(st["on"], json!(3));
        assert_eq!(st["pool"], json!(5));
        assert_eq!(st["total"], json!(5));
        assert!(st["found"].is_null());
        assert_eq!(enabled(&f), vec![true, true, true, false, false], "the second half is off");

        // Dota closed early again: the culprit is in the half that stayed on
        outcome(&f.o, true);
        let st = event(&f, 2);
        assert_eq!(st["step"], json!(2));
        assert_eq!(st["on"], json!(2));
        assert_eq!(st["pool"], json!(3));
        assert_eq!(enabled(&f), vec![true, true, false, false, false]);

        // a run of a minute or more: the tried half is clear and one mod is left to blame
        outcome(&f.o, false);
        let st = event(&f, 3);
        assert_eq!(st["found"]["id"], json!(f.ids[2]));
        assert_eq!(st["found"]["name"], json!("Mod 3"));
        assert_eq!(enabled(&f), vec![true, true, false, true, true], "the culprit is off, the rest are back on");

        // with a culprit found, "restore" only clears the state: the culprit stays off
        let r = f.o.invoke("game:bisectRestore", &[]).unwrap().unwrap();
        assert!(r["state"].is_null());
        assert_eq!(enabled(&f), vec![true, true, false, true, true]);
        assert_eq!(f.o.core().settings.get("bisect"), Some(&Value::Null));
    }

    #[test]
    fn restore_mid_hunt_turns_everything_back_on() {
        let f = fixture(4);
        assert!(f.o.invoke("game:bisectState", &[]).unwrap().unwrap()["state"].is_null());
        f.o.invoke("game:bisectStart", &[]).unwrap().unwrap();
        assert_eq!(enabled(&f), vec![true, true, false, false]);
        let r = f.o.invoke("game:bisectRestore", &[]).unwrap().unwrap();
        assert!(r["state"].is_null());
        assert_eq!(enabled(&f), vec![true, true, true, true]);
        assert_eq!(f.o.invoke("game:bisectState", &[]).unwrap().unwrap()["state"], Value::Null);
    }

    #[test]
    fn a_hunt_needs_two_mods_and_does_not_start_twice() {
        let f = fixture(1);
        let r = f.o.invoke("game:bisectStart", &[]).unwrap().unwrap();
        assert!(crate::js::truthy(&r["error"]), "one mod is nothing to split");
        assert_eq!(enabled(&f), vec![true], "and nothing was switched");

        let f = fixture(3);
        f.o.invoke("game:bisectStart", &[]).unwrap().unwrap();
        let r = f.o.invoke("game:bisectStart", &[]).unwrap().unwrap();
        assert!(crate::js::truthy(&r["error"]), "a second hunt does not start over the first");
        assert_eq!(f.o.invoke("game:bisectState", &[]).unwrap().unwrap()["state"]["total"], json!(3));
    }

    #[test]
    fn no_hunt_in_flight_means_a_verdict_does_nothing() {
        let f = fixture(3);
        outcome(&f.o, true);
        outcome(&f.o, false);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(enabled(&f), vec![true, true, true]);
        assert!(f.told.events.lock().unwrap().iter().all(|(ch, _)| ch != EVENT));
    }
}
