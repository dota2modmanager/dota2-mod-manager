//! The window that asks which mods to put into a pack (views/library/pick-mods.ts): standalone
//! mods, each with a tick, one box that ticks them all, a counter, Cancel and Add. The pack's menu
//! opens it (record-actions.ts addToPack); the chosen ids go to `packs:addMembers`. The "slots are
//! running out" banner opens it to make a new pack, and the chosen ones are then asked a name for.

use std::collections::HashSet;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use serde_json::json;

use super::lib_data::{LibOverlay, PickDialog};
use super::widgets::{btn, check_box, Btn, Size};
use crate::chrome::ToastKind;
use crate::theme::*;
use crate::{Shell, L};

impl Shell {
    /// record-actions.ts standalonePackable: the mods that can go into a pack, with their names.
    fn pack_candidates(&self) -> Vec<(String, String, String)> {
        self.installed
            .iter()
            .filter(|m| m.packable)
            .map(|m| {
                let name = match &m.style_label {
                    Some(s) => format!("{} ({s})", m.name),
                    None => m.name.to_string(),
                };
                (m.id.clone(), name, m.sub.to_string())
            })
            .collect()
    }

    /// record-actions.ts addToPack: open the picker for this pack.
    pub(crate) fn open_pick(&mut self, id: String, cx: &mut Context<Self>) {
        let candidates = self.pack_candidates();
        if candidates.is_empty() {
            return self.toast(L!("Нет отдельных модов для добавления"), ToastKind::Info, cx);
        }
        self.lib.overlay = Some(LibOverlay::Pick(PickDialog {
            id: Some(id),
            title: L!("Добавить моды в пак"),
            ok: L!("Добавить"),
            candidates,
            sel: HashSet::new(),
        }));
        cx.notify();
    }

    /// actions.ts combine: the picker for a new pack, nothing ticked: which mods share a slot is the
    /// person's choice, and with all of them ticked one press packed the whole list.
    pub(crate) fn open_pick_new(&mut self, cx: &mut Context<Self>) {
        let candidates = self.pack_candidates();
        if candidates.len() < 2 {
            return self.toast(L!("Нет отдельных модов для добавления"), ToastKind::Info, cx);
        }
        self.lib.overlay = Some(LibOverlay::Pick(PickDialog {
            id: None,
            title: L!("Объединить в пак"),
            ok: L!("Объединить"),
            candidates,
            sel: HashSet::new(),
        }));
        cx.notify();
    }

    /// pick-mods.ts done: the ticked ids into the pack, or nothing when none are ticked.
    fn pick_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LibOverlay::Pick(d)) = &self.lib.overlay else { return };
        let id = d.id.clone();
        let ids: Vec<String> = d.candidates.iter().filter(|(cid, _, _)| d.sel.contains(cid)).map(|(cid, _, _)| cid.clone()).collect();
        self.lib.overlay = None;
        cx.notify();
        if ids.is_empty() {
            return;
        }
        let Some(id) = id else {
            // the same as ticking them in the list and pressing the button there
            self.lib.sel = ids.into_iter().collect();
            return self.combine(window, cx);
        };
        self.call("packs:addMembers", vec![json!(id), json!(ids)], cx, |this, r, cx| {
            match r {
                Err(e) => this.toast(e, ToastKind::Error, cx),
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => this.toast(L!("Добавлено в пак: {0}", v["added"].as_u64().unwrap_or(0)), ToastKind::Ok, cx),
            }
            this.load_library(cx);
        });
    }

    /// The picker over the list (modal.css `.confirm-overlay`, library.css `.pick-list`).
    pub(crate) fn pick_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::Pick(d)) = &self.lib.overlay else { return None };
        let (title, ok, candidates, sel) = (d.title.clone(), d.ok.clone(), d.candidates.clone(), d.sel.clone());
        let total = candidates.len();
        let n = sel.len();
        let all_on = n == total && total > 0;
        let some = n > 0 && n < total;
        // a new pack is of two mods at least
        let ready = n >= if d.id.is_none() { 2 } else { 1 };
        let rows: Vec<AnyElement> = candidates
            .iter()
            .map(|(id, name, sub)| {
                let checked = sel.contains(id);
                let tick = id.clone();
                div()
                    .id(SharedString::from(format!("pick-{id}")))
                    .flex().items_center().gap(px(11.)).px(px(10.)).py(px(8.)).rounded(px(RADIUS_XS)).cursor_pointer()
                    .hover(|s| s.bg(surface()))
                    .child(check_box(checked, false))
                    .child(div().flex_1().min_w_0().text_size(px(13.)).text_color(text()).truncate().child(name.clone()))
                    .child(div().flex_none().text_size(px(11.)).text_color(muted()).child(sub.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(LibOverlay::Pick(d)) = &mut this.lib.overlay
                            && !d.sel.remove(&tick)
                        {
                            d.sel.insert(tick.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id("pickOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("pickBox").w(px(520.)).max_h(px(760.)).flex().flex_col()
                        .pt(px(24.)).px(px(26.)).pb(px(20.))
                        .bg(surface_solid()).border_1().border_color(border_strong()).rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(
                            div().flex().items_center().justify_between().mt(px(14.)).px(px(4.))
                                .child(
                                    div().id("pickSelAll").flex().items_center().gap(px(9.)).cursor_pointer()
                                        .child(check_box(all_on, some))
                                        .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::MEDIUM).child(L!("Выбрать всё")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(LibOverlay::Pick(d)) = &mut this.lib.overlay {
                                                if d.sel.len() == d.candidates.len() {
                                                    d.sel.clear();
                                                } else {
                                                    d.sel = d.candidates.iter().map(|(id, _, _)| id.clone()).collect();
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(div().text_size(px(11.5)).text_color(muted()).child(format!("{n} / {total}"))),
                        )
                        .child(div().id("pickList").mt(px(8.)).mb(px(4.)).max_h(px(420.)).overflow_y_scroll().flex().flex_col().gap(px(4.)).children(rows))
                        .child(
                            div().flex().justify_end().gap(px(10.)).mt(px(12.))
                                .child(btn("pickNo", Btn::Plain, Size::Md, None, L!("Отмена")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx))))
                                .child(btn("pickYes", Btn::Primary, Size::Md, None, ok)
                                    .when(!ready, |b| b.opacity(0.45))
                                    .when(ready, |b| b.on_click(cx.listener(|this, _, window, cx| this.pick_add(window, cx))))),
                        ),
                )
                .into_any_element(),
        )
    }
}
