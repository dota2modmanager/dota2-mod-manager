//! Keys for the things done every session (renderer/ui/hotkeys.ts) and the way back through the
//! sections (core/view-history.ts): Ctrl+1..6, Ctrl+F, F5, Alt+Left/Right and the mouse's side
//! buttons. Nothing here installs or deletes anything, and while a window is open over the page the
//! keys are that window's: only back works there, and closes it.

use gpui::{Context, DispatchPhase, Entity, Modifiers, MouseButton, MouseUpEvent, NavigationDirection, Window};
use serde_json::json;

use crate::chrome::ToastKind;
use crate::{Page, Shell, L};

/// The title bar's order, Settings last.
const SECTIONS: [Page; 6] = [Page::Catalog, Page::Items, Page::Workshop, Page::MyMods, Page::Presets, Page::Settings];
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

#[derive(Debug, PartialEq)]
enum Key {
    Back,
    Forward,
    Section(Page),
    Search,
    Refresh,
}

/// `main` is Ctrl, Cmd on macOS.
fn key_of(key: &str, main: bool, m: &Modifiers) -> Option<Key> {
    let plain = !m.alt && !m.shift;
    match key {
        "left" if m.alt && !m.control && !m.shift => Some(Key::Back),
        "right" if m.alt && !m.control && !m.shift => Some(Key::Forward),
        "f5" => Some(Key::Refresh),
        // the same key under a Russian layout
        "f" | "F" | "а" if main && plain => Some(Key::Search),
        n if main && plain => {
            let n: usize = n.parse().ok()?;
            SECTIONS.get(n.checked_sub(1)?).map(|p| Key::Section(*p))
        }
        _ => None,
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
            // the text line's own arrows belong to it
            let typing = e.context_stack.iter().any(|c| c.contains("TextInput"));
            if !typing && !m.control && !m.alt && !m.platform && this.hud_key(&e.keystroke.key, m.shift, cx) {
                return;
            }
            let Some(key) = key_of(&e.keystroke.key, m.secondary(cx), &m) else { return };
            match key {
                Key::Back => this.travel(NavigationDirection::Back, window, cx),
                Key::Forward => this.travel(NavigationDirection::Forward, window, cx),
                _ if this.over_page() => {}
                Key::Section(page) => {
                    if this.page != page {
                        this.go(page, cx);
                    }
                }
                Key::Search => {
                    let focus = this.search_input.read(cx).focus_handle.clone();
                    focus.focus(window, cx);
                    cx.notify();
                }
                Key::Refresh => {
                    this.toast(L!("Обновляю каталог…"), ToastKind::Ok, cx);
                    this.load_catalog(true, cx);
                }
            }
        })
        .detach();
    }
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
    fn a_key_means_one_thing_and_only_with_its_modifier() {
        let ctrl = Modifiers { control: true, ..Default::default() };
        let alt = Modifiers { alt: true, ..Default::default() };
        assert_eq!(key_of("1", true, &ctrl), Some(Key::Section(Page::Catalog)));
        assert_eq!(key_of("6", true, &ctrl), Some(Key::Section(Page::Settings)));
        assert_eq!((key_of("7", true, &ctrl), key_of("0", true, &ctrl)), (None, None));
        assert_eq!(key_of("1", false, &Modifiers::default()), None);
        assert_eq!(key_of("f", true, &ctrl), Some(Key::Search));
        assert_eq!(key_of("left", false, &alt), Some(Key::Back));
        assert_eq!(key_of("left", true, &ctrl), None);
    }
}
