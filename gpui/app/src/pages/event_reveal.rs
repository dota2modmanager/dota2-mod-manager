//! The handing-over of a gift (renderer/event/reveal.ts, reveal-art.ts). The web window paints it on a
//! canvas; here it is a layer over the window: the reward's picture and name come in one after
//! another (motion.rs), and the button installs it. Closes on Escape and on the cross.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::{json, Value};

use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::{L, Shell};

/// The reward on show: the manifest's entry, and when the layer came up.
pub struct Reveal {
    pub id: String,
    pub name: String,
    pub since: Instant,
    pub busy: bool,
}

/// The manifest's name for the window's language (rewards.ts rewardName).
pub fn reward_name(m: &Value, ru: bool) -> String {
    let pick = |k: &str| m["name"][k].as_str().map(str::to_string);
    if ru { pick("ru").or_else(|| pick("en")) } else { pick("en") }.unwrap_or_default()
}

impl Shell {
    /// views/event.ts giftCode: after the key is spent, the gift's entry is found in the manifest by its
    /// slot, never by the code, and handed over.
    pub fn event_open_reveal(&mut self, cx: &mut Context<Self>) {
        self.call("event:rewardsManifest", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
                let Some(m) = v["mods"].as_array().and_then(|a| a.iter().find(|m| m["slot"] == "gift")) else { return };
                this.event.reveal = Some(Reveal {
                    id: m["id"].as_str().unwrap_or("").to_string(),
                    name: reward_name(m, ru),
                    since: Instant::now(),
                    busy: false,
                });
                // the entrance runs on the clock: the window is drawn again while it does
                cx.spawn(async move |this, cx| {
                    for _ in 0..80 {
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// Escape closes the reveal layer or puts the winter shovel down; true when it handled it.
    pub fn event_escape(&mut self) -> bool {
        if self.event.reveal.take().is_some() {
            return true;
        }
        if self.event.sky.holding {
            self.event.sky.set_shovel(false);
            return true;
        }
        false
    }

    pub fn event_reveal_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.event.reveal.as_ref()?;
        let (name, busy, id) = (r.name.clone(), r.busy, r.id.clone());
        let at = |i: usize| (CardIn { since: r.since, step_ms: 220., dur_ms: 520., most: 3 }, i);
        let (c0, i0) = at(0);
        let (c1, i1) = at(1);
        let (c2, i2) = at(2);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(bg_deep(), 0.85))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .w(px(420.))
                        .px(px(28.))
                        .py(px(28.))
                        .rounded(px(RADIUS_LG))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .child(
                            div()
                                .id("ev-reveal-x")
                                .absolute()
                                .top(px(12.))
                                .right(px(12.))
                                .cursor_pointer()
                                .text_color(muted())
                                .hover(|s| s.text_color(text()))
                                .child(icon("close", 20.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.event.reveal = None;
                                    cx.notify();
                                })),
                        )
                        .child(div().enters(c0, i0).child(icon("redeem", 72.).text_color(primary())))
                        .child(div().enters(c1, i1).font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::EXTRA_BOLD).text_center().child(name))
                        .child(
                            div().enters(c2, i2).child(if busy {
                                btn("ev-reveal-busy", Btn::Plain, Size::Md, Some("download"), L!("Ставлю…")).opacity(0.45)
                            } else {
                                btn("ev-reveal-get", Btn::Primary, Size::Md, Some("download"), L!("Скачать")).on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.event.reveal.as_mut() {
                                        r.busy = true;
                                    }
                                    this.call("event:rewardInstall", vec![json!({ "id": id })], cx, |this, r, cx| {
                                        // the layer stays until the install answers; a refusal is told
                                        match r {
                                            Ok(_) => this.event.reveal = None,
                                            Err(e) => {
                                                if let Some(r) = this.event.reveal.as_mut() {
                                                    r.busy = false;
                                                }
                                                this.toast(e, ToastKind::Error, cx);
                                            }
                                        }
                                        this.load_library(cx);
                                    });
                                    cx.notify();
                                }))
                            }),
                        ),
                )
                .into_any_element(),
        )
    }
}
