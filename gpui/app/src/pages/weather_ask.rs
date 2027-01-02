//! A weather or a terrain picked with the item table off. No file of a mod can bring one: it goes on with a map
//! built for it ("Своя карта") or through the item table. The window says what each way takes, and
//! the player picks.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

use super::widgets::{btn, Btn, Size};
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// The card pressed under "Погода" or "Ландшафт": its place in the items, the item and its style.
#[derive(Clone)]
pub struct WeatherAsk {
    pub slot_ix: usize,
    pub id: String,
    pub style: usize,
    pub terrain: bool,
}

impl Shell {
    pub(super) fn ask_weather(&mut self, ask: WeatherAsk, cx: &mut Context<Self>) {
        self.preset_ui.weather_ask = Some(ask);
        cx.notify();
    }

    pub fn close_weather_ask(&mut self, cx: &mut Context<Self>) {
        self.preset_ui.weather_ask = None;
        cx.notify();
    }

    fn weather_by_map(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.preset_ui.weather_ask.take() else { return };
        self.map_with(ask.terrain, ask.id, cx);
    }

    /// The table has a question of its own, with what it changes in the game's files.
    fn weather_by_table(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.preset_ui.weather_ask.take() else { return };
        self.allow_item_table(cx, move |this, yes, cx| {
            if yes {
                this.wear_in(ask.slot_ix, ask.id, ask.style, cx);
            }
        });
        cx.notify();
    }

    pub fn weather_ask_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let terrain = self.preset_ui.weather_ask.as_ref()?.terrain;
        let way = |id: &'static str, ic: &'static str, title: String, text: String| {
            div()
                .id(id)
                .flex()
                .items_start()
                .gap(px(16.))
                .p(px(16.))
                .rounded(px(RADIUS_SM))
                .bg(surface())
                .border_1()
                .border_color(border())
                .cursor_pointer()
                .hover(|s| s.border_color(primary()).bg(bg_elev()))
                .child(icon(ic, 24.).text_color(primary()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(TEXT_MD)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(
                            div()
                                .text_size(px(TEXT_SM))
                                .line_height(gpui::relative(1.5))
                                .text_color(muted())
                                .child(text),
                        ),
                )
        };
        let by_map = way(
            "weatherMap",
            "landscape",
            L!("Собрать свою карту"),
            if terrain {
                L!("Приложение соберёт карту с этим ландшафтом и поставит её модом. Файлы самой игры не меняются.")
            } else {
                L!("Приложение соберёт карту с этой погодой и поставит её модом. Файлы самой игры не меняются.")
            },
        );
        let by_table = way(
            "weatherTable",
            "table_rows",
            L!("Включить таблицу предметов"),
            L!("Карту собирать не надо, и заработают остальные виды из игры. Приложение впишет свою папку в два файла игры."),
        );
        Some(
            crate::toast_tray::covering()
                .id("weatherOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.close_weather_ask(cx)))
                .child(
                    div()
                        .id("weatherBox")
                        .w(px(520.))
                        .pt(px(24.))
                        .px(px(26.))
                        .pb(px(20.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(win_edge())
                        .rounded(px(RADIUS_LG))
                        .shadow(win_light())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .font_family(HEAD)
                                .text_size(px(TEXT_LG))
                                .font_weight(FontWeight::BOLD)
                                .child(if terrain { L!("Как поставить ландшафт") } else { L!("Как поставить погоду") }),
                        )
                        .child(
                            div()
                                .mt(px(8.))
                                .mb(px(16.))
                                .text_size(px(TEXT_SM))
                                .line_height(gpui::relative(1.65))
                                .text_color(muted())
                                .child(if terrain {
                                    L!("Ландшафт это целая карта, поэтому обычным модом его не поставить. Есть два способа:")
                                } else {
                                    L!("Погода живёт в самой карте, поэтому обычным модом её не поставить. Есть два способа:")
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(by_map.on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.weather_by_map(cx)
                                })))
                                .child(by_table.on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.weather_by_table(cx)
                                }))),
                        )
                        .child(
                            div().mt(px(16.)).flex().justify_end().child(
                                btn("weatherNo", Btn::Plain, Size::Md, None, L!("Отмена"))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_weather_ask(cx))),
                            ),
                        ),
                )
                .into_any_element(),
        )
    }
}
