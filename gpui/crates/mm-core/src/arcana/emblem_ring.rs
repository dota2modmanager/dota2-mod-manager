//! An emblem draws on the ring under the selected hero, and Dota hides that ring unless
//! r_draw_selected_ring is 1. While an emblem is on, the line is kept in the
//! game's autoexec.cfg under a comment of ours; only our two lines are ever touched.

use std::path::Path;

use serde_json::Value;

/// The comment the line sits under, which is how the app knows the line is its own.
pub const RING_MARK: &str = "// Dota 2 Mod Manager: emblems show on the selection ring";
/// The command that shows the ring.
pub const RING_LINE: &str = "r_draw_selected_ring 1";
/// The categories whose mods need the ring.
pub const RING_CATEGORIES: [&str; 1] = ["emblems"];
/// The slot of an emblem picked on the Items page, which goes in through the item table.
pub const RING_SLOT: &str = "emblem";

/// Whether a record of the library needs the ring. An emblem from Items counts too: without the
/// line it showed under every hero but the player's own (issue 1445).
pub fn needs_ring(rec: &Value, schema_on: bool) -> bool {
    let is = |k: &str, v: &str| rec.get(k).and_then(Value::as_str) == Some(v);
    rec.get("enabled") != Some(&Value::Bool(false))
        && (RING_CATEGORIES.iter().any(|c| is("categoryId", c))
            || (schema_on && is("categoryId", "cosmetic") && is("slot", RING_SLOT)))
}

fn theirs(l: &str) -> bool {
    crate::autoexec_line::sets(l, "r_draw_selected_ring", "1")
}

/// Put the line in or take it out of <game>/dota/cfg/autoexec.cfg; writes only on a change.
pub fn keep_ring(game: &Path, on: bool) -> Result<Option<&'static str>, String> {
    crate::autoexec_line::keep_line(game, RING_MARK, RING_LINE, theirs, on)
}

#[cfg(test)]
mod tests {
    use super::needs_ring;
    use serde_json::json;

    #[test]
    fn an_emblem_from_items_needs_the_ring_as_one_from_the_catalog_does() {
        let mod_ = json!({ "categoryId": "emblems", "enabled": true });
        let pick = json!({ "categoryId": "cosmetic", "slot": "emblem", "itemId": "960", "enabled": true });
        assert!(needs_ring(&mod_, true) && needs_ring(&mod_, false));
        assert!(needs_ring(&pick, true));
        // the pick lives in the item table alone, so with the table off nothing draws on the ring
        assert!(!needs_ring(&pick, false));
        let hud = json!({ "categoryId": "cosmetic", "slot": "hud", "itemId": "2", "enabled": true });
        assert!(!needs_ring(&hud, true));
        for mut off in [mod_, pick] {
            off["enabled"] = json!(false);
            assert!(!needs_ring(&off, true));
        }
    }
}
