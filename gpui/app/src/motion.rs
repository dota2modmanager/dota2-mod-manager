//! What moves in the window without being asked (renderer/styles: `cardIn`, `pictureArrives`,
//! `slideIn`; renderer/motion). Everything is drawn from the time gone by since it began, and the
//! window draws itself again only while something is under way.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{px, Styled};

/// --dur-medium and --dur-medium-long
pub const MEDIUM: Duration = Duration::from_millis(250);
pub const FADE: Duration = Duration::from_millis(300);
/// the longest entrance: the last staggered card's delay and its own time
const ENTRANCE: Duration = Duration::from_millis(1400);

thread_local! {
    /// when a picture waited for came in, by its id, until it has faded in
    static ARRIVED: RefCell<HashMap<u64, Instant>> = RefCell::new(HashMap::new());
}

pub fn picture_arrived(id: u64) {
    ARRIVED.with_borrow_mut(|a| a.insert(id, Instant::now()));
}

/// How much of a picture shows: whole, but for one that has just come in.
pub fn picture_shown(id: u64) -> f32 {
    ARRIVED.with_borrow(|a| a.get(&id).map_or(1., |at| ease_out(part(*at, FADE))))
}

fn pictures_arriving() -> bool {
    ARRIVED.with_borrow_mut(|a| {
        a.retain(|_, at| at.elapsed() < FADE);
        !a.is_empty()
    })
}

pub fn part(since: Instant, of: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / of.as_secs_f32()).clamp(0., 1.)
}

/// --ease, cubic-bezier(0.16, 1, 0.3, 1)
pub fn ease_out(t: f32) -> f32 {
    bezier(0.16, 1., 0.3, 1., t)
}

/// --ease-standard, cubic-bezier(0.2, 0, 0, 1)
pub fn ease_standard(t: f32) -> f32 {
    bezier(0.2, 0., 0., 1., t)
}

/// --ease-spring, cubic-bezier(0.34, 1.4, 0.64, 1): past the end and back to it
pub fn spring(t: f32) -> f32 {
    bezier(0.34, 1.4, 0.64, 1., t)
}

/// slow at both ends, for what turns into something else
pub fn ease_in_out(t: f32) -> f32 {
    bezier(0.6, 0., 0.2, 1., t)
}

/// CSS `cubic-bezier`: the curve's height where its x is `t`, found by halving.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let at = |a: f32, b: f32, s: f32| 3. * a * s * (1. - s) * (1. - s) + 3. * b * s * s * (1. - s) + s * s * s;
    let (mut low, mut high) = (0., 1.);
    for _ in 0..18 {
        let mid = (low + high) / 2.;
        if at(x1, x2, mid) < t { low = mid } else { high = mid }
    }
    at(y1, y2, (low + high) / 2.)
}

/// `cardIn`: from 14 px under its place and unseen, each card a little after the one before it.
#[derive(Clone, Copy)]
pub struct CardIn {
    pub since: Instant,
    pub step_ms: f32,
    pub dur_ms: f32,
    /// the last card that waits longer than the one before
    pub most: usize,
}

impl CardIn {
    fn shown(&self, i: usize) -> f32 {
        let ms = self.since.elapsed().as_secs_f32() * 1000. - i.min(self.most) as f32 * self.step_ms;
        ease_out((ms / self.dur_ms).clamp(0., 1.))
    }
}

pub trait Enters: Styled + Sized {
    fn enters(self, card: CardIn, i: usize) -> Self {
        match card.shown(i) {
            1. => self,
            t => self.opacity(t).top(px(14. * (1. - t))),
        }
    }
}
impl<T: Styled> Enters for T {}

/// When the screen on show came up, told by what it shows.
pub struct Screen {
    key: String,
    since: Instant,
}

impl Default for Screen {
    fn default() -> Self {
        Screen { key: String::new(), since: Instant::now() }
    }
}

impl Screen {
    pub fn show(&mut self, key: String) {
        if self.key != key {
            *self = Screen { key, since: Instant::now() };
        }
    }

    /// Nothing on show: the same screen again comes in anew.
    pub fn close(&mut self) {
        self.key.clear();
    }

    /// `viewIn`: how much of a page that has just come up shows.
    pub fn shown(&self) -> f32 {
        ease_out(part(self.since, MEDIUM))
    }

    /// `.card`
    pub fn cards(&self) -> CardIn {
        CardIn { since: self.since, step_ms: 22., dur_ms: 400., most: 28 }
    }
}

/// A length as the layout draws it: every authored one is rounded to whole pixels of the screen, so
/// a place counted by adding rows up has to add the rounded ones.
pub fn on_screen(length: f32, scale: f32) -> f32 {
    let at = length * scale;
    (at.abs() - 0.5).ceil().copysign(at) / scale
}

/// A rail's highlight: it travels from the row that had it to the one picked (Rail.tsx `layoutId`).
#[derive(Default)]
pub struct Pill {
    on: Option<(String, f32)>,
    from: f32,
    since: Option<Instant>,
}

impl Pill {
    /// Where to draw it for a row `y` px down the rail. A row that moved by itself, a section
    /// folding over it, takes the highlight along.
    pub fn at(&mut self, key: &str, y: f32) -> f32 {
        if let Some((was, old)) = &self.on
            && was != key
        {
            self.from = self.place(*old);
            self.since = Some(Instant::now());
        }
        self.on = Some((key.to_string(), y));
        self.place(y)
    }

    fn place(&self, to: f32) -> f32 {
        let t = self.since.map_or(1., |s| ease_standard(part(s, MEDIUM)));
        self.from + (to - self.from) * t
    }

    pub fn gone(&mut self) {
        *self = Pill::default();
    }

    fn moving(&self) -> bool {
        self.since.is_some_and(|s| s.elapsed() < MEDIUM)
    }
}

/// The rail's sections folding and unfolding: when each was last pressed.
#[derive(Default)]
pub struct Folds(HashMap<String, Instant>);

impl Folds {
    pub fn pressed(&mut self, key: &str) {
        self.0.insert(key.to_string(), Instant::now());
    }

    /// How much of a section is open, from 0 to 1.
    pub fn open(&self, key: &str, folded: bool) -> f32 {
        let t = self.0.get(key).map_or(1., |at| ease_standard(part(*at, MEDIUM)));
        if folded { 1. - t } else { t }
    }

    fn moving(&self) -> bool {
        self.0.values().any(|at| at.elapsed() < MEDIUM)
    }
}

#[derive(Default)]
pub struct Motion {
    pub page: Screen,
    /// the hero's window, over the page
    pub ward: Screen,
    pub pill: Pill,
    pub folds: Folds,
    /// since when the progress card shows
    pub progress: Option<Instant>,
    /// when the newest toast came
    pub toast: Option<Instant>,
    /// when the update bar came (update.rs)
    pub update: Option<Instant>,
    /// when the bar about a game that closed early came or changed (crash_hunt.rs)
    pub hunt: Option<Instant>,
    /// when the mascot began its turn (theme.ts spin)
    pub spin: Option<Instant>,
    /// how the mascot stands by the pointer
    pub lean: crate::pages::theme_menu::Lean,
}

impl Motion {
    /// Whether the window has to draw itself again for the next frame.
    pub fn under_way(&self) -> bool {
        let fresh = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < FADE);
        pictures_arriving()
            || self.page.since.elapsed() < ENTRANCE
            || self.ward.since.elapsed() < ENTRANCE
            || self.pill.moving()
            || self.folds.moving()
            || fresh(self.progress)
            || self.toast.is_some_and(|at| at.elapsed() < crate::toast_line::OUT)
            || fresh(self.update)
            || fresh(self.hunt)
            || self.lean.moving()
            || self.spin.is_some_and(|at| at.elapsed() < crate::pages::theme_menu::SPIN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_and_end_where_css_has_them() {
        for ease in [ease_out, ease_standard] {
            assert_eq!((ease(0.), ease(1.)), (0., 1.));
            assert!((1..10).all(|i| ease(i as f32 / 10.) > ease((i - 1) as f32 / 10.)));
        }
        // cubic-bezier(0.16, 1, 0.3, 1) is nearly there by the middle
        assert!(ease_out(0.5) > 0.95);
    }

    #[test]
    fn the_first_highlight_does_not_travel_and_the_next_starts_where_it_was() {
        let mut pill = Pill::default();
        assert_eq!(pill.at("a", 40.), 40.);
        assert_eq!(pill.at("a", 60.), 60., "its row moved and took it along");
        assert!((pill.at("b", 200.) - 60.).abs() < 20.);
    }

    #[test]
    fn the_highlight_stays_on_its_row_at_every_scale() {
        for percent in [75, 80, 85, 90, 95, 100, 110, 125, 150, 175] {
            let scale = percent as f32 / 100.;
            let row = on_screen(31., scale);
            let pixels = row * scale;
            assert!((pixels - pixels.round()).abs() < 1e-3, "{percent}%: a row is {pixels} px");
            assert!((row - 31.).abs() <= 0.5 / scale + 1e-3, "{percent}%");
        }
        assert_eq!(on_screen(31., 1.), 31.);
    }

    #[test]
    fn a_section_nobody_pressed_is_simply_open_or_folded() {
        let mut folds = Folds::default();
        assert_eq!((folds.open("x", false), folds.open("x", true)), (1., 0.));
        folds.pressed("x");
        assert!(folds.open("x", true) > 0.5, "it folds from open");
    }
}
