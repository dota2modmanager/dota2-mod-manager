//! Mods that take turns: several looks for one hero, several songs, several backgrounds. One of a
//! group is on at a time, and each time Dota closes another one goes on, so the next game starts
//! with it. Asked for in Discord on 2026-12-28.
//!
//! The groups are lists of record ids in the settings (`modTurns`). A mod is in one group at most.
//! Switching goes through `mods:setEnabledMany`'s batch, as a press in My mods does.

use serde_json::{json, Value};

use super::{arg, Core, Owner, R};
use crate::owner_library::set_enabled_many;

pub const CHANNELS: &[&str] = &["turns:set", "turns:drop"];
const KEY: &str = "modTurns";

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        let ids = texts(&arg(args, 0));
        Ok(match channel {
            "turns:set" => set(o, ids),
            _ => answer(edit(&mut o.core(), |groups| leave(groups, &ids))),
        })
    })
}

fn texts(list: &Value) -> Vec<String> {
    list.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn answer(r: Result<(), String>) -> Value {
    r.map_or_else(|e| json!({ "error": e }), |()| json!({ "ok": true }))
}

/// The groups as kept, without the mods removed since and the groups left with one.
fn groups(c: &Core) -> Vec<Vec<String>> {
    let kept = c.settings.get(KEY).cloned().unwrap_or_default();
    kept.as_array()
        .into_iter()
        .flatten()
        .map(|g| texts(g).into_iter().filter(|id| c.library.find(&json!(id)).is_some()).collect::<Vec<_>>())
        .filter(|g| g.len() >= 2)
        .collect()
}

/// The list My mods shows, with the others each mod takes turns with (`turns`).
pub(crate) fn tell_list(c: &Core, list: &mut Value) {
    let groups = groups(c);
    for rec in list["installed"].as_array_mut().into_iter().flatten() {
        let Some(id) = rec["id"].as_str().map(String::from) else { continue };
        if let Some(g) = groups.iter().find(|g| g.contains(&id)) {
            rec["turns"] = g.iter().filter(|x| **x != id).cloned().collect();
        }
    }
}

fn leave(groups: &mut [Vec<String>], ids: &[String]) {
    for g in groups.iter_mut() {
        g.retain(|x| !ids.contains(x));
    }
}

fn edit(c: &mut Core, change: impl FnOnce(&mut Vec<Vec<String>>)) -> Result<(), String> {
    let mut now = groups(c);
    change(&mut now);
    now.retain(|g| g.len() >= 2);
    c.settings.set(KEY, json!(now)).map_err(|e| e.to_string())
}

/// These mods take turns from now on. One of them stays on at once where the game lets the app
/// write; with Dota open that waits for it to close, like every turn.
fn set(o: &Owner, mut ids: Vec<String>) -> Value {
    let mut seen = std::collections::HashSet::new();
    ids.retain(|x| seen.insert(x.clone()));
    let on = {
        let mut c = o.core();
        let first_on = ids.iter().find(|id| is_on(&c, id)).cloned();
        let kept = ids.clone();
        if let Err(e) = edit(&mut c, |groups| {
            leave(groups, &kept);
            groups.push(kept.clone());
        }) {
            return json!({ "error": e });
        }
        first_on
    };
    if let Some(on) = on.filter(|_| o.blocked("toggle").is_none()) {
        if let Err(e) = leave_on(o, &ids, &on) {
            return json!({ "error": e });
        }
    }
    json!({ "ok": true })
}

fn is_on(c: &Core, id: &str) -> bool {
    c.library.find(&json!(id)).is_some_and(|r| r.get("enabled") != Some(&Value::Bool(false)))
}

/// `next` on and the rest of the group off. It goes on first: when that fails, the one that was on
/// stays.
fn leave_on(o: &Owner, group: &[String], next: &str) -> Result<(), String> {
    let run = |ids: Vec<&str>, on: bool| {
        let r = set_enabled_many(o, &json!(ids), on);
        let failed = r["errors"].as_array().and_then(|e| e.first()).or(r.get("error"));
        failed.and_then(Value::as_str).map_or(Ok(()), |e| Err(e.to_string()))
    };
    run(vec![next], true)?;
    run(group.iter().map(String::as_str).filter(|x| *x != next).collect(), false)
}

/// Dota was seen closed after a game: every group gets another of its mods. A group the player
/// switched off whole is left off.
pub(super) fn closed(o: &Owner) {
    take_turns(o, &mut crate::shuffle_roll::random);
}

fn take_turns(o: &Owner, random: &mut dyn FnMut(usize) -> usize) {
    let turns: Vec<(Vec<String>, String)> = {
        let c = o.core();
        if c.installer.master_is_off().unwrap_or(false) {
            return;
        }
        groups(&c)
            .into_iter()
            .filter_map(|g| {
                let on = g.iter().find(|id| is_on(&c, id))?;
                let others: Vec<&String> = g.iter().filter(|x| *x != on).collect();
                let next = others[random(others.len())].clone();
                Some((g, next))
            })
            .collect()
    };
    if turns.is_empty() {
        return;
    }
    if let Some(why) = o.blocked("toggle") {
        o.diag(&format!("mods by turns: not changed: {}", why["error"]));
        return;
    }
    for (group, next) in &turns {
        if let Err(e) = leave_on(o, group, next) {
            o.diag(&format!("mods by turns: not changed: {e}"));
        }
    }
    o.diag(&format!("mods by turns: Dota closed, {} group(s) changed", turns.len()));
    super::owner_shuffle::tell_all(o);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::channel_args::check_args;
    use crate::owner::{Options, Shell};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    struct Quiet;
    impl Shell for Quiet {
        fn event(&self, _: &str, _: Vec<Value>) {}
        fn request(&self, _: &str, _: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    struct Stand {
        o: Arc<Owner>,
        open: Arc<AtomicBool>,
        root: std::path::PathBuf,
        ids: Vec<String>,
    }

    impl Drop for Stand {
        fn drop(&mut self) {
            self.o.settled();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// An owner with no game folder and `n` mods, all on.
    fn stand(n: usize) -> Stand {
        let root = std::env::temp_dir().join(format!("mm-owner-turns-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        let open = Arc::new(AtomicBool::new(false));
        let runs = open.clone();
        let options = Options {
            user_data: root.clone(),
            app_version: "9.9.9".into(),
            app_root: root.clone(),
            downloads: root.clone(),
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(move || runs.load(Ordering::SeqCst)),
            now: crate::net_fetch::now_ms,
        };
        let o = Owner::start(options, Arc::new(Quiet));
        let ids = (1..=n)
            .map(|i| {
                let rec = json!({ "name": format!("Mod {i}"), "files": [] });
                crate::js::string(&o.core().library.add(&rec, None).unwrap()["id"])
            })
            .collect();
        Stand { o, open, root, ids }
    }

    impl Stand {
        fn call(&self, channel: &str, ids: &[String]) {
            let args = [json!(ids)];
            assert_eq!(check_args(channel, &args), None);
            assert_eq!(self.o.invoke(channel, &args).unwrap().unwrap(), json!({ "ok": true }));
        }
        /// Which are on, by their place.
        fn on(&self) -> Vec<usize> {
            let c = self.o.core();
            (0..self.ids.len()).filter(|i| is_on(&c, &self.ids[*i])).collect()
        }
    }

    #[test]
    fn one_of_a_group_is_on_and_each_close_puts_another_on() {
        let s = stand(4);
        s.call("turns:set", &s.ids[..3]);
        assert_eq!(s.on(), [0, 3], "the first stays, the mod outside the group is left alone");
        take_turns(&s.o, &mut |_| 1);
        assert_eq!(s.on(), [2, 3]);
        take_turns(&s.o, &mut |_| 0);
        assert_eq!(s.on(), [0, 3]);
    }

    #[test]
    fn with_dota_open_the_group_is_kept_and_waits_for_the_close() {
        let s = stand(2);
        s.open.store(true, Ordering::SeqCst);
        s.call("turns:set", &s.ids);
        assert_eq!(s.on(), [0, 1]);
        s.open.store(false, Ordering::SeqCst);
        take_turns(&s.o, &mut |_| 0);
        assert_eq!(s.on(), [1]);
    }

    #[test]
    fn a_group_switched_off_whole_stays_off_and_one_mod_alone_is_no_group() {
        let s = stand(3);
        s.call("turns:set", &s.ids[..2]);
        set_enabled_many(&s.o, &json!(s.ids), false);
        take_turns(&s.o, &mut |_| 0);
        assert!(s.on().is_empty());

        // the second moves to a group of its own, which leaves the first alone
        s.call("turns:set", &s.ids[1..]);
        assert_eq!(groups(&s.o.core()), [s.ids[1..].to_vec()]);
        s.call("turns:drop", &s.ids[2..]);
        assert!(groups(&s.o.core()).is_empty());
    }
}
