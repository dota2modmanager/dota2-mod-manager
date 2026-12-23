//! The interface scale: 70% to 250% (settings.json `uiScale`), over the whole window at once.
//! `platform.rs` has how; here is the zoom itself and the turning of places and sizes by it.

mod platform;

use gpui::{App, Application, Bounds, FileDropEvent, Pixels, PlatformInput, Point, ScrollDelta, WindowBounds, px};
use mm_core::main_window::{Area, clamp_zoom, start_scale, window_fit};
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    // the window lives on one thread, and so does everything that asks
    static ZOOM: Cell<f32> = const { Cell::new(1.) };
}

/// The window's floor in the system's px, lower than the web page's was.
const SMALLEST: (f32, f32) = (900., 560.);

/// How many of the system's px one of the window's is.
pub fn get() -> f32 {
    ZOOM.get()
}

/// The program over a platform whose windows zoom.
pub fn application() -> Application {
    Application::with_platform(Rc::new(platform::ZoomedPlatform { inner: gpui_platform::current_platform(false) }))
}

/// Takes the zoom before the window opens: the saved one, or on a first start the one that fits the
/// screen. Gives the window's size, its smallest size, and the zoom to save when it was chosen here.
pub fn at_start(saved: &Value, cx: &App) -> (gpui::Size<Pixels>, gpui::Size<Pixels>, Option<f64>) {
    let area = cx.primary_display().map(|d| d.visible_bounds().size).map(|s| Area { width: f64::from(s.width), height: f64::from(s.height) });
    let first = saved.is_null().then(|| start_scale(area)).filter(|z| *z != 1.);
    let zoom = first.unwrap_or_else(|| clamp_zoom(saved.get("uiScale").unwrap_or(&json!(1))));
    ZOOM.set(zoom as f32);
    let fit = window_fit(area, zoom);
    let floor = gpui::size(px((fit.min_width as f32).min(SMALLEST.0)), px((fit.min_height as f32).min(SMALLEST.1)));
    (gpui::size(px(fit.width as f32), px(fit.height as f32)), floor, first)
}

/// Another zoom for the windows that are open. They are laid out again once what is running now is over.
pub fn set(zoom: f32, cx: &mut App) {
    if ZOOM.replace(zoom) == zoom {
        return;
    }
    for handle in cx.windows() {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                #[cfg(target_os = "macos")]
                window.set_traffic_light_position(mac_lights());
                window.bounds_changed(cx)
            });
        });
    }
}

/// The Mac's own buttons, which do not zoom, in the middle of a bar that does.
pub fn mac_lights() -> Point<Pixels> {
    gpui::point(px(14.), px((48. * get() / 2. - 8.).max(4.)))
}

/// A place in the system's window as a place in ours.
fn at(p: Point<Pixels>) -> Point<Pixels> {
    p.map(|v| v / get())
}

fn less(b: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds { origin: at(b.origin), size: b.size.map(|v| v / get()) }
}

/// Ours as the system's: for what the system is told, like where the text being typed is.
pub fn more(b: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds { origin: b.origin.map(|v| v * get()), size: b.size.map(|v| v * get()) }
}

/// A place the system asks about, in ours.
pub fn asked_at(p: Point<Pixels>) -> Point<Pixels> {
    at(p)
}

fn less_window(b: WindowBounds) -> WindowBounds {
    match b {
        WindowBounds::Windowed(b) => WindowBounds::Windowed(less(b)),
        WindowBounds::Maximized(b) => WindowBounds::Maximized(less(b)),
        WindowBounds::Fullscreen(b) => WindowBounds::Fullscreen(less(b)),
    }
}

/// An event of the system's window with its places in ours.
fn scaled(mut input: PlatformInput, zoom: f32) -> PlatformInput {
    let turn = |p: &mut Point<Pixels>| *p = p.map(|v| v / zoom);
    match &mut input {
        PlatformInput::MouseDown(e) => turn(&mut e.position),
        PlatformInput::MouseUp(e) => turn(&mut e.position),
        PlatformInput::MousePressure(e) => turn(&mut e.position),
        PlatformInput::MouseMove(e) => turn(&mut e.position),
        PlatformInput::MouseExited(e) => turn(&mut e.position),
        PlatformInput::Scroll(e) => {
            turn(&mut e.position);
            // a trackpad's px follow the fingers; a wheel's lines are ours already
            if let ScrollDelta::Pixels(by) = &mut e.delta {
                turn(by);
            }
        }
        PlatformInput::Pinch(e) => turn(&mut e.position),
        PlatformInput::Touch(e) => {
            turn(&mut e.position);
            if let Some(p) = &mut e.predicted_position {
                turn(p);
            }
        }
        PlatformInput::FileDrop(FileDropEvent::Entered { position, .. } | FileDropEvent::Pending { position } | FileDropEvent::Submit { position }) => turn(position),
        // keys have no place, and the gestures left are recognized by GPUI from what came through here
        _ => {}
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{MouseMoveEvent, ScrollEvent, point, size};

    #[test]
    fn the_mouse_lands_where_the_picture_is() {
        let PlatformInput::MouseMove(e) = scaled(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(300.), px(150.)), ..Default::default() }), 1.5) else { panic!() };
        assert_eq!(e.position, point(px(200.), px(100.)));
        let dropped = scaled(PlatformInput::FileDrop(FileDropEvent::Submit { position: point(px(70.), px(7.)) }), 0.7);
        let PlatformInput::FileDrop(FileDropEvent::Submit { position }) = dropped else { panic!() };
        assert!((f32::from(position.x) - 100.).abs() < 0.01);
    }

    #[test]
    fn a_trackpad_scrolls_as_far_as_the_fingers_went_and_a_wheel_by_its_lines() {
        let by = |delta| match scaled(PlatformInput::Scroll(ScrollEvent { delta, ..Default::default() }), 2.) {
            PlatformInput::Scroll(e) => e.delta,
            _ => panic!(),
        };
        assert!(matches!(by(ScrollDelta::Pixels(point(px(0.), px(40.)))), ScrollDelta::Pixels(p) if p.y == px(20.)));
        assert!(matches!(by(ScrollDelta::Lines(point(0., 3.))), ScrollDelta::Lines(p) if p.y == 3.));
    }

    #[test]
    fn the_window_is_as_many_times_smaller_and_what_the_system_is_told_is_turned_back() {
        ZOOM.set(1.25);
        let system = Bounds { origin: point(px(100.), px(50.)), size: size(px(1500.), px(1000.)) };
        assert_eq!(less(system).size, size(px(1200.), px(800.)));
        assert_eq!(more(less(system)), system);
        ZOOM.set(1.);
    }
}
