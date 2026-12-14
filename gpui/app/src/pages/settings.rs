//! Settings (renderer/views/settings.ts): `settings:get`, and each switch saved with `settings:set`.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString};
use serde_json::json;

use crate::theme::*;
use crate::Shell;

fn card(title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded_xl()
        .bg(surface())
        .border_1()
        .border_color(border())
        .child(
            div()
                .px_5()
                .pt_4()
                .pb_2()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(faint())
                .child(title.to_uppercase()),
        )
}

fn row(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    div()
        .px_5()
        .py_3()
        .flex()
        .items_center()
        .gap_4()
        .border_t_1()
        .border_color(border())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label.into()))
                .child(div().text_size(px(13.)).text_color(muted()).child(hint.into())),
        )
}

fn value(v: impl Into<SharedString>) -> Div {
    div()
        .px_3()
        .h(px(30.))
        .flex()
        .items_center()
        .rounded_full()
        .bg(surface_solid())
        .border_1()
        .border_color(border())
        .text_size(px(13.))
        .child(v.into())
}

impl Shell {
    pub fn settings_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;
        let path = s.game_path.clone().or_else(|| self.dota_path.clone()).unwrap_or_else(|| "not set".into());

        let mut behaviour = card("Behaviour");
        for (ix, t) in s.toggles.iter().enumerate() {
            let (key, on) = (t.key, t.on);
            behaviour = behaviour.child(
                row(t.label, t.hint).child(
                    div()
                        .id(("toggle", ix))
                        .cursor_pointer()
                        .child(switch(on))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.call("settings:set", vec![json!(key), json!(!on)], cx, |this, _, cx| this.load_settings(cx));
                        })),
                ),
            );
        }

        div()
            .id("settings")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(px(820.))
                    .mx_auto()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child("Settings"))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(faint())
                            .child("The same settings as the Electron app: a change here is a change there."),
                    )
                    .child(
                        card("Game")
                            .child(
                                row("Dota 2 folder", "Where the mods are installed").child(
                                    div()
                                        .max_w(px(380.))
                                        .font_family(MONO)
                                        .text_size(px(12.))
                                        .text_color(muted())
                                        .truncate()
                                        .child(path),
                                ),
                            )
                            .child(row("Game language", "The voice and text folder mods are written into").child(value(s.game_lang.clone())))
                            .child(
                                row("Reload the catalog", "Fetch the signed catalog again").child(
                                    pill_button("Refresh")
                                        .id("refresh")
                                        .on_click(cx.listener(|this, _, _, cx| this.load_catalog(true, cx))),
                                ),
                            ),
                    )
                    .child(
                        card("Appearance")
                            .child(row("Interface language", "The app's own words").child(value(s.ui_lang.clone())))
                            .child(row("Colours", "Picked by clicking the hero beside the logo").child(value(s.theme.clone())))
                            .child(row("Interface scale", "Ctrl + wheel over a panel scales it").child(value(format!("{:.0}%", s.ui_scale * 100.)))),
                    )
                    .child(behaviour),
            )
    }
}
