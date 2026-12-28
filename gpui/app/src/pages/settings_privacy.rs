//! Settings, "Privacy" (renderer/settings/PrivacyBlock.tsx): anonymous statistics and its JSON
//! preview, install ID reset, automatic crash reports, and download counter.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::json;

use super::settings::{row, row_first, section};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::theme::*;
use crate::{L, Shell};

impl Shell {
    pub fn settings_privacy(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("shield", L!("Приватность"));

        // 1. Anonymous statistics (PrivacyBlock.tsx telemetry)
        let tel = self.set_ui.telemetry_on;
        s = s.child(
            row_first(L!("Анонимная статистика"), L!("Раз в день: версия, система, язык, сколько модов и какие из каталога, какими функциями пользовались. Без имени, Discord ID, путей и названий твоих модов.")).child(
                div()
                    .id("telemetryToggle")
                    .cursor_pointer()
                    .child(toggle_sw(tel, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_telemetry(!tel, cx))),
            ),
        );

        // 2. Preview of the exact ping JSON
        let ping_open = self.set_ui.ping_open;
        s = s.child(
            row(L!("Что отправляется"), L!("Ровно тот JSON, который уйдёт следующим.")).child(
                btn("telemetryShowBtn", Btn::Plain, Size::Sm, Some("data_object"), L!("Показать")).on_click(cx.listener(|this, _, _, cx| this.toggle_ping(cx))),
            ),
        );
        if ping_open && !self.set_ui.ping_text.is_empty() {
            s = s.child(
                div()
                    .pb(px(12.))
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(RADIUS_SM))
                            .bg(bg_elev())
                            .border_1()
                            .border_color(border())
                            .font_family(mono())
                            .text_size(px(12.))
                            .text_color(muted())
                            .child(self.set_ui.ping_text.clone()),
                    ),
            );
        }

        // 3. Install number reset
        s = s.child(
            row(L!("Номер установки"), L!("Случайный, ни к чему не привязан. Новый номер отвязывает всё, что уже отправлено.")).child(
                btn("telemetryNewIdBtn", Btn::Plain, Size::Sm, Some("autorenew"), L!("Сменить")).on_click(cx.listener(|this, _, window, cx| this.new_install_id(window, cx))),
            ),
        );

        // 4. Crash reports without asking (PrivacyBlock.tsx crashAutoSend)
        let auto_crash = self.settings.toggles.iter().find(|t| t.key == "crashAutoSend").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(
                L!("Отчёты о падениях без вопроса"),
                L!("Если приложение упадёт, при следующем запуске уйдёт короткий отчёт: текст ошибки, версия, система, моды из каталога и конец журнала без путей к твоей папке. Выключишь - будем спрашивать."),
            )
            .child(
                div()
                    .id("crashAutoSendToggle")
                    .cursor_pointer()
                    .child(toggle_sw(auto_crash, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("crashAutoSend", !auto_crash, cx))),
            ),
        );

        // 5. Download count (PrivacyBlock.tsx countDownloads)
        let count = self.settings.toggles.iter().find(|t| t.key == "countDownloads").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(L!("Считать мои скачивания"), L!("Когда ставишь мод из каталога, приложение сообщает счётчику каталога его название, и больше ничего. Из этого счётчика и цифры скачиваний на карточках.")).child(
                div()
                    .id("countDownloadsToggle")
                    .cursor_pointer()
                    .child(toggle_sw(count, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("countDownloads", !count, cx))),
            ),
        );
        s
    }

    fn set_telemetry(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_ui.telemetry_on = on;
        self.call("settings:set", vec![json!("telemetry"), json!(on)], cx, move |this, r, cx| match r {
            Ok(_) => this.load_settings_screen(cx),
            Err(e) => {
                this.set_ui.telemetry_on = !on;
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    /// ui/telemetry.ts showPing: the exact JSON that would go next, folded open in place.
    fn toggle_ping(&mut self, cx: &mut Context<Self>) {
        self.set_ui.ping_open = !self.set_ui.ping_open;
        if self.set_ui.ping_open {
            self.call("telemetry:preview", vec![], cx, |this, r, cx| match r {
                Ok(v) => {
                    this.set_ui.ping_text = serde_json::to_string_pretty(&v["ping"]).unwrap_or_default();
                    cx.notify();
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        }
        cx.notify();
    }

    /// PrivacyBlock.tsx newId: asked once, then a fresh install number.
    fn new_install_id(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let d = Dialog::confirm(
            L!("Сменить номер установки? Всё, что уже отправлено, больше нельзя будет связать с этим компьютером."),
            L!("Сменить"),
            false,
            |this, cx| {
                this.call("telemetry:newId", vec![], cx, |this, r, cx| match r {
                    Ok(_) => this.toast(L!("Номер установки сменён"), ToastKind::Ok, cx),
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                });
            },
        );
        self.open_dialog(d, window, cx);
    }
}
