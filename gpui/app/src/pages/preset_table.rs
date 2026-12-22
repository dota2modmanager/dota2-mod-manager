//! The item table, asked for where it is needed (renderer/ui/game-files.ts allowItemTable and
//! itemTableDialog, styles/modal.css .safe-box). One window said in full: what for, which two
//! files, how it comes back, and the part nobody can promise. A "not now" still lets the mods go
//! on; the answer is kept in settings.schemaPatch and Settings takes it back.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::json;

use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

pub type TableThen = Box<dyn FnOnce(&mut Shell, bool, &mut Context<Shell>)>;

/// The question open over the window, with what runs after the answer (allowItemTable's caller).
pub struct TableAsk {
    pub then: TableThen,
}

impl Shell {
    /// ui/game-files.ts allowItemTable: true when the game will read the item table, allowed
    /// already or allowed just now. `then` runs either way; a refusal still applies the mods.
    pub fn allow_item_table(&mut self, cx: &mut Context<Self>, then: impl FnOnce(&mut Shell, bool, &mut Context<Self>) + 'static) {
        if self.settings.schema_patch {
            then(self, true, cx);
            return;
        }
        if !self.settings.dota_path_valid {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            then(self, false, cx);
            return;
        }
        self.preset_ui.table_ask = Some(TableAsk { then: Box::new(then) });
        cx.notify();
    }

    /// ui/game-files.ts setItemTable(true) or the "not now": the answer, then the caller's work.
    pub fn answer_table(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(ask) = self.preset_ui.table_ask.take() else { return };
        if yes {
            self.call("patch:setEnabled", vec![json!(true)], cx, move |this, r, cx| {
                match r {
                    Ok(_) => {
                        this.settings.schema_patch = true;
                        this.toast(L!("Готово: виды из игры и эффекты модов работают"), ToastKind::Ok, cx);
                        (ask.then)(this, true, cx);
                    }
                    Err(e) => {
                        this.toast(e, ToastKind::Error, cx);
                        (ask.then)(this, false, cx);
                    }
                }
                this.load_library(cx);
            });
        } else {
            (ask.then)(self, false, cx);
        }
        cx.notify();
    }

    /// modal.css .safe-box: the one dialog that has to be read rather than clicked through.
    pub fn preset_table_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.preset_ui.table_ask.as_ref()?;
        let file = |name: &str, what: String| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(RADIUS_XS))
                        .bg(bg_elev())
                        .font_family("Consolas")
                        .text_size(px(TEXT_XS))
                        .text_color(primary())
                        .child(name.to_string()),
                )
                .child(div().flex_1().text_size(px(TEXT_SM)).text_color(muted()).child(what))
        };
        Some(
            div()
                .id("tableOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.answer_table(false, cx)))
                .child(
                    div()
                        .id("tableBox")
                        .w(px(600.))
                        .max_h(px(760.))
                        .overflow_y_scroll()
                        .pt(px(24.))
                        .px(px(26.))
                        .pb(px(20.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.), shadow_of(alpha(primary(), 0.10), 0., 0., 50.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .font_family(HEAD)
                                .text_size(px(TEXT_LG))
                                .font_weight(FontWeight::BOLD)
                                .line_height(gpui::relative(1.25))
                                .mb(px(24.))
                                .child(L!("Включить виды из игры и эффекты")),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_SM))
                                .line_height(gpui::relative(1.65))
                                .text_color(muted())
                                .child(L!("Предметы героев ставятся файлами и таблицы не просят. Она нужна для остального: видов из игры вроде погоды и курьеров, эффектов модов и тех частей предметов, которые файлом не передать. Чтобы Dota её прочитала, приложение впишет свою папку в два файла игры:")),
                        )
                        .child(
                            div()
                                .mt(px(12.))
                                .px(px(16.))
                                .py(px(12.))
                                .rounded(px(RADIUS_SM))
                                .bg(surface())
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(file("gameinfo_branchspecific.gi", L!("+ строка с папкой модов")))
                                .child(file("dota.signatures", L!("+ подпись изменённого файла"))),
                        )
                        .child(
                            div()
                                .mt(px(16.))
                                .text_size(px(TEXT_SM))
                                .line_height(gpui::relative(1.65))
                                .text_color(faint())
                                .child(L!("Спрашиваем один раз. Оригиналы сохраняются: в настройках, раздел «Файлы игры», они возвращаются байт в байт. После обновления Dota приложение впишет правку заново само.")),
                        )
                        .child(
                            div()
                                .mt(px(16.))
                                .px(px(16.))
                                .py(px(12.))
                                .rounded(px(RADIUS_SM))
                                .border_1()
                                .border_color(alpha(warning(), 0.32))
                                .bg(alpha(warning(), 0.11))
                                .flex()
                                .items_start()
                                .gap(px(12.))
                                .child(icon("warning", 18.).text_color(warning()))
                                .child(
                                    div()
                                        .flex_1().min_w_0()
                                        .text_size(px(TEXT_SM))
                                        .line_height(gpui::relative(1.65))
                                        .text_color(muted())
                                        .child(L!("Правку файлов игры в моддинге Dota считают небезопасной. За 8+ лет мы не знаем ни одного бана за это. Гарантий всё равно не даём.")),
                                ),
                        )
                        .child(
                            div()
                                .mt(px(24.))
                                .flex()
                                .justify_end()
                                .gap(px(10.))
                                .child(btn("tableNo", Btn::Plain, Size::Md, None, L!("Не сейчас")).on_click(cx.listener(|this, _, _, cx| this.answer_table(false, cx))))
                                .child(btn("tableYes", Btn::Primary, Size::Md, None, L!("Включить")).on_click(cx.listener(|this, _, _, cx| this.answer_table(true, cx)))),
                        ),
                )
                .into_any_element(),
        )
    }
}
