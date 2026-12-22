//! A field the mouse is held on: a slider's line, the colour picker's square. The browser gives the
//! web window `<input type="range">`; here it is an invisible layer over what is drawn.

use gpui::{AnyElement, Context, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
use gpui::{DispatchPhase, canvas, div, prelude::*, px};

use crate::Shell;
use crate::theme::*;

/// `.scale-range`: the line's height and the thumb's
const LINE: f32 = 6.;
const THUMB: f32 = 15.;

impl Shell {
    /// Laid over its parent, which is `relative`. `on` hears where the mouse is, from 0 to 1 across
    /// and down, with the press, every move while it is held, and once more, `true`, when let go.
    pub(super) fn pad(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Shell, [f32; 2], bool, &mut Context<Shell>) + Clone + 'static,
    ) -> AnyElement {
        let shell = cx.entity();
        let held = self.items_ui.held == Some(id);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let at = move |p: gpui::Point<gpui::Pixels>| {
                    let part = |n: gpui::Pixels, len: gpui::Pixels| (f32::from(n) / f32::from(len).max(1.)).clamp(0., 1.);
                    [part(p.x - bounds.left(), bounds.size.width), part(p.y - bounds.top(), bounds.size.height)]
                };
                let tell = move |p, held: Option<&'static str>, cx: &mut gpui::App| {
                    shell.update(cx, |this, cx| {
                        this.items_ui.held = held;
                        on(this, at(p), held.is_none(), cx);
                        cx.notify();
                    });
                };
                if !held {
                    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                            // or a press let go outside the window would close it as a click beside it
                            cx.stop_propagation();
                            tell(e.position, Some(id), cx);
                        }
                    });
                    return;
                }
                let moved = tell.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        // let go where the window did not hear it
                        let still = (e.pressed_button == Some(MouseButton::Left)).then_some(id);
                        moved(e.position, still, cx);
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        tell(e.position, None, cx);
                    }
                });
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// `.scale-range`: `part` is where the thumb stands, from 0 to 1. Dead while `busy`.
    pub(super) fn slider(
        &self,
        id: &'static str,
        part: f32,
        busy: bool,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Shell, f32, bool, &mut Context<Shell>) + Clone + 'static,
    ) -> AnyElement {
        div()
            .relative()
            .w_full()
            .h(px(THUMB + 4.))
            .flex()
            .items_center()
            .when(busy, |d| d.opacity(0.45))
            .child(div().w_full().h(px(LINE)).rounded_full().bg(bg_elev()).border_1().border_color(border()))
            .child(thumb(part, 0.5, primary()))
            .when(!busy, |d| d.cursor_pointer().child(self.pad(id, cx, move |this, [x, _], done, cx| on(this, x, done, cx))))
            .into_any_element()
    }
}

/// The round mark over a pad, its middle at `x`, `y` from 0 to 1.
pub(super) fn thumb(x: f32, y: f32, colour: gpui::Rgba) -> gpui::Div {
    div()
        .absolute()
        .left(gpui::relative(x))
        .top(gpui::relative(y))
        .ml(px(-THUMB / 2.))
        .mt(px(-THUMB / 2.))
        .size(px(THUMB))
        .rounded_full()
        .bg(colour)
        .shadow(vec![shadow_of(primary_glow(), 0., 0., 10.)])
}
