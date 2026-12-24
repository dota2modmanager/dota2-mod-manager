//! What the author's desk needs around the window (catalog/creator/CreatorCard.tsx,
//! catalog/screen/tool-search.ts, views/creator.ts AUTHOR_KEY, creator/DraftWizard.tsx colours):
//! the catalog card that opens the desk after a search for "свой мод", the author kept between
//! runs, and the free hex field of a style's colour.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::{json, Value};

use super::creator::input_box;
use crate::feel::Lit;
use crate::i18n::Lang;
use crate::icons::icon;
use crate::item_gems::from_hex;
use crate::theme::*;
use crate::{Shell, L};

/// tool-search.ts WORDS.creator: beginnings of words, lower case.
const CREATOR_WORDS: [&str; 22] = [
    "свой мод", "свои мод", "мой мод", "мои мод", "своего мод", "своих мод", "выложить", "выложи", "опубликов", "загрузить", "загрузи", "закинуть",
    "закину", "добавить мод", "добавить свой", "кабинет", "черновик", "my mod", "own mod", "publish", "upload", "submit",
];

/// tool-search.ts begins: whether `word` begins a word in `q` ("фон" in "свой фон", not "телефон").
fn begins(q: &str, word: &str) -> bool {
    q.match_indices(word).any(|(at, _)| q[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
}

/// tool-search.ts toolsForSearch, the creator's part: whether a search leads with the desk's card.
pub fn creator_lead(query: &str) -> bool {
    let q = query.trim().to_lowercase().replace('ё', "е").split_whitespace().collect::<Vec<_>>().join(" ");
    if q.chars().count() < 3 {
        return false;
    }
    CREATOR_WORDS.iter().any(|w| begins(&q, &w.replace('ё', "е"))) || begins(&q, "creator")
}

/// views/creator.ts AUTHOR_KEY: the author the desk was left on, kept in the user data folder
/// (the original keeps it in localStorage; the port has no such store of its own).
fn author_file() -> std::path::PathBuf {
    crate::data::real_user_data().join("creator-author.txt")
}

pub fn saved_author() -> String {
    std::fs::read_to_string(author_file()).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// An empty name forgets it, as removeItem does; a failed write is no news to anyone.
pub fn save_author(name: &str) {
    let name = name.trim();
    if name.is_empty() {
        let _ = std::fs::remove_file(author_file());
    } else {
        let _ = std::fs::write(author_file(), name);
    }
}

/// RulesNotice.tsx SEEN_KEY: the note about the upload rules was closed on this computer.
fn rules_file() -> std::path::PathBuf {
    crate::data::real_user_data().join("creator-rules-seen.txt")
}

pub fn rules_seen() -> bool {
    rules_file().is_file()
}

/// A lost mark only means the note comes back once.
pub fn mark_rules_seen() {
    let _ = std::fs::write(rules_file(), "1");
}

/// The wiki page for the window's language: Russian, and English for anything else.
pub fn rules_url(lang: Lang) -> &'static str {
    match lang {
        Lang::Ru => "https://h6rd.github.io/Dota2PornFxWiki/ru/upload.html",
        _ => "https://h6rd.github.io/Dota2PornFxWiki/en/upload.html",
    }
}

/// "#RRGGBB" as the draft keeps colours, from what was typed; None until it reads.
pub fn hex_typed(text: &str) -> Option<String> {
    from_hex(text).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
}

impl Shell {
    /// DraftWizard.tsx: a field is saved when it loses focus (the same save a step change makes).
    pub fn creator_follow_blur(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(i) = self.creator.inputs.clone() else { return };
        let mut fields = vec![i.name, i.description, i.video, i.author, i.author_url, i.extra_name, i.extra_url];
        fields.extend(i.labels);
        for e in fields {
            let handle = e.read(cx).focus_handle.clone();
            cx.on_blur(&handle, window, |this, _, cx| {
                if this.creator.open {
                    this.creator_flush(cx);
                }
            })
            .detach();
        }
    }

    /// CreatorCard.tsx: the card of the desk above the search results.
    pub fn creator_lead_card(&mut self, card_w: f32, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("creatorLeadCard")
            .w(px(card_w))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(border())
            .cursor_pointer()
            .lit(surface_hover(), Some(alpha(primary(), 0.5)))
            .on_click(cx.listener(|this, _, _, cx| this.open_creator(None, cx)))
            .child(
                div()
                    .w_full()
                    .aspect_ratio(16. / 10.)
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg_elev())
                    .child(icon("edit_note", 44.).text_color(faint())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .pt(px(11.))
                    .px(px(14.))
                    .pb(px(13.))
                    .child(div().font_weight(FontWeight::BOLD).text_size(px(14.5)).line_height(px(19.)).child(L!("Кабинет автора")))
                    .child(div().text_size(px(11.5)).text_color(faint()).line_clamp(2).text_ellipsis().child(L!("Свой мод или фон в каталог: черновик и модерация"))),
            )
            .into_any_element()
    }

    /// The hex field of one colour of a style: a typed colour that reads is set at once.
    pub fn creator_hex_changed(&mut self, style: usize, slot: usize, text: &str, cx: &mut Context<Self>) {
        let (Some(c), Some(d)) = (hex_typed(text), self.creator.current().cloned()) else { return };
        let Some(st) = d.styles.get(style) else { return };
        if st.colors.get(slot).is_some_and(|x| x.eq_ignore_ascii_case(&c)) {
            return;
        }
        let mut colors = st.colors.clone();
        while colors.len() <= slot {
            colors.push(c.clone());
        }
        colors[slot] = c;
        let styles: Vec<Value> = d.styles.iter().enumerate().map(|(n, s)| json!({ "label": s.label, "colors": if n == style { colors.clone() } else { s.colors.clone() } })).collect();
        self.creator_set(json!({ "styles": styles }), cx);
    }

    /// The hex input of a style's colour, `slot` 0 or 1.
    pub fn creator_hex_input(&self, style: usize, slot: usize) -> Option<AnyElement> {
        let i = self.creator.inputs.as_ref()?.hex.get(style * 2 + slot)?;
        Some(input_box(i).flex_none().w(px(92.)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_open_in_the_windows_language() {
        assert!(rules_url(Lang::Ru).ends_with("/ru/upload.html"));
        assert!(rules_url(Lang::En).ends_with("/en/upload.html"));
        assert!(rules_url(Lang::Zh).ends_with("/en/upload.html"));
    }

    #[test]
    fn lead_words() {
        assert!(creator_lead("свой мод"));
        assert!(creator_lead("  Как ВЫЛОЖИТЬ  мод"));
        assert!(creator_lead("my mod"));
        assert!(!creator_lead("телефон мод"));
        assert!(!creator_lead("мо"));
        assert!(!creator_lead("pudge"));
    }

    #[test]
    fn typed_hex() {
        assert_eq!(hex_typed("#FFAF00").as_deref(), Some("#ffaf00"));
        assert_eq!(hex_typed("ffaf00").as_deref(), Some("#ffaf00"));
        assert_eq!(hex_typed("#ffaf0"), None);
    }
}
