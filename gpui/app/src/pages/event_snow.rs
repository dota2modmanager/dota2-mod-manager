//! The snowfall of the winter dressing (renderer/ui/winter.ts, ui/snow.ts): flakes falling over the
//! window, out of the pointer's way. The sky is pure and tested; the layer paints it as quads, at
//! most thirty frames a second, and only while the level is above none, the winter theme is worn
//! and the window is the one in use. Not here: the drift on the window's floor, the shovel and the
//! shake (snow.ts), which need a canvas of pixels.

use std::time::{Duration, Instant};

use gpui::Styled as _;
use gpui::{canvas, px, rgba, AnyElement, Context, IntoElement, Window};

use crate::Shell;

/// snow.ts: flakes in the air per snowfall level: none, a little, snowfall, blizzard
pub const FLAKES: [usize; 4] = [0, 70, 160, 360];
/// snow.ts: how hard the wind blows at each level, px/s
pub const WIND: [f64; 4] = [0., 14., 22., 70.];
/// the frame gap: thirty a second at most
const FRAME: Duration = Duration::from_millis(33);
/// snow.ts fall(): new flakes a frame, at half the rate of the web window, so twice as many
const SPAWN_PER_FRAME: usize = 8;

#[derive(Clone, Copy)]
pub struct Flake {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    fall: f64,
    phase: f64,
    sway: f64,
}

#[derive(Default)]
pub struct Sky {
    pub level: usize,
    pub flakes: Vec<Flake>,
    pub w: f64,
    pub h: f64,
    pub active: bool,
    pub running: bool,
    hooked: bool,
    wind: f64,
    wind_to: f64,
    wind_at: f64,
    t: f64,
    rng: u64,
}

impl Sky {
    fn rnd(&mut self, a: f64, b: f64) -> f64 {
        if self.rng == 0 {
            self.rng = 0x9e37_79b9_7f4a_7c15;
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        a + ((x >> 11) as f64 / (1u64 << 53) as f64) * (b - a)
    }

    pub fn set_level(&mut self, level: i64) {
        self.level = level.clamp(0, 3) as usize;
        if self.level == 0 {
            self.flakes.clear();
        }
    }

    /// snow.ts fall: the wind drifts, new flakes come in at the top, old ones leave at the bottom.
    pub fn step(&mut self, dt: f64) {
        if self.w <= 0. || self.h <= 0. {
            return;
        }
        self.t += dt;
        if self.t > self.wind_at {
            self.wind_at = self.t + self.rnd(3., 9.);
            self.wind_to = self.rnd(-1., 1.) * WIND[self.level];
        }
        self.wind += (self.wind_to - self.wind) * (dt * 0.7).min(1.);
        let speed_up = if self.level == 3 { 1.6 } else { 1. };
        let want = FLAKES[self.level];
        for _ in 0..SPAWN_PER_FRAME {
            if self.flakes.len() >= want {
                break;
            }
            let f = Flake {
                x: self.rnd(0., self.w),
                y: -self.rnd(2., 20.),
                r: self.rnd(1.5, 3.),
                fall: self.rnd(24., 60.),
                phase: self.rnd(0., 6.3),
                sway: self.rnd(0.8, 2.),
            };
            self.flakes.push(f);
        }
        for _ in 0..6 {
            if self.flakes.len() > want {
                self.flakes.pop();
            }
        }
        let (t, wind, w, h) = (self.t, self.wind, self.w, self.h);
        for f in self.flakes.iter_mut() {
            f.y += f.fall * speed_up * dt;
            f.x += (wind + (t * f.sway + f.phase).sin() * 14.) * dt;
            if f.x < -10. {
                f.x = w + 10.;
            } else if f.x > w + 10. {
                f.x = -10.;
            }
        }
        self.flakes.retain(|f| f.y < h);
    }
}

impl Shell {
    /// Whether the snow should be falling now.
    fn sky_wanted(&self) -> bool {
        self.event.sky.level > 0 && self.event_on && self.settings.theme == "winter" && self.event.sky.active
    }

    /// Called every frame the window is drawn: the size, whether the window is in use, and the loop.
    pub fn sky_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.viewport_size();
        self.event.sky.w = f32::from(size.width) as f64;
        self.event.sky.h = f32::from(size.height) as f64;
        self.event.sky.active = window.is_window_active();
        if !self.event.sky.hooked {
            self.event.sky.hooked = true;
            // a window brought back to the front starts the snow again
            cx.observe_window_activation(window, |this, window, cx| {
                this.event.sky.active = window.is_window_active();
                cx.notify();
            })
            .detach();
        }
        if self.sky_wanted() && !self.event.sky.running {
            self.event.sky.running = true;
            cx.spawn(async move |this, cx| {
                let mut last = Instant::now();
                loop {
                    cx.background_executor().timer(FRAME).await;
                    let now = Instant::now();
                    let dt = (now - last).as_secs_f64().min(0.1);
                    last = now;
                    let go = this.update(cx, |this, cx| {
                        if !this.sky_wanted() {
                            this.event.sky.flakes.clear();
                            this.event.sky.running = false;
                            cx.notify();
                            return false;
                        }
                        this.event.sky.step(dt);
                        cx.notify();
                        true
                    });
                    if !matches!(go, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    /// The flakes over the window; nothing when none fall. It holds no hitbox, so the pointer goes through.
    pub fn snow_layer(&self) -> Option<AnyElement> {
        if self.event.sky.flakes.is_empty() {
            return None;
        }
        let flakes: Vec<(f32, f32, f32)> = self.event.sky.flakes.iter().map(|f| (f.x as f32, f.y as f32, f.r as f32)).collect();
        Some(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for (x, y, r) in &flakes {
                        let at = gpui::point(bounds.origin.x + px(x - r), bounds.origin.y + px(y - r));
                        let quad = gpui::fill(gpui::Bounds::new(at, gpui::size(px(r * 2.), px(r * 2.))), rgba(0xffffffeb));
                        window.paint_quad(quad.corner_radii(px(*r)));
                    }
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky(level: i64) -> Sky {
        let mut s = Sky { w: 1000., h: 700., ..Default::default() };
        s.set_level(level);
        s
    }

    #[test]
    fn no_snow_falls_at_level_none() {
        let mut s = sky(0);
        for _ in 0..100 {
            s.step(1. / 30.);
        }
        assert!(s.flakes.is_empty());
    }

    #[test]
    fn each_level_fills_the_sky_to_its_count() {
        for (level, want) in FLAKES.iter().enumerate().skip(1) {
            let mut s = sky(level as i64);
            // a flake lives a few seconds; the sky is full long before the first ones land
            for _ in 0..50 {
                s.step(1. / 30.);
            }
            assert!(s.flakes.len() <= *want, "level {level}");
            assert!(s.flakes.len() * 10 >= *want * 8, "level {level}: {}", s.flakes.len());
        }
    }

    #[test]
    fn a_lower_level_thins_the_sky_and_none_clears_it() {
        let mut s = sky(3);
        for _ in 0..60 {
            s.step(1. / 30.);
        }
        s.set_level(1);
        for _ in 0..60 {
            s.step(1. / 30.);
        }
        assert!(s.flakes.len() <= FLAKES[1]);
        s.set_level(0);
        assert!(s.flakes.is_empty());
        s.set_level(9);
        assert_eq!(s.level, 3);
    }

    #[test]
    fn flakes_leave_at_the_bottom_and_wrap_at_the_sides() {
        let mut s = sky(2);
        for _ in 0..600 {
            s.step(1. / 30.);
        }
        assert!(s.flakes.iter().all(|f| f.y < 700. && f.x >= -10. && f.x <= 1010.));
    }
}
