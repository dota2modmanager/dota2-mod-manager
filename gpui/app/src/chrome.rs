//! What is not a page (renderer/shell/): the title bar, the progress bar and the status bar.

use gpui::{div, prelude::*, px, relative, Context, Div, FontWeight, SharedString};
use serde_json::json;

use crate::theme::*;
use crate::{Page, Shell, Status};

impl Shell {
    pub fn titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |id: &'static str, label: SharedString, page: Page, badge: Option<usize>, cx: &mut Context<Self>| {
            let active = self.page == page;
            div()
                .id(id)
                .h_full()
                .px_3()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { text() } else { muted() })
                .border_b_2()
                .border_color(if active { primary() } else { gpui::transparent_black().into() })
                .hover(|s| s.text_color(text()))
                .child(label)
                .when_some(badge.filter(|n| *n > 0), |d, n| {
                    d.child(
                        div()
                            .px(px(6.))
                            .rounded_full()
                            .bg(surface_hover())
                            .text_size(px(11.))
                            .text_color(muted())
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let installed = self.installed.len();
        div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .border_b_1()
            .border_color(border())
            .child(
                div()
                    .id("home")
                    .flex()
                    .items_center()
                    .gap_2()
                    .mr_4()
                    .cursor_pointer()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child("Mod Manager"))
                    .child(
                        div()
                            .px_2()
                            .rounded_full()
                            .bg(primary_dim())
                            .border_1()
                            .border_color(border())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(primary())
                            .child("DOTA 2"),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.category = None;
                        this.go(Page::Catalog, cx);
                    })),
            )
            .child(tab("t-catalog", "Catalog".into(), Page::Catalog, None, cx))
            .child(tab("t-items", "Items".into(), Page::Items, None, cx))
            .child(tab("t-workshop", "Workshop".into(), Page::Workshop, None, cx))
            .child(tab("t-mymods", "My mods".into(), Page::MyMods, Some(installed), cx))
            .child(tab("t-presets", "Presets".into(), Page::Presets, None, cx))
            .child(tab("t-settings", "Settings".into(), Page::Settings, None, cx))
            .child(div().flex_1())
            .child(
                div()
                    .w(px(210.))
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .text_size(px(14.))
                    .text_color(faint())
                    .child("Search mods…"),
            )
    }

    /// `#progressBar`: what the core is doing, filled as far as it has counted.
    pub fn progress_bar(&self) -> Option<Div> {
        let p = self.progress.as_ref()?;
        let words = match &p.stage {
            Some(stage) if !p.label.is_empty() => format!("{} · {stage}", p.label),
            Some(stage) => stage.clone(),
            None => p.label.clone(),
        };
        Some(
            div()
                .flex_none()
                .px_4()
                .py_2()
                .flex()
                .flex_col()
                .gap_1()
                .border_t_1()
                .border_color(border())
                .text_size(px(13.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(words)
                        .when_some(p.fraction, |d, f| d.child(div().text_color(muted()).child(format!("{:.0}%", f * 100.)))),
                )
                .child(
                    div().h(px(4.)).w_full().rounded_full().bg(surface_hover()).child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(primary())
                            .w(relative(p.fraction.unwrap_or(1.).clamp(0., 1.))),
                    ),
                ),
        )
    }

    pub fn statusbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (dot, label) = match (&self.dota_path, self.dota_running) {
            (Some(_), true) => (primary(), "Dota 2 is running"),
            (Some(_), false) => (success(), "Dota 2 found"),
            (None, _) => (danger(), "Looking for Dota 2…"),
        };
        let note: Option<(SharedString, bool)> = match (&self.notice, &self.status) {
            (Some(e), _) => Some((e.clone().into(), true)),
            (None, Status::Loading) => Some(("loading the catalog…".into(), false)),
            (None, Status::Ready { stale: Some(e) }) => Some((format!("catalog from cache ({e})").into(), false)),
            (None, Status::Failed(e)) => Some((format!("catalog failed: {e}").into(), true)),
            (None, Status::Ready { stale: None }) => None,
        };
        let mods_on = !self.master_off;
        div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .border_t_1()
            .border_color(border())
            .text_size(px(13.))
            .child(div().size(px(8.)).rounded_full().bg(dot))
            .child(label)
            .when_some(note, |d, (n, bad)| {
                d.child(div().min_w_0().truncate().text_color(if bad { danger() } else { faint() }).child(n))
            })
            .child(div().flex_1())
            .child(pill_button("Mods folder").id("modsfolder").on_click(cx.listener(|this, _, _, _| {
                if let Some(p) = &this.dota_path {
                    // the language folder the mods are written into, the game's own when there is none
                    let game = std::path::Path::new(p);
                    let lang = game.join(format!("dota_{}", this.settings.game_lang));
                    let folder = if lang.is_dir() { lang } else { game.join("dota") };
                    let _ = crate::backend::open_with_system(&folder.to_string_lossy());
                }
            })))
            .child(
                div()
                    .id("modsmaster")
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .cursor_pointer()
                    .child("Mods:")
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(if mods_on { success() } else { danger() })
                            .child(if mods_on { "on" } else { "off" }),
                    )
                    .child(switch(mods_on))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.call("mods:setMaster", vec![json!(!mods_on)], cx, move |this, r, cx| {
                            if r.is_ok() {
                                this.master_off = mods_on;
                                this.load_library(cx);
                            }
                        });
                    })),
            )
            .child(
                div()
                    .id("play")
                    .h(px(34.))
                    .px_5()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(primary())
                    .text_color(on_primary())
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child("▶  Play")
                    // the core's launch: Steam, with the launch options and the checks before it
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.call("game:launch", vec![], cx, |this, r, _| {
                            if let Some(w) = r.ok().and_then(|v| v["warning"].as_str().map(str::to_string)) {
                                this.notice = Some(w);
                            }
                        });
                    })),
            )
    }
}
