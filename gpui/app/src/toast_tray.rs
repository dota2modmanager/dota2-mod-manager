//! The messages while a window covers the page. The status bar and the bell are in the dark then, so
//! a message comes out from under the window's lower edge, like a drawer, and goes back in there. A
//! window with no room under it has them rise from the same edge inside it, on the left: its head and
//! the buttons on the right of its foot stay clear.
//!
//! What covers the page is told by `covering()`, which every such window's dark is made of.

use std::cell::Cell;

use gpui::{canvas, div, prelude::*, px, AnyElement, Bounds, Context, Div, Pixels, Window};

use crate::chrome::asks;
use crate::hands::{Mark, Named};
use crate::theme::*;
use crate::toast_line::at;
use crate::{motion, Shell, Toast};

/// The room under a window an error with two lines and its links takes.
const ROOM: f32 = 116.;
const WIDE: f32 = 520.;

thread_local! {
    /// the box of the window on top, as drawn in this frame
    static FRONT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    /// whether the last look found one
    static KNOWN: Cell<bool> = const { Cell::new(false) };
}

/// The dark a window stands in, with its box as the only child: messages keep to that box.
#[track_caller]
pub fn covering() -> Div {
    // each window has a place of its own in the code: it fades in when it comes, and not again
    let at = std::panic::Location::caller();
    div().opacity(crate::feel::came(&format!("{}:{}", at.file(), at.line()))).on_children_prepainted(|boxes, window, _| {
        // with more in it, the rest is a window over this one, which has told of itself
        if let [one] = boxes[..] {
            FRONT.set(Some(one));
            if !KNOWN.get() {
                window.request_animation_frame();
            }
        }
    })
}

/// The box the last frame had on top, once for each frame.
pub fn front() -> Option<Bounds<Pixels>> {
    let front = FRONT.take();
    KNOWN.set(front.is_some());
    front
}

/// Where the drawer stands.
#[derive(Debug, PartialEq)]
struct Place {
    left: f32,
    wide: f32,
    /// the window's lower edge
    edge: f32,
    /// up into the window, for there is no room under it
    up: bool,
}

fn place(front: Bounds<Pixels>, view: f32) -> Place {
    let wide = (f32::from(front.size.width) - 64.).min(WIDE);
    let edge = f32::from(front.bottom());
    let up = view - edge < ROOM;
    Place { left: if up { f32::from(front.left()) + 24. } else { f32::from(front.center().x) - wide / 2. }, wide, edge, up }
}

impl Shell {
    pub fn toast_tray(&self, front: Bounds<Pixels>, window: &Window, cx: &mut Context<Self>) -> Div {
        let view = f32::from(window.viewport_size().height);
        let Place { left, wide, edge, up } = place(front, view);
        // an error stands nearest to the window
        let mut list: Vec<&Toast> = self.toasts.iter().collect();
        list.sort_by_key(|t| !asks(t.kind, &t.acts));
        div()
            .absolute()
            .left(px(left))
            .w(px(wide))
            .flex()
            .items_center()
            .map(|d| if up { d.bottom(px(view - edge + 1.)).flex_col_reverse() } else { d.top(px(edge)).flex_col() })
            // the window may be gone since: then the next frame puts the messages where they belong
            .child(canvas(|_, window, _| if FRONT.get().is_none() { window.request_animation_frame() }, |_, _, _, _| {}).absolute().size_0())
            .children(list.into_iter().enumerate().map(|(i, t)| self.tray_item(t, wide - 28. * i as f32, up, cx)))
    }

    fn tray_item(&self, t: &Toast, wide: f32, up: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let note = asks(t.kind, &t.acts);
        let tall = self.tray_tall[usize::from(note)].clone();
        let out = motion::ease_in_out((at(t) / 0.75).min(1.));
        // the log and the links open under a question, where nobody would see them
        let free = self.dialog.is_none() && self.offer.is_none();
        div()
            .relative()
            .w(px(wide))
            .h(px(tall.get() * out))
            .overflow_hidden()
            .child(
                div()
                    .id(("toast", id))
                    .named(|| Mark::new("toast").text(t.text.to_string()).over())
                    .absolute()
                    .left_0()
                    .w_full()
                    .occlude()
                    .border_1()
                    .map(|d| if up { d.top_0().rounded_t(px(RADIUS_MD)).border_b_0() } else { d.bottom_0().rounded_b(px(RADIUS_MD)).border_t_0() })
                    .border_color(alpha(primary(), 0.32))
                    .bg(surface_solid())
                    .text_size(px(13.))
                    .line_height(gpui::relative(1.4))
                    .text_color(text())
                    .child(
                        canvas(
                            move |b: Bounds<Pixels>, window, _| {
                                let now = f32::from(b.size.height);
                                if (tall.replace(now) - now).abs() > 0.5 {
                                    window.request_animation_frame();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .child(self.toast_body(t, 1., cx))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| this.toast_held(id, *on, cx)))
                    .when(free, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.open_toast_log(cx)))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_message_comes_from_under_the_window_or_rises_in_it_when_there_is_no_room() {
        let window = |top: f32, tall: f32| Bounds::new(point(px(400.), px(top)), size(px(660.), px(tall)));
        assert_eq!(place(window(200., 480.), 900.), Place { left: 470., wide: 520., edge: 680., up: false });
        assert_eq!(place(window(30., 840.), 900.), Place { left: 424., wide: 520., edge: 870., up: true });
    }
}
