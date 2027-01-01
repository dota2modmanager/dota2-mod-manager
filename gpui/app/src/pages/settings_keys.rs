//! Settings, "Keys": every action the keyboard has (hotkeys.rs) and the keys that do it. A press on
//! the keys asks for new ones, and the next press is taken for them (section_keys.rs).

use gpui::{div, prelude::*, px, Context, Div, FontWeight, Keystroke, SharedString};
use serde_json::json;

use super::settings::{hint_line, section};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::hotkeys::{pressed, written, Do, Hotkeys};
use crate::theme::*;
use crate::{L, Shell};

/// Two columns of actions from this width of the section, px.
const TWO_FROM: f32 = 640.;

impl Shell {
    pub fn settings_keys(&mut self, body_w: f32, cx: &mut Context<Self>) -> Div {
        let mac = cfg!(target_os = "macos");
        let inner = body_w - 50.;
        let cell_w = if body_w >= TWO_FROM { (inner - 32.) / 2. } else { inner };
        let asked = self.set_ui.key_asked;
        let cells = Do::ALL.map(|what| {
            let keys = self.settings.hotkeys.of(what);
            let asking = asked == Some(what);
            let words = match keys {
                _ if asking => L!("Нажми клавиши…"),
                "" => L!("Не задано"),
                keys => written(keys, mac),
            };
            div()
                .w(px(cell_w))
                .h(px(40.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(what.label()))
                .child(
                    btn(SharedString::from(format!("key-{}", what.id())), if asking { Btn::Primary } else { Btn::Plain }, Size::Sm, None, words)
                        .min_w(px(96.))
                        .when(keys.is_empty() && !asking, |d| d.text_color(faint()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            // a search still focused would take the keys as its own
                            window.blur(cx);
                            this.set_ui.key_asked = (this.set_ui.key_asked != Some(what)).then_some(what);
                            cx.notify();
                        })),
                )
        });
        section("keyboard", L!("Клавиши"))
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(24.))
                    .child(div().flex_1().min_w_0().child(hint_line(L!("Нажми на сочетание и введи новое. Backspace убирает его, Esc оставляет прежнее.").into())))
                    .when(self.settings.hotkeys.changed(), |d| {
                        d.child(btn("keysReset", Btn::Plain, Size::Sm, None, L!("Сбросить")).on_click(cx.listener(|this, _, _, cx| this.keep_hotkeys(Hotkeys::default(), cx))))
                    }),
            )
            .child(div().py(px(8.)).flex().flex_wrap().gap_x(px(32.)).children(cells))
    }

    /// The press that answers "Press the keys": true while one was asked for, and it goes no further.
    pub fn key_answered(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(what) = self.set_ui.key_asked else { return false };
        if self.page != crate::Page::Settings {
            self.set_ui.key_asked = None;
            return false;
        }
        let keys = match k.key.as_str() {
            "escape" => {
                self.set_ui.key_asked = None;
                cx.notify();
                return true;
            }
            "backspace" => String::new(),
            _ => match pressed(k, cfg!(target_os = "macos")) {
                Some(keys) => keys,
                None => {
                    self.toast(L!("Эти клавиши заняты самим окном или печатают текст. Добавь Ctrl или Alt либо возьми F1-F12."), ToastKind::Info, cx);
                    return true;
                }
            },
        };
        self.set_ui.key_asked = None;
        let mut all = self.settings.hotkeys.clone();
        let lost = all.give(what, &keys);
        self.keep_hotkeys(all, cx);
        if let Some(lost) = lost {
            self.toast(L!("Раньше это сочетание было у «{0}», теперь у него нет клавиш", lost.label()), ToastKind::Info, cx);
        }
        true
    }

    fn keep_hotkeys(&mut self, keys: Hotkeys, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.settings.hotkeys, keys);
        let value = self.settings.hotkeys.to_json();
        self.call("settings:set", vec![json!("hotkeys"), value], cx, move |this, r, cx| {
            if let Err(e) = r {
                this.settings.hotkeys = before;
                this.toast(e, ToastKind::Error, cx);
            }
        });
        cx.notify();
    }
}
