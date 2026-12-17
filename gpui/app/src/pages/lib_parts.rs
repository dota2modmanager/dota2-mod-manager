//! The items inside an installed pack, each with a switch (views/library/mod-parts.ts): a window
//! listing them by hero with their item pictures, "Все включены", a counter, Cancel and Apply.
//! Switching one off takes it out of the hero's body and its slot together (install/mod_parts.rs).

use std::collections::HashSet;

use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, ObjectFit, SharedString};
use serde_json::{json, Value};

use super::lib_data::{LibOverlay, PartsDialog};
use super::widgets::{btn, check_box, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// mod-parts.ts row: where the item sits — in the body, as its own model, and its effects.
fn part_where(p: &Value) -> String {
    let mut bits: Vec<String> = vec![];
    if p["inBody"] == true {
        bits.push(L!("в теле героя"));
    }
    if p["inSlot"] == true {
        bits.push(L!("отдельной моделью"));
    }
    let fx = p["fx"].as_u64().unwrap_or(0);
    if fx > 0 {
        bits.push(L!("эффекты и иконки способностей: {0}", fx));
    }
    bits.join(" · ")
}

impl Shell {
    /// record-actions.ts menuFor "Предметы пака": read the pack's items, then open the window.
    pub(crate) fn open_parts(&mut self, id: String, cx: &mut Context<Self>) {
        let name = self.installed.iter().find(|m| m.id == id).map(|m| m.name.to_string()).unwrap_or_default();
        self.lib.parts_gen = self.lib.parts_gen.wrapping_add(1);
        let seq = self.lib.parts_gen;
        self.call("mods:parts", vec![json!(id)], cx, move |this, r, cx| {
            if this.page != crate::Page::MyMods || this.lib.parts_gen != seq {
                return;
            }
            let v = match r {
                Ok(v) => v,
                Err(e) => return this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
            };
            if let Some(e) = v["error"].as_str() {
                return this.toast(format!("{name}: {e}"), ToastKind::Error, cx);
            }
            let parts = v["parts"].as_array().cloned().unwrap_or_default();
            if parts.is_empty() {
                return this.toast(L!("В «{0}» не нашлось предметов героя", name), ToastKind::Info, cx);
            }
            let off = parts.iter().filter(|p| p["on"] != true).filter_map(|p| p["key"].as_str().map(str::to_string)).collect();
            this.lib.overlay = Some(LibOverlay::Parts(PartsDialog { id, name, parts, off, busy: false }));
            cx.notify();
        });
    }

    /// mod-parts.ts apply: write the pack again without the unticked items, once, only on a change.
    fn parts_apply(&mut self, cx: &mut Context<Self>) {
        let Some(LibOverlay::Parts(d)) = &self.lib.overlay else { return };
        let (id, name) = (d.id.clone(), d.name.clone());
        let key = |p: &Value| p["key"].as_str().unwrap_or("").to_string();
        let off: Vec<String> = d.parts.iter().filter(|p| d.off.contains(&key(p))).map(key).collect();
        let was: Vec<String> = d.parts.iter().filter(|p| p["on"] != true).map(key).collect();
        if off.len() == was.len() && off.iter().all(|k| was.contains(k)) {
            self.lib.overlay = None;
            cx.notify();
            return;
        }
        if let Some(LibOverlay::Parts(d)) = &mut self.lib.overlay {
            d.busy = true;
        }
        let n = off.len();
        let target_id = id.clone();
        self.call("mods:setParts", vec![json!(id), json!(off)], cx, move |this, r, cx| {
            let same = matches!(&this.lib.overlay, Some(LibOverlay::Parts(d)) if d.id == target_id);
            match r {
                Err(e) => {
                    this.toast(format!("{name}: {e}"), ToastKind::Error, cx);
                    if same && let Some(LibOverlay::Parts(d)) = &mut this.lib.overlay {
                        d.busy = false;
                    }
                }
                Ok(v) if v["error"].is_string() => {
                    this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx);
                    if same && let Some(LibOverlay::Parts(d)) = &mut this.lib.overlay {
                        d.busy = false;
                    }
                }
                Ok(_) => {
                    if same {
                        this.lib.overlay = None;
                    }
                    this.toast(
                        if n > 0 { L!("«{0}»: выключено предметов: {1}", name, n) } else { L!("«{0}»: все предметы снова включены", name) },
                        ToastKind::Ok,
                        cx,
                    );
                    this.load_library(cx);
                }
            }
            cx.notify();
        });
    }

    /// The window over the list (modal.css `.confirm-overlay`, library.css `.pick-list`).
    pub(crate) fn parts_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::Parts(d)) = &self.lib.overlay else { return None };
        let (name, parts, off, busy) = (d.name.clone(), d.parts.clone(), d.off.clone(), d.busy);
        let total = parts.len();
        let on = total - off.len();
        let all_on = off.is_empty();
        let some = !all_on && on > 0;
        // mod-parts.ts body: a heading per hero once there is more than one
        let mut heroes: Vec<String> = vec![];
        for p in &parts {
            let h = p["hero"].as_str().unwrap_or("").to_string();
            if !heroes.contains(&h) {
                heroes.push(h);
            }
        }
        let by_hero = heroes.len() >= 2;
        let mut list: Vec<AnyElement> = vec![];
        for h in &heroes {
            if by_hero {
                list.push(
                    div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(muted()).mt(px(8.)).mx(px(4.)).mb(px(2.))
                        .child(if h.is_empty() { L!("Без героя") } else { h.clone() })
                        .into_any_element(),
                );
            }
            for p in parts.iter().filter(|p| p["hero"].as_str().unwrap_or("") == h) {
                list.push(self.part_row(p, &off, cx));
            }
        }
        let head = div()
            .flex().items_center().justify_between().mt(px(14.)).px(px(4.))
            .child(
                div().id("partsAll").flex().items_center().gap(px(9.)).cursor_pointer()
                    .child(check_box(all_on, some))
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::MEDIUM).child(L!("Все включены")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(LibOverlay::Parts(d)) = &mut this.lib.overlay {
                            if d.off.is_empty() {
                                d.off = d.parts.iter().filter_map(|p| p["key"].as_str().map(str::to_string)).collect();
                            } else {
                                d.off.clear();
                            }
                        }
                        cx.notify();
                    })),
            )
            .child(div().text_size(px(11.5)).text_color(muted()).child(format!("{on} / {total}")));
        Some(
            div()
                .id("partsOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("partsBox").w(px(560.)).max_h(px(760.)).flex().flex_col()
                        .pt(px(24.)).px(px(26.)).pb(px(20.))
                        .bg(surface_solid()).border_1().border_color(border_strong()).rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(L!("Предметы в «{0}»", name)))
                        .child(div().mt(px(6.)).text_size(px(TEXT_XS)).text_color(muted()).line_height(gpui::relative(1.45))
                            .child(L!("Выключенный предмет вырезается и из тела героя, и из своего слота, вместе с его эффектами и иконками способностей: на его месте снова будет предмет из игры.")))
                        .child(head)
                        .child(div().id("partsList").mt(px(8.)).mb(px(4.)).max_h(px(420.)).overflow_y_scroll().flex().flex_col().gap(px(4.)).children(list))
                        .child(
                            div().flex().justify_end().gap(px(10.)).mt(px(12.))
                                .child(btn("partsNo", Btn::Plain, Size::Md, None, L!("Отмена")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx))))
                                .child(btn("partsYes", Btn::Primary, Size::Md, None, L!("Применить")).when(busy, |b| b.opacity(0.5))
                                    .when(!busy, |b| b.on_click(cx.listener(|this, _, _, cx| this.parts_apply(cx))))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// One item: a tick, its picture, its name and where it sits.
    fn part_row(&mut self, p: &Value, off: &HashSet<String>, cx: &mut Context<Self>) -> AnyElement {
        let key = p["key"].as_str().unwrap_or("").to_string();
        let checked = !off.contains(&key);
        let name = p["name"].as_str().unwrap_or("").to_string();
        let slot = p["slotLabel"].as_str().unwrap_or("");
        let where_ = part_where(p);
        let sub = [slot, where_.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        let icon_box = div().w(px(44.)).h(px(29.)).flex_none().rounded(px(6.)).overflow_hidden().bg(surface_solid()).flex().items_center().justify_center();
        let picture = if p["itemId"].as_str().is_some() {
            match self.item_icon(&name, cx) {
                Some(im) => img(im).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                None => icon("image", 16.).text_color(faint()).into_any_element(),
            }
        } else {
            icon("image", 16.).text_color(faint()).into_any_element()
        };
        let tick_key = key.clone();
        div()
            .id(SharedString::from(format!("part-{key}")))
            .flex().items_center().gap(px(11.)).px(px(10.)).py(px(8.)).rounded(px(RADIUS_XS)).cursor_pointer()
            .hover(|s| s.bg(surface()))
            .child(check_box(checked, false))
            .child(icon_box.child(picture))
            .child(
                div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
                    .child(div().text_size(px(13.)).text_color(text()).truncate().child(name))
                    .child(div().text_size(px(11.)).text_color(muted()).child(sub)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(LibOverlay::Parts(d)) = &mut this.lib.overlay
                    && !d.off.remove(&tick_key)
                {
                    d.off.insert(tick_key.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }
}
