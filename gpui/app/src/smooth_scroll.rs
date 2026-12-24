//! The mouse wheel glides instead of stepping (renderer/ui/smooth-scroll.ts and
//! smooth-scroll-math.ts).
//!
//! GPUI moves a pane by a wheel notch's whole distance at once. Here a notch is caught at the
//! window's root before any pane sees it, and its distance is added to where the glide is headed;
//! each frame after hands the panes the part of it that frame covers, as a scroll of exact pixels
//! where the wheel was turned, so the pane that was under the pointer then scrolls to the end of the
//! glide though the pointer has gone on to another, lists of rows included.
//! The glide closes 63% of what is left every TAU_MS, so notches in quick succession add up and a
//! fast spin runs on smoothly.
//!
//! Left as they come: a touchpad (it sends exact pixels, or on X11 fractions of a line, and glides
//! on its own), Ctrl, Shift or Alt with the wheel, sideways moves, and the system's "reduce
//! motion". A press anywhere ends the glide where it stands, so the click lands on what is under
//! the pointer and not on what slid there.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use gpui::{point, px, App, DispatchPhase, MouseDownEvent, MouseMoveEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, Window};

/// smooth-scroll-math.ts TAU_MS: soft, but over in about a third of a second.
pub const TAU_MS: f32 = 80.;
/// Closer than this to the target, px, the glide lands on it and stops.
pub const LAND_PX: f32 = 1.;
/// What one notch moves, px: Chromium's 100 for a notch, which X11 and Windows report as 3 lines.
pub const NOTCH_PX: f32 = 100.;
const LINES_PER_NOTCH: f32 = 3.;

/// One frame of the glide: where it stands `dt_ms` after `current`, heading for `target`.
pub fn glide(current: f32, target: f32, dt_ms: f32) -> f32 {
    let left = target - current;
    if left.abs() <= LAND_PX {
        return target;
    }
    let next = current + left * (1. - (-dt_ms.max(0.) / TAU_MS).exp());
    if (target - next).abs() <= LAND_PX { target } else { next }
}

/// A wheel's notch comes as whole lines; a touchpad on X11 as fractions of one.
pub fn is_wheel_notch(lines: f32) -> bool {
    lines.abs() >= 1. && (lines.abs() - lines.abs().round()).abs() < 0.01
}

/// How far a scroll goes down, px: a notch is as long whether it glides or not.
pub fn distance(delta: ScrollDelta) -> f32 {
    match delta {
        ScrollDelta::Pixels(p) => p.y.into(),
        ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH * NOTCH_PX,
    }
}

struct Glide {
    /// how far the wheel has asked to go, px, and how far the glide has gone
    target: f32,
    at: f32,
    last: Instant,
    /// where the wheel was turned: the pane there gets the whole of it, wherever the pointer goes
    place: Point<Pixels>,
}

/// Two notches this close are over the same thing, px.
const SAME_PLACE: f64 = 24.;

thread_local! {
    static GLIDE: RefCell<Option<Glide>> = const { RefCell::new(None) };
    /// set while the glide hands its own scroll to the window, so it is not caught again
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// Listen for the wheel for this frame: called from the root's paint (a canvas), so it is the
/// first listener in the capture phase and sees the notch before any pane.
pub fn listen(window: &mut Window) {
    window.on_mouse_event(|e: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || OWN.get() || cx.reduce_motion() {
            return;
        }
        let ScrollDelta::Lines(lines) = e.delta else { return };
        if e.modifiers.control || e.modifiers.platform || e.modifiers.shift || e.modifiers.alt || lines.x != 0. || !is_wheel_notch(lines.y) {
            return;
        }
        cx.stop_propagation();
        let by = distance(e.delta);
        let start = GLIDE.with_borrow_mut(|g| match g {
            // a turn over something else leaves what was gliding, and begins there
            Some(g) if (e.position - g.place).magnitude() > SAME_PLACE => {
                *g = Glide { target: by, at: 0., last: Instant::now(), place: e.position };
                false
            }
            Some(g) => {
                // a turn the other way starts over from where the glide stands
                if (g.target - g.at).signum() != by.signum() {
                    g.target = g.at;
                }
                g.target += by;
                false
            }
            None => {
                *g = Some(Glide { target: by, at: 0., last: Instant::now(), place: e.position });
                true
            }
        });
        if start {
            window.on_next_frame(frame);
        }
    });
    window.on_mouse_event(|_: &MouseDownEvent, phase, _, _| {
        if phase == DispatchPhase::Capture {
            GLIDE.set(None);
        }
    });
}

fn frame(window: &mut Window, cx: &mut App) {
    let step = GLIDE.with_borrow_mut(|g| {
        let glide_now = g.as_mut()?;
        let now = Instant::now();
        let dt = now.duration_since(glide_now.last).as_secs_f32() * 1000.;
        glide_now.last = now;
        let next = glide(glide_now.at, glide_now.target, dt);
        let step = next - glide_now.at;
        glide_now.at = next;
        let place = glide_now.place;
        if next == glide_now.target {
            *g = None;
        }
        Some((step, place))
    });
    let Some((step, place)) = step else { return };
    if step != 0. {
        let pointer = window.mouse_position();
        let event = ScrollEvent {
            position: place,
            delta: ScrollDelta::Pixels(point(px(0.), px(step))),
            modifiers: window.modifiers(),
            ..Default::default()
        };
        OWN.set(true);
        window.dispatch_event(PlatformInput::Scroll(event), cx);
        // the scroll took the pointer with it
        if pointer != place {
            window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: pointer, pressed_button: None, modifiers: window.modifiers() }), cx);
        }
        OWN.set(false);
    }
    if GLIDE.with_borrow(Option::is_some) {
        window.on_next_frame(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glide_closes_most_of_the_way_each_tau_and_lands() {
        let one = glide(0., 100., TAU_MS);
        assert!((one - 63.2).abs() < 0.5, "{one}");
        assert_eq!(glide(99.5, 100., 1.), 100.);
        assert_eq!(glide(0., 100., 10_000.), 100.);
        assert_eq!(glide(50., 100., -5.), 50.);
    }

    #[test]
    fn notches_are_whole_lines_and_touchpad_steps_are_not() {
        assert!(is_wheel_notch(3.));
        assert!(is_wheel_notch(-6.));
        assert!(!is_wheel_notch(0.37));
        assert!(!is_wheel_notch(1.5));
        assert!(!is_wheel_notch(0.));
    }
}
