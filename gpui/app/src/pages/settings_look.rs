//! Settings, "General" (renderer/settings/SettingsScreen.tsx `general`, BackgroundBlock.tsx,
//! ui/chrome.ts scale, views/settings.ts language): language, interface scale, start with system /
//! hide in tray, Discord presence, and beta builds for eligible testers.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::json;

use super::settings::{row, row_first, row_more, section};
use super::widgets::{btn, toggle_sw, Btn, Choice, Size};
use crate::chrome::ToastKind;
use crate::theme::*;
use crate::{L, Shell};

/// ui/chrome.ts SCALE_MIN / SCALE_MAX: 70% to 250% in steps of 5%.
const SCALE_MIN: i32 = 70;
const SCALE_MAX: i32 = 250;

pub fn clamp_scale(pct: i32) -> i32 {
    let snapped = ((pct as f32) / 5.).round() as i32 * 5;
    snapped.clamp(SCALE_MIN, SCALE_MAX)
}

fn scale_part(pct: i32) -> f32 {
    ((clamp_scale(pct) - SCALE_MIN) as f32 / (SCALE_MAX - SCALE_MIN) as f32).clamp(0., 1.)
}

fn part_to_scale(part: f32) -> i32 {
    let raw = SCALE_MIN as f32 + part.clamp(0., 1.) * (SCALE_MAX - SCALE_MIN) as f32;
    clamp_scale(raw.round() as i32)
}

impl Shell {
    pub fn settings_look(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("tune", L!("Основное"));

        // 1. Language (SettingsScreen.tsx `uiLangSelect`, views/settings.ts language)
        let langs = vec![
            Choice { value: "en".into(), label: "English".into() },
            Choice { value: "ru".into(), label: "Русский".into() },
            Choice { value: "zh-CN".into(), label: "简体中文".into() },
        ];
        s = s.child(
            row_first(L!("Язык"), "").child(self.dropdown("uiLangSelect", "translate", &self.settings.ui_lang.clone(), None, None, langs, |this, v, cx| this.apply_language(v, cx), cx)),
        );

        // 2. Interface scale (SettingsScreen.tsx Scale, controls.css `.scale-ctl`), Ctrl with + - 0 too
        let pct = self.set_ui.scale_pct;
        let slider = div().w(px(160.)).child(self.slider("masterRange", scale_part(pct), false, cx, |this, part, done, cx| {
            let next = part_to_scale(part);
            this.set_ui.scale_pct = next;
            if done {
                this.set_scale(next, cx);
            }
        }));
        let scale_ctl = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(10.))
            .child(btn("masterDown", Btn::Plain, Size::Sm, Some("remove"), "").px(px(9.)).on_click(cx.listener(|this, _, _, cx| this.step_scale(Some(-5), cx))))
            .child(slider)
            .child(div().min_w(px(46.)).text_size(px(12.5)).text_color(muted()).flex().justify_center().child(format!("{pct}%")))
            .child(btn("masterUp", Btn::Plain, Size::Sm, Some("add"), "").px(px(9.)).on_click(cx.listener(|this, _, _, cx| this.step_scale(Some(5), cx))))
            .child(btn("masterReset", Btn::Plain, Size::Sm, None, L!("Сбросить")).on_click(cx.listener(|this, _, _, cx| this.step_scale(None, cx))));
        s = s.child(row(L!("Масштаб"), "").child(scale_ctl));

        // 3. Start with OS and hide in tray (BackgroundBlock.tsx)
        let bg_on = self.settings.toggles.iter().find(|t| t.key == "runInBackground").map(|t| t.on).unwrap_or(true);
        let (bg_label, bg_more_text) = if cfg!(target_os = "macos") {
            (
                L!("Открывать при входе в систему и прятать в строку меню"),
                L!("Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение открывается без окна при входе в macOS, а красная кнопка прячет его в строку меню: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно из меню его значка в строке меню."),
            )
        } else {
            (
                L!("Запускать вместе с Windows и сворачивать в трей"),
                L!("Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение стартует вместе с Windows без окна, а крестик прячет его в трей: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно правым кликом по значку в трее."),
            )
        };
        let bg_more = self.more("backgroundMore", bg_more_text, cx);
        s = s.child(
            row_more(bg_label, "", Some(bg_more)).child(
                div()
                    .id("backgroundToggle")
                    .cursor_pointer()
                    .child(toggle_sw(bg_on, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("runInBackground", !bg_on, cx))),
            ),
        );

        // 4. No motion while another program is in front (rest.rs)
        let rest = self.settings.toggles.iter().find(|t| t.key == "restUnfocused").is_none_or(|t| t.on);
        s = s.child(
            row(L!("Останавливать анимации, когда окно не в фокусе"), L!("Пока ты в другой программе или в игре, 3D-превью, ролики и анимации замирают и не нагружают компьютер.")).child(
                div()
                    .id("restToggle")
                    .cursor_pointer()
                    .child(toggle_sw(rest, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("restUnfocused", !rest, cx))),
            ),
        );

        // 5. Discord status (SettingsScreen.tsx `presenceToggle`)
        let presence = self.settings.toggles.iter().find(|t| t.key == "discordPresence").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(L!("Показывать в Discord, что ты в Mod Manager"), L!("В самом Discord для этого включено «Отображать текущую активность как статус».")).child(
                div()
                    .id("presenceToggle")
                    .cursor_pointer()
                    .child(toggle_sw(presence, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("discordPresence", !presence, cx))),
            ),
        );

        // 6. Beta builds, offered only to accounts on the signed tester list (SettingsScreen.tsx `betaToggle`)
        if self.set_ui.beta.eligible {
            let on = self.set_ui.beta.on;
            let more = self.more(
                "betaMore",
                L!("Твой аккаунт в списке тестеров: приложение будет обновляться до сборок, которых ещё нет у остальных. Выйдешь из Discord, и оно вернётся на обычные."),
                cx,
            );
            s = s.child(
                row_more(L!("Бета-версии"), "", Some(more)).child(
                    div()
                        .id("betaToggle")
                        .cursor_pointer()
                        .child(toggle_sw(on, false))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_beta(!on, cx))),
                ),
            );
        }
        s
    }

    fn step_scale(&mut self, delta: Option<i32>, cx: &mut Context<Self>) {
        let next = match delta {
            Some(d) => clamp_scale(self.set_ui.scale_pct + d),
            None => 100,
        };
        self.set_scale(next, cx);
    }

    /// The window at another scale, from here and from the keys (section_keys.rs).
    pub fn set_scale(&mut self, pct: i32, cx: &mut Context<Self>) {
        let pct = clamp_scale(pct);
        self.set_ui.scale_pct = pct;
        let factor = f64::from(pct) / 100.;
        crate::zoom::set(factor as f32, cx);
        self.save_zoom(factor, cx);
        cx.notify();
    }

    /// Saves `uiScale` in settings.json via `ui:setZoom` (owner_app.rs).
    pub fn save_zoom(&mut self, factor: f64, cx: &mut Context<Self>) {
        self.call("ui:setZoom", vec![json!(factor)], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
        });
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
                this.relocalize(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        cx.notify();
    }

    fn set_beta(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_ui.beta.on = on;
        self.call("beta:set", vec![json!(on)], cx, move |this, r, cx| match r {
            Ok(v) => {
                this.set_ui.beta = super::settings::Beta { eligible: v["eligible"].as_bool().unwrap_or(false), on: v["on"].as_bool().unwrap_or(false) };
                this.toast(if this.set_ui.beta.on { L!("Бета-версии включены") } else { L!("Бета-версии выключены") }, ToastKind::Ok, cx);
            }
            Err(e) => {
                this.set_ui.beta.on = !on;
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_clamps_and_snaps_to_five_percent_steps() {
        assert_eq!(clamp_scale(50), 70);
        assert_eq!(clamp_scale(300), 250);
        assert_eq!(clamp_scale(102), 100);
        assert_eq!(clamp_scale(103), 105);
        assert_eq!(part_to_scale(0.), 70);
        assert_eq!(part_to_scale(1.), 250);
        assert_eq!(part_to_scale(scale_part(100)), 100);
    }
}
