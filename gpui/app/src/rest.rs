//! The window at rest: while another program is in front, nothing in this one moves. The 3D view
//! keeps its last frame, movies and the event's games wait, and GPUI shows its animations still. It
//! all goes on when the window is in front again. The setting `restUnfocused` turns this off.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{Context, Window};

use crate::Shell;

/// Read from the threads that beat time too, so not a cell.
static RESTING: AtomicBool = AtomicBool::new(false);

pub fn resting() -> bool {
    RESTING.load(Ordering::Relaxed)
}

/// How long a loop that wakes every `ms` sleeps now.
pub fn tick(ms: u64) -> Duration {
    Duration::from_millis(if resting() { ms.max(250) } else { ms })
}

/// A window driven by a test or a tool is seldom in front and has to move all the same.
/// `MM_GPUI_REST=1` makes it rest as a player's does.
fn driven() -> bool {
    let asked = std::env::var_os("MM_GPUI_REST").is_some();
    !asked && (crate::hands::on() || std::env::vars_os().any(|(k, _)| k.to_str().is_some_and(|k| k.starts_with("MM_GPUI_") || k == "MM_UI_LIVE")))
}

fn wanted(active: bool, setting: bool, driven: bool) -> bool {
    !active && setting && !driven
}

impl Shell {
    /// The window went behind another or came back.
    pub fn follow_rest(&mut self, window: &Window, cx: &mut Context<Self>) {
        let setting = self.settings.toggles.iter().find(|t| t.key == "restUnfocused").is_none_or(|t| t.on);
        let on = wanted(window.is_window_active(), setting, driven());
        if RESTING.swap(on, Ordering::Relaxed) == on {
            return;
        }
        if on {
            self.mascot_rest();
        }
        cx.set_reduce_motion(on);
        self.hero3d_rest(on);
        self.hero_face_rest(on);
        self.movie_rest(on);
        self.portrait_rest(on);
        self.clip_rest(on);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn only_a_players_window_behind_another_rests() {
        assert!(wanted(false, true, false));
        assert!(!wanted(true, true, false), "in front");
        assert!(!wanted(false, false, false), "switched off in the settings");
        assert!(!wanted(false, true, true), "driven by a test");
    }
}
