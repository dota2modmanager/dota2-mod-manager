//! Settings, "Appearance" (renderer/settings/ThemesBlock.tsx, BackgroundBlock.tsx, HeroPicker.tsx,
//! views/settings.ts language): the app's language, its themes, the hero whose face the mascot
//! wears, and running in the background. The scale is left out: this window does not scale yet.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString};
use serde_json::json;

use super::settings::{row, row_wide, section};
use super::widgets::{toggle_sw, Choice};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Shell};

/// ui/theme-list.ts: the eight heroes' themes, then the app's own six.
const HERO_THEMES: [&str; 8] = ["ursa", "brew", "fura", "storm", "invoker", "meepo", "bh", "axe"];
const EXTRA_THEMES: [&str; 6] = ["sunset", "abyss", "neon", "rgb", "plasma", "toxic"];

/// A theme's name as Settings shows it (ui/theme-list.ts themeName).
fn theme_name(id: &str) -> String {
    match id {
        "sunset" => L!("Закат"),
        "abyss" => L!("Бездна"),
        "neon" => L!("Неон"),
        "rgb" => "RGB".into(),
        "plasma" => L!("Плазма"),
        "toxic" => L!("Токсик"),
        _ => mm_core::hero_names::display_name(id),
    }
}

/// settings/hero-suggest.ts heroSuggestions: the heroes not chosen yet that match the query, best
/// first (a name that starts with it, then one with a word that does, then any that holds it).
pub fn hero_suggestions(built: &[(String, String)], chosen: &[String], query: &str, limit: usize) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let rank = |name: &str| -> u8 {
        let n = name.to_lowercase();
        if n.starts_with(&q) {
            0
        } else if n.split([' ', '\'', '-']).any(|w| w.starts_with(&q)) {
            1
        } else {
            2
        }
    };
    let mut hits: Vec<(u8, String, String)> = built
        .iter()
        .filter(|(id, name)| !chosen.iter().any(|c| c == id) && name.to_lowercase().contains(&q))
        .map(|(id, name)| (rank(name), id.clone(), name.clone()))
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    hits.into_iter().take(limit).map(|(_, id, name)| (id, name)).collect()
}

impl Shell {
    pub fn settings_look(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("tune", L!("Основное"));

        // the app's own language, applied at once (views/settings.ts language)
        let langs = vec![
            Choice { value: "en".into(), label: "English".into() },
            Choice { value: "ru".into(), label: "Русский".into() },
            Choice { value: "zh-CN".into(), label: "简体中文".into() },
        ];
        s = s.child(
            row(L!("Язык"), L!("Язык")).child(self.dropdown("uiLangSelect", "translate", &self.settings.ui_lang.clone(), None, None, langs, |this, v, cx| this.apply_language(v, cx), cx)),
        );

        // the themes, each a card in its own colours (ThemesBlock.tsx ThemeCard)
        let current = self.settings.theme.clone();
        let mut cards: Vec<gpui::AnyElement> = vec![];
        for id in HERO_THEMES.iter().chain(EXTRA_THEMES.iter()) {
            let on = *id == current;
            let swatch = palette_of(id).map(|p| p.primary).unwrap_or_else(primary);
            let name = theme_name(id);
            let id = id.to_string();
            cards.push(
                div()
                    .id(SharedString::from(format!("theme-{id}")))
                    .w(px(118.))
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .p(px(9.))
                    .rounded(px(RADIUS_SM))
                    .border_1()
                    .cursor_pointer()
                    .bg(if on { primary_dim() } else { surface_solid() })
                    .border_color(if on { primary() } else { border() })
                    .hover(|st| st.border_color(border_strong()))
                    .child(
                        div()
                            .h(px(34.))
                            .rounded(px(RADIUS_XS))
                            .bg(swatch)
                            .border_1()
                            .border_color(border()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(name))
                            .when(on, |d| d.child(icon("check_circle", 15.).text_color(primary()))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.wear_theme(id.clone(), cx)))
                    .into_any_element(),
            );
        }
        // the hero whose face the mascot wears, typed by name, under the grid (HeroPicker.tsx)
        let picker = self.hero_avatar_list(cx);
        s = s.child(
            row_wide(L!("Тема окна"), L!("Цвета всего приложения. Маскот в заголовке тоже переключает их по кругу."))
                .child(div().flex().flex_wrap().gap(px(8.)).children(cards))
                .child(picker),
        );

        // running in the background (BackgroundBlock.tsx)
        let bg = self.settings.toggles.iter().find(|t| t.key == "runInBackground").map(|t| t.on).unwrap_or(true);
        let (label, more) = if cfg!(target_os = "macos") {
            (L!("Открывать при входе в систему и прятать в строку меню"), L!("Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение открывается без окна при входе в macOS, а красная кнопка прячет его в строку меню: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно из меню его значка в строке меню."))
        } else {
            (L!("Запускать вместе с Windows и сворачивать в трей"), L!("Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение стартует вместе с Windows без окна, а крестик прячет его в трей: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно правым кликом по значку в трее."))
        };
        s = s.child(
            row(label, more).child(
                div()
                    .id("backgroundToggle")
                    .cursor_pointer()
                    .child(toggle_sw(bg, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("runInBackground", !bg, cx))),
            ),
        );
        s
    }

    /// The hero typed by name to wear its theme: the mascot's face (HeroPicker.tsx, hero-suggest.ts).
    fn hero_avatar_list(&mut self, cx: &mut Context<Self>) -> Div {
        if self.set_ui.hero_input.is_none() {
            let input = cx.new(|cx| TextInput::new(L!("Имя героя…"), cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &crate::text_input::Changed, cx| {
                this.set_ui.hero_query = input.read(cx).text().trim().to_string();
                cx.notify();
            })
            .detach();
            self.set_ui.hero_input = Some(input);
        }
        let built: Vec<(String, String)> = HERO_THEMES.iter().map(|h| (h.to_string(), mm_core::hero_names::display_name(h))).collect();
        let found = hero_suggestions(&built, &[], &self.set_ui.hero_query.clone(), 8);
        let input = self.set_ui.hero_input.clone().unwrap();
        let mut list = div().flex().flex_col().gap(px(6.)).child(
            div()
                .h(px(32.))
                .max_w(px(300.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded_full()
                .bg(surface())
                .border_1()
                .border_color(border())
                .child(input),
        );
        if !found.is_empty() {
            let mut menu = div().flex().flex_col().max_w(px(300.)).p_1().rounded(px(RADIUS_SM)).border_1().border_color(border()).bg(surface_solid());
            for (id, name) in found {
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("heropick-{id}")))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(RADIUS_XS))
                        .text_size(px(TEXT_SM))
                        .cursor_pointer()
                        .hover(|st| st.bg(state_hover()))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_ui.hero_query = String::new();
                            if let Some(i) = &this.set_ui.hero_input {
                                i.update(cx, |i, cx| i.set_text("", cx));
                            }
                            this.wear_theme(id.clone(), cx);
                        })),
                );
            }
            list = list.child(menu);
        }
        list
    }

    /// ui/theme.ts wearTheme: put it on at once and keep it in settings.
    fn wear_theme(&mut self, id: String, cx: &mut Context<Self>) {
        crate::theme::set_theme(&id);
        self.settings.theme = id.clone();
        self.call("settings:set", vec![json!("theme"), json!(id)], cx, |_, _, _| {});
        cx.notify();
    }

    /// views/settings.ts language: only the app's language, applied at once.
    fn apply_language(&mut self, lang: String, cx: &mut Context<Self>) {
        crate::i18n::set_lang(&lang);
        let toast = match lang.as_str() {
            "ru" => L!("Язык переключён на Русский"),
            "zh-CN" => L!("Язык переключён на 简体中文"),
            _ => L!("Язык переключён на English"),
        };
        self.call("settings:set", vec![json!("uiLang"), json!(lang)], cx, move |this, r, cx| match r {
            Ok(_) => {
                this.toast(toast, ToastKind::Ok, cx);
                this.load_settings(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_suggestions_rank_a_prefix_before_a_word_before_a_hold() {
        let built: Vec<(String, String)> = [
            ("skywrath", "Skywrath Mage"),
            ("tusk", "Tusk"),
            ("prophet", "Nature's Prophet"),
            ("storm", "Storm Spirit"),
        ]
        .iter()
        .map(|(i, n)| (i.to_string(), n.to_string()))
        .collect();
        // "sk": Skywrath starts with it, Tusk only holds it
        let hits = hero_suggestions(&built, &[], "sk", 8);
        assert_eq!(hits[0].0, "skywrath");
        // "pro": Nature's Prophet has a word that starts with it
        let hits = hero_suggestions(&built, &[], "pro", 8);
        assert_eq!(hits[0].0, "prophet");
        // an empty query offers nothing; a chosen hero is left out
        assert!(hero_suggestions(&built, &[], "  ", 8).is_empty());
        assert!(hero_suggestions(&built, &["storm".into()], "storm", 8).is_empty());
    }

    #[test]
    fn a_theme_is_named_as_the_settings_show_it() {
        assert_eq!(theme_name("sunset"), L!("Закат"));
        assert_eq!(theme_name("rgb"), "RGB");
    }
}
