//! Shuffle in the status bar: ReShuffle with an arrow, and the window the arrow opens (match_panel.rs
//! has its frame) with the one setting over all of Shuffle: whether a close of Dota rolls. The button
//! is there only while something shuffles (shuffle.rs).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{canvas, deferred, div, prelude::*, px, AnyElement, Bounds, Context, Div, FontWeight, MouseDownEvent, Pixels, Stateful};
use serde_json::json;

use crate::icons::icon;
use crate::match_panel::{bar_window, switch_row};
use crate::pages::tip;
use crate::pages::widgets::{chevron, shuts_on_scroll, Part};
use crate::shuffle::{roll_key, Asked};
use crate::theme::*;
use crate::{Shell, L};

/// Under this the status bar has no room for the button's word (its tooltip says more anyway).
const WORD_FROM: f32 = 1280.;
const POPUP_W: f32 = 360.;

#[derive(Default)]
pub struct ShuffleUi {
    pub open: bool,
    /// where the button was last drawn: a click on it is not one beside the window
    at: Rc<Cell<Bounds<Pixels>>>,
}

impl Shell {
    pub fn open_shuffle_popup(&mut self, open: bool, cx: &mut Context<Self>) {
        if open == self.shuffle_ui.open {
            return;
        }
        if open {
            self.open_match_dialog(false, cx);
        }
        self.shuffle_ui.open = open;
        cx.notify();
    }

    /// The status bar's button, there while something shuffles: another look now on everything that
    /// does, and the arrow to when that happens by itself.
    pub fn shuffle_button(&mut self, bar_w: f32, cx: &mut Context<Self>) -> Option<Div> {
        let live = self.shuffle.roll_button(None)?;
        let open = self.shuffle_ui.open;
        let hint = self.shuffle.refusal.clone().unwrap_or_else(|| L!("Надеть другие образы везде, где включена случайная смена"));
        let part = |id: &'static str, end: Part| {
            // GPUI clips the group to its box, not its round ends
            end.round(div())
                .id(id)
                .relative()
                .h_full()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
        };
        let pressed = |d: Stateful<Div>, end: Part| d.cursor_pointer().hover(|s| s.text_color(text())).child(end.lit());
        let roll = part("reshuffleBtn", Part::First)
            .px_4()
            .tooltip(tip(hint))
            .when(live, |d| {
                pressed(d, Part::First)
                    .on_click(cx.listener(|this, _, _, cx| this.change_shuffle(roll_key(None), Asked::Roll, "shuffle:roll", vec![], cx)))
            })
            .when(!live, |d| d.opacity(0.5))
            .child(icon("shuffle", 17.))
            .when(bar_w >= WORD_FROM, |d| d.child(L!("Перемешать")));
        let more = pressed(part("shuffleMore", Part::Last).px(px(10.)), Part::Last)
            .tooltip(tip(L!("Когда перемешивать")))
            .child(chevron(open, 2., 0., 17., faint()))
            .on_click(cx.listener(move |this, _, _, cx| this.open_shuffle_popup(!open, cx)));
        let button = div()
            .flex()
            .items_stretch()
            .h(px(34.))
            .rounded_full()
            .border_1()
            .border_color(border())
            .bg(surface())
            .overflow_hidden()
            .child(roll)
            .child(div().w(px(1.)).flex_none().bg(border()))
            .child(more);
        let at = self.shuffle_ui.at.clone();
        Some(
            div()
                .relative()
                .flex_none()
                .child(button)
                .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                .when(open, |d| d.child(deferred(self.shuffle_popup(cx)).with_priority(1))),
        )
    }

    fn shuffle_popup(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.shuffle.busy.contains("shuffle:setOnClose");
        let by_button = self.shuffle.by_button;
        let row = switch_row(
            "shuffleAtClose",
            L!("Автоперемешивание"),
            L!("Перемешивает, когда закрываешь Доту"),
            !by_button,
            !busy,
        )
        .when(!busy, |d| {
            d.on_click(cx.listener(move |this, _, _, cx| {
                // on when it is off now, and the other way round
                this.change_shuffle("shuffle:setOnClose".into(), Asked::Change, "shuffle:setOnClose", vec![json!(by_button)], cx)
            }))
        });
        let body = div().px(px(20.)).py(px(18.)).child(row);
        let at = self.shuffle_ui.at.clone();
        // hung from the button's right end, and moved along where that would take it past the window's
        // left edge: match mode's words and button push this one far over in a narrow window
        let over = (POPUP_W + 8. - f32::from(at.get().right())).max(0.);
        bar_window("shufflePopup", POPUP_W, "shuffle", L!("Случайная смена"), L!("Свежие образы из твоих списков"), body.into_any_element())
            .right(px(-over))
            // a click beside it closes it; one on the button is the button's own
            .on_mouse_down_out(cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if !at.get().contains(&e.position) {
                    this.open_shuffle_popup(false, cx);
                }
            }))
            .child(shuts_on_scroll(|this, cx| this.open_shuffle_popup(false, cx), cx))
            .into_any_element()
    }
}
