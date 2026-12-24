//! How the window answers a hand (renderer/styles: `transition` on nearly every control). GPUI
//! swaps a hover style from one frame to the next; here a control is drawn from how far it has got
//! between its two looks, and the window is asked for frames only while something is on its way.
//!
//! - `felt` builds an element from how much the pointer is on it, 0 to 1.
//! - `slid` builds one from a value that glides to where it is told (a switch's knob).
//! - `veil` is the common case of `felt`: a control's hover colour, fading in and out under its words.
//! - `came` is how far a window or a menu is through its entrance, by its name.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    div, px, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseMoveEvent,
    ParentElement, Pixels, Rgba, Styled, Window,
};

use crate::motion::ease_out;
use crate::theme::alpha;

/// --dur-fast: a control's answer to the pointer
const FAST: f32 = 130.;
/// a knob's way across its switch
const KNOB: f32 = 190.;
/// a pane's way to the section picked
const SCROLLS: f32 = 420.;
/// a window's or a menu's entrance
const CAME: Duration = Duration::from_millis(220);

/// a control turning into what a press made it
const POP: Duration = Duration::from_millis(260);

/// A value on its way: where it set off from, when, and where to.
#[derive(Clone, Copy)]
struct Way {
    from: f32,
    to: f32,
    since: Instant,
}

impl Way {
    fn at(&self, ms: f32) -> f32 {
        let t = (self.since.elapsed().as_secs_f32() * 1000. / ms).min(1.);
        self.from + (self.to - self.from) * ease_out(t)
    }

    fn head(&mut self, to: f32, ms: f32) {
        if self.to != to {
            *self = Way { from: self.at(ms), to, since: Instant::now() };
        }
    }

    fn moving(&self, ms: f32) -> bool {
        self.from != self.to && self.since.elapsed().as_secs_f32() * 1000. < ms
    }
}

/// Where a felt element's value comes from.
enum Toward {
    Pointer,
    Value(f32),
}

pub struct Felt {
    id: ElementId,
    toward: Toward,
    ms: f32,
    build: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
}

/// Kept for an element from frame to frame.
#[derive(Clone)]
struct Kept {
    way: Way,
    over: Rc<Cell<bool>>,
}

/// An element drawn from how much the pointer is on it. Put it into a box that has an id: it is told
/// apart by that and its own.
pub fn felt(id: impl Into<ElementId>, build: impl FnOnce(f32) -> AnyElement + 'static) -> Felt {
    Felt { id: id.into(), toward: Toward::Pointer, ms: FAST, build: Some(Box::new(build)) }
}

/// An element drawn from a value that glides to `to` when it changes.
pub fn slid(id: impl Into<ElementId>, to: f32, build: impl FnOnce(f32) -> AnyElement + 'static) -> Felt {
    Felt { id: id.into(), toward: Toward::Value(to), ms: KNOB, build: Some(Box::new(build)) }
}

/// A control's look under the pointer: `bg` and an `edge` over its own border, as round as it is
/// (`None`: a pill). The control's first child, for its words go over it.
pub fn veil(bg: Rgba, edge: Option<Rgba>, radius: Option<f32>) -> Felt {
    felt("veil", move |t| {
        let out = if edge.is_some() { -1. } else { 0. };
        let d = div().absolute().top(px(out)).left(px(out)).right(px(out)).bottom(px(out));
        if t == 0. {
            return d.into_any_element();
        }
        let d = match radius {
            Some(r) => d.rounded(px(r)),
            None => d.rounded_full(),
        };
        let d = d.bg(alpha(bg, t));
        match edge {
            Some(c) => d.border_1().border_color(alpha(c, t)),
            None => d,
        }
        .into_any_element()
    })
}

impl Element for Felt {
    type RequestLayoutState = (AnyElement, Rc<Cell<bool>>);
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let still = cx.reduce_motion();
        let ms = self.ms;
        let (t, over) = window.with_element_state(id.expect("felt has an id"), |kept: Option<Kept>, window| {
            let first = match self.toward {
                Toward::Pointer => 0.,
                Toward::Value(v) => v,
            };
            let mut kept = kept.unwrap_or_else(|| Kept { way: Way { from: first, to: first, since: Instant::now() }, over: Rc::default() });
            let to = match self.toward {
                Toward::Pointer => f32::from(u8::from(kept.over.get())),
                Toward::Value(v) => v,
            };
            kept.way.head(to, ms);
            let t = if still { to } else { kept.way.at(ms) };
            if !still && kept.way.moving(ms) {
                window.request_animation_frame();
            }
            ((t, kept.over.clone()), kept)
        });
        let mut child = (self.build.take().expect("felt is laid out once"))(t);
        (child.request_layout(window, cx), (child, over))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (child, _): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        let hitbox = matches!(self.toward, Toward::Pointer).then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal));
        child.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (child, over): &mut Self::RequestLayoutState,
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(hitbox) = hitbox.take() {
            // what slid from under the pointer, or under it, without a move of the pointer
            if over.replace(hitbox.is_hovered(window)) != hitbox.is_hovered(window) {
                window.request_animation_frame();
            }
            let over = over.clone();
            let view = window.current_view();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == gpui::DispatchPhase::Capture && over.get() != hitbox.is_hovered(window) {
                    over.set(!over.get());
                    cx.notify(view);
                }
            });
        }
        child.paint(window, cx);
    }
}

thread_local! {
    /// the frame being drawn, and the entrances by name: when each began and the last frame it was in
    static FRAME: Cell<u64> = const { Cell::new(0) };
    /// a pane on its way, and where the last step left it
    static SCROLL: RefCell<Option<(gpui::ScrollHandle, Way, f32)>> = const { RefCell::new(None) };
    static WAYS: RefCell<HashMap<String, Way>> = RefCell::new(HashMap::new());
    static HOT: RefCell<HashMap<String, Way>> = RefCell::new(HashMap::new());
    static POPS: RefCell<HashMap<String, Instant>> = RefCell::new(HashMap::new());
    static CAMES: RefCell<HashMap<String, (Instant, u64)>> = RefCell::new(HashMap::new());
}

/// Takes a pane to `y` (its offset, so down is below zero) by a glide.
pub fn scroll_to(pane: &gpui::ScrollHandle, y: f32) {
    let from = f32::from(pane.offset().y);
    SCROLL.set(Some((pane.clone(), Way { from, to: y, since: Instant::now() }, from)));
}

/// The glide's next step. The wheel, or anything else that moved the pane, ends it.
fn scroll_step() {
    let Some((pane, way, was)) = SCROLL.take() else { return };
    let at = pane.offset();
    if (f32::from(at.y) - was).abs() > 1.5 {
        return;
    }
    let now = way.at(SCROLLS);
    pane.set_offset(gpui::point(at.x, px(now)));
    if way.moving(SCROLLS) {
        SCROLL.set(Some((pane, way, now)));
    }
}

/// A new frame of the window: what was not in the last one has gone, and comes anew.
pub fn frame() {
    let now = FRAME.get() + 1;
    FRAME.set(now);
    scroll_step();
    CAMES.with_borrow_mut(|c| c.retain(|_, (_, last)| *last + 1 >= now));
}

/// How far through its entrance `name` is, 0 to 1: it began in the first frame it was drawn in.
pub fn came(name: &str) -> f32 {
    let now = FRAME.get();
    CAMES.with_borrow_mut(|c| {
        let since = match c.get_mut(name) {
            Some((since, last)) => {
                *last = now;
                *since
            }
            None => {
                let since = Instant::now();
                c.insert(name.to_string(), (since, now));
                since
            }
        };
        ease_out(crate::motion::part(since, CAME))
    })
}

/// A value the window keeps by name, gliding to `to` when it changes (the search field's width).
pub fn glide(name: &str, to: f32) -> f32 {
    WAYS.with_borrow_mut(|w| {
        let way = w.entry(name.to_string()).or_insert(Way { from: to, to, since: Instant::now() });
        way.head(to, KNOB);
        way.at(KNOB)
    })
}

/// The pointer came onto the card `key`, or left it.
pub fn over(key: &str, on: bool) {
    HOT.with_borrow_mut(|h| {
        let now = Instant::now();
        h.entry(key.to_string()).or_insert(Way { from: 0., to: 0., since: now }).head(f32::from(u8::from(on)), FAST);
        h.retain(|_, w| w.to != 0. || w.moving(FAST));
    });
}

/// How lit the card `key` is by the pointer, 0 to 1.
pub fn hot(key: &str) -> f32 {
    HOT.with_borrow(|h| h.get(key).map_or(0., |w| w.at(FAST)))
}

/// A control answers a press that changed it: `key` fades into its new look.
pub fn pop(key: &str) {
    POPS.with_borrow_mut(|p| {
        p.retain(|_, at| at.elapsed() < POP);
        p.insert(key.to_string(), Instant::now());
    });
}

/// How far `key` is into the look its press gave it: 0 at the press, 1 at rest. For colour and light
/// only: an icon is a letter, and a letter that changes its size every frame shakes on the pixels.
pub fn popped(key: &str) -> f32 {
    POPS.with_borrow(|p| p.get(key).map_or(1., |at| settle(crate::motion::part(*at, POP))))
}

/// Most of the way at once, for the button is never seen empty; then slower.
fn settle(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Whether anything kept by name is on its way.
pub fn coming() -> bool {
    CAMES.with_borrow(|c| c.values().any(|(since, _)| since.elapsed() < CAME))
        || WAYS.with_borrow(|w| w.values().any(|w| w.moving(KNOB)))
        || HOT.with_borrow(|h| h.values().any(|w| w.moving(FAST)))
        || SCROLL.with_borrow(Option::is_some)
        || POPS.with_borrow(|p| p.values().any(|at| at.elapsed() < POP))
}

/// A control's hover look put on it where it stands in the chain: `lit` is `hover` for a colour and a
/// border, fading. As round as the control was made before it, so it goes after `rounded_…`.
pub trait Lit: Sized {
    fn lit(self, bg: impl Into<Rgba>, edge: Option<Rgba>) -> Self;
}

impl Lit for gpui::Stateful<gpui::Div> {
    fn lit(mut self, bg: impl Into<Rgba>, edge: Option<Rgba>) -> Self {
        let bg = bg.into();
        let style = self.style();
        let round = style.corner_radii.clone();
        let out = if style.border_widths.top.is_some() { -1. } else { 0. };
        self.child(felt("lit-over", move |t| {
            let mut d = div().absolute().top(px(out)).left(px(out)).right(px(out)).bottom(px(out));
            d.style().corner_radii = round;
            if t == 0. {
                return d.into_any_element();
            }
            let d = d.bg(alpha(bg, t));
            match edge {
                Some(c) => d.border_1().border_color(alpha(c, t)),
                None => d,
            }
            .into_any_element()
        }))
    }
}

/// A box coming in: from a little under its place, and out of nothing.
pub trait Comes: Styled + Sized {
    fn comes(self, name: &str) -> Self {
        match came(name) {
            1. => self,
            t => self.opacity(t).top(px(12. * (1. - t))),
        }
    }
}
impl<T: Styled> Comes for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_turned_back_half_way_starts_from_where_it_is() {
        let mut way = Way { from: 0., to: 1., since: Instant::now() - Duration::from_millis(20) };
        let here = way.at(FAST);
        assert!(here > 0. && here < 1.);
        way.head(0., FAST);
        assert!((way.from - here).abs() < 0.2 && way.to == 0. && way.moving(FAST));
    }

    #[test]
    fn a_pressed_control_only_goes_forward_and_comes_to_rest() {
        assert_eq!((settle(0.), settle(1.)), (0., 1.));
        assert!((0..100).all(|i| settle(i as f32 / 100.) < settle((i + 1) as f32 / 100.)));
    }

    #[test]
    fn what_left_the_window_comes_in_anew() {
        frame();
        came("a window");
        CAMES.with_borrow_mut(|c| c.get_mut("a window").unwrap().0 -= Duration::from_secs(1));
        frame();
        assert_eq!(came("a window"), 1., "it stays through the frames it is in");
        frame();
        frame();
        assert!(came("a window") < 1.);
    }
}
