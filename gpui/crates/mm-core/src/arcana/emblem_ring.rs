//! An emblem draws on the ring under the selected hero, and Dota hides that ring unless
//! r_draw_selected_ring is 1. While an emblem is on, the line is kept in the
//! game's autoexec.cfg under a comment of ours; only our two lines are ever touched.

use std::path::Path;

/// The comment the line sits under, which is how the app knows the line is its own.
pub const RING_MARK: &str = "// Dota 2 Mod Manager: emblems show on the selection ring";
/// The command that shows the ring.
pub const RING_LINE: &str = "r_draw_selected_ring 1";
/// The categories whose mods need the ring.
pub const RING_CATEGORIES: [&str; 1] = ["emblems"];

fn theirs(l: &str) -> bool {
    crate::autoexec_line::sets(l, "r_draw_selected_ring", "1")
}

/// Put the line in or take it out of <game>/dota/cfg/autoexec.cfg; writes only on a change.
pub fn keep_ring(game: &Path, on: bool) -> Result<Option<&'static str>, String> {
    crate::autoexec_line::keep_line(game, RING_MARK, RING_LINE, theirs, on)
}
