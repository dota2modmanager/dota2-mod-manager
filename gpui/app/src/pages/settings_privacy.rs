//! Settings, "Privacy" (renderer/settings/PrivacyBlock.tsx, core/adult.ts, SettingsScreen.tsx):
//! the anonymous statistics and the exact ping, the install number, crash reports, the download
//! count, the adult mods the catalog hides until asked, and the Discord status.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::json;

use super::settings::{row, section};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::i18n::plural;
use crate::theme::*;
use crate::{L, Shell};

impl Shell {
    pub fn settings_privacy(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("shield", L!("Приватность"));

        // the anonymous statistics (PrivacyBlock.tsx telemetry)
        let tel = self.set_ui.telemetry_on;
        s = s.child(
            row(L!("Анонимная статистика"), L!("Раз в день: версия, система, язык, сколько модов и какие из каталога, какими функциями пользовались. Без имени, Discord ID, путей и названий твоих модов.")).child(
                div()
                    .id("telemetryToggle")
                    .cursor_pointer()
                    .child(toggle_sw(tel, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_telemetry(!tel, cx))),
            ),
        );
        let ping_open = self.set_ui.ping_open;
        s = s.child(
            row(L!("Что отправляется"), L!("Ровно тот JSON, который уйдёт следующим.")).child(
                btn("telemetryShowBtn", Btn::Plain, Size::Sm, Some("data_object"), L!("Показать")).on_click(cx.listener(|this, _, _, cx| this.toggle_ping(cx))),
            ),
        );
        // the exact ping, shown in place (ui/telemetry.ts showPing opens a box; here it folds open)
        if ping_open && !self.set_ui.ping_text.is_empty() {
            s = s.child(
                div()
                    .px(px(18.))
                    .pb(px(11.))
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(RADIUS_SM))
                            .bg(bg_elev())
                            .border_1()
                            .border_color(border())
                            .font_family(MONO)
                            .text_size(px(12.))
                            .text_color(muted())
                            .child(self.set_ui.ping_text.clone()),
                    ),
            );
        }
        s = s.child(
            row(L!("Номер установки"), L!("Случайный, ни к чему не привязан. Новый номер отвязывает всё, что уже отправлено.")).child(
                btn("telemetryNewIdBtn", Btn::Plain, Size::Sm, Some("autorenew"), L!("Сменить")).on_click(cx.listener(|this, _, window, cx| this.new_install_id(window, cx))),
            ),
        );

        // crash reports without asking (PrivacyBlock.tsx crashAutoSend)
        let crash = self.settings.toggles.iter().find(|t| t.key == "crashAutoSend").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(L!("Отчёты о падениях без вопроса"), L!("Если приложение упадёт, при следующем запуске уйдёт короткий отчёт: текст ошибки, версия, система, моды из каталога и конец журнала без путей к твоей папке. Выключишь - будем спрашивать.")).child(
                div()
                    .id("crashAutoSendToggle")
                    .cursor_pointer()
                    .child(toggle_sw(crash, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("crashAutoSend", !crash, cx))),
            ),
        );

        // the download count (PrivacyBlock.tsx countDownloads)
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

        // the adult mods (core/adult.ts): hidden until the user says they are 18
        let adult = self.settings.show_adult;
        let n = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).filter(|m| m.adult()).count();
        let hint = if n > 0 {
            L!("{0} с откровенными моделями героев. Включая, ты подтверждаешь, что тебе есть 18 лет.", format!("{n} {}", plural(n as i64, "мод", "мода", "модов")))
        } else {
            L!("Включая, ты подтверждаешь, что тебе есть 18 лет.")
        };
        s = s.child(
            row(L!("Моды 18+"), hint).child(
                div()
                    .id("adultToggle")
                    .cursor_pointer()
                    .child(toggle_sw(adult, false))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.show_adult = !adult;
                        this.call("settings:set", vec![json!("showAdult"), json!(!adult)], cx, move |this, r, cx| match r {
                            Ok(_) => this.load_settings(cx),
                            Err(e) => {
                                this.settings.show_adult = adult;
                                this.toast(e, ToastKind::Error, cx);
                            }
                        });
                    })),
            ),
        );

        // the Discord status (SettingsScreen.tsx presence)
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
