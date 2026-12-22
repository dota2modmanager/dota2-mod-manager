//! Who holds the core, so a window stuck waiting on it says why. Every channel takes `Owner::core`
//! for its turn; on 2026-12-03 a Developer build hung with every channel and both watchers waiting
//! on it and no live thread holding it (a dump of all threads showed none). The guard here notes
//! the channel and thread that took the core and forgets them as it lets go; a watcher writes to
//! the app's log once a holder keeps it past [`TOO_LONG`], so the next hang names its channel.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use super::{Core, Owner};

/// Longer than any channel's turn should hold the core: a mod's install runs in steps.
pub const TOO_LONG: Duration = Duration::from_secs(30);
const LOOK_EVERY: Duration = Duration::from_secs(5);

thread_local! {
    /// The channel this thread answers now ("" outside a channel).
    static CHANNEL: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Marks this thread as answering `channel` until the returned value goes.
pub fn answering(channel: &str) -> impl Drop {
    struct Was(String);
    impl Drop for Was {
        fn drop(&mut self) {
            let was = std::mem::take(&mut self.0);
            CHANNEL.with(|c| *c.borrow_mut() = was);
        }
    }
    Was(CHANNEL.with(|c| std::mem::replace(&mut *c.borrow_mut(), channel.to_string())))
}

/// Who took the core, and when.
#[derive(Debug, Clone)]
pub struct Holder {
    pub channel: String,
    pub thread: String,
    pub since: Instant,
    told: bool,
}

/// The core's holder now, if any.
#[derive(Default)]
pub struct Held(Mutex<Option<Holder>>);

impl Held {
    fn set(&self, h: Option<Holder>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = h;
    }

    /// The holder past `limit` not yet told about, marked told.
    pub fn overdue(&self, limit: Duration) -> Option<Holder> {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let h = g.as_mut().filter(|h| !h.told && h.since.elapsed() >= limit)?;
        h.told = true;
        Some(h.clone())
    }
}

/// The core for one turn; letting it go clears the note of who holds it.
pub struct CoreGuard<'a> {
    pub(super) guard: MutexGuard<'a, Core>,
    pub(super) held: &'a Held,
}

impl<'a> CoreGuard<'a> {
    pub(super) fn new(guard: MutexGuard<'a, Core>, held: &'a Held) -> Self {
        let thread = std::thread::current();
        let name = format!("{} {:?}", thread.name().unwrap_or("unnamed"), thread.id());
        let channel = CHANNEL.with(|c| c.borrow().clone());
        held.set(Some(Holder { channel, thread: name, since: Instant::now(), told: false }));
        CoreGuard { guard, held }
    }
}

impl Drop for CoreGuard<'_> {
    fn drop(&mut self) {
        self.held.set(None);
    }
}

impl Deref for CoreGuard<'_> {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.guard
    }
}

impl DerefMut for CoreGuard<'_> {
    fn deref_mut(&mut self) -> &mut Core {
        &mut self.guard
    }
}

/// The line the log gets for a holder kept too long.
pub fn line(h: &Holder) -> String {
    let what = if h.channel.is_empty() { "outside a channel".to_string() } else { format!("by {}", h.channel) };
    format!("core: held {}s {what} on thread {}", h.since.elapsed().as_secs(), h.thread)
}

/// A background thread with a name, so a holder this module reports is one anybody can find:
/// the lines reports sent in read "held 34s outside a channel on thread unnamed", which points
/// at nothing. Fire-and-forget workers drop the Result with `let _ =`: a thread Windows refuses
/// under memory pressure is then work that does not happen, not a panic (the class of report
/// WJFD9P). A worker that a waiter depends on calls `expect` instead, so the waiter hears of the
/// failure rather than waiting on a thread that never started.
pub fn spawn_named(name: &str, work: impl FnOnce() + Send + 'static) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().name(name.to_string()).spawn(work)
}

/// Looks in on the core while the owner lives and logs a holder kept too long, once per turn.
pub fn watch(owner: Weak<Owner>, held: Arc<Held>) {
    let _ = spawn_named("core-watch", move || loop {
        std::thread::sleep(LOOK_EVERY);
        let Some(o) = owner.upgrade() else { return };
        if let Some(h) = held.overdue(TOO_LONG) {
            let l = line(&h);
            crate::say!("{l}");
            o.diag(&l);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_holder_kept_too_long_is_told_once_and_a_let_go_one_never() {
        let held = Held::default();
        let _turn = answering("library:list");
        held.set(Some(Holder {
            channel: "library:list".into(),
            thread: "w".into(),
            since: Instant::now() - TOO_LONG,
            told: false,
        }));
        let h = held.overdue(TOO_LONG).expect("overdue");
        assert!(line(&h).contains("by library:list on thread w"), "{}", line(&h));
        assert!(held.overdue(TOO_LONG).is_none(), "told twice");
        held.set(None);
        assert!(held.overdue(Duration::ZERO).is_none());
        CHANNEL.with(|c| assert_eq!(*c.borrow(), "library:list"));
    }

    #[test]
    fn a_named_worker_is_named_on_the_watchdogs_own_format() {
        let (tx, rx) = std::sync::mpsc::channel();
        let h = spawn_named("test-worker", move || {
            // the Holder's thread field, built exactly as CoreGuard::new builds it
            let t = std::thread::current();
            let _ = tx.send(format!("{} {:?}", t.name().unwrap_or("unnamed"), t.id()));
        })
        .expect("the worker starts");
        h.join().unwrap();
        let named = rx.recv().unwrap();
        assert!(named.starts_with("test-worker "), "the watchdog would print {named}");
    }

    /// The class guard: no shipped file of the owner starts a thread without a name, so a holder
    /// the watchdog reports is always one anybody can find. The files named *_tests.rs are tests
    /// whole; in the rest, what stands before the file's first test gate is what ships.
    #[test]
    fn no_owner_file_starts_an_unnamed_thread() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/owner");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).expect("the owner's folder") {
            let path = entry.expect("an entry").path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a readable file");
            assert!(!shipped_part(&text).contains("thread::spawn"), "{name} starts a thread without a name");
            checked += 1;
        }
        assert!(checked > 20, "the owner's folder was not walked: {checked} file(s)");
    }

    /// What ships of a file: everything before its first test gate. The gates come in two shapes
    /// here, #[cfg(test)] and the compiler tests' #[cfg(all(test, windows))].
    pub(super) fn shipped_part(text: &str) -> &str {
        let gate = ["#[cfg(test)]", "#[cfg(all(test"].iter().filter_map(|m| text.find(m)).min();
        gate.map_or(text, |i| &text[..i])
    }
}
