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
//!
//! Windows can be told to scroll "one screen at a time". The system says so with u32::MAX in place of
//! the lines, and GPUI multiplies by it: a notch threw the page to its very end. Such a notch goes most
//! of a window here.
//!
//! A press of the wheel scrolls as in a browser: the page runs toward the pointer, faster the farther
//! it is from where the wheel was pressed, until a click or, when it was dragged, the release.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use gpui::{
    point, prelude::*, px, App, CursorStyle, DispatchPhase, Div, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, Window,
};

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

/// The lines of a notch when the system scrolls by screens, WHEEL_PAGESCROLL, as GPUI holds them.
const SCREEN: f32 = u32::MAX as f32;
/// The part of the window's height such a notch goes: what was at the edge stays in sight.
const SCREEN_PART: f32 = 0.7;

/// The notches of a scroll by screens; the finest wheels send a 120th of one.
fn screens(lines: f32) -> Option<f32> {
    (lines.abs() >= SCREEN / 121.).then_some(lines / SCREEN)
}

/// This near to where the wheel was pressed the page stands, px.
const STILL: f32 = 12.;

/// How fast the page runs with the pointer that far from where the wheel was pressed, px a second.
pub fn run_speed(away: f32) -> f32 {
    let far = (away.abs() - STILL).max(0.);
    away.signum() * (far * 6. + far * far * 0.06).min(12_000.)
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
    static RUN: Cell<Option<Run>> = const { Cell::new(None) };
    /// set while the glide hands its own scroll to the window, so it is not caught again
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// The page running after a press of the wheel.
#[derive(Clone, Copy)]
struct Run {
    from: Point<Pixels>,
    last: Instant,
    held: bool,
    /// leaving the window ends the run, unless it was not in front to begin with
    front: bool,
    /// the pointer has left the place while the wheel was held: its release ends the run
    dragged: bool,
}

/// Hands the window a scroll of its own, not to be caught here again.
fn send(event: ScrollEvent, window: &mut Window, cx: &mut App) {
    let (pointer, place) = (window.mouse_position(), event.position);
    OWN.set(true);
    window.dispatch_event(PlatformInput::Scroll(event), cx);
    // the scroll took the pointer with it
    if pointer != place {
        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: pointer, pressed_button: None, modifiers: window.modifiers() }), cx);
    }
    OWN.set(false);
}

/// Listen for the wheel for this frame: called from the root's paint (a canvas), so it is the
/// first listener in the capture phase and sees the notch before any pane.
pub fn listen(window: &mut Window) {
    window.on_mouse_event(|e: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || OWN.get() {
            return;
        }
        end_run(window);
        let ScrollDelta::Lines(lines) = e.delta else { return };
        let page = screens(lines.y).map(|n| n * f32::from(window.viewport_size().height) * SCREEN_PART);
        if page.is_some() || screens(lines.x).is_some() {
            let held = e.modifiers.control || e.modifiers.platform || e.modifiers.shift || e.modifiers.alt;
            let one = |lines| screens(lines).map_or(lines, |n| n * LINES_PER_NOTCH);
            let delta = match page {
                Some(by) if !held => cx.reduce_motion().then(|| ScrollDelta::Pixels(point(px(0.), px(by)))),
                // sideways, or a key that gives the wheel another meaning
                _ => Some(ScrollDelta::Lines(point(one(lines.x), one(lines.y)))),
            };
            if let Some(delta) = delta {
                cx.stop_propagation();
                return send(ScrollEvent { delta, ..e.clone() }, window, cx);
            }
        }
        if cx.reduce_motion() {
            return;
        }
        if e.modifiers.control || e.modifiers.platform || e.modifiers.shift || e.modifiers.alt || lines.x != 0. || (page.is_none() && !is_wheel_notch(lines.y)) {
            return;
        }
        cx.stop_propagation();
        let by = page.unwrap_or_else(|| distance(e.delta));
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
    window.on_mouse_event(|e: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            GLIDE.set(None);
            if end_run(window) {
                cx.stop_propagation();
            }
        } else if e.button == MouseButton::Middle {
            // nothing on the page had a use for it
            RUN.set(Some(Run { from: e.position, last: Instant::now(), held: true, front: window.is_window_active(), dragged: false }));
            window.refresh();
            window.on_next_frame(run);
        }
    });
    window.on_mouse_event(|e: &MouseUpEvent, phase, window, _| {
        if phase != DispatchPhase::Capture || e.button != MouseButton::Middle {
            return;
        }
        match RUN.get() {
            Some(r) if r.dragged => _ = end_run(window),
            Some(r) => RUN.set(Some(Run { held: false, ..r })),
            None => {}
        }
    });
    window.on_key_event(|_: &KeyDownEvent, phase, window, _| {
        if phase == DispatchPhase::Capture {
            end_run(window);
        }
    });
}

/// Whether the page was running.
fn end_run(window: &mut Window) -> bool {
    let ran = RUN.take().is_some();
    if ran {
        window.refresh();
    }
    ran
}

fn run(window: &mut Window, cx: &mut App) {
    let Some(mut now) = RUN.get() else { return };
    if now.front && !window.is_window_active() {
        end_run(window);
        return;
    }
    let (pointer, at) = (window.mouse_position(), Instant::now());
    let speed = run_speed((pointer.y - now.from.y).into());
    let step = speed * at.duration_since(now.last).as_secs_f32().min(0.1);
    now.last = at;
    now.dragged |= speed != 0. && now.held;
    RUN.set(Some(now));
    if step != 0. {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-step)));
        send(ScrollEvent { position: now.from, delta, ..Default::default() }, window, cx);
    }
    window.on_next_frame(run);
}

/// The mark where the wheel was pressed, while the page runs from it.
pub fn mark() -> Option<Div> {
    use crate::theme::*;
    const SIDE: f32 = 32.;
    let at = RUN.get()?.from;
    let round = gpui::div()
        .absolute()
        .left(at.x - px(SIDE / 2.))
        .top(at.y - px(SIDE / 2.))
        .size(px(SIDE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(border())
        .bg(surface_solid())
        .child(crate::icons::icon("unfold_more", 20.).text_color(text()));
    Some(gpui::div().absolute().inset_0().cursor(CursorStyle::ResizeUpDown).child(round))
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
        let event = ScrollEvent {
            position: place,
            delta: ScrollDelta::Pixels(point(px(0.), px(step))),
            modifiers: window.modifiers(),
            ..Default::default()
        };
        send(event, window, cx);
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
    fn a_notch_by_screens_is_not_four_billion_lines() {
        assert_eq!(screens(-SCREEN), Some(-1.));
        assert_eq!(screens(SCREEN * 2.), Some(2.));
        assert!(screens(SCREEN / 120.).is_some());
        assert_eq!(screens(100.), None);
    }

    #[test]
    fn the_page_runs_toward_the_pointer_and_stands_by_the_mark() {
        assert_eq!(run_speed(STILL), 0.);
        assert_eq!(run_speed(-5.), 0.);
        assert!(run_speed(100.) > 0. && run_speed(200.) > 2. * run_speed(100.));
        assert_eq!(run_speed(-100.), -run_speed(100.));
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
