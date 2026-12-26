//! What the mascot does besides showing a face (renderer/ui/theme.ts, ui/theme-menu.ts): the turn
//! that carries a theme change, the rainbow's round of the eight heroes, and the right-button menu
//! that loads, saves and drops a theme of one's own. A custom theme's picture is drawn here too
//! (ui/custom-theme.ts themeCss).

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{anchored, deferred, div, img, prelude::*, px, AnyElement, Context, FontWeight, ObjectFit, RenderImage, Window};

use super::settings_themes::{load_stored_theme, theme_round, HALLOWEEN_ON};
use crate::feel::Comes;
use crate::icons::icon;
use crate::motion;
use crate::theme::*;
use crate::{L, Shell};

/// `.tb-mascot.spinning`: the turn takes --dur-medium-long, and the theme changes half way.
pub const SPIN: Duration = Duration::from_millis(300);
/// `.tb-mascot`'s own transition, --dur-base
const LEAN: Duration = Duration::from_millis(200);

/// How the face stands: its size and its turn, degrees clockwise.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub scale: f32,
    pub deg: f32,
}

pub const REST: Pose = Pose { scale: 1., deg: 0. };
/// `.tb-mascot:hover`
const UNDER_POINTER: Pose = Pose { scale: 1.18, deg: -6. };
/// `.tb-mascot:active`
const PRESSED: Pose = Pose { scale: 0.94, deg: 0. };

impl Pose {
    fn to(self, to: Pose, t: f32) -> Pose {
        Pose { scale: self.scale + (to.scale - self.scale) * t, deg: self.deg + (to.deg - self.deg) * t }
    }
}

/// `mascotSpin`: the old hero turns away and shrinks, the new one turns back.
pub fn spin_pose(t: f32) -> Pose {
    let half = Pose { scale: 0.4, deg: 180. };
    if t < 0.5 {
        REST.to(half, motion::ease_standard(t * 2.))
    } else {
        half.to(Pose { scale: 1., deg: 360. }, motion::ease_standard(t * 2. - 1.))
    }
}

/// The face on its way from one stand to another.
pub struct Lean {
    from: Pose,
    to: Pose,
    since: Instant,
}

impl Default for Lean {
    fn default() -> Self {
        Lean { from: REST, to: REST, since: Instant::now() }
    }
}

impl Lean {
    fn now(&self) -> Pose {
        self.from.to(self.to, motion::spring(motion::part(self.since, LEAN)))
    }

    fn head(&mut self, to: Pose) {
        if self.to != to {
            *self = Lean { from: self.now(), to, since: Instant::now() };
        }
    }

    pub fn moving(&self) -> bool {
        self.from != self.to && self.since.elapsed() < LEAN
    }
}

/// The side of the box a turned face is drawn in, for a face of `FACE` px at its largest, corner up.
const FACE: f32 = 24.;
const TURNED: f32 = 44.;

/// `src` (straight alpha) turned and sized into a square of `side` pixels, `face` of them its width
/// at rest: GPUI itself draws pictures upright only.
fn turned(src: &image::RgbaImage, side: u32, face: f32, pose: Pose) -> image::RgbaImage {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (sin, cos) = pose.deg.to_radians().sin_cos();
    let step = w.max(h) / (face * pose.scale).max(0.01);
    let mid = side as f32 / 2.;
    let at = |x: i64, y: i64| -> [f32; 4] {
        if x < 0 || y < 0 || x >= src.width() as i64 || y >= src.height() as i64 {
            return [0.; 4];
        }
        let p = src.get_pixel(x as u32, y as u32).0.map(f32::from);
        let a = p[3] / 255.;
        [p[0] * a, p[1] * a, p[2] * a, a]
    };
    image::RgbaImage::from_fn(side, side, |x, y| {
        let mut sum = [0f32; 4];
        // four looks into each pixel, for a face shrunk by its turn not to crumble
        for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let (dx, dy) = (x as f32 + ox - mid, y as f32 + oy - mid);
            let sx = (dx * cos + dy * sin) * step + w / 2. - 0.5;
            let sy = (dy * cos - dx * sin) * step + h / 2. - 0.5;
            let (x0, y0) = (sx.floor(), sy.floor());
            let (fx, fy) = (sx - x0, sy - y0);
            for (nx, ny, part) in [(0, 0, (1. - fx) * (1. - fy)), (1, 0, fx * (1. - fy)), (0, 1, (1. - fx) * fy), (1, 1, fx * fy)] {
                let p = at(x0 as i64 + nx, y0 as i64 + ny);
                (0..4).for_each(|i| sum[i] += p[i] * part / 4.);
            }
        }
        let a = sum[3];
        let c = |v: f32| if a > 0. { (v / a).round().clamp(0., 255.) as u8 } else { 0 };
        image::Rgba([c(sum[0]), c(sum[1]), c(sum[2]), (a * 255.).round() as u8])
    })
}

/// The colours of the blades of a theme's wheel: taken evenly from the line under its title bar, or
/// the theme's main ones when it has no such line.
fn blades(p: &Palette) -> [gpui::Rgba; 6] {
    let Some(stops) = p.trim_stops.filter(|s| s.n > 1) else { return [p.primary, p.accent, p.secondary, p.primary, p.accent, p.secondary] };
    std::array::from_fn(|i| {
        let at = i as f32 / 6. * (stops.n - 1) as f32;
        let k = at as usize;
        mix(stops.c[k + 1], at.fract(), stops.c[k])
    })
}

/// The mascot of a theme that has no hero: a wheel of curved blades in the theme's own colours.
fn wheel(pose: Pose) -> AnyElement {
    let colours = blades(&palette());
    gpui::canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let mid = b.center();
            let r = FACE * 0.44 * pose.scale;
            let at = |deg: f32, far: f32| {
                let (sin, cos) = (deg + pose.deg).to_radians().sin_cos();
                gpui::point(mid.x + px(cos * far * r), mid.y + px(sin * far * r))
            };
            for (i, colour) in colours.into_iter().enumerate() {
                let deg = i as f32 * 60. - 90.;
                let mut path = gpui::PathBuilder::fill();
                path.move_to(at(deg, 0.2));
                path.curve_to(at(deg + 34., 1.), at(deg - 4., 0.68));
                // the rim: its middle point pulled out for the arc to stay round
                path.curve_to(at(deg + 82., 1.), at(deg + 58., 1.095));
                path.curve_to(at(deg + 48., 0.2), at(deg + 44., 0.68));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, colour);
                }
            }
        },
    )
    .size(px(FACE))
    .flex_none()
    .into_any_element()
}

/// The snowflake of the winter theme, drawn by lines for it to turn like the faces do.
fn snowflake(pose: Pose) -> AnyElement {
    let colour = primary();
    gpui::canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let mid = b.center();
            let r = FACE * 0.42 * pose.scale;
            let to = |deg: f32, far: f32| {
                let (sin, cos) = (deg + pose.deg).to_radians().sin_cos();
                (cos * far * r, sin * far * r)
            };
            let mut path = gpui::PathBuilder::stroke(px(1.7 * pose.scale));
            let mut line = |a: (f32, f32), b: (f32, f32)| {
                path.move_to(gpui::point(mid.x + px(a.0), mid.y + px(a.1)));
                path.line_to(gpui::point(mid.x + px(b.0), mid.y + px(b.1)));
            };
            for arm in 0..6 {
                let deg = arm as f32 * 60. + 30.;
                line((0., 0.), to(deg, 1.));
                let fork = to(deg, 0.52);
                line(fork, to(deg - 24., 0.9));
                line(fork, to(deg + 24., 0.9));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .size(px(FACE))
    .flex_none()
    .into_any_element()
}

/// The mascot's picture taken apart: GPUI plays a moving picture by drawing the whole window at the
/// screen's own rate, so its pictures are drawn one at a time here, on the lights' slow clock.
pub struct Face {
    /// the picture they are of
    of: u64,
    /// each with the moment it ends, ms from the first
    frames: Vec<(Arc<RenderImage>, image::RgbaImage, u32)>,
    /// the last one drawn turned: of which picture, how it stood and how large, and itself
    turned: Option<(gpui::ImageId, Pose, u32, Arc<RenderImage>)>,
}

impl Face {
    fn read(of: &gpui::Image) -> Face {
        use image::AnimationDecoder;
        let mut end = 0;
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&of.bytes));
        let frames = decoder.map(|d| d.into_frames().take_while(Result::is_ok).flatten().collect::<Vec<_>>()).unwrap_or_default();
        // a picture that does not move is a single one
        let frames = if frames.is_empty() {
            image::load_from_memory(&of.bytes).map(|i| vec![image::Frame::new(i.thumbnail(96, 96).to_rgba8())]).unwrap_or_default()
        } else {
            frames
        };
        let frames: Vec<_> = frames
            .into_iter()
            .map(|f| {
                let (ms, of) = f.delay().numer_denom_ms();
                end += (ms / of.max(1)).max(20);
                let mut buf = f.into_buffer();
                // GPUI draws blue first
                buf.pixels_mut().for_each(|p| p.0.swap(0, 2));
                (Arc::new(RenderImage::new(vec![image::Frame::new(buf.clone())])), buf, end)
            })
            .collect();
        Face { of: of.id(), frames, turned: None }
    }

    fn now(&self) -> Option<&(Arc<RenderImage>, image::RgbaImage, u32)> {
        let whole = self.frames.last()?.2;
        let at = (crate::theme_fx::round(whole as f32 / 1000.) * whole as f32) as u32;
        self.frames.iter().find(|(_, _, end)| at < *end).or(self.frames.last())
    }

    /// The picture for this moment as it stands in `pose`, in a square of `TURNED` px.
    fn standing(&mut self, pose: Pose, window: &mut Window) -> Option<Arc<RenderImage>> {
        let dpr = window.scale_factor();
        let side = (TURNED * dpr).round() as u32;
        let (upright, pixels, _) = self.now()?;
        let of = upright.id;
        if let Some((o, p, s, image)) = &self.turned
            && (*o, *p, *s) == (of, pose, side)
        {
            return Some(image.clone());
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(turned(pixels, side, FACE * dpr, pose))]));
        self.let_go(window);
        self.turned = Some((of, pose, side, image.clone()));
        Some(image)
    }

    /// The turned picture leaves the graphics card's memory: there is a new one for every step.
    fn let_go(&mut self, window: &mut Window) {
        if let Some((.., old)) = self.turned.take() {
            let _ = window.drop_image(old);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeAction {
    Load,
    Save,
    Drop,
}

/// ui/menu.ts MenuItem: a word with an icon, or a line between groups.
#[derive(Clone)]
pub struct ThemeMenuItem {
    pub label: String,
    pub icon: &'static str,
    pub danger: bool,
    pub separator: bool,
    pub action: ThemeAction,
}

/// theme-menu.ts bindThemeMenu: the items and their order; dropping is offered only with a theme of one's own.
pub fn menu_entries(is_custom: bool, has_custom: bool) -> Vec<ThemeMenuItem> {
    let item = |label: String, icon: &'static str, danger: bool, action: ThemeAction| ThemeMenuItem { label, icon, danger, separator: false, action };
    let mut out = vec![
        item(L!("Загрузить тему из файла…"), "upload_file", false, ThemeAction::Load),
        item(if is_custom { L!("Сохранить тему в файл…") } else { L!("Сохранить эти цвета как тему…") }, "download", false, ThemeAction::Save),
    ];
    if has_custom {
        out.push(ThemeMenuItem { label: String::new(), icon: "", danger: false, separator: true, action: ThemeAction::Drop });
        out.push(item(L!("Убрать свою тему"), "delete", true, ThemeAction::Drop));
    }
    out
}

impl Shell {
    /// The mascot for this moment, in the middle of its place: upright, or as the pointer or its
    /// turn has it stand.
    pub fn mascot_face(&mut self, picture: Option<Arc<gpui::Image>>, window: &mut Window) -> Option<AnyElement> {
        let pose = self.mascot_pose();
        // the face before stays until the new one is read: without one the bar would jump
        if let Some(picture) = &picture
            && self.face.as_ref().is_none_or(|f| f.of != picture.id())
        {
            if let Some(old) = &mut self.face {
                old.let_go(window);
            }
            self.face = Some(Face::read(picture));
        }
        let face = self.face.as_mut()?;
        let (frame, side) = if pose == REST { (face.now().map(|f| f.0.clone()), FACE) } else { (face.standing(pose, window), TURNED) };
        Some(match frame {
            Some(frame) => img(frame).size(px(side)).flex_none().into_any_element(),
            None => img(picture?).size(px(FACE * pose.scale)).flex_none().into_any_element(),
        })
    }

    pub fn mascot_leans(&self) -> bool {
        self.motion.lean.to != REST
    }

    pub fn mascot_snowflake(&mut self) -> AnyElement {
        snowflake(self.mascot_pose())
    }

    pub fn mascot_wheel(&mut self) -> AnyElement {
        wheel(self.mascot_pose())
    }

    /// The pointer came to the mascot, pressed it, or went away.
    pub fn mascot_lean(&mut self, over: bool, pressed: bool, cx: &mut Context<Self>) {
        self.motion.lean.head(if pressed { PRESSED } else if over { UNDER_POINTER } else { REST });
        cx.notify();
    }

    /// The mascot stands straight at once.
    pub(crate) fn mascot_rest(&mut self) {
        self.motion.spin = None;
        self.motion.lean = Lean { from: REST, to: REST, since: Instant::now() };
    }

    /// theme.ts spin: the mascot turns and `swap` runs half way; a turn already under way swaps at once.
    pub fn spin_then(&mut self, swap: impl FnOnce(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        if self.motion.spin.is_some_and(|at| at.elapsed() < SPIN) {
            swap(self, cx);
            return;
        }
        self.motion.spin = Some(Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SPIN / 2).await;
            let _ = this.update(cx, |this, cx| swap(this, cx));
        })
        .detach();
    }

    /// `.spinning:hover` has no stand of its own: after its turn the face leans to the pointer anew.
    fn mascot_pose(&mut self) -> Pose {
        if let Some(at) = self.motion.spin {
            if at.elapsed() < SPIN {
                return spin_pose(motion::part(at, SPIN));
            }
            self.motion.spin = None;
            let to = self.motion.lean.to;
            self.motion.lean = Lean { from: REST, to, since: Instant::now() };
        }
        self.motion.lean.now()
    }

    /// theme.ts: a click goes to the next theme of the round, unless the face is still turning.
    pub fn next_theme(&mut self, cx: &mut Context<Self>) {
        if self.motion.spin.is_some_and(|at| at.elapsed() < SPIN) {
            return;
        }
        self.wear_theme(self.theme_after(), cx);
    }

    /// The theme a press on the mascot goes to: the next of the round, the first hero's from a theme
    /// that is not in it.
    pub fn theme_after(&self) -> String {
        let round = theme_round(self.set_ui.custom_theme.is_some(), self.set_ui.secret_on, self.set_ui.blood_on && HALLOWEEN_ON, self.event_on);
        let at = round.iter().position(|id| *id == self.settings.theme);
        round[at.map_or(0, |i| (i + 1) % round.len())].to_string()
    }

    /// At start: the user's own theme, and the loop that moves the rainbow to the next hero every HUE_MS.
    pub fn start_themes(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = load_stored_theme() {
            set_custom_palette(Some(t.palette));
            self.set_ui.custom_theme = Some(t);
            if self.settings.theme == "custom" {
                set_theme("custom");
            }
        }
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(HUE_MS)).await;
            let alive = this.update(cx, |this, cx| {
                if rainbow_worn() && !crate::rest::resting() {
                    let next = hue_at((hue() as u64 + 1) * HUE_MS);
                    this.spin_then(move |_, cx| {
                        set_hue(next);
                        cx.notify();
                    }, cx);
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
    }

    /// custom-theme.ts themeCss: the theme's picture under the window, the floor colour over it at 82%.
    pub fn theme_backdrop(&self) -> Option<AnyElement> {
        if self.settings.theme != "custom" {
            return None;
        }
        let picture = self.set_ui.custom_theme.as_ref()?.picture.clone()?;
        Some(
            div()
                .absolute()
                .size_full()
                .child(img(picture).size_full().object_fit(ObjectFit::Cover))
                .child(div().absolute().size_full().bg(alpha(palette().surface, 0.82)))
                .into_any_element(),
        )
    }

    /// The menu on the mascot, at the click (ui/menu.ts); a click outside closes it.
    pub fn mascot_menu_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (x, y) = self.mascot_menu?;
        let is_custom = self.settings.theme == "custom";
        let items = menu_entries(is_custom, self.set_ui.custom_theme.is_some());
        Some(
            deferred(
                anchored().position(gpui::point(px(x), px(y))).snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id("mascotMenu")
                        .comes("mascotMenu")
                        .occlude()
                        .min_w(px(232.))
                        .p_1()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface_solid())
                        .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.mascot_menu = None;
                            cx.notify();
                        }))
                        .child(super::widgets::shuts_on_scroll(|this, _| this.mascot_menu = None, cx))
                        .children(items.into_iter().enumerate().map(|(i, it)| {
                            if it.separator {
                                return div().h(px(1.)).my_1().mx_2().bg(border()).into_any_element();
                            }
                            let (is_danger, action) = (it.danger, it.action);
                            div()
                                .id(("mascotMenuItem", i))
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(px(RADIUS_XS))
                                .text_size(px(TEXT_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_color(if is_danger { danger() } else { muted() })
                                .hover(move |s| {
                                    s.bg(if is_danger { alpha(danger(), 0.14) } else { state_hover() })
                                        .text_color(if is_danger { danger() } else { text() })
                                })
                                .child(icon(it.icon, 16.).text_color(if is_danger { danger() } else { primary() }))
                                .child(it.label.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.mascot_menu = None;
                                    cx.notify();
                                    match action {
                                        ThemeAction::Load => this.load_custom_theme(cx),
                                        ThemeAction::Save => this.save_custom_theme(is_custom, cx),
                                        ThemeAction::Drop => this.drop_custom_theme(is_custom, cx),
                                    }
                                }))
                                .into_any_element()
                        })),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_turns_all_the_way_round_and_is_smallest_half_way() {
        assert_eq!(spin_pose(0.), REST);
        assert_eq!(spin_pose(0.5), Pose { scale: 0.4, deg: 180. });
        assert_eq!(spin_pose(1.), Pose { scale: 1., deg: 360. });
        assert!((1..=100).all(|i| spin_pose(i as f32 / 100.).deg >= spin_pose((i - 1) as f32 / 100.).deg));
    }

    #[test]
    fn a_picture_turned_a_quarter_clockwise_has_its_top_on_the_right() {
        let red = image::Rgba([255, 0, 0, 255]);
        let src = image::RgbaImage::from_fn(8, 8, |_, y| if y < 4 { red } else { image::Rgba([0, 0, 255, 255]) });
        let out = turned(&src, 16, 8., Pose { scale: 1., deg: 90. });
        assert_eq!((out.get_pixel(10, 8).0, out.get_pixel(5, 8).0), ([255, 0, 0, 255], [0, 0, 255, 255]));
        assert_eq!(out.get_pixel(1, 1).0[3], 0, "nothing past the picture's edge");
    }

    #[test]
    fn a_theme_without_a_hero_has_a_wheel_of_its_own_colours() {
        for id in ["sunset", "abyss", "neon", "rgb", "plasma", "toxic"] {
            assert_eq!(crate::data::mascot_hero(id), None);
            let c = blades(&palette_of(id).unwrap());
            assert!(c.iter().any(|x| *x != c[0]), "{id} is of one colour");
        }
    }

    #[test]
    fn dropping_is_offered_only_with_a_theme_of_ones_own() {
        assert_eq!(menu_entries(false, false).len(), 2);
        let with = menu_entries(true, true);
        assert_eq!(with.len(), 4);
        assert!(with[3].danger && with[2].separator);
    }

    #[test]
    fn the_rainbow_goes_round_the_eight() {
        assert_eq!((hue_at(0), hue_at(HUE_MS - 1), hue_at(HUE_MS), hue_at(HUE_MS * 8)), (0, 0, 1, 0));
    }
}
