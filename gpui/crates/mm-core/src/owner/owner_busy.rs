//! What the owner is in the middle of: an update that installs itself unattended waits for none of
//! it to be running (mm_core::updater::when_to_install).

use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Owner, BACKGROUND_CHANGES};

/// The channels that write into the game or the library, which a process ending under them would
/// leave half done. `update:install` is the one that ends the process on purpose.
pub(crate) fn writes_game(channel: &str) -> bool {
    channel != "update:install"
        && (BACKGROUND_CHANGES.contains(&channel) || channel.ends_with(":install") || channel.ends_with(":apply"))
}

/// One turn of a channel in [`writes_game`], counted for as long as it is answered.
pub(super) struct Writing<'a>(&'a AtomicUsize);

impl<'a> Writing<'a> {
    pub(super) fn start(n: &'a AtomicUsize) -> Self {
        n.fetch_add(1, Ordering::SeqCst);
        Writing(n)
    }
}

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Owner {
    /// Whether an operation that must not be cut short runs now: a channel that writes the game
    /// (an install, an apply, a removal, a pack's build), the rebuild after a Dota update, or the
    /// item table's build. An update that installs itself waits for none of them to be running.
    pub fn busy(&self) -> bool {
        self.writing.load(Ordering::SeqCst) > 0
            || self.rebuilding()
            || self.builds.lock().unwrap_or_else(|e| e.into_inner()).pending > 0
    }
}
