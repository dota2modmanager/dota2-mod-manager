//! My mods (renderer/views/library.ts, styles/library.css): the installed mods as `mods:list`
//! has them. The switches and Delete go through the core into the game; the ticks are the window's.

use gpui::{div, prelude::*, px, uniform_list, Context, FontWeight};
use serde_json::json;

use crate::theme::*;
use crate::Shell;

const ROW_H: f32 = 68.;

fn checkbox(on: bool) -> gpui::Div {
    div()
        .size(px(18.))
        .flex_none()
        .rounded(px(5.))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .when(on, |d| d.bg(primary()).border_color(primary()).text_color(on_primary()).child("✓"))
        .when(!on, |d| d.border_color(border_strong()))
}

impl Shell {
    pub fn my_mods_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.installed.len();
        let on = self.installed.iter().filter(|m| m.enabled).count();
        let all_picked = total > 0 && self.installed.iter().all(|m| m.picked);
        let shown = self.library_rows().len();

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .px_6()
            .pt_6()
            .gap_4()
            .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child("My mods"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(200.))
                            .h(px(32.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded_full()
                            .bg(surface())
                            .border_1()
                            .border_color(border())
                            .child(self.library_input.clone()),
                    )
                    .child(div().text_size(px(13.)).text_color(muted()).child(match self.slots {
                        Some((used, ceil)) => format!("{total} mods · {on} on · {used}/{ceil} slots"),
                        None => format!("{total} mods · {on} on"),
                    }))
                    .child(div().flex_1())
                    .child(pill_button("Import VPK").id("import-vpk"))
                    .child(pill_button("Import folder").id("import-folder")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_1()
                    .text_size(px(13.))
                    .child(
                        div()
                            .id("select-all")
                            .flex()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(checkbox(all_picked))
                            .child("Select all")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.installed.iter_mut().for_each(|m| m.picked = !all_picked);
                                cx.notify();
                            })),
                    )
                    .child(div().text_color(faint()).child("Tick mods to combine them into a pack or manage in bulk"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("enable-all")
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .hover(|s| s.text_color(primary()))
                            .child("Enable all")
                            .on_click(cx.listener(|this, _, _, cx| this.set_all(true, cx))),
                    )
                    .child(
                        div()
                            .id("disable-all")
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .hover(|s| s.text_color(primary()))
                            .child("Disable all")
                            .on_click(cx.listener(|this, _, _, cx| this.set_all(false, cx))),
                    ),
            )
            .when(total == 0, |d| {
                d.child(div().pt_6().text_color(faint()).child("No mods installed yet."))
            })
            .child(
                uniform_list(
                    "installed",
                    shown,
                    cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                        let rows = this.library_rows();
                        range
                            .map(|row| {
                                let ix = rows[row];
                                let preview = this.installed[ix].preview.clone();
                                let thumb = this.cover(preview.as_deref(), cx);
                                let m = &this.installed[ix];
                                let confirming = this.confirm_delete.as_deref() == Some(m.id.as_str());
                                div().h(px(ROW_H)).pb_2().child(
                                    div()
                                        .h_full()
                                        .px_4()
                                        .flex()
                                        .items_center()
                                        .gap_4()
                                        .rounded_xl()
                                        .bg(surface())
                                        .border_1()
                                        .border_color(border())
                                        .when(!m.enabled, |d| d.opacity(0.6))
                                        .child(
                                            div()
                                                .id(("pick", ix))
                                                .cursor_pointer()
                                                .child(checkbox(m.picked))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.installed[ix].picked ^= true;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .w(px(68.))
                                                .h(px(38.))
                                                .flex_none()
                                                .rounded_md()
                                                .overflow_hidden()
                                                .child(thumb),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .child(div().font_weight(FontWeight::BOLD).truncate().child(m.name.clone()))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .gap_2()
                                                        .text_size(px(12.))
                                                        .text_color(muted())
                                                        .child(m.sub.clone())
                                                        .child(div().font_family(MONO).text_color(faint()).child(m.pak.clone())),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id(("enable", ix))
                                                .cursor_pointer()
                                                .child(switch(m.enabled))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let m = &this.installed[ix];
                                                    let args = vec![json!(m.id), json!(!m.enabled)];
                                                    this.call("mods:setEnabled", args, cx, |this, _, cx| this.load_library(cx));
                                                })),
                                        )
                                        .child(
                                            div()
                                                .id(("delete", ix))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(surface_hover()))
                                                .h(px(28.))
                                                .px_3()
                                                .flex()
                                                .items_center()
                                                .rounded_full()
                                                .bg(surface())
                                                .border_1()
                                                .border_color(border())
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(danger())
                                                .child(if confirming { "Delete?" } else { "Delete" })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let id = this.installed[ix].id.clone();
                                                    // the first press asks, the second removes it from the game
                                                    if this.confirm_delete.as_deref() != Some(id.as_str()) {
                                                        this.confirm_delete = Some(id);
                                                        cx.notify();
                                                        return;
                                                    }
                                                    this.confirm_delete = None;
                                                    this.call("mods:remove", vec![json!(id)], cx, |this, _, cx| this.load_library(cx));
                                                })),
                                        ),
                                )
                            })
                            .collect()
                    }),
                )
                .flex_1(),
            )
    }
}

impl Shell {
    /// The rows My mods lists: every mod, or those its search finds by name, hero or category.
    fn library_rows(&self) -> Vec<usize> {
        (0..self.installed.len())
            .filter(|&ix| {
                let m = &self.installed[ix];
                crate::data::matches(&self.library_query, &format!("{} {}", m.name, m.sub))
            })
            .collect()
    }

    /// Enable all / Disable all: the ticked mods when some are ticked, every mod otherwise.
    fn set_all(&mut self, on: bool, cx: &mut Context<Self>) {
        let picked: Vec<&str> = self.installed.iter().filter(|m| m.picked).map(|m| m.id.as_str()).collect();
        let ids: Vec<&str> = if picked.is_empty() { self.installed.iter().map(|m| m.id.as_str()).collect() } else { picked };
        let args = vec![json!(ids), json!(on)];
        self.call("mods:setEnabledMany", args, cx, |this, _, cx| this.load_library(cx));
    }
}
