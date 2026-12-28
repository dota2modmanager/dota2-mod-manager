//! The item table's builds in the background: the newest asked for, how many have not answered, and
//! what a cancel or a failure has to go back to (looks/shuffle_undo.rs).
//!
//! Lock order: the core first, then `builds`. A build's own checks ask `builds` with the core held,
//! so nothing here takes the core while it holds `builds`.

use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::sync::MutexGuard;

use serde_json::{json, Value};

use super::{core_watch, Owner};
use crate::settings::Settings;
use crate::shuffle_state::{read_groups, Groups};

#[derive(Default)]
pub(super) struct Builds {
    pub(super) generation: u64,
    /// everything `settled` waits for: these builds, and the rebuild after a Dota update
    pub(super) pending: usize,
    /// the item table's builds alone
    table: usize,
    /// Cancel stopped every build up to this one
    cancelled: u64,
    /// the newest build whose answer is final, and that answer
    done: (u64, Value),
    /// the shuffle lists from before what the build under way is writing; None with no build
    before: Option<Groups>,
    /// the lists the player has changed since that build started: a cancel leaves those as they are
    theirs: HashSet<String>,
    /// `before` and `theirs` as a cancel found them, for it to put back
    stopped: Option<(Groups, HashSet<String>)>,
}

/// A build counted and not started yet.
#[must_use]
pub(super) struct Asked {
    pub(super) build: u64,
    /// none was running: the window greys what waits for a build
    first: bool,
}

fn has(out: &Value, key: &str) -> bool {
    out.get(key).is_some_and(crate::js::truthy)
}

impl Owner {
    pub(super) fn builds(&self) -> MutexGuard<'_, Builds> {
        self.builds.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a build of the item table is running or asked for.
    pub(super) fn building(&self) -> bool {
        self.builds().table > 0
    }

    /// The first build that will have what is changed now in it.
    pub(super) fn next_build(&self) -> u64 {
        self.builds().generation + 1
    }

    /// A build asked for, with the core held so that nothing changes the lists in between. `before`:
    /// the lists from before the change that asks for it.
    pub(super) fn ask_build(&self, before: Groups) -> Asked {
        let mut b = self.builds();
        let first = b.table == 0;
        if first {
            b.before = Some(before);
            b.theirs.clear();
            b.stopped = None;
        }
        b.table += 1;
        b.pending += 1;
        b.generation += 1;
        Asked { build: b.generation, first }
    }

    /// The player changed a group's list or its switch.
    pub(super) fn list_edited(&self, group: &str) {
        let mut b = self.builds();
        if b.table > 0 {
            b.theirs.insert(group.to_string());
        }
    }

    /// The game was written, with the core still held: a cancel from here on goes back to this.
    pub(super) fn written(&self, settings: &Settings) {
        let mut b = self.builds();
        b.before = (b.table > 1).then(|| read_groups(settings));
        b.theirs.clear();
        b.stopped = None;
    }

    /// What a cancel that put the looks back has to put the lists back to. Asked once, with the core
    /// held; None when the game was written before the cancel could stop it.
    pub(super) fn take_stopped(&self) -> Option<(Groups, HashSet<String>)> {
        self.builds().stopped.take()
    }

    /// Build the item table again on a worker thread: a build asked for
    /// while one runs stops that one before it writes, and the newest builds from the library as it
    /// is then. The receiver answers once this build is done or has given way to a newer one.
    pub fn refresh_schema_in_background(&self) -> Receiver<Value> {
        let asked = {
            // a look picked by hand is in the library by now and nobody has asked about its shuffle
            // yet, so the switches as kept are still the ones from before it
            let c = self.core();
            self.ask_build(read_groups(&c.settings))
        };
        self.run_build(asked)
    }

    /// Dota has closed: a build it held the files of is made now, not at the next start of the app.
    /// False when none is owed, one is on its way, or match mode is on, which builds what it is owed
    /// itself.
    pub fn build_owed(&self) -> bool {
        let owed = {
            let c = self.core();
            let on = |k: &str| c.settings.get(k).is_some_and(crate::js::truthy);
            on("schemaPending") && !on("matchMode")
        };
        let owed = owed && self.builds().table == 0;
        if owed {
            drop(self.refresh_schema_in_background());
        }
        owed
    }

    /// The build asked for and waited for: its answer, or that of the newer one it gave way to.
    pub(super) fn refresh_schema_and_wait(&self) -> Value {
        let asked = {
            let c = self.core();
            self.ask_build(read_groups(&c.settings))
        };
        self.run_and_wait(asked)
    }

    pub(super) fn run_and_wait(&self, asked: Asked) -> Value {
        let build = asked.build;
        drop(self.run_build(asked));
        let mut b = self.builds();
        while b.done.0 < build {
            b = self.builds_done.wait(b).unwrap_or_else(|e| e.into_inner());
        }
        b.done.1.clone()
    }

    pub(super) fn run_build(&self, asked: Asked) -> Receiver<Value> {
        let Asked { build, first } = asked;
        let (tx, rx) = std::sync::mpsc::channel();
        let Some(me) = self.me.upgrade() else { return rx };
        if first {
            super::owner_shuffle::tell_refusal(self);
        }
        // a thread the OS refused would leave the build counter up and every waiter on it stuck;
        // the sender went with it, so this call's receiver reads the failure as a disconnect
        if let Err(e) = core_watch::spawn_named("schema-build", move || {
            let turn = me.build_turn.lock().unwrap_or_else(|e| e.into_inner());
            let newest = |o: &Owner| o.builds().generation;
            let out = if newest(&me) != build {
                json!({ "ok": true, "superseded": true })
            } else {
                let began = std::time::Instant::now();
                let out = me.refresh_schema(&|| newest(&me) != build);
                // "an item takes twenty seconds" can only be looked into with this in the report
                me.diag(&format!("item build: {} ms", began.elapsed().as_millis()));
                if let Some(e) = out["error"].as_str() {
                    me.diag(&format!("item build failed: {e}"));
                }
                out
            };
            let out = me.answered(build, out);
            drop(turn);
            let _ = tx.send(out);
        }) {
            self.diag(&format!("no thread for the item table's build: {e}"));
            self.answered(build, json!({ "ok": false, "error": e.to_string() }));
        }
        rx
    }

    /// A build's answer taken in: the rolls it was writing kept or taken back, then everybody
    /// waiting told. The answer as they get it.
    fn answered(&self, build: u64, out: Value) -> Value {
        let (out, last_word) = {
            let b = self.builds();
            let unwritten = has(&out, "superseded") || has(&out, "error");
            if unwritten && build <= b.cancelled {
                (json!({ "ok": true, "cancelled": true }), true)
            } else {
                // behind this one waits a newer build, which has what this one did not write
                let newer = b.generation != build;
                (out, !(unwritten && newer))
            }
        };
        // before anybody is told there is no build: a roll pressed then would find the failed one on
        let took_back = last_word && super::owner_shuffle::built(self, build, &out);
        let ended = {
            let mut b = self.builds();
            b.table -= 1;
            b.pending -= 1;
            // builds take their turns in any order, and a stopped one can answer after a newer one did
            if last_word && build >= b.done.0 {
                b.done = (build, out.clone());
            }
            if b.table == 0 {
                b.before = None;
                b.theirs.clear();
            }
            self.builds_done.notify_all();
            b.table == 0
        };
        if ended {
            super::owner_shuffle::tell_refusal(self);
        }
        if took_back {
            super::owner_shuffle::tell_all(self);
        }
        out
    }

    /// Stop the build of the item table that is running, if one is: false when none was.
    pub fn cancel_builds(&self) -> bool {
        let mut b = self.builds();
        if b.pending == 0 {
            return false;
        }
        if b.table > 0 {
            b.stopped = b.before.clone().map(|before| (before, b.theirs.clone()));
        }
        b.cancelled = b.generation;
        b.generation += 1;
        true
    }

    /// Wait until no build of the item table is running or asked for (the Play button waits on it).
    pub fn settled(&self) {
        let mut b = self.builds();
        while b.pending > 0 {
            b = self.builds_done.wait(b).unwrap_or_else(|e| e.into_inner());
        }
    }
}
