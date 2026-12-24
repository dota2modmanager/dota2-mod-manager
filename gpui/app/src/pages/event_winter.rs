//! The window's winter dressing: a garland of nine swinging, spinning snowflakes under the title bar,
//! and the shovel button that appears once the snow drift grows deep enough.

use std::f32::consts::{PI, TAU};
use std::time::Instant;

use gpui::{
    canvas, div, point, prelude::*, px, rgb, rgba, AnyElement, Bounds, Context, CursorStyle, MouseButton, PathBuilder,
    Pixels, Point, Rgba, Window,
};

use super::event_snow::paint_snow;
use crate::icons::icon;
use crate::theme::*;
use crate::Shell;

#[derive(Clone, Copy)]
struct Hang {
    x_frac: f32,
    len: f32,
    period: f32,
    delay: f32,
}

pub struct WinterDressing {
    hangs: [Hang; 9],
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
        Self { hangs }
    }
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
        // the css's lengths reached into the page's title
        let len = h.len * 0.45;
        let swing = 6.0_f32.to_radians() * ((t + h.delay) * PI / h.period).sin();
        let (ss, sc) = swing.sin_cos();
        let end_x = anchor_x + len * ss;
        let end_y = anchor_y + len * sc;
        let bob_x = anchor_x + (len + 11.0) * ss;
        let bob_y = anchor_y + (len + 11.0) * sc;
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
    /// The snow: behind the page, for its flakes over the words made both hard to read, and in front
    /// of it only while the shovel is in hand.
    pub fn winter_snow(&mut self, front: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.winter_dressed() || self.event.sky.holding != front {
            return None;
        }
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

        Some(if holding {
            div()
                .id("wsn-snow")
                .absolute()
                .left_0()
                .right_0()
                .top(px(crate::panels::top_h()))
                .bottom(px(crate::panels::bottom_h()))
                .cursor(if digging { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    if !this.event.sky.holding {
                        return;
                    }
                    this.event.sky.digging = true;
                    let x = f32::from(e.position.x) as f64;
                    let y = (f32::from(e.position.y) - crate::panels::top_h()) as f64;
                    this.event.sky.dig_to(x, y, true, Instant::now());
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                    if !this.event.sky.holding {
                        return;
                    }
                    if this.event.sky.digging && e.pressed_button == Some(MouseButton::Left) {
                        let x = f32::from(e.position.x) as f64;
                        let y = (f32::from(e.position.y) - crate::panels::top_h()) as f64;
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
            div().absolute().left_0().right_0().top(px(crate::panels::top_h())).bottom(px(crate::panels::bottom_h())).child(snow_canvas).into_any_element()
        })
    }

    /// The winter dressing over the page (`.wsn`): garland and the shovel button.
    /// Only drawn when the winter theme is worn.
    pub fn winter_layer(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.winter_dressed() {
            return None;
        }
        let holding = self.event.sky.holding;
        let show_spade = self.event.sky.show_spade();
        let hangs = self.event.winter.hangs;
        let t = self.event.sky.t as f32;
        let thread_col = alpha(text(), 0.35);
        let garland = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| paint_garland(bounds, &hangs, t, thread_col, window),
        )
        .absolute()
        .left_0()
        .right_0()
        .top(px(crate::panels::top_h()))
        .h(px(72.));

        let spade = show_spade.then(|| {
            div()
                .id("wsn-spade")
                .absolute()
                .left(px(14.))
                .bottom(px(crate::panels::bottom_h() + 6.))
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
                .child(garland)
                .children(spade)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garland_has_nine_even_hangs_matching_winter_ts_lengths() {
        let d = WinterDressing::default();
        let lens: Vec<i32> = d.hangs.iter().map(|h| h.len as i32).collect();
        assert_eq!(lens, [12, 26, 40, 19, 33, 12, 26, 40, 19]);
        assert!((d.hangs[4].x_frac - 0.5).abs() < 1e-4);
    }
}
