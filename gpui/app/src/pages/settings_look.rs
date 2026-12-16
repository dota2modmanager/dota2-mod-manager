//! Settings, "General" (renderer/settings/ThemesBlock.tsx, views/settings.ts language): the app's
//! language and its themes. Left out until this window has them: the scale, and starting with the
//! system and hiding in the tray.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString};
use serde_json::json;

use super::settings::{row, row_wide, section};
use super::widgets::Choice;
use crate::chrome::ToastKind;
use crate::icons::icon;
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
            row(L!("Язык"), "").child(self.dropdown("uiLangSelect", "translate", &self.settings.ui_lang.clone(), None, None, langs, |this, v, cx| this.apply_language(v, cx), cx)),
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
        s = s.child(
            row_wide(L!("Тема окна"), L!("Цвета всего приложения. Маскот в заголовке тоже переключает их по кругу."))
                .child(div().flex().flex_wrap().gap(px(8.)).children(cards)),
        );
        s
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
    fn a_theme_is_named_as_the_settings_show_it() {
        assert_eq!(theme_name("sunset"), L!("Закат"));
        assert_eq!(theme_name("rgb"), "RGB");
    }
}
