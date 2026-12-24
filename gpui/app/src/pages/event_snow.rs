//! The snowfall and drift physics of the winter dressing (renderer/ui/snow.ts, ui/winter.ts):
//! falling flakes with wind and window-drag inertia, a column-based snow drift along the bottom
//! that settles by angle of repose, a shovel to dig it away, window shake that flings snow into
//! the air, and RLE persistence between runs. Driven by one timer while the winter theme is worn
//! and the window is active; holds still without losing snow when the window is hidden.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    linear_color_stop, linear_gradient, point, px, rgb, rgba, Context, Path, PathBuilder, Pixels, Point, Window,
};
use serde_json::{json, Value};

use crate::Shell;

/// snow.ts: cell size, px
pub const CELL: f64 = 4.0;
/// snow.ts: units of snow a full cell holds
pub const FULL: i32 = 8;
const UNIT: f64 = CELL / FULL as f64;
/// snow.ts: flakes in the air per snowfall level: none, a little, snowfall, blizzard
pub const FLAKES: [usize; 4] = [0, 70, 160, 360];
/// snow.ts: how hard the wind blows at each level, px/s
pub const WIND: [f64; 4] = [0., 14., 22., 70.];
/// ui/winter.ts DEFAULT_SNOW: snowfall on first wear
pub const DEFAULT_SNOW: i64 = 2;
const GRAIN_LIMIT: usize = 6000;
const GRAVITY: f64 = 1400.0;
/// steepest step between neighbouring columns the drift keeps (~27 degrees)
const REPOSE: i32 = FULL / 2;
const MAX_SHARE: f64 = 0.6;
const MAX_RISE: f64 = 360.0;
const TICK: f64 = 1.0 / 60.0;
/// capsule shovel blade (BLADE_LEN long, 2 * BLADE_R wide), walked in PATH_STEP px steps
const BLADE_LEN: f64 = 32.0;
const BLADE_R: f64 = 8.0;
const PATH_STEP: f64 = 2.5;
/// how deep the drift must be for the shovel button to appear, px (ui/winter.ts)
pub const SHOVEL_DEPTH: f64 = 14.0;
const SETTLE_MS: u128 = 500;
const SHAKE_CLAMP: f64 = 250.0;
const SLIDE_MAX: f64 = 600.0;
const FLING_RANGE: f64 = 2400.0;
const PUSH: f64 = 2.2;
const PUSH_MAX: f64 = 420.0;
const PUSH_FADE: f64 = 2.4;
/// between two frames of falling snow
const FRAME_SNOW: Duration = Duration::from_millis(30);
/// idle garland sway cadence (~20 fps, ambient.ts STEP_MS)
const FRAME_IDLE: Duration = Duration::from_millis(50);
/// at rest, the drift's vector paths are rebuilt at most this often (snow.ts DRIFT_MS)
const DRIFT_REBUILD: Duration = Duration::from_millis(100);
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// snow.ts fall(): 4 flakes per 60 Hz frame and 3 trimmed, scaled by the real frame time
const SPAWN_PER_SEC: f64 = 240.;
const TRIM_PER_SEC: f64 = 180.;

#[derive(Clone, Copy)]
pub struct Flake {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    fall: f64,
    phase: f64,
    sway: f64,
    pub vx: f64,
    pub vy: f64,
}

/// snow.ts Grain: snow in flight; `kept` (window shake) re-settles on the drift, while shovel
/// spray (`!kept`) fades out after `life` seconds.
#[derive(Clone, Copy)]
pub struct Grain {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub m: i32,
    pub kept: bool,
    pub age: f64,
    pub life: f64,
}

/// Cached vector paths for the snow drift; `Path` wraps an `Arc`, so cloning on paint is O(1).
#[derive(Clone, Default)]
pub struct DriftCache {
    pub fill: Option<Path>,
    pub glow: Option<Path>,
    pub rim: Option<Path>,
    pub sparkles: Vec<(f32, f32)>,
    origin: (f32, f32),
    size: (f32, f32),
}

pub struct Sky {
    pub level: usize,
    pub flakes: Vec<Flake>,
    pub grains: Vec<Grain>,
    pub w: f64,
    pub h: f64,
    pub gw: usize,
    cap: i32,
    /// units of snow per column
    pub hu: Vec<i32>,
    ys: Vec<f64>,
    wake: Vec<u8>,
    cur: Vec<u8>,
    kept: Vec<i32>,
    pub max_h: f64,
    pub changed: bool,
    pub holding: bool,
    pub digging: bool,
    last_pt: Option<(f64, f64, Instant)>,
    svx: f64,
    svy: f64,
    dir_x: f64,
    dir_y: f64,
    pub active: bool,
    pub running: bool,
    dressed: bool,
    loaded: bool,
    hooked: bool,
    wind: f64,
    wind_to: f64,
    wind_at: f64,
    pub t: f64,
    acc: f64,
    tick: u32,
    rng: u64,
    // window shake tracking
    last_win: Option<(f64, f64, f64, f64)>,
    wvx: f64,
    wvy: f64,
    creep: f64,
    born: Instant,
    // render cache & persistence throttle
    pub cache: DriftCache,
    drifted_at: Option<Instant>,
    dirty_save: bool,
    saved_at: Instant,
    /// the next frame of falling snow is on its way
    waiting: bool,
    /// when the last frame stepped the snow: the real dt comes from here
    last_frame: Option<Instant>,
}

impl Default for Sky {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            level: DEFAULT_SNOW as usize,
            flakes: Vec::new(),
            grains: Vec::new(),
            w: 0.,
            h: 0.,
            gw: 0,
            cap: 0,
            hu: Vec::new(),
            ys: Vec::new(),
            wake: Vec::new(),
            cur: Vec::new(),
            kept: Vec::new(),
            max_h: 0.,
            changed: true,
            holding: false,
            digging: false,
            last_pt: None,
            svx: 0.,
            svy: 0.,
            dir_x: 1.,
            dir_y: 0.,
            active: false,
            running: false,
            dressed: false,
            loaded: false,
            hooked: false,
            wind: 0.,
            wind_to: 0.,
            wind_at: 0.,
            t: 0.,
            acc: 0.,
            tick: 0,
            rng: 0,
            last_win: None,
            wvx: 0.,
            wvy: 0.,
            creep: 0.,
            born: now,
            cache: DriftCache::default(),
            drifted_at: None,
            dirty_save: false,
            saved_at: now,
            last_frame: None,
            waiting: false,
        }
    }
}

/// snow.ts resample: linearly stretch or squeeze a row of column heights to `n` entries.
pub fn resample(src: &[i32], n: usize) -> Vec<i32> {
    let mut out = vec![0; n];
    let m = src.len();
    if m == 0 || n == 0 {
        return out;
    }
    for (i, slot) in out.iter_mut().enumerate() {
        let p = if n > 1 { (i * (m - 1)) as f64 / (n - 1) as f64 } else { 0. };
        let j = p.floor() as usize;
        let f = p - j as f64;
        let a = src[j] as f64;
        let b = src[(j + 1).min(m - 1)] as f64;
        *slot = (a * (1. - f) + b * f).round().max(0.) as i32;
    }
    out
}

/// snow.ts encode: run-length coding `"units x run,..."`
pub fn encode_rle(masses: &[i32]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < masses.len() {
        let mut j = i + 1;
        while j < masses.len() && masses[j] == masses[i] {
            j += 1;
        }
        parts.push(format!("{}x{}", masses[i], j - i));
        i = j;
    }
    parts.join(",")
}

/// snow.ts load: decode run-length coded column heights; reject invalid or oversized data.
pub fn decode_rle(rle: &str) -> Vec<i32> {
    if rle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for part in rle.split(',') {
        let Some((vs, ns)) = part.split_once('x') else { return Vec::new() };
        let (Ok(v), Ok(n)) = (vs.parse::<i32>(), ns.parse::<usize>()) else { return Vec::new() };
        if n < 1 || out.len().saturating_add(n) > 20_000 {
            return Vec::new();
        }
        out.resize(out.len() + n, v.max(0));
    }
    out
}

fn drift_path() -> PathBuf {
    crate::data::real_user_data().join("gpui-snow.json")
}

fn load_drift_file() -> Vec<i32> {
    let Ok(text) = std::fs::read_to_string(drift_path()) else { return Vec::new() };
    let Ok(raw) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    if raw["v"].as_i64() != Some(2) || raw["cell"].as_f64() != Some(CELL) {
        return Vec::new();
    }
    raw["rle"].as_str().map(decode_rle).unwrap_or_default()
}

fn save_drift_file(hu: &[i32]) {
    if hu.is_empty() {
        return;
    }
    let body = json!({ "v": 2, "cell": CELL, "rle": encode_rle(hu) });
    let _ = std::fs::write(drift_path(), body.to_string());
}

impl Sky {
    fn rand01(&mut self) -> f64 {
        if self.rng == 0 {
            self.rng = 0x9e37_79b9_7f4a_7c15;
        }
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn rnd(&mut self, a: f64, b: f64) -> f64 {
        a + self.rand01() * (b - a)
    }

    pub fn set_level(&mut self, level: i64) {
        self.level = level.clamp(0, 3) as usize;
        self.wind_at = 0.;
    }

    pub fn set_shovel(&mut self, on: bool) {
        if on == self.holding {
            return;
        }
        self.holding = on;
        self.digging = false;
        self.last_pt = None;
    }

    /// Whether the shovel button should be visible (ui/winter.ts showSpade).
    pub fn show_spade(&self) -> bool {
        self.holding || self.max_h >= SHOVEL_DEPTH
    }

    fn col_of(&self, x: f64) -> usize {
        if self.gw == 0 {
            return 0;
        }
        (x / CELL).floor().clamp(0., (self.gw - 1) as f64) as usize
    }

    fn col_h(&self, c: usize) -> f64 {
        self.hu[c] as f64 * UNIT
    }

    pub fn surface(&self, x: f64) -> f64 {
        if self.gw == 0 { self.h } else { self.h - self.col_h(self.col_of(x)) }
    }

    fn wake_around(&mut self, c: usize) {
        if self.gw == 0 {
            return;
        }
        let lo = c.saturating_sub(2);
        let hi = (c + 2).min(self.gw - 1);
        for slot in &mut self.wake[lo..=hi] {
            *slot = 1;
        }
    }

    /// Resize the snow field, stretching/squeezing any existing drift to keep its snow.
    pub fn resize(&mut self, w: f64, h: f64) {
        if w < 2. || h < 2. {
            return;
        }
        let (rw, rh) = (w.round(), h.round());
        if (rw - self.w).abs() < 0.5 && (rh - self.h).abs() < 0.5 && self.gw > 0 {
            return;
        }
        let before = if self.gw > 0 { self.hu.clone() } else { self.kept.clone() };
        self.w = rw;
        self.h = rh;
        self.gw = (self.w / CELL).ceil() as usize;
        let max_cells = ((self.h * MAX_SHARE).min(MAX_RISE) / CELL).ceil().max(4.) as i32;
        self.cap = max_cells * FULL;
        self.hu = vec![0; self.gw];
        self.ys = vec![self.h; self.gw];
        self.wake = vec![1; self.gw];
        self.cur = vec![0; self.gw];
        let resampled = resample(&before, self.gw);
        for (c, v) in resampled.into_iter().enumerate() {
            self.hu[c] = v.clamp(0, self.cap);
        }
        self.recompute_max_h();
        self.changed = true;
    }

    fn recompute_max_h(&mut self) {
        let hi = self.hu.iter().copied().max().unwrap_or(0);
        self.max_h = hi as f64 * UNIT;
    }

    /// snow.ts deposit: each unit lands near column `c` and rolls downhill past REPOSE.
    pub fn deposit(&mut self, c: usize, m: i32) {
        if self.gw == 0 || m <= 0 {
            return;
        }
        for _ in 0..m {
            let spread = ((self.rand01() + self.rand01() - 1.) * 4.).round() as isize;
            let mut t = (c as isize + spread).clamp(0, (self.gw - 1) as isize) as usize;
            for _ in 0..8 {
                let l = if t > 0 { self.hu[t - 1] } else { i32::MAX };
                let r = if t + 1 < self.gw { self.hu[t + 1] } else { i32::MAX };
                if l.min(r) >= self.hu[t] - REPOSE {
                    break;
                }
                if l < r || (l == r && self.rand01() < 0.5) {
                    t -= 1;
                } else {
                    t += 1;
                }
            }
            if self.hu[t] < self.cap {
                self.hu[t] += 1;
            }
            self.wake_around(t);
        }
        self.recompute_max_h();
        self.changed = true;
        self.dirty_save = true;
    }

    /// snow.ts relax: smooth slopes steeper than REPOSE and shed narrow peaks.
    fn relax(&mut self, c: usize) -> bool {
        let mut moved = false;
        let mut s: isize = if self.rand01() < 0.5 { 1 } else { -1 };
        for _ in 0..2 {
            let ni = c as isize + s;
            s = -s;
            if ni < 0 || ni >= self.gw as isize {
                continue;
            }
            let n = ni as usize;
            let over = self.hu[c] - self.hu[n] - REPOSE;
            if over <= 0 {
                continue;
            }
            let half = (over + 1) / 2;
            let m = half.min(1 + (over >> 2));
            self.hu[c] -= m;
            self.hu[n] += m;
            moved = true;
            self.wake_around(c);
            self.wake_around(n);
        }
        if c > 0 && c + 1 < self.gw && (self.hu[c] * 2) - (self.hu[c - 1] + self.hu[c + 1]) >= 4 {
            let n = if self.hu[c - 1] < self.hu[c + 1]
                || (self.hu[c - 1] == self.hu[c + 1] && self.rand01() < 0.5)
            {
                c - 1
            } else {
                c + 1
            };
            self.hu[c] -= 1;
            self.hu[n] += 1;
            moved = true;
            self.wake_around(c);
            self.wake_around(n);
        }
        moved
    }

    /// One relaxation tick across woken columns (snow.ts step).
    pub fn step_drift(&mut self) -> bool {
        if self.gw == 0 {
            return false;
        }
        self.cur.copy_from_slice(&self.wake);
        self.wake.fill(0);
        let lr = (self.tick & 1) == 0;
        self.tick = self.tick.wrapping_add(1);
        let mut any = false;
        for k in 0..self.gw {
            let c = if lr { k } else { self.gw - 1 - k };
            if self.cur[c] != 0 && self.relax(c) {
                any = true;
            }
        }
        if any {
            self.recompute_max_h();
            self.changed = true;
            self.dirty_save = true;
        }
        any
    }

    fn loosen(&mut self, x: f64, y: f64, vx: f64, vy: f64, m: i32, kept: bool) {
        if self.grains.len() >= GRAIN_LIMIT {
            if kept {
                let c = self.col_of(x);
                self.deposit(c, m);
            }
            return;
        }
        let life = if kept { 0. } else { self.rnd(0.4, 0.8) };
        self.grains.push(Grain { x, y, vx, vy, m, kept, age: 0., life });
    }

    /// snow.ts slideTop: slow window drag creeps the top snow layer toward the trailing wall.
    fn slide_top(&mut self, dir: isize) {
        for k in 0..self.gw {
            let c = if dir > 0 { self.gw - 1 - k } else { k };
            let to = c as isize + dir;
            if to < 0 || to >= self.gw as isize || self.hu[c] <= 0 {
                continue;
            }
            let m = ((self.hu[c] - 1) % FULL) + 1;
            self.hu[c] -= m;
            self.wake_around(c);
            self.deposit(to as usize, m);
        }
    }

    /// snow.ts shake: react to window motion (drag slides snow, fast shake flings it).
    pub fn shake_step(&mut self, sx: f64, sy: f64, ow: f64, oh: f64, real_dt: f64, settled: bool) {
        let prev = self.last_win.replace((sx, sy, ow, oh));
        let Some((lx, ly, lw, lh)) = prev else { return };
        let resized = (ow - lw).abs() > 0.5 || (oh - lh).abs() > 0.5;
        if resized || !settled {
            self.wvx = 0.;
            self.wvy = 0.;
            return;
        }
        let dt = real_dt.max(0.008);
        let dx = (sx - lx).clamp(-SHAKE_CLAMP, SHAKE_CLAMP);
        let dy = (sy - ly).clamp(-SHAKE_CLAMP, SHAKE_CLAMP);
        self.wvx += (dx / dt - self.wvx) * 0.5;
        self.wvy += (dy / dt - self.wvy) * 0.5;
        let speed = self.wvx.hypot(self.wvy);
        if dx.abs() < 0.01 && dy.abs() < 0.01 && speed < 20. {
            self.wvx = 0.;
            self.wvy = 0.;
            self.creep = 0.;
            return;
        }
        for f in &mut self.flakes {
            let k = PUSH * (2.2 / (f.r + 0.7));
            f.vx = (f.vx - dx * k).clamp(-PUSH_MAX, PUSH_MAX);
            f.vy = (f.vy - dy * k).clamp(-PUSH_MAX, PUSH_MAX);
        }
        for p in &mut self.grains {
            if p.kept {
                p.x -= dx * 0.9;
                p.y -= dy * 0.9;
            }
        }
        if speed < SLIDE_MAX {
            self.creep += (-dx * 0.9) / CELL;
            let n = (self.creep.abs().floor() as usize).min(4);
            if n > 0 {
                let dir: isize = if self.creep > 0. { 1 } else { -1 };
                self.creep -= dir as f64 * n as f64;
                for _ in 0..n {
                    self.slide_top(dir);
                }
            }
            return;
        }
        self.creep = 0.;
        let s = ((speed - SLIDE_MAX) / FLING_RANGE).min(1.);
        let chance = 0.35 + 0.65 * s;
        let vx0 = (-self.wvx * 0.7).clamp(-1400., 1400.);
        let vy0 = (-self.wvy * 0.7).clamp(-1400., 1400.);
        for c in 0..self.gw {
            if self.hu[c] <= 0 || self.rand01() > chance {
                continue;
            }
            let cells = 1 + (s * 5. + self.rand01()).floor() as usize;
            for _ in 0..cells {
                if self.hu[c] <= 0 {
                    break;
                }
                let m = ((self.hu[c] - 1) % FULL) + 1;
                let y = self.h - (self.hu[c] as f64 - m as f64 / 2.) * UNIT;
                self.hu[c] -= m;
                let gx = (c as f64 + self.rand01()) * CELL;
                let gvx = vx0 + self.rnd(-40., 40.);
                let gvy = vy0 - self.rnd(60., 200.) * (0.3 + s);
                self.loosen(gx, y, gvx, gvy, m, true);
            }
            self.wake_around(c);
        }
        self.recompute_max_h();
        self.changed = true;
        self.dirty_save = true;
    }

    /// snow.ts stamp: capsule blade at `(x, y)` with axis `(ax, ay)` throws touched cells off the drift.
    pub fn stamp(&mut self, x: f64, y: f64, ax: f64, ay: f64) {
        if self.gw == 0 {
            return;
        }
        let half = (BLADE_LEN - 2. * BLADE_R) / 2.;
        let reach = BLADE_R + CELL * 0.6;
        let ex = ax.abs() * half + reach;
        let ey = ay.abs() * half + reach;
        let c0 = ((x - ex) / CELL).floor().clamp(0., (self.gw - 1) as f64) as usize;
        let c1 = ((x + ex) / CELL).floor().clamp(0., (self.gw - 1) as f64) as usize;
        let k0 = ((self.h - y - ey) / CELL).floor().max(0.) as i32;
        let k1 = ((self.h - y + ey) / CELL).floor() as i32;
        if k1 < k0 {
            return;
        }
        let mut any = false;
        for c in c0..=c1 {
            let cells = (self.hu[c] + FULL - 1) / FULL;
            let mut taken = 0;
            for k in k0..=k1.min(cells - 1) {
                let cx = (c as f64 + 0.5) * CELL;
                let cy = self.h - (k as f64 + 0.5) * CELL;
                let t = ((cx - x) * ax + (cy - y) * ay).clamp(-half, half);
                let ox = cx - (x + ax * t);
                let oy = cy - (y + ay * t);
                if ox * ox + oy * oy > reach * reach {
                    continue;
                }
                let m = FULL.min(self.hu[c] - k * FULL);
                if m <= 0 {
                    continue;
                }
                taken += m;
                let gvx = (self.svx * 0.9).clamp(-1500., 1500.) + self.rnd(-40., 40.);
                let gvy = (self.svy * 0.9).clamp(-1500., 1500.) - self.rnd(120., 280.);
                self.loosen(cx, cy, gvx, gvy, m, false);
            }
            if taken > 0 {
                self.hu[c] = (self.hu[c] - taken).max(0);
                self.wake_around(c);
                any = true;
            }
        }
        if any {
            self.recompute_max_h();
            self.changed = true;
            self.dirty_save = true;
        }
    }

    /// snow.ts dig: walk the pointer stroke in PATH_STEP increments so the blade never leaves gaps.
    pub fn dig_to(&mut self, x: f64, y: f64, first: bool, now: Instant) {
        let prev = if first { None } else { self.last_pt };
        self.last_pt = Some((x, y, now));
        if self.gw == 0 {
            return;
        }
        if first {
            self.svx = 0.;
            self.svy = 0.;
            self.dir_x = 1.;
            self.dir_y = 0.;
        }
        let Some((px, py, pt)) = prev else {
            self.stamp(x, y, -self.dir_y, self.dir_x);
            return;
        };
        let dx = x - px;
        let dy = y - py;
        let len = dx.hypot(dy);
        if len < 0.01 {
            return;
        }
        let dt = now.saturating_duration_since(pt).as_secs_f64().max(0.004);
        self.svx += (dx / dt - self.svx) * 0.35;
        self.svy += (dy / dt - self.svy) * 0.35;
        self.dir_x += (dx / len - self.dir_x) * 0.4;
        self.dir_y += (dy / len - self.dir_y) * 0.4;
        let dl = self.dir_x.hypot(self.dir_y).max(1e-6);
        self.dir_x /= dl;
        self.dir_y /= dl;
        let steps = (len / PATH_STEP).ceil().max(1.) as usize;
        for i in 1..=steps {
            let k = i as f64 / steps as f64;
            self.stamp(px + dx * k, py + dy * k, -self.dir_y, self.dir_x);
        }
    }

    /// snow.ts fall: spawn/trim flakes, step wind and sway, deposit flakes that hit the drift.
    fn fall(&mut self, dt: f64) {
        if self.t > self.wind_at {
            self.wind_at = self.t + self.rnd(3., 9.);
            self.wind_to = self.rnd(-1., 1.) * WIND[self.level];
        }
        self.wind += (self.wind_to - self.wind) * (dt * 0.7).min(1.);
        let speed_up = if self.level == 3 { 1.6 } else { 1. };
        let want = FLAKES[self.level];
        for _ in 0..((dt * SPAWN_PER_SEC).ceil() as usize).max(1) {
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
                vx: 0.,
                vy: 0.,
            };
            self.flakes.push(f);
        }
        for _ in 0..((dt * TRIM_PER_SEC).ceil() as usize).max(1) {
            if self.flakes.len() > want {
                self.flakes.pop();
            }
        }
        let fade = (-PUSH_FADE * dt).exp();
        let (t, wind, w) = (self.t, self.wind, self.w);
        let mut i = self.flakes.len();
        while i > 0 {
            i -= 1;
            let f = &mut self.flakes[i];
            f.vx *= fade;
            f.vy *= fade;
            f.y += (f.fall * speed_up + f.vy) * dt;
            f.x += (wind + (t * f.sway + f.phase).sin() * 14. + f.vx) * dt;
            if f.x < -10. {
                f.x = w + 10.;
            } else if f.x > w + 10. {
                f.x = -10.;
            }
            if f.y < -40. {
                let ny = -self.rnd(2., 20.);
                let nx = self.rnd(0., w);
                let f = &mut self.flakes[i];
                f.y = ny;
                f.x = nx;
                f.vy = 0.;
            }
            let (fx, fy, fr) = (self.flakes[i].x, self.flakes[i].y, self.flakes[i].r);
            if fy >= self.surface(fx) {
                let c = self.col_of(fx);
                self.deposit(c, if fr > 1.9 { 2 } else { 1 });
                self.flakes.swap_remove(i);
            }
        }
    }

    /// snow.ts fly: step airborne grains (shake grains bounce and re-settle; shovel spray fades).
    fn fly(&mut self, dt: f64) {
        let drag = (-0.5 * dt).exp();
        let w = self.w;
        let mut i = self.grains.len();
        while i > 0 {
            i -= 1;
            let p = &mut self.grains[i];
            p.age += dt;
            p.vy += GRAVITY * (if p.kept { 1. } else { 0.35 }) * dt;
            p.vx *= drag;
            p.vy *= drag;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            let mut gone = false;
            if p.kept {
                if p.x < 0. {
                    p.x = 0.;
                    p.vx = p.vx.abs() * 0.4;
                } else if p.x > w {
                    p.x = w;
                    p.vx = -p.vx.abs() * 0.4;
                }
                if p.y < 0. {
                    p.y = 0.;
                    p.vy = p.vy.abs() * 0.3;
                }
                let (px, py, pvy, pm) = (p.x, p.y, p.vy, p.m);
                if pvy > 0. && py >= self.surface(px) {
                    let c = self.col_of(px);
                    self.deposit(c, pm);
                    gone = true;
                }
            } else if p.age >= p.life || p.x < -12. || p.x > w + 12. {
                gone = true;
            }
            if gone {
                self.grains.swap_remove(i);
            }
        }
    }

    /// Advance flakes, grains and drift relaxation by `dt` seconds.
    pub fn step(&mut self, dt: f64) {
        if self.w <= 0. || self.h <= 0. {
            return;
        }
        if self.gw == 0 {
            self.resize(self.w, self.h);
        }
        let dt = dt.clamp(0.001, 0.05);
        self.t += dt;
        self.fall(dt);
        self.fly(dt);
        self.acc += dt;
        for _ in 0..4 {
            if self.acc < TICK {
                break;
            }
            self.acc -= TICK;
            self.step_drift();
        }
        self.acc = self.acc.min(TICK);
    }

    /// Rebuild cached drift vector paths if the drift changed (throttled to DRIFT_REBUILD at rest).
    pub fn refresh_cache(&mut self, ox: f32, oy: f32, now: Instant) {
        let size = (self.w as f32, self.h as f32);
        let origin = (ox, oy);
        let geom_changed = self.cache.origin != origin || self.cache.size != size;
        if !self.changed && !geom_changed {
            return;
        }
        let stirred = self.holding || !self.grains.is_empty() || self.wvx != 0. || self.wvy != 0.;
        let due = self.drifted_at.is_none_or(|t| now.duration_since(t) >= DRIFT_REBUILD);
        if !geom_changed && !stirred && !due {
            return;
        }
        self.changed = false;
        self.drifted_at = Some(now);
        self.cache.origin = origin;
        self.cache.size = size;
        self.cache.fill = None;
        self.cache.glow = None;
        self.cache.rim = None;
        self.cache.sparkles.clear();
        if self.gw == 0 || self.max_h <= 0.05 {
            return;
        }
        for c in 0..self.gw {
            self.ys[c] = self.h - self.col_h(c);
        }
        // snow.ts paintGrid: two passes of 1-2-1 smoothing take the corners off the outline
        for _ in 0..2 {
            let mut prev = self.ys[0];
            for c in 1..self.gw.saturating_sub(1) {
                let here = self.ys[c];
                self.ys[c] = (prev + 2. * here + self.ys[c + 1]) / 4.;
                prev = here;
            }
        }
        let pt = |x: f64, y: f64| -> Point<Pixels> { point(px(ox + x as f32), px(oy + y as f32)) };
        let trace = |b: &mut PathBuilder, ys: &[f64], c0: usize, c1: usize| {
            for i in (c0 + 1)..=c1 {
                let ax = (i as f64 - 0.5) * CELL;
                let bx = (i as f64 + 0.5) * CELL;
                b.curve_to(pt((ax + bx) / 2., (ys[i - 1] + ys[i]) / 2.), pt(ax, ys[i - 1]));
            }
            b.line_to(pt((c1 as f64 + 0.5) * CELL, ys[c1]));
        };
        let mut fill = PathBuilder::fill();
        fill.move_to(pt(0., self.h));
        fill.line_to(pt(0., self.ys[0]));
        fill.line_to(pt(0.5 * CELL, self.ys[0]));
        trace(&mut fill, &self.ys, 0, self.gw - 1);
        fill.line_to(pt(self.w, self.ys[self.gw - 1]));
        fill.line_to(pt(self.w, self.h));
        fill.close();
        self.cache.fill = fill.build().ok();

        // top rim & soft blue-white glow along contiguous non-empty spans
        let mut rim = PathBuilder::stroke(px(1.25));
        let mut glow = PathBuilder::stroke(px(5.0));
        let mut any_span = false;
        let mut c = 0;
        while c < self.gw {
            if self.hu[c] <= 0 {
                c += 1;
                continue;
            }
            let mut e = c;
            while e + 1 < self.gw && self.hu[e + 1] > 0 {
                e += 1;
            }
            let a = c.saturating_sub(1);
            let b = (e + 1).min(self.gw - 1);
            let start = pt((a as f64 + 0.5) * CELL, self.ys[a]);
            rim.move_to(start);
            trace(&mut rim, &self.ys, a, b);
            let gstart = pt((a as f64 + 0.5) * CELL, self.ys[a] - 1.0);
            glow.move_to(gstart);
            for i in (a + 1)..=b {
                let ax = (i as f64 - 0.5) * CELL;
                let bx = (i as f64 + 0.5) * CELL;
                glow.curve_to(pt((ax + bx) / 2., (self.ys[i - 1] + self.ys[i]) / 2. - 1.0), pt(ax, self.ys[i - 1] - 1.0));
            }
            glow.line_to(pt((b as f64 + 0.5) * CELL, self.ys[b] - 1.0));
            any_span = true;
            c = e + 1;
        }
        if any_span {
            self.cache.rim = rim.build().ok();
            self.cache.glow = glow.build().ok();
        }
        // snow.ts paintGrid: deterministic sparkles just under the drift surface
        for c in 0..self.gw {
            if self.hu[c] < 3 {
                continue;
            }
            let hsh = ((c as u32).wrapping_add(1)).wrapping_mul(2_654_435_761);
            if !hsh.is_multiple_of(17) {
                continue;
            }
            let sx = (c as f64 + 0.5) * CELL + ((hsh >> 5) % 5) as f64 - 2.;
            let sy = self.ys[c] + 3. + ((hsh >> 9) % 7) as f64;
            if sy > self.h - 1. {
                continue;
            }
            self.cache.sparkles.push((sx as f32, sy as f32));
        }
    }

    pub fn is_busy(&self) -> bool {
        self.level > 0
            || !self.flakes.is_empty()
            || !self.grains.is_empty()
            || self.changed
            || self.holding
            || self.wvx != 0.
            || self.wvy != 0.
    }
}

/// Paint the cached drift, flakes, and airborne grains inside the snow canvas bounds.
pub fn paint_snow(
    bounds: gpui::Bounds<Pixels>,
    cache: &DriftCache,
    flakes: &[(f32, f32, f32)],
    grains: &[(f32, f32, f32, f32)],
    window: &mut Window,
) {
    if let Some(glow) = &cache.glow {
        window.paint_path(glow.clone(), rgba(0x96c3f055));
    }
    if let Some(fill) = &cache.fill {
        let grad = linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xb4d0ee), 1.));
        window.paint_path(fill.clone(), grad);
    }
    if let Some(rim) = &cache.rim {
        window.paint_path(rim.clone(), rgba(0xfffffff2));
    }
    for (sx, sy) in &cache.sparkles {
        let at = point(bounds.origin.x + px(sx - 0.9), bounds.origin.y + px(sy - 0.9));
        let quad = gpui::fill(gpui::Bounds::new(at, gpui::size(px(1.8), px(1.8))), rgba(0xfffffff2));
        window.paint_quad(quad.corner_radii(px(0.9)));
    }
    for (x, y, r) in flakes {
        let at = point(bounds.origin.x + px(x - r), bounds.origin.y + px(y - r));
        let quad = gpui::fill(gpui::Bounds::new(at, gpui::size(px(r * 2.), px(r * 2.))), rgba(0xffffff8c));
        window.paint_quad(quad.corner_radii(px(*r)));
    }
    for (x, y, r, alpha) in grains {
        let a = (alpha.clamp(0., 1.) * 247.).round() as u32;
        if a == 0 {
            continue;
        }
        let col = rgba((0xf6fbff << 8) | a);
        let at = point(bounds.origin.x + px(x - r), bounds.origin.y + px(y - r));
        let quad = gpui::fill(gpui::Bounds::new(at, gpui::size(px(r * 2.), px(r * 2.))), col);
        window.paint_quad(quad.corner_radii(px(*r)));
    }
}

impl Shell {
    /// Whether the winter dressing (snow, garland) is currently worn (ui/theme.ts).
    pub fn winter_dressed(&self) -> bool {
        self.settings.theme == "winter"
    }

    /// Whether the winter animation timer should run now: worn and window visible/active.
    fn winter_loop_wanted(&self) -> bool {
        self.winter_dressed() && self.event.sky.active
    }

    /// Called every frame: updates field size, window shake, persisted drift, and animation loop.
    pub fn sky_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dressed = self.winter_dressed();
        let now = Instant::now();
        if dressed && !self.event.sky.dressed {
            self.event.sky.dressed = true;
            self.event.sky.born = now;
            self.event.sky.last_win = None;
            if !self.event.sky.loaded {
                self.event.sky.loaded = true;
                self.event.sky.kept = load_drift_file();
            }
        } else if !dressed && self.event.sky.dressed {
            self.event.sky.dressed = false;
            self.event.sky.set_shovel(false);
            if self.event.sky.dirty_save {
                save_drift_file(&self.event.sky.hu);
                self.event.sky.dirty_save = false;
            }
        }

        let vp = window.viewport_size();
        let w = f32::from(vp.width) as f64;
        let h = (f32::from(vp.height) - crate::panels::top_h() - crate::panels::bottom_h()).max(0.) as f64;
        self.event.sky.active = window.is_window_active();
        if dressed {
            self.event.sky.resize(w, h);
            if self.winter_loop_wanted() {
                // every monitor frame: the snow moves by the real time since the last one
                let dt = self.event.sky.last_frame.map_or(1. / 60., |t| now.duration_since(t).as_secs_f64().min(0.1));
                self.event.sky.last_frame = Some(now);
                let wb = window.window_bounds().get_bounds();
                let settled = now.duration_since(self.event.sky.born).as_millis() >= SETTLE_MS;
                self.event.sky.shake_step(
                    f32::from(wb.origin.x) as f64,
                    f32::from(wb.origin.y) as f64,
                    f32::from(wb.size.width) as f64,
                    f32::from(wb.size.height) as f64,
                    dt,
                    settled,
                );
                self.event.sky.step(dt);
                if self.event.sky.dirty_save && now.duration_since(self.event.sky.saved_at) >= SAVE_EVERY {
                    save_drift_file(&self.event.sky.hu);
                    self.event.sky.dirty_save = false;
                    self.event.sky.saved_at = now;
                }
            } else {
                self.event.sky.last_frame = None;
            }
            self.event.sky.refresh_cache(0., crate::panels::top_h(), now);
            if self.winter_loop_wanted() {
                if self.event.sky.holding {
                    window.request_animation_frame();
                } else if self.event.sky.is_busy() && !self.event.sky.waiting {
                    // a flake falls a pixel or two in this time; at the screen's own rate the snow alone
                    // took a whole core
                    self.event.sky.waiting = true;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(FRAME_SNOW).await;
                        let _ = this.update(cx, |this, cx| {
                            this.event.sky.waiting = false;
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
        } else {
            self.event.sky.last_frame = None;
        }
        if !self.event.sky.hooked {
            self.event.sky.hooked = true;
            // a window brought back to the front resumes the winter loop without losing snow
            cx.observe_window_activation(window, |this, window, cx| {
                this.event.sky.active = window.is_window_active();
                this.event.sky.last_win = None;
                cx.notify();
            })
            .detach();
        }

        if self.winter_loop_wanted() && !self.event.sky.running {
            self.event.sky.running = true;
            // a moving sky is drawn by sky_frame; this slow
            // pulse only keeps an idle sky alive (garland sway) and ends when the dressing goes
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(FRAME_IDLE).await;
                let go = this.update(cx, |this, cx| {
                    if !this.winter_loop_wanted() {
                        this.event.sky.running = false;
                        this.event.sky.last_win = None;
                        if this.event.sky.dirty_save {
                            save_drift_file(&this.event.sky.hu);
                            this.event.sky.dirty_save = false;
                        }
                        return false;
                    }
                    if !this.event.sky.is_busy() {
                        cx.notify();
                    }
                    true
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky(level: i64) -> Sky {
        let mut s = Sky::default();
        s.resize(1000., 700.);
        s.set_level(level);
        s
    }

    /// Cost of one frame of blizzard (step + drift path rebuild), printed with --nocapture.
    #[test]
    fn frame_cost_bench() {
        let mut s = sky(3);
        let t0 = Instant::now();
        for _ in 0..1200 {
            s.step(1. / 60.);
        }
        let step_ms = t0.elapsed().as_secs_f64() * 1000. / 1200.;
        let t1 = Instant::now();
        for i in 0..200 {
            s.changed = true;
            s.refresh_cache(0., 0., t1 + Duration::from_millis(200 * i));
        }
        let cache_ms = t1.elapsed().as_secs_f64() * 1000. / 200.;
        println!("snow frame: step {step_ms:.3} ms, drift path rebuild {cache_ms:.3} ms, flakes {}", s.flakes.len());
        assert!(step_ms < 8.);
    }

    #[test]
    fn default_level_is_snowfall() {
        assert_eq!(Sky::default().level, DEFAULT_SNOW as usize);
    }

    #[test]
    fn no_snow_falls_at_level_none() {
        let mut s = sky(0);
        for _ in 0..100 {
            s.step(1. / 30.);
        }
        assert!(s.flakes.is_empty());
        assert_eq!(s.max_h, 0.);
    }

    #[test]
    fn each_level_fills_the_sky_to_its_count() {
        for (level, want) in FLAKES.iter().enumerate().skip(1) {
            let mut s = sky(level as i64);
            for _ in 0..50 {
                s.step(1. / 30.);
            }
            assert!(s.flakes.len() <= *want, "level {level}");
            assert!(s.flakes.len() * 10 >= *want * 8, "level {level}: {}", s.flakes.len());
        }
    }

    #[test]
    fn a_lower_level_thins_the_sky_and_none_drains_it() {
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
        for _ in 0..60 {
            s.step(1. / 30.);
        }
        assert!(s.flakes.is_empty());
        s.set_level(9);
        assert_eq!(s.level, 3);
    }

    #[test]
    fn falling_flakes_gather_into_a_drift_at_the_bottom() {
        let mut s = sky(3);
        for _ in 0..900 {
            s.step(1. / 30.);
        }
        let total: i32 = s.hu.iter().sum();
        assert!(total > 0, "snow should accumulate in columns");
        assert!(s.max_h > 0., "drift height should grow");
        assert!(s.flakes.iter().all(|f| f.y < 700. && f.x >= -10. && f.x <= 1010.));
    }

    #[test]
    fn drift_relaxes_steep_spikes_to_angle_of_repose() {
        let mut s = sky(0);
        let mid = s.gw / 2;
        s.hu[mid] = 100;
        s.wake_around(mid);
        for _ in 0..400 {
            if !s.step_drift() {
                break;
            }
        }
        assert_eq!(s.hu.iter().sum::<i32>(), 100, "relaxation conserves snow");
        for pair in s.hu.windows(2) {
            assert!((pair[0] - pair[1]).abs() <= REPOSE, "slope steeper than REPOSE: {pair:?}");
        }
    }

    #[test]
    fn shovel_digs_snow_and_spawns_fading_spray() {
        let mut s = sky(0);
        for c in 0..s.gw {
            s.hu[c] = 60; // 30 px deep
        }
        s.recompute_max_h();
        assert!(s.show_spade());
        let before: i32 = s.hu.iter().sum();
        let t0 = Instant::now();
        s.set_shovel(true);
        s.dig_to(500., 685., true, t0);
        s.dig_to(560., 685., false, t0 + Duration::from_millis(30));
        let after: i32 = s.hu.iter().sum();
        assert!(after < before, "shovel must remove snow");
        assert!(!s.grains.is_empty(), "shovel spawns spray grains");
        assert!(s.grains.iter().all(|g| !g.kept));
    }

    #[test]
    fn window_shake_flings_snow_and_conserves_mass_after_settling() {
        let mut s = sky(0);
        for slot in &mut s.hu[20..80] {
            *slot = 40;
        }
        s.recompute_max_h();
        let before: i32 = s.hu.iter().sum();
        s.shake_step(100., 100., 1000., 700., 0.016, true);
        // fast horizontal yank above SLIDE_MAX
        s.shake_step(350., 100., 1000., 700., 0.016, true);
        assert!(!s.grains.is_empty(), "fast shake should fling grains");
        assert!(s.grains.iter().all(|g| g.kept));
        for _ in 0..600 {
            s.step(1. / 30.);
        }
        assert!(s.grains.is_empty(), "kept grains should land back on drift");
        assert_eq!(s.hu.iter().sum::<i32>(), before, "shake never loses snow");
    }

    #[test]
    fn rle_roundtrip_and_resize_resample_preserve_drift() {
        let src = vec![0, 0, 5, 5, 5, 12, 0];
        let encoded = encode_rle(&src);
        assert_eq!(encoded, "0x2,5x3,12x1,0x1");
        assert_eq!(decode_rle(&encoded), src);
        assert!(decode_rle("bad").is_empty());
        let wide = resample(&src, 14);
        assert_eq!(wide.len(), 14);
        assert!(wide.iter().copied().max().unwrap_or(0) >= 10);
    }
}
