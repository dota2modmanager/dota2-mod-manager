//! The window's winter dressing (renderer/ui/winter.ts, styles/winter.css):
//! a garland of nine swinging, spinning snowflakes under the title bar, a snowman over the status
//! bar whose eyes follow the pointer and whose hat jumps on click, a sack of sweets on the right
//! that rocks and spills candies on click, and the shovel button that appears once the snow drift
//! grows deep enough.

use std::f32::consts::{PI, TAU};
use std::time::Instant;

use gpui::{
    canvas, div, point, prelude::*, px, rgb, rgba, AnyElement, Bounds, Context, CursorStyle, MouseButton, PathBuilder,
    Pixels, Point, Rgba, Window,
};

use super::event_snow::paint_snow;
use crate::chrome::{STATUS_H, TB_H};
use crate::icons::icon;
use crate::theme::*;
use crate::Shell;

const CANDY_COLOURS: [u32; 6] = [0xff5a6e, 0xffd34d, 0x6fd16f, 0x5cb6ff, 0xc58bff, 0xff9a3c];
const HAT_MS: f32 = 520.0;
const ROCK_MS: f32 = 600.0;
const CANDY_MS: f32 = 1100.0;

#[derive(Clone, Copy)]
struct Hang {
    x_frac: f32,
    len: f32,
    period: f32,
    delay: f32,
}

#[derive(Clone, Copy)]
struct Candy {
    born: Instant,
    color: u32,
    dx: f32,
    hop: f32,
    rot: f32,
}

pub struct WinterDressing {
    hangs: [Hang; 9],
    hat_at: Option<Instant>,
    rock_at: Option<Instant>,
    candies: Vec<Candy>,
    rng: u64,
}

impl Default for WinterDressing {
    fn default() -> Self {
        let mut rng: u64 = 0x517c_c1b7_2722_0a95;
        let mut next = || -> f32 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            ((rng >> 11) as f64 / (1u64 << 53) as f64) as f32
        };
        let hangs = std::array::from_fn(|i| Hang {
            x_frac: (i as f32 + 0.5) / 9.0,
            len: 12.0 + ((i * 7) % 5) as f32 * 7.0,
            delay: next() * 6.0,
            period: 4.0 + next() * 3.0,
        });
        Self { hangs, hat_at: None, rock_at: None, candies: Vec::new(), rng }
    }
}

impl WinterDressing {
    fn rand01(&mut self) -> f32 {
        if self.rng == 0 {
            self.rng = 0x9e37_79b9_7f4a_7c15;
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 11) as f64 / (1u64 << 53) as f64) as f32
    }

    pub fn jump_hat(&mut self, now: Instant) {
        self.hat_at = Some(now);
    }

    /// winter.ts sack click: rock the sack and spill six tumbling candies.
    pub fn spill_sack(&mut self, now: Instant) {
        self.rock_at = Some(now);
        for i in 0..6 {
            let dx = -70.0 + (i as f32 / 5.0) * 90.0 + (self.rand01() * 20.0 - 10.0);
            let rot = (self.rand01() * 720.0 - 360.0).to_radians();
            let hop = 50.0 + self.rand01() * 40.0;
            self.candies.push(Candy { born: now, color: CANDY_COLOURS[i % CANDY_COLOURS.len()], dx, hop, rot });
        }
        if self.candies.len() > 48 {
            let drop = self.candies.len() - 48;
            self.candies.drain(..drop);
        }
    }

    pub fn prune_candies(&mut self, now: Instant) {
        self.candies.retain(|c| now.duration_since(c.born).as_secs_f32() * 1000.0 < CANDY_MS);
        if self.hat_at.is_some_and(|t| now.duration_since(t).as_secs_f32() * 1000.0 >= HAT_MS) {
            self.hat_at = None;
        }
        if self.rock_at.is_some_and(|t| now.duration_since(t).as_secs_f32() * 1000.0 >= ROCK_MS) {
            self.rock_at = None;
        }
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.hat_at.is_some_and(|t| now.duration_since(t).as_secs_f32() * 1000.0 < HAT_MS)
            || self.rock_at.is_some_and(|t| now.duration_since(t).as_secs_f32() * 1000.0 < ROCK_MS)
            || !self.candies.is_empty()
    }
}

/// winter.css @keyframes wsnHat: (dy, angle_rad) over 0..1 progress.
fn hat_pose(p: f32) -> (f32, f32) {
    let p = p.clamp(0., 1.);
    if p < 0.4 {
        let u = ease_out_quad(p / 0.4);
        (-16.0 * u, (-14.0_f32).to_radians() * u)
    } else if p < 0.7 {
        let u = (p - 0.4) / 0.3;
        (-16.0 + 18.0 * u, (-14.0_f32 + 18.0 * u).to_radians())
    } else {
        let u = (p - 0.7) / 0.3;
        (2.0 * (1.0 - u), (4.0_f32 * (1.0 - u)).to_radians())
    }
}

/// winter.css @keyframes wsnRock: angle_rad over 0..1 progress.
fn rock_angle(p: f32) -> f32 {
    let p = p.clamp(0., 1.);
    let deg = if p < 0.2 {
        -9.0 * (p / 0.2)
    } else if p < 0.45 {
        -9.0 + 16.0 * ((p - 0.2) / 0.25)
    } else if p < 0.7 {
        7.0 - 11.0 * ((p - 0.45) / 0.25)
    } else {
        -4.0 * (1.0 - (p - 0.7) / 0.3)
    };
    deg.to_radians()
}

/// winter.ts look(): clamp pupil offset to at most 1.5 px toward the pointer.
fn pupil_offset(mouse_x: f32, mouse_y: f32, center_x: f32, center_y: f32) -> (f32, f32) {
    let (dx, dy) = (mouse_x - center_x, mouse_y - center_y);
    let d = dx.hypot(dy).max(1.0);
    let k = (d / 40.0).min(1.5);
    ((dx / d) * k, (dy / d) * k)
}

fn ease_out_quad(u: f32) -> f32 {
    1.0 - (1.0 - u) * (1.0 - u)
}

fn rot_pt(cx: f32, cy: f32, x: f32, y: f32, angle: f32) -> Point<Pixels> {
    let (s, c) = angle.sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    point(px(cx + dx * c - dy * s), px(cy + dx * s + dy * c))
}

fn paint_circle(cx: f32, cy: f32, r: f32, fill: Rgba, border: Option<(f32, Rgba)>, window: &mut Window) {
    let mut quad = gpui::fill(Bounds::new(point(px(cx - r), px(cy - r)), gpui::size(px(r * 2.), px(r * 2.))), fill)
        .corner_radii(px(r));
    if let Some((bw, bc)) = border {
        quad.border_widths = gpui::Edges::all(px(bw));
        quad.border_color = bc.into();
    }
    window.paint_quad(quad);
}

/// Paint the horizontal frost wire and nine swinging, spinning snowflakes (winter.ts + winter.css).
fn paint_garland(bounds: Bounds<Pixels>, hangs: &[Hang; 9], t: f32, thread_col: Rgba, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    // .wsn-garland::before: 2px horizontal frost line fading at 12% edges
    let edge = w * 0.12;
    let mid_col = rgba(0xbee1ff8c);
    let zero = rgba(0xbee1ff00);
    window.paint_quad(gpui::fill(
        Bounds::new(point(px(ox), px(oy - 1.)), gpui::size(px(edge), px(2.))),
        gpui::linear_gradient(90., gpui::linear_color_stop(zero, 0.), gpui::linear_color_stop(mid_col, 1.)),
    ));
    window.paint_quad(gpui::fill(
        Bounds::new(point(px(ox + edge), px(oy - 1.)), gpui::size(px((w - 2. * edge).max(0.)), px(2.))),
        mid_col,
    ));
    window.paint_quad(gpui::fill(
        Bounds::new(point(px(ox + w - edge), px(oy - 1.)), gpui::size(px(edge), px(2.))),
        gpui::linear_gradient(90., gpui::linear_color_stop(mid_col, 0.), gpui::linear_color_stop(zero, 1.)),
    ));

    let mut threads = PathBuilder::stroke(px(1.0));
    let mut flakes = PathBuilder::stroke(px(1.4));
    for h in hangs {
        let anchor_x = ox + h.x_frac * w;
        let anchor_y = oy;
        let swing = 6.0_f32.to_radians() * ((t + h.delay) * PI / h.period).sin();
        let (ss, sc) = swing.sin_cos();
        let end_x = anchor_x + h.len * ss;
        let end_y = anchor_y + h.len * sc;
        let bob_x = anchor_x + (h.len + 11.0) * ss;
        let bob_y = anchor_y + (h.len + 11.0) * sc;
        threads.move_to(point(px(anchor_x), px(anchor_y)));
        threads.line_to(point(px(end_x), px(end_y)));
        // soft radial glow behind the flake (.wsn-bob)
        paint_circle(bob_x, bob_y, 11.0, rgba(0xa0d2ff20), None, window);
        paint_circle(bob_x, bob_y, 6.5, rgba(0xa0d2ff38), None, window);
        // 6-armed snowflake spinning slowly (winter.ts flake(), viewBox -10..10 in 22px box)
        let spin = swing + ((t + h.delay) / (h.period * 3.0)) * TAU;
        let scale = 1.05_f32;
        for arm in 0..3 {
            let a = spin + (arm as f32) * (PI / 3.0);
            let p = |lx: f32, ly: f32| -> Point<Pixels> {
                let (sa, ca) = a.sin_cos();
                point(px(bob_x + (lx * ca - ly * sa) * scale), px(bob_y + (lx * sa + ly * ca) * scale))
            };
            flakes.move_to(p(0., -9.));
            flakes.line_to(p(0., 9.));
            flakes.move_to(p(-2.6, -6.4));
            flakes.line_to(p(0., -4.0));
            flakes.line_to(p(2.6, -6.4));
            flakes.move_to(p(-2.6, 6.4));
            flakes.line_to(p(0., 4.0));
            flakes.line_to(p(2.6, 6.4));
        }
    }
    if let Ok(path) = threads.build() {
        window.paint_path(path, thread_col);
    }
    if let Ok(path) = flakes.build() {
        window.paint_path(path, rgb(0xe6f4ff));
    }
}

/// Paint the snowman (winter.ts snowman(), 62x87) with mouse-tracking pupils and jumping hat.
fn paint_snowman(bounds: Bounds<Pixels>, hat_progress: Option<f32>, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let mp = window.mouse_position();
    let (px_off, py_off) = pupil_offset(f32::from(mp.x), f32::from(mp.y), ox + 31.0, oy + 87.0 * 0.4);

    // body and head
    paint_circle(ox + 31.0, oy + 62.0, 21.0, rgb(0xf6faff), Some((1.4, rgb(0x9db8d0))), window);
    paint_circle(ox + 31.0, oy + 36.0, 15.0, rgb(0xf6faff), Some((1.4, rgb(0x9db8d0))), window);
    // coal buttons
    paint_circle(ox + 31.0, oy + 62.0, 2.0, rgb(0x1e2630), None, window);
    paint_circle(ox + 31.0, oy + 71.0, 2.0, rgb(0x1e2630), None, window);
    // scarf + tail
    let mut scarf = PathBuilder::fill();
    scarf.move_to(point(px(ox + 16.), px(oy + 49.)));
    scarf.curve_to(point(px(ox + 46.), px(oy + 49.)), point(px(ox + 31.), px(oy + 57.)));
    scarf.line_to(point(px(ox + 47.5), px(oy + 56.)));
    scarf.curve_to(point(px(ox + 14.5), px(oy + 56.)), point(px(ox + 31.), px(oy + 64.)));
    scarf.close();
    if let Ok(path) = scarf.build() {
        window.paint_path(path, rgb(0xd8283c));
    }
    let mut tail = PathBuilder::fill();
    tail.move_to(point(px(ox + 39.), px(oy + 54.)));
    tail.line_to(point(px(ox + 43.), px(oy + 68.)));
    tail.line_to(point(px(ox + 36.), px(oy + 69.2)));
    tail.line_to(point(px(ox + 35.), px(oy + 57.2)));
    tail.close();
    if let Ok(path) = tail.build() {
        window.paint_path(path, rgb(0xb01c2e));
    }
    // eyes and mouse-tracking pupils
    for ex in [25.5_f32, 36.5] {
        paint_circle(ox + ex, oy + 34.0, 3.2, rgb(0xffffff), Some((0.8, rgb(0x9db8d0))), window);
        paint_circle(ox + ex + px_off, oy + 34.0 + py_off, 1.5, rgb(0x1e2630), None, window);
    }
    // carrot nose
    let mut nose = PathBuilder::fill();
    nose.move_to(point(px(ox + 31.), px(oy + 38.)));
    nose.line_to(point(px(ox + 44.), px(oy + 41.6)));
    nose.line_to(point(px(ox + 31.), px(oy + 43.8)));
    nose.close();
    if let Ok(path) = nose.build() {
        window.paint_path(path, rgb(0xff8a1f));
    }
    // hat (jumps and tilts when clicked)
    let (hat_dy, hat_ang) = hat_progress.map(hat_pose).unwrap_or((0., 0.));
    let pivot = (ox + 31.0, oy + 28.0 + hat_dy);
    let paint_rot_rect = |rx: f32, ry: f32, rw: f32, rh: f32, col: Rgba, window: &mut Window| {
        let mut b = PathBuilder::fill();
        let (x0, y0) = (ox + rx, oy + ry + hat_dy);
        let (x1, y1) = (x0 + rw, y0 + rh);
        b.move_to(rot_pt(pivot.0, pivot.1, x0, y0, hat_ang));
        b.line_to(rot_pt(pivot.0, pivot.1, x1, y0, hat_ang));
        b.line_to(rot_pt(pivot.0, pivot.1, x1, y1, hat_ang));
        b.line_to(rot_pt(pivot.0, pivot.1, x0, y1, hat_ang));
        b.close();
        if let Ok(path) = b.build() {
            window.paint_path(path, col);
        }
    };
    paint_rot_rect(14., 24., 34., 4., rgb(0x1e2630), window);
    paint_rot_rect(19., 5., 24., 21., rgb(0x1e2630), window);
    paint_rot_rect(19., 18., 24., 5., rgb(0xd8283c), window);
}

/// Paint the sack of sweets (winter.ts bag(), 60x64) with click rock and flying candies.
fn paint_sack(bounds: Bounds<Pixels>, rock_progress: Option<f32>, candies: &[(f32, u32, f32, f32, f32)], window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let ang = rock_progress.map(rock_angle).unwrap_or(0.);
    let (piv_x, piv_y) = (ox + 30.0, oy + 64.0);
    let p = |x: f32, y: f32| rot_pt(piv_x, piv_y, ox + x, oy + y, ang);

    // sack body
    let mut body = PathBuilder::fill();
    body.move_to(p(12., 20.));
    body.curve_to(p(4., 48.), p(4., 30.));
    body.curve_to(p(30., 60.), p(4., 60.));
    body.curve_to(p(56., 48.), p(56., 60.));
    body.curve_to(p(48., 20.), p(56., 30.));
    body.close();
    if let Ok(path) = body.build() {
        window.paint_path(path, rgb(0xb98650));
    }
    let mut body_out = PathBuilder::stroke(px(1.4));
    body_out.move_to(p(12., 20.));
    body_out.curve_to(p(4., 48.), p(4., 30.));
    body_out.curve_to(p(30., 60.), p(4., 60.));
    body_out.curve_to(p(56., 48.), p(56., 60.));
    body_out.curve_to(p(48., 20.), p(56., 30.));
    body_out.close();
    if let Ok(path) = body_out.build() {
        window.paint_path(path, rgb(0x7a5430));
    }
    // neck
    let mut neck = PathBuilder::fill();
    neck.move_to(p(12., 20.));
    neck.curve_to(p(18., 8.), p(16., 14.));
    neck.curve_to(p(30., 11.), p(22., 11.));
    neck.curve_to(p(42., 8.), p(38., 11.));
    neck.curve_to(p(48., 20.), p(44., 14.));
    neck.curve_to(p(12., 20.), p(30., 26.));
    neck.close();
    if let Ok(path) = neck.build() {
        window.paint_path(path, rgb(0xa5733f));
    }
    // red rope
    let mut rope = PathBuilder::stroke(px(3.0));
    rope.move_to(p(10., 21.));
    rope.curve_to(p(50., 21.), p(30., 29.));
    if let Ok(path) = rope.build() {
        window.paint_path(path, rgb(0xd8283c));
    }
    // three dots on the sack
    for (dx, dy, r, col) in [(21., 40., 4., 0xffd34d), (37., 46., 4., 0xff5a6e), (32., 33., 3., 0x6fd16f)] {
        let pt = p(dx, dy);
        paint_circle(f32::from(pt.x), f32::from(pt.y), r, rgb(col), None, window);
    }
    // spilled candies hopping up and fading out (winter.css @keyframes wsnCandy)
    for &(prog, col, dx, hop, rot) in candies {
        let prog = prog.clamp(0., 1.);
        let (tx, ty) = if prog < 0.35 {
            let u = ease_out_quad(prog / 0.35);
            (dx * 0.5 * u, -hop * u)
        } else {
            let u = (prog - 0.35) / 0.65;
            (dx * (0.5 + 0.5 * u), -hop + (hop + 52.0) * (u * u))
        };
        let alpha = ((1.0 - prog) * 255.0).round() as u32;
        if alpha == 0 {
            continue;
        }
        let cx = ox + 29.0 + tx;
        let cy = oy + 9.0 + ty;
        let a = rot * prog;
        let mut pill = PathBuilder::fill();
        pill.move_to(rot_pt(cx, cy, cx - 5., cy - 3., a));
        pill.line_to(rot_pt(cx, cy, cx + 5., cy - 3., a));
        pill.line_to(rot_pt(cx, cy, cx + 5., cy + 3., a));
        pill.line_to(rot_pt(cx, cy, cx - 5., cy + 3., a));
        pill.close();
        if let Ok(path) = pill.build() {
            window.paint_path(path, rgba((col << 8) | alpha));
        }
    }
}

/// Paint the little shovel icon at the pointer while the player holds it (snow.ts SHOVEL_SVG).
fn paint_shovel_cursor(window: &mut Window) {
    let mp = window.mouse_position();
    // hotspot (4, 28) in 32x32 SVG
    let ox = f32::from(mp.x) - 4.0;
    let oy = f32::from(mp.y) - 28.0;
    let mut shaft = PathBuilder::stroke(px(3.2));
    shaft.move_to(point(px(ox + 5.), px(oy + 27.)));
    shaft.line_to(point(px(ox + 14.), px(oy + 18.)));
    if let Ok(path) = shaft.build() {
        window.paint_path(path, rgb(0x8a5a2b));
    }
    let mut grip = PathBuilder::stroke(px(3.4));
    grip.move_to(point(px(ox + 3.), px(oy + 29.)));
    grip.line_to(point(px(ox + 6.), px(oy + 26.)));
    if let Ok(path) = grip.build() {
        window.paint_path(path, rgb(0x5a3a18));
    }
    let mut blade = PathBuilder::fill();
    blade.move_to(point(px(ox + 12.), px(oy + 14.)));
    blade.line_to(point(px(ox + 18.), px(oy + 20.)));
    blade.line_to(point(px(ox + 25.), px(oy + 17.)));
    blade.line_to(point(px(ox + 29.), px(oy + 11.)));
    blade.line_to(point(px(ox + 23.), px(oy + 5.)));
    blade.line_to(point(px(ox + 17.), px(oy + 9.)));
    blade.close();
    if let Ok(path) = blade.build() {
        window.paint_path(path, rgb(0xc9d4de));
    }
    let mut outline = PathBuilder::stroke(px(1.4));
    outline.move_to(point(px(ox + 12.), px(oy + 14.)));
    outline.line_to(point(px(ox + 18.), px(oy + 20.)));
    outline.line_to(point(px(ox + 25.), px(oy + 17.)));
    outline.line_to(point(px(ox + 29.), px(oy + 11.)));
    outline.line_to(point(px(ox + 23.), px(oy + 5.)));
    outline.line_to(point(px(ox + 17.), px(oy + 9.)));
    outline.close();
    if let Ok(path) = outline.build() {
        window.paint_path(path, rgb(0x46566a));
    }
}

impl Shell {
    /// The complete winter overlay (`.wsn`): snow canvas underneath, then garland, snowman, sack
    /// and the shovel button. Only drawn when the winter theme is worn.
    pub fn winter_layer(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.winter_dressed() {
            return None;
        }
        let now = Instant::now();
        let cache = self.event.sky.cache.clone();
        let flakes: Vec<(f32, f32, f32)> =
            self.event.sky.flakes.iter().map(|f| (f.x as f32, f.y as f32, f.r as f32)).collect();
        let grains: Vec<(f32, f32, f32, f32)> = self
            .event
            .sky
            .grains
            .iter()
            .map(|p| {
                let r = 1.5 + (p.m as f32).sqrt() * 0.5;
                let a = if p.kept { 1.0 } else { (1.0 - p.age / p.life.max(0.01)).clamp(0., 1.) as f32 };
                (p.x as f32, p.y as f32, r, a)
            })
            .collect();
        let holding = self.event.sky.holding;
        let digging = self.event.sky.digging;
        let show_spade = self.event.sky.show_spade();

        let snow_canvas = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                paint_snow(bounds, &cache, &flakes, &grains, window);
                if holding {
                    paint_shovel_cursor(window);
                }
            },
        )
        .size_full();

        let snow_box = if holding {
            div()
                .id("wsn-snow")
                .absolute()
                .left_0()
                .right_0()
                .top(px(TB_H))
                .bottom(px(STATUS_H))
                .cursor(if digging { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    if !this.event.sky.holding {
                        return;
                    }
                    this.event.sky.digging = true;
                    let x = f32::from(e.position.x) as f64;
                    let y = (f32::from(e.position.y) - TB_H) as f64;
                    this.event.sky.dig_to(x, y, true, Instant::now());
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                    if !this.event.sky.holding {
                        return;
                    }
                    if this.event.sky.digging && e.pressed_button == Some(MouseButton::Left) {
                        let x = f32::from(e.position.x) as f64;
                        let y = (f32::from(e.position.y) - TB_H) as f64;
                        this.event.sky.dig_to(x, y, false, Instant::now());
                    }
                    cx.notify();
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
                    this.event.sky.digging = false;
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                    this.event.sky.set_shovel(false);
                    cx.notify();
                }))
                .child(snow_canvas)
                .into_any_element()
        } else {
            div().absolute().left_0().right_0().top(px(TB_H)).bottom(px(STATUS_H)).child(snow_canvas).into_any_element()
        };

        let hangs = self.event.winter.hangs;
        let t = self.event.sky.t as f32;
        let thread_col = alpha(text(), 0.5);
        let garland = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| paint_garland(bounds, &hangs, t, thread_col, window),
        )
        .absolute()
        .left_0()
        .right_0()
        .top(px(TB_H))
        .h(px(72.));

        let hat_prog = self
            .event
            .winter
            .hat_at
            .map(|at| (now.duration_since(at).as_secs_f32() * 1000.0) / HAT_MS)
            .filter(|p| *p < 1.0);
        let snowman = div()
            .id("wsn-snowman")
            .absolute()
            .left(px(14.))
            .bottom(px(STATUS_H))
            .w(px(62.))
            .h(px(87.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.event.winter.jump_hat(Instant::now());
                cx.notify();
            }))
            .child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_snowman(bounds, hat_prog, window)).size_full());

        let rock_prog = self
            .event
            .winter
            .rock_at
            .map(|at| (now.duration_since(at).as_secs_f32() * 1000.0) / ROCK_MS)
            .filter(|p| *p < 1.0);
        let candies: Vec<(f32, u32, f32, f32, f32)> = self
            .event
            .winter
            .candies
            .iter()
            .filter_map(|c| {
                let p = (now.duration_since(c.born).as_secs_f32() * 1000.0) / CANDY_MS;
                (p < 1.0).then_some((p, c.color, c.dx, c.hop, c.rot))
            })
            .collect();
        let sack = div()
            .id("wsn-bag")
            .absolute()
            .right(px(16.))
            .bottom(px(STATUS_H))
            .w(px(60.))
            .h(px(64.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.event.winter.spill_sack(Instant::now());
                cx.notify();
            }))
            .child(
                canvas(|_, _, _| {}, move |bounds, _, window, _| paint_sack(bounds, rock_prog, &candies, window))
                    .size_full(),
            );

        let spade = show_spade.then(|| {
            div()
                .id("wsn-spade")
                .absolute()
                .left(px(82.))
                .bottom(px(STATUS_H + 6.))
                .size(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(alpha(primary(), 0.40))
                .bg(if holding { primary() } else { surface_solid() })
                .text_color(if holding { on_primary() } else { primary() })
                .cursor_pointer()
                .child(icon("hardware", 18.))
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = !this.event.sky.holding;
                    this.event.sky.set_shovel(next);
                    cx.notify();
                }))
        });

        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(snow_box)
                .child(garland)
                .child(snowman)
                .child(sack)
                .children(spade)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn garland_has_nine_even_hangs_matching_winter_ts_lengths() {
        let d = WinterDressing::default();
        let lens: Vec<i32> = d.hangs.iter().map(|h| h.len as i32).collect();
        assert_eq!(lens, [12, 26, 40, 19, 33, 12, 26, 40, 19]);
        assert!((d.hangs[4].x_frac - 0.5).abs() < 1e-4);
    }

    #[test]
    fn snowman_pupils_clamp_within_one_and_a_half_px() {
        let (tx, ty) = pupil_offset(500., 500., 45., 700.);
        assert!((tx.hypot(ty) - 1.5).abs() < 1e-4);
        let (cx, cy) = pupil_offset(45., 700., 45., 700.);
        assert_eq!((cx, cy), (0., 0.));
    }

    #[test]
    fn sack_click_spills_six_candies_that_expire_after_duration() {
        let mut d = WinterDressing::default();
        let t0 = Instant::now();
        d.spill_sack(t0);
        assert_eq!(d.candies.len(), 6);
        assert!(d.is_animating(t0 + Duration::from_millis(200)));
        d.prune_candies(t0 + Duration::from_millis(1200));
        assert!(d.candies.is_empty());
        assert!(!d.is_animating(t0 + Duration::from_millis(1200)));
    }
}
