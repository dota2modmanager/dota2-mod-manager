//! Carries out what the keys do (hotkeys.rs has the keys) and the way back through the sections
//! (core/view-history.ts), by key and by the mouse's side buttons. Nothing here installs or deletes
//! anything, and while a window is open over the page the keys are that window's: only back works
//! there, and closes it, and in a hero's window the keys that go to another hero or item.

use gpui::{Context, DispatchPhase, Entity, MouseButton, MouseUpEvent, NavigationDirection, Window};
use serde_json::json;

use crate::chrome::ToastKind;
use crate::hotkeys::{pressed, Do};
use crate::{Page, Shell, L};

const LIMIT: usize = 50;

/// The sections visited, as a browser keeps its pages.
#[derive(Default)]
pub struct Sections {
    list: Vec<Page>,
    at: usize,
    /// the section Discord was told of
    told: Option<Page>,
}

impl Sections {
    /// The section on show; true when it is another one than before, by going back too.
    fn visit(&mut self, page: Page) -> bool {
        let new = self.told.replace(page) != Some(page);
        if self.list.get(self.at) == Some(&page) {
            return new;
        }
        // a new visit after going back drops the way forward
        self.list.truncate(self.at + 1);
        self.list.push(page);
        let over = self.list.len().saturating_sub(LIMIT);
        self.list.drain(..over);
        self.at = self.list.len() - 1;
        new
    }

    fn back(&mut self) -> Option<Page> {
        self.at = self.at.checked_sub(1)?;
        self.list.get(self.at).copied()
    }

    fn forward(&mut self) -> Option<Page> {
        let page = self.list.get(self.at + 1).copied()?;
        self.at += 1;
        Some(page)
    }
}

/// core/router.ts: the section's name as the core knows it (presence_status.rs).
fn view_name(page: Page) -> &'static str {
    match page {
        Page::Home => "home",
        Page::Catalog => "catalog",
        Page::Items => "items",
        Page::Workshop => "studio",
        Page::MyMods => "library",
        Page::Presets => "presets",
        Page::Settings => "settings",
        Page::Profile => "profile",
        Page::Event => "event",
    }
}

/// The side buttons, wherever the pointer is: a window over the page takes the page's own clicks.
pub fn listen(shell: Entity<Shell>, window: &mut Window) {
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        let MouseButton::Navigate(way) = e.button else { return };
        if phase != DispatchPhase::Capture {
            return;
        }
        cx.stop_propagation();
        shell.update(cx, |shell, cx| shell.travel(way, window, cx));
    });
}

impl Shell {
    /// Called with every frame, since a search, a link or a card opens a section too: a new one goes
    /// into the history and to what Discord shows the user is doing.
    pub fn section_shown(&mut self, cx: &mut Context<Self>) {
        if self.sections.visit(self.page) {
            self.call("presence:view", vec![json!(view_name(self.page))], cx, |_, _, _| {});
        }
    }

    fn travel(&mut self, way: NavigationDirection, window: &mut Window, cx: &mut Context<Self>) {
        let over = self.over_page();
        let page = match way {
            // back closes what is open on top first, the way it does on a phone
            NavigationDirection::Back if over => {
                if !self.close_clip(window, cx) && !self.preset_escape(cx) {
                    self.escape(cx);
                }
                None
            }
            NavigationDirection::Back => self.sections.back(),
            NavigationDirection::Forward if over => None,
            NavigationDirection::Forward => self.sections.forward(),
        };
        if let Some(page) = page {
            self.go(page, cx);
        }
    }

    pub fn keys_follow_window(&mut self, cx: &mut Context<Self>) {
        cx.observe_keystrokes(|this, e, window, cx| {
            if e.action.is_some() {
                return;
            }
            let m = e.keystroke.modifiers;
            if m.secondary(cx)
                && !m.alt
                && let Some(zoom) = mm_core::main_window::zoom_for(&e.keystroke.key, f64::from(crate::zoom::get()))
            {
                this.set_scale((zoom * 100.).round() as i32, cx);
                return;
            }
            if this.key_answered(&e.keystroke, cx) {
                return;
            }
            // the text line's own arrows belong to it
            let typing = e.context_stack.iter().any(|c| c.contains("TextInput"));
            if !typing && !m.control && !m.alt && !m.platform && this.hud_key(&e.keystroke.key, m.shift, cx) {
                return;
            }
            let Some(what) = pressed(&e.keystroke, cfg!(target_os = "macos")).and_then(|k| this.settings.hotkeys.find(&k)) else { return };
            // arrows and the like alone belong to the line being written in; F5 and Ctrl+1 do not
            if typing && !m.control && !m.alt && !m.platform && !e.keystroke.key.starts_with('f') {
                return;
            }
            this.act(what, window, cx);
        })
        .detach();
    }

    fn act(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        let section = match what {
            Do::Back => return self.travel(NavigationDirection::Back, window, cx),
            Do::Forward => return self.travel(NavigationDirection::Forward, window, cx),
            Do::PrevHero => return self.step_hero(-1, cx),
            Do::NextHero => return self.step_hero(1, cx),
            Do::PrevPart => return self.step_part(-1, cx),
            Do::NextPart => return self.step_part(1, cx),
            _ if self.over_page() => return,
            Do::Search => {
                let focus = self.search_input.read(cx).focus_handle.clone();
                focus.focus(window, cx);
                return cx.notify();
            }
            Do::Refresh => {
                self.toast(L!("Обновляю каталог…"), ToastKind::Ok, cx);
                return self.load_catalog(true, cx);
            }
            Do::Queue => return self.open_queue(cx),
            Do::Folder => return self.open_mods_folder(cx),
            Do::Mods => return self.switch_mods(cx),
            Do::Play => return self.launch_game(cx),
            Do::Catalog => Page::Catalog,
            Do::Items => Page::Items,
            Do::Workshop => Page::Workshop,
            Do::MyMods => Page::MyMods,
            Do::Presets => Page::Presets,
            Do::Settings => Page::Settings,
        };
        if self.page != section {
            self.go(section, cx);
        }
    }

    /// The hero beside the one on show, in the grid's order and round its ends: in his window, or
    /// among the catalog's mods of one hero.
    fn step_hero(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.over_hero() {
            return;
        }
        match self.page {
            Page::Items => self.step_dressed(by, cx),
            Page::Catalog => self.step_catalog_hero(by, cx),
            _ => {}
        }
    }
}

/// The one `by` places from `now` in a list that goes round.
pub fn beside<T: PartialEq>(list: &[T], now: &T, by: isize) -> Option<usize> {
    let at = list.iter().position(|x| x == now)?;
    Some((at as isize + by).rem_euclid(list.len() as isize) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_walk_the_sections_as_a_browser_does() {
        let mut s = Sections::default();
        for p in [Page::Home, Page::Catalog, Page::Catalog, Page::Settings] {
            s.visit(p);
        }
        assert_eq!((s.back(), s.back(), s.back()), (Some(Page::Catalog), Some(Page::Home), None));
        assert!(s.visit(Page::Home), "Discord hears of going back");
        assert!(!s.visit(Page::Home));
        assert_eq!(s.forward(), Some(Page::Catalog), "going back is not a visit");
        assert!(s.visit(Page::Items));
        assert_eq!(s.forward(), None, "a new visit drops the way forward");
        assert_eq!(s.back(), Some(Page::Catalog));
    }

    #[test]
    fn the_history_does_not_grow_for_ever() {
        let mut s = Sections::default();
        for i in 0..200 {
            s.visit(if i % 2 == 0 { Page::Home } else { Page::Catalog });
        }
        assert_eq!((s.list.len(), s.at), (LIMIT, LIMIT - 1));
    }

    #[test]
    fn the_last_hero_is_followed_by_the_first() {
        let heroes = ["axe", "lina", "zeus"];
        assert_eq!(beside(&heroes, &"axe", 1), Some(1));
        assert_eq!(beside(&heroes, &"zeus", 1), Some(0));
        assert_eq!(beside(&heroes, &"axe", -1), Some(2));
        assert_eq!(beside(&heroes, &"pudge", 1), None);
    }
}
