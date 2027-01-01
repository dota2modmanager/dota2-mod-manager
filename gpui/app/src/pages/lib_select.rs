//! Picking rows in My mods with the keyboard's help (views/library/row-select.ts,
//! library/selection.ts, build.ts tickOrder): Ctrl+click ticks one, Shift+click a range, Ctrl+A
//! every row the search shows, Escape takes the ticks off, Delete removes them after the question.
//! The keys work only while My mods is on screen, nothing is typed into a field, and no window is
//! open over it.

use std::collections::HashSet;

use gpui::{Context, Window};

use crate::{Page, Shell};

/// selection.ts clickSelect: Ctrl ticks or unticks one row, Shift ticks every row from the last
/// one clicked to this one (adding to what is ticked). Returns the row the next Shift counts from.
pub fn click_select(sel: &mut HashSet<String>, order: &[String], anchor: &str, key: &str, ctrl: bool, shift: bool) -> String {
    let from = order.iter().position(|k| k == anchor);
    let to = order.iter().position(|k| k == key);
    if shift && let (Some(a), Some(b)) = (from, to) {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        for k in &order[lo..=hi] {
            sel.insert(k.clone());
        }
        return anchor.to_string();
    }
    let _ = ctrl;
    if !sel.remove(key) {
        sel.insert(key.to_string());
    }
    key.to_string()
}

impl Shell {
    /// build.ts tickOrder: every tick box as the screen shows them, top to bottom — the mods, an
    /// open pack's members under it, then the cosmetics. The list draws only the rows near the
    /// screen, so a Shift range cannot read it off the page.
    pub(crate) fn tick_order(&self) -> Vec<String> {
        let (mods, cos) = self.lib_parts();
        let mut out = vec![];
        for i in mods.into_iter().chain(cos) {
            let m = &self.installed[i];
            if m.font {
                continue;
            }
            out.push(m.id.clone());
            if m.pack && self.lib.open.contains(&m.id) {
                for x in &m.members {
                    out.push(format!("{}/{}", m.id, x.id));
                }
            }
        }
        out
    }

    /// selection.ts selectableMods + selectableCosmetics: the rows the search shows that have a
    /// tick (a font has no switch, so nothing to tick).
    fn select_all_rows(&self) -> Vec<String> {
        let (mods, cos) = self.lib_parts();
        mods.iter()
            .filter(|&&i| !self.installed[i].font)
            .map(|&i| self.installed[i].id.clone())
            .chain(cos.iter().map(|&i| self.installed[i].id.clone()))
            .collect()
    }

    /// A click on a row or its tick with the modifiers row-select.ts reads.
    pub(crate) fn row_click(&mut self, key: &str, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        let order = self.tick_order();
        let anchor = self.lib.anchor.clone();
        self.lib.anchor = click_select(&mut self.lib.sel, &order, &anchor, key, ctrl, shift);
        cx.notify();
    }

    /// Whether one of My mods' own windows is open over the list.
    pub(crate) fn lib_overlay_open(&self) -> bool {
        self.lib.overlay.is_some()
    }

    /// row-select.ts bindRowSelect: the keys, heard once for the window. A text field that used the
    /// key keeps it (its action is set); a window over the list blocks them all. Escape lives in
    /// `Shell::escape` (match_dialog.rs) so one press closes strictly one layer.
    /// Whether a window, a menu or a question is open over the page: the keyboard is its own then.
    pub fn over_page(&self) -> bool {
        self.items_hero.is_some() || self.over_hero()
    }

    /// Something stands over the hero's window too.
    pub fn over_hero(&self) -> bool {
        self.lib_overlay_open()
            || self.dialog.is_some()
            || self.offer.is_some()
            || self.report.open
            || self.queue.open
            || self.lib.menu.is_some()
            || self.modal.is_some()
            || self.clip.is_some()
            || self.match_ui.open
            || self.shuffle_ui.open
            || self.help_open
            || self.open_dropdown.is_some()
            || self.studio.tool.is_some()
            || self.preset_ui.table_ask.is_some()
            || self.preset_ui.weather_ask.is_some()
            || self.preset_ui.share.is_some()
            || self.preset_ui.menu.is_some()
            || self.profile.menu_open
            || self.creator.open
            || self.paint.hero.is_some()
            || self.event.reveal.is_some()
    }

    pub fn lib_follow_window(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_keystrokes(|this, e, window, cx| {
            let mods = &e.keystroke.modifiers;
            let busy = this.over_page() || this.match_ui.choosing;
            let mine = this.page == Page::MyMods && !busy && e.action.is_none();
            match e.keystroke.key.as_str() {
                "a" if mine && (mods.control || mods.platform) && !mods.alt && !mods.shift => {
                    for id in this.select_all_rows() {
                        this.lib.sel.insert(id);
                    }
                    cx.notify();
                }
                "delete" if mine && !this.lib.sel.is_empty() => this.remove_ticked(window, cx),
                _ => {}
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn order() -> Vec<String> {
        ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ctrl_ticks_one_and_shift_ticks_a_range() {
        let mut sel = set(&[]);
        // a plain or Ctrl click ticks the one row and becomes the anchor
        assert_eq!(click_select(&mut sel, &order(), "", "b", true, false), "b");
        assert!(sel.contains("b"));
        // Shift from the anchor ticks every row between, keeping the anchor
        assert_eq!(click_select(&mut sel, &order(), "b", "d", false, true), "b");
        assert_eq!(sel, set(&["b", "c", "d"]));
        // Shift backwards too, and it adds rather than replaces
        click_select(&mut sel, &order(), "b", "a", false, true);
        assert_eq!(sel, set(&["a", "b", "c", "d"]));
        // a Ctrl click on a ticked row unticks it
        assert_eq!(click_select(&mut sel, &order(), "b", "c", true, false), "c");
        assert!(!sel.contains("c"));
    }

    #[test]
    fn shift_without_an_anchor_just_ticks_the_one() {
        let mut sel = set(&[]);
        assert_eq!(click_select(&mut sel, &order(), "", "c", false, true), "c");
        assert_eq!(sel, set(&["c"]));
        // an anchor or key not in the order falls back to a single tick
        let mut sel2 = set(&[]);
        assert_eq!(click_select(&mut sel2, &order(), "zz", "b", false, true), "b");
        assert_eq!(sel2, set(&["b"]));
    }
}
