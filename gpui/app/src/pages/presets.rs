//! Presets (renderer/presets/, styles/presets.css): what is on now saved under a name, and put
//! back with one press. A card leads with the mods' pictures and a line of counts by category,
//! as PresetCard.tsx does; a received preset waits to be installed.

use std::collections::BTreeMap;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::{json, Value};

use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::Shell;

/// Pictures on a card before the rest is a count.
const STRIP: usize = 10;

impl Shell {
    pub fn load_presets(&mut self, cx: &mut Context<Self>) {
        self.call("presets:list", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.presets = list;
            }
        });
    }

    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.notice = Some("Name the preset first".into());
            cx.notify();
            return;
        }
        self.preset_input.update(cx, |input, cx| input.set_text("", cx));
        self.call("presets:save", vec![json!(name)], cx, |this, _, cx| this.load_presets(cx));
    }

    fn preset_action(&mut self, channel: &'static str, id: String, cx: &mut Context<Self>) {
        self.busy_preset = Some(id.clone());
        self.call(channel, vec![json!(id)], cx, |this, r, cx| {
            this.busy_preset = None;
            if let Ok(v) = &r {
                let missing: Vec<&str> = v["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                if !missing.is_empty() {
                    this.notice = Some(format!("Not in the catalog any more: {}", missing.join(", ")));
                }
            }
            this.load_library(cx);
        });
    }

    fn delete_preset(&mut self, id: String, cx: &mut Context<Self>) {
        // the first press asks
        if self.confirm_delete.as_deref() != Some(id.as_str()) {
            self.confirm_delete = Some(id);
            cx.notify();
            return;
        }
        self.confirm_delete = None;
        self.call("presets:delete", vec![json!(id)], cx, |this, _, cx| this.load_presets(cx));
    }

    pub fn presets_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let presets = self.presets.clone();
        let cards: Vec<AnyElement> = presets.iter().map(|p| self.preset_card(p, cx)).collect();
        div()
            .id("presets")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child("Presets"))
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(muted())
                            .child("Save what is on now, and switch back to it with one press."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(320.))
                                    .h(px(32.))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .rounded_full()
                                    .bg(surface())
                                    .border_1()
                                    .border_color(border())
                                    .child(self.preset_input.clone()),
                            )
                            .child(
                                pill_button("Save what is on now")
                                    .id("preset-save")
                                    .on_click(cx.listener(|this, _, _, cx| this.save_preset(cx))),
                            ),
                    )
                    .when(cards.is_empty(), |d| d.child(div().pt_4().text_color(faint()).child("No presets yet.")))
                    .children(cards),
            )
    }

    fn preset_card(&mut self, p: &Value, cx: &mut Context<Self>) -> AnyElement {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let name: SharedString = p["name"].as_str().unwrap_or("?").to_string().into();
        let wanted = !p["wanted"].is_null();
        let on = p["on"].as_str();
        let busy = self.busy_preset.as_deref() == Some(id.as_str());
        let confirming = self.confirm_delete.as_deref() == Some(id.as_str());
        let mod_ids: Vec<String> =
            p["modIds"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let absent = p["absent"].as_array().map_or(0, Vec::len);
        // the looks from the game it puts on, slot by slot: a preset of nothing but these is not empty
        let picks = p["picks"].as_array().map_or(0, Vec::len);
        let size = match (mod_ids.len(), picks) {
            (m, 0) => format!("{m} mods"),
            (0, i) => format!("{i} items"),
            (m, i) => format!("{m} mods · {i} items"),
        };

        // the members as this library has them: their pictures, and counts by what they are
        let members: Vec<(Option<String>, String)> = mod_ids
            .iter()
            .filter_map(|mid| self.installed.iter().find(|m| &m.id == mid))
            .map(|m| (m.preview.clone(), m.sub.split(" · ").next().unwrap_or("").to_string()))
            .collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (_, kind) in &members {
            *counts.entry(kind.clone()).or_default() += 1;
        }
        let strip: Vec<AnyElement> = members
            .iter()
            .take(STRIP)
            .map(|(rel, _)| {
                let pic = self.cover_in(rel.as_deref(), 6., cx);
                div().w(px(72.)).h(px(40.)).flex_none().rounded_md().overflow_hidden().child(pic).into_any_element()
            })
            .collect();
        let rest = members.len().saturating_sub(STRIP);

        let done = on == Some("active") && absent == 0;
        let (apply_label, apply_channel) = if wanted {
            ("Install", "presets:resolve")
        } else if done {
            ("Applied", "")
        } else if on == Some("changed") {
            ("Revert", "presets:apply")
        } else {
            ("Apply", "presets:apply")
        };
        let apply_id = id.clone();
        let delete_id = id.clone();

        let badge = match on {
            Some("active") => Some(("Selected", success())),
            Some("changed") => Some(("Changed", muted())),
            _ if wanted => Some(("Received", primary())),
            _ => None,
        };

        div()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_xl()
            .bg(surface())
            .border_1()
            .border_color(if on == Some("active") { primary() } else { border() })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(17.)).font_weight(FontWeight::BOLD).child(name))
                    .when_some(badge, |d, (label, color)| {
                        d.child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(color).child(label))
                    })
                    .child(div().text_size(px(13.)).text_color(faint()).child(size))
                    .when(absent > 0, |d| {
                        d.child(div().text_size(px(13.)).text_color(danger()).child(format!("{absent} not installed")))
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .id(SharedString::from(format!("apply-{id}")))
                            .h(px(30.))
                            .px_4()
                            .flex()
                            .items_center()
                            .rounded_full()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .when(!done && !busy, |d| d.bg(primary()).text_color(on_primary()).cursor_pointer())
                            .when(done || busy, |d| d.bg(surface_hover()).text_color(muted()))
                            .child(if busy { "Working…" } else { apply_label })
                            .when(!done && !busy, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    this.preset_action(apply_channel, apply_id.clone(), cx)
                                }))
                            }),
                    )
                    .child(
                        pill_button(if confirming { "Delete?" } else { "Delete" })
                            .id(SharedString::from(format!("pdel-{id}")))
                            .text_color(danger())
                            .on_click(cx.listener(move |this, _, _, cx| this.delete_preset(delete_id.clone(), cx))),
                    ),
            )
            .when(mod_ids.is_empty() && picks == 0 && absent == 0, |d| d.child(div().text_size(px(13.)).text_color(faint()).child("Empty: applying it switches everything off")))
            .when(!strip.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(strip)
                        .when(rest > 0, |d| d.child(div().text_size(px(13.)).text_color(muted()).child(format!("+{rest}")))),
                )
            })
            .when(!counts.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap_2().children(counts.into_iter().map(|(kind, n)| {
                    div()
                        .px_2()
                        .rounded_full()
                        .bg(surface_hover())
                        .text_size(px(12.))
                        .child(format!("{kind} {n}"))
                })))
            })
            .into_any_element()
    }
}
