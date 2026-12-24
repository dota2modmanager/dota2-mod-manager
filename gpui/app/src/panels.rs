//! The sizes of the window's own bars (renderer/ui/chrome.ts `bindGrip`): the title bar, the status
//! bar and the left menu grow and shrink by dragging the edge between them and the page. A double
//! click on the edge puts the size back. Kept in settings.json `panels`, as 5.x kept them.

use std::cell::Cell;

use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, CursorStyle, DispatchPhase, Entity, MouseButton, MouseMoveEvent, MouseUpEvent, Window};
use serde_json::{json, Value};

use crate::theme::{alpha, primary};
use crate::Shell;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bar {
    Top,
    Bottom,
    Rail,
}

/// The bar whose edge is held, its size and the pointer's place when it was taken.
pub struct Held {
    bar: Bar,
    size: f32,
    from: f32,
}

impl Bar {
    fn key(self) -> &'static str {
        match self {
            Bar::Top => "topH",
            Bar::Bottom => "bottomH",
            Bar::Rail => "railW",
        }
    }

    /// constants.ts PANEL_DEFAULTS; the menu is a little wider, for its longest name to fit.
    const fn usual(self) -> f32 {
        match self {
            Bar::Top => 48.,
            Bar::Bottom => 50.,
            Bar::Rail => 236.,
        }
    }

    /// constants.ts PANEL_LIMITS, the smallest raised to what the bars' own buttons take
    fn limits(self) -> (f32, f32) {
        match self {
            Bar::Top => (40., 88.),
            Bar::Bottom => (42., 96.),
            Bar::Rail => (168., 400.),
        }
    }
}

/// What 5.x kept for a menu nobody had resized.
const OLD_RAIL: f64 = 218.;

thread_local! {
    static SIZES: Cell<[f32; 3]> = const { Cell::new([Bar::Top.usual(), Bar::Bottom.usual(), Bar::Rail.usual()]) };
}

fn size(bar: Bar) -> f32 {
    SIZES.get()[bar as usize]
}

fn set(bar: Bar, to: f32) {
    let (least, most) = bar.limits();
    let mut all = SIZES.get();
    all[bar as usize] = to.clamp(least, most).round();
    SIZES.set(all);
}

pub fn top_h() -> f32 {
    size(Bar::Top)
}

pub fn bottom_h() -> f32 {
    size(Bar::Bottom)
}

pub fn rail_w() -> f32 {
    size(Bar::Rail)
}

/// The sizes settings.json keeps; what is missing or no number is as usual.
pub fn read(v: &Value) {
    for bar in [Bar::Top, Bar::Bottom, Bar::Rail] {
        let kept = v[bar.key()].as_f64().filter(|n| n.is_finite() && !(bar == Bar::Rail && *n == OLD_RAIL));
        set(bar, kept.map_or(bar.usual(), |n| n as f32));
    }
}

/// `panels` with the sizes of now, the rest of what 5.x kept there untouched.
fn written(before: &Value) -> Value {
    let mut all = before.as_object().cloned().unwrap_or_default();
    for bar in [Bar::Top, Bar::Bottom, Bar::Rail] {
        all.insert(bar.key().into(), json!(size(bar)));
    }
    Value::Object(all)
}

/// The held edge follows the pointer over whatever it goes, and lets go anywhere.
pub fn listen(shell: Entity<Shell>, window: &mut Window) {
    let held = shell.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        held.update(cx, |this, cx| {
            let Some(g) = &this.grip else { return };
            // let go outside the window
            if e.pressed_button != Some(MouseButton::Left) {
                return this.let_go_grip(cx);
            }
            let went = match g.bar {
                Bar::Top => f32::from(e.position.y) - g.from,
                Bar::Bottom => g.from - f32::from(e.position.y),
                Bar::Rail => f32::from(e.position.x) - g.from,
            };
            set(g.bar, g.size + went);
            cx.notify();
        });
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            shell.update(cx, |this, cx| this.let_go_grip(cx));
        }
    });
}

impl Shell {
    fn let_go_grip(&mut self, cx: &mut Context<Self>) {
        if self.grip.take().is_some() {
            self.save_panels(cx);
        }
    }

    fn save_panels(&mut self, cx: &mut Context<Self>) {
        let now = written(&self.profile.settings_raw["panels"]);
        self.profile.settings_raw["panels"] = now.clone();
        self.call("settings:set", vec![json!("panels"), now], cx, |_, r, _| {
            if let Err(e) = r {
                log::warn!("panels: {e}");
            }
        });
        cx.notify();
    }

    /// The edge of a bar: a strip 6 px wide with a handle that shows under the pointer.
    pub fn panel_grip(&self, bar: Bar, cx: &mut Context<Self>) -> AnyElement {
        let held = self.grip.as_ref().is_some_and(|g| g.bar == bar);
        let along = bar != Bar::Rail;
        let handle = move |t: f32| {
            let t = if held { 1. } else { t };
            let line = div().rounded_full().bg(alpha(primary(), 0.75 * t));
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(if along { line.w(px(36. + 36. * t)).h(px(3.)) } else { line.h(px(36. + 36. * t)).w(px(3.)) })
                .into_any_element()
        };
        let id = match bar {
            Bar::Top => "gripTop",
            Bar::Bottom => "gripBottom",
            Bar::Rail => "gripRail",
        };
        div()
            .id(id)
            .flex_none()
            .map(|d| if along { d.w_full().h(px(6.)) } else { d.h_full().w(px(6.)) })
            .cursor(if along { CursorStyle::ResizeUpDown } else { CursorStyle::ResizeLeftRight })
            .child(crate::feel::felt("handle", handle))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let from = if along { e.position.y } else { e.position.x };
                    this.grip = Some(Held { bar, size: size(bar), from: f32::from(from) });
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    set(bar, bar.usual());
                    this.save_panels(cx);
                }
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_kept_within_its_limits_and_the_rest_of_panels_stays() {
        read(&json!({ "topH": 5000, "bottomH": "wide", "railW": 300, "topZoom": 1.2 }));
        assert_eq!((top_h(), bottom_h(), rail_w()), (88., 50., 300.));
        let kept = written(&json!({ "topZoom": 1.2, "railW": 1 }));
        assert_eq!((kept["topZoom"].as_f64(), kept["railW"].as_f64()), (Some(1.2), Some(300.)));
        read(&json!({ "railW": 218 }));
        assert_eq!(rail_w(), Bar::Rail.usual(), "5.x wrote its own usual width for everyone");
        read(&Value::Null);
        assert_eq!((top_h(), bottom_h()), (48., 50.));
    }
}
