//! The hero search of the game's own grid: there is no field, the letters typed stand large over the
//! portraits and fade, the heroes they name stay in colour and the rest go grey (hero_grid_new.css).
//! A hero answers to his name and to the names the game keeps for this (`cosmetics:heroNames`).

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, Animation, AnimationExt, AnyElement, Context, FontWeight, SharedString};

use crate::theme::*;
use crate::{Page, Shell, L};

/// QuickSearchFadeOutTime: whole for the first half of it, gone at the end.
const FADE: f32 = 1.5;
/// The longest line that is still a name.
const LONGEST: usize = 24;

#[derive(Default)]
pub struct HeroTyping {
    text: String,
    /// raised by every key, so that the letters come up anew
    turn: usize,
    /// when the last key came: a letter after the others have faded begins a new name
    last: Option<Instant>,
    names: std::collections::HashMap<String, Vec<String>>,
}

fn plain(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

/// Whether what is typed is in the name, wherever it stands: "lana" is Balanar too, as in the game.
fn has(name: &str, typed: &str) -> bool {
    let name = plain(name);
    name.contains(typed) || name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().contains(typed)
}

impl HeroTyping {
    /// Whether the hero is the one typed; None while nothing is.
    pub fn found(&self, id: &str, label: &str) -> Option<bool> {
        let typed = plain(self.text.trim());
        if typed.is_empty() {
            return None;
        }
        Some(has(label, &typed) || self.names.get(id).is_some_and(|n| n.iter().any(|n| has(n, &typed))))
    }

    /// The line over the grid: how many heroes are found, or how to look for one.
    pub(super) fn count(&self, tiles: &[super::catalog::HeroTile]) -> String {
        if self.text.trim().is_empty() {
            return L!("Начни печатать имя героя").to_string();
        }
        let n = tiles.iter().filter(|t| t.found == Some(true)).count() as i64;
        format!("{n} {}", crate::i18n::plural(n, "герой", "героя", "героев"))
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }

    /// `#QuickSearch`: the letters over the grid, which takes the presses through them.
    pub fn letters(&self) -> Option<AnyElement> {
        if self.text.is_empty() {
            return None;
        }
        let word: SharedString = self.text.to_uppercase().into();
        let size = if word.chars().count() > 12 { 64. } else { 100. };
        let line = |colour| div().whitespace_nowrap().font_family(HEAD).text_size(px(size)).line_height(px(size * 1.2)).font_weight(FontWeight::NORMAL).text_color(colour).child(word.clone());
        let word = div().relative().child(div().absolute().top(px(3.)).left(px(3.)).child(line(shadow_ink(0.7)))).child(line(gpui::rgba(0xffffffff)));
        let shown = Animation::new(Duration::from_secs_f32(FADE));
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(word)
                .with_animation(SharedString::from(format!("typed-{}", self.turn)), shown, |d, t| d.opacity(((1. - t) * 2.).min(1.)))
                .into_any_element(),
        )
    }
}

impl Shell {
    pub fn load_hero_names(&mut self, cx: &mut Context<Self>) {
        self.call("cosmetics:heroNames", vec![], cx, |this, r, cx| {
            let Ok(v) = r else { return };
            let list = |v: &serde_json::Value| v.as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect();
            this.items_ui.typing.names = v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), list(v))).collect();
            cx.notify();
        });
    }

    /// The heroes' grid is on show and nothing is over it.
    pub(super) fn heroes_on_show(&self) -> bool {
        let shown = match self.page {
            Page::Items => self.items.is_some() && self.items_ui.world.is_none(),
            Page::Catalog => self.catalog_shows_heroes(),
            _ => false,
        };
        shown && self.items_hero.is_none() && !self.over_page()
    }

    pub fn typing_follow_window(&mut self, cx: &mut Context<Self>) {
        cx.observe_keystrokes(|this, e, _, cx| {
            let (key, mods) = (&e.keystroke, &e.keystroke.modifiers);
            let elsewhere = e.context_stack.iter().any(|c| c.contains("TextInput"));
            if !this.heroes_on_show() || elsewhere || e.action.is_some() || (mods.control || mods.alt || mods.platform) && key.key != "backspace" {
                return;
            }
            let typing = &mut this.items_ui.typing;
            match key.key.as_str() {
                "backspace" if mods.control || mods.alt || mods.platform => typing.clear(),
                "backspace" if !typing.text.is_empty() => {
                    typing.text.pop();
                }
                "escape" if !typing.text.is_empty() => typing.clear(),
                _ => {
                    let letters = key.key_char.as_deref().filter(|c| c.chars().all(|c| c.is_alphanumeric() || " -'.".contains(c)));
                    let Some(letters) = letters.filter(|c| *c != " " || !typing.text.is_empty()) else { return };
                    if typing.last.is_some_and(|t| t.elapsed().as_secs_f32() > FADE) {
                        typing.clear();
                    }
                    if typing.text.chars().count() >= LONGEST {
                        return;
                    }
                    typing.text.push_str(letters);
                }
            }
            typing.turn += 1;
            typing.last = Some(Instant::now());
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hero_answers_to_every_name_the_game_has_for_him() {
        let names = ["Templar", "Assassin", "ta", "Lanaya", "ланайя", "темпларка"].map(str::to_string).to_vec();
        let mut t = HeroTyping { names: [("templar_assassin".to_string(), names)].into(), ..Default::default() };
        assert_eq!(t.found("templar_assassin", "Templar Assassin"), None);
        for (typed, found) in [("ta", true), ("LANA", true), ("Лана", true), ("templar as", true), ("templaras", true), ("assa", true), ("plar", true), ("sf", false)] {
            t.text = typed.into();
            assert_eq!(t.found("templar_assassin", "Templar Assassin"), Some(found), "{typed}");
        }
    }
}
