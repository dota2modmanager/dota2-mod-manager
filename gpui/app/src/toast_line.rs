//! The line of the status bar a plain message is shown in. It comes out of the words on Dota like a
//! drop: a ring lights up round them, stretches into the box of the message, and once the last
//! message is read the box draws back to the ring and the ring goes out. Everything is drawn from
//! one number, `at`, which runs from 0 to 1 on the way out and back again on the way in.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, AnyElement, Context};

use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::theme::*;
use crate::{motion, Shell, Toast, L};

pub const OUT: Duration = Duration::from_millis(760);
pub const BACK: Duration = Duration::from_millis(680);
/// The ring stands this far off the words.
const ROOM: f32 = 11.;

/// How far out the line is.
pub fn at(t: &Toast) -> f32 {
    match t.leaving {
        Some(since) => 1. - motion::part(since, BACK),
        None => motion::part(t.since, OUT),
    }
}

/// The start of a line that is `at` out already: a message that comes while the last one leaves
/// turns it round where it is.
pub fn began(at: f32) -> Instant {
    let now = Instant::now();
    now.checked_sub(OUT.mul_f32(at.clamp(0., 1.))).unwrap_or(now)
}

struct Stage {
    /// the ring round the words
    ring: f32,
    /// the words on Dota
    says: f32,
    /// from the ring to the whole box
    grown: f32,
    /// the message in the box
    told: f32,
}

fn stage(at: f32) -> Stage {
    let part = |from: f32, to: f32| ((at - from) / (to - from)).clamp(0., 1.);
    Stage { ring: part(0., 0.26), says: 1. - part(0.26, 0.46), grown: motion::ease_in_out(part(0.24, 0.86)), told: motion::ease_out(part(0.6, 1.)) }
}

/// How much of the words on Dota shows while this message is out.
pub fn says(t: &Toast) -> f32 {
    stage(at(t)).says
}

impl Shell {
    /// `free` is the room up to the buttons on the right.
    pub fn toast_line(&self, t: &Toast, free: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let s = stage(at(t));
        let from = self.says_at.get();
        let (left, small) = (f32::from(from.left()) - ROOM, f32::from(from.size.width) + 2. * ROOM);
        let whole = (free - left).max(small);
        let mix = |a: f32, b: f32| a + (b - a) * s.grown;
        let (tall, dot) = (mix(28., crate::panels::bottom_h() - 14.), self.dota_says().0);
        // the words of a message that took another's place rise into the box that stays
        let fresh = motion::ease_out(motion::part(t.said, motion::FADE)).min(s.told);
        let (ic, colour) = crate::toast_log::look(t.kind);
        // laid out for the whole box from the start: it is uncovered, not squeezed
        let words = div()
            .w(px(whole - 2.))
            .flex_none()
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(9.))
            .child(icon(ic, 17.).text_color(colour).flex_none().opacity(s.told * (0.3 + 0.7 * fresh)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .top(px(9. * (1. - fresh)))
                    .opacity(fresh)
                    .flex()
                    .gap(px(10.))
                    .child(t.text.clone())
                    .when(t.more > 0, |d| d.child(div().flex_none().text_color(faint()).child(L!("и ещё {0}", t.more)))),
            );
        // it glows while it is a ring and is a quiet box once it is out
        let glow = s.ring * (1. - s.grown);
        div()
            .id(("toast", id))
            .named(|| Mark::new("toast").text(t.text.to_string()).over())
            .absolute()
            .occlude()
            .left(px(left))
            .bottom(px((crate::panels::bottom_h() - 1. - tall) / 2.))
            .w(px(mix(small, whole)))
            .map(|d| if s.grown < 1. { d.h(px(tall)) } else { d.min_h(px(tall)) })
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(px(mix(14., RADIUS_SM)))
            .border_1()
            .border_color(alpha(dot, 0.65 * glow + 0.10 * s.ring))
            .bg(alpha(bg_elev(), 1. - s.says))
            .shadow(vec![shadow_of(alpha(dot, 0.24 * glow), 0., 0., 16.)])
            .text_size(px(13.))
            .line_height(gpui::relative(1.4))
            .text_color(text())
            .cursor_pointer()
            .child(words)
            // it stays while the pointer is on it
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.toast_held(id, *on, cx)))
            // the whole of it, and what came before (toast_log.rs)
            .on_click(cx.listener(|this, _, _, cx| this.open_toast_log(cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_comes_before_the_box_and_the_box_before_the_message() {
        let s = stage(0.24);
        assert!(s.ring > 0.9 && s.grown == 0. && s.says == 1. && s.told == 0.);
        let s = stage(0.6);
        assert!(s.grown > 0.3 && s.grown < 1. && s.says == 0. && s.told == 0.);
        let (none, whole) = (stage(0.), stage(1.));
        assert_eq!((none.ring, none.says, none.grown, none.told), (0., 1., 0., 0.));
        assert_eq!((whole.says, whole.grown, whole.told), (0., 1., 1.));
        assert!((motion::part(began(0.5), OUT) - 0.5).abs() < 0.05);
    }
}
