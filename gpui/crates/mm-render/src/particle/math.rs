//! Vectors, turns and noise of the particle systems, in double precision: the noise is sampled at
//! offsets of millions. Ported from Source 2 Viewer (MIT), as `vendor/dota-loadout` has it.

use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

pub const ONE: V3 = v3(1.0, 1.0, 1.0);
pub const UP: V3 = v3(0.0, 0.0, 1.0);
pub const FORWARD: V3 = v3(1.0, 0.0, 0.0);

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl SubAssign for V3 {
    fn sub_assign(&mut self, o: V3) {
        *self = *self - o;
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        self * -1.0
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
/// Each part by its own.
impl Mul for V3 {
    type Output = V3;
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}

impl V3 {
    pub fn of(f: impl Fn(usize) -> f64) -> V3 {
        v3(f(0), f(1), f(2))
    }
    pub fn at(self, i: usize) -> f64 {
        [self.x, self.y, self.z][i.min(2)]
    }
    pub fn with(mut self, i: usize, value: f64) -> V3 {
        match i {
            0 => self.x = value,
            1 => self.y = value,
            _ => self.z = value,
        }
        self
    }
    pub fn map(self, f: impl Fn(f64) -> f64) -> V3 {
        v3(f(self.x), f(self.y), f(self.z))
    }
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn squared(self) -> f64 {
        self.dot(self)
    }
    pub fn length(self) -> f64 {
        self.squared().sqrt()
    }
    /// One long, or nothing for nothing.
    pub fn unit(self) -> V3 {
        let length = self.length();
        self * if length > 0.0 { 1.0 / length } else { 0.0 }
    }
    pub fn lerp(self, o: V3, t: f64) -> V3 {
        self + (o - self) * t
    }
    pub fn mix(self, o: V3, t: V3) -> V3 {
        self + (o - self) * t
    }
    pub fn far(self, o: V3) -> f64 {
        (self - o).length()
    }
}

/// A turn: x, y, z, w.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat(pub [f64; 4]);

impl Default for Quat {
    fn default() -> Quat {
        Quat([0.0, 0.0, 0.0, 1.0])
    }
}

impl Quat {
    pub fn about(axis: V3, angle: f64) -> Quat {
        let (s, c) = (angle / 2.0).sin_cos();
        Quat([axis.x * s, axis.y * s, axis.z * s, c])
    }
    /// The game's angles in radians: pitch about y, yaw about z, roll about x, the roll first.
    pub fn angles(pitch: f64, yaw: f64, roll: f64) -> Quat {
        Quat::about(UP, yaw).then(Quat::about(v3(0.0, 1.0, 0.0), pitch)).then(Quat::about(FORWARD, roll))
    }
    /// The product: `o` is done first.
    pub fn then(self, o: Quat) -> Quat {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (self.0, o.0);
        Quat([
            ax * bw + aw * bx + ay * bz - az * by,
            ay * bw + aw * by + az * bx - ax * bz,
            az * bw + aw * bz + ax * by - ay * bx,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }
    pub fn back(self) -> Quat {
        let [x, y, z, w] = self.0;
        Quat([-x, -y, -z, w])
    }
    pub fn unit(self) -> Quat {
        let length = self.0.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length > 0.0 {
            Quat(self.0.map(|v| v / length))
        } else {
            Quat::default()
        }
    }
    pub fn turn(self, v: V3) -> V3 {
        let [x, y, z, w] = self.0;
        let axis = v3(x, y, z);
        let t = axis.cross(v) * 2.0;
        v + t * w + axis.cross(t)
    }
    /// The turn whose axes are these three, each one long.
    pub fn axes(f: V3, left: V3, up: V3) -> Quat {
        let (a, b, c) = (f.x, left.y, up.z);
        let sum = a + b + c;
        let q = if sum > 0.0 {
            let s = (sum + 1.0).sqrt() * 2.0;
            [(left.z - up.y) / s, (up.x - f.z) / s, (f.y - left.x) / s, s / 4.0]
        } else if a > b && a > c {
            let s = (1.0 + a - b - c).sqrt() * 2.0;
            [s / 4.0, (left.x + f.y) / s, (up.x + f.z) / s, (left.z - up.y) / s]
        } else if b > c {
            let s = (1.0 + b - a - c).sqrt() * 2.0;
            [(left.x + f.y) / s, s / 4.0, (up.y + left.z) / s, (up.x - f.z) / s]
        } else {
            let s = (1.0 + c - a - b).sqrt() * 2.0;
            [(up.x + f.z) / s, (up.y + left.z) / s, s / 4.0, (f.y - left.x) / s]
        };
        Quat(q).unit()
    }
    /// The turn that faces along a direction, as the game makes one (VectorVectors).
    pub fn facing(forward: V3) -> Quat {
        let f = forward.unit();
        let right = if f.x.abs() < 1e-6 && f.y.abs() < 1e-6 { v3(0.0, -1.0, 0.0) } else { f.cross(UP).unit() };
        Quat::axes(f, -right, right.cross(f))
    }
    /// The turn a model drawn by a particle takes from the particle's normal, by the game's own
    /// choice of the side (`C_OP_RenderModels` in `particles.dll`): its front along the normal, or
    /// with `up` its top, which then stands a quarter turn round even when the normal is straight up.
    pub fn modelled(normal: V3, up: bool) -> Quat {
        if normal.squared() <= 0.0 {
            return Quat::default();
        }
        let n = normal.unit();
        let side = v3((1.0 - n.z) * n.y * n.y + n.z, 0.0, -n.x);
        let side = side - n * side.dot(n);
        let side = if side.squared() > 1e-12 { side.unit() } else { FORWARD };
        if up { Quat::axes(n.cross(side), -side, n) } else { Quat::axes(n, side, n.cross(side)) }
    }
    /// The shortest turn from one direction to another.
    pub fn between(from: V3, to: V3) -> Quat {
        let (from, to) = (from.unit(), to.unit());
        let w = 1.0 + from.dot(to);
        if w < 1e-6 {
            // right about, around anything across
            let across = if from.x.abs() < 0.9 { FORWARD } else { UP };
            return Quat::about(from.cross(across).unit(), std::f64::consts::PI);
        }
        let axis = from.cross(to);
        Quat([axis.x, axis.y, axis.z, w]).unit()
    }
    /// Pitch, yaw and roll in radians.
    pub fn euler(self) -> V3 {
        let [x, y, z, w] = self.0;
        let f = self.turn(FORWARD);
        let flat = f.x.hypot(f.y);
        if flat > 0.001 {
            return v3((-f.z).atan2(flat), f.y.atan2(f.x), (2.0 * (y * z + w * x)).atan2(1.0 - 2.0 * (x * x + y * y)));
        }
        v3((-f.z).atan2(flat), (-2.0 * (x * y - w * z)).atan2(1.0 - 2.0 * (x * x + z * z)), 0.0)
    }
}

/// Where something is and how it is turned: a control point, a bone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub at: V3,
    pub turn: Quat,
}

impl Place {
    pub fn out(&self, v: V3) -> V3 {
        self.turn.turn(v) + self.at
    }
    pub fn inward(&self, v: V3) -> V3 {
        self.turn.back().turn(v - self.at)
    }
    pub fn forward(&self) -> V3 {
        self.turn.turn(FORWARD)
    }
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
pub fn saturate(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}
/// Where x is from a to b, 0 to 1 within.
pub fn part(x: f64, a: f64, b: f64) -> f64 {
    if a == b {
        return f64::from(x >= b);
    }
    (x - a) / (b - a)
}
pub fn remap(x: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    lerp(c, d, saturate(part(x, a, b)))
}
pub fn ease(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}
pub fn bias(x: f64, b: f64) -> f64 {
    if b <= 0.0 || b >= 1.0 {
        return f64::from(u8::from(b >= 1.0));
    }
    x / ((1.0 / b - 2.0) * (1.0 - x) + 1.0)
}

/// The same 0 to 1 for the same two numbers.
pub fn hash(a: i64, b: i64) -> f64 {
    let mut h = ((a as u32) ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b)
        ^ (b as u32).wrapping_add(0x632b_e5ab).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    f64::from(h) / 4_294_967_296.0
}

/// The curl lattice: 256 vectors, and the permutations of the three axes.
const CURL: &[u8; 3072] = include_bytes!("curl.bin");
const PERM: &[u8; 768] = include_bytes!("perm.bin");

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
fn gradient(h: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 1 { -u } else { u }) + (if h & 2 == 2 { -v } else { v })
}

/// Perlin's improved noise, about -1 to 1.
pub fn perlin(at: V3) -> f64 {
    let cell = |v: f64| v.floor() as i64 as usize & 255;
    let p = |i: usize| PERM[i & 255] as usize;
    let (cx, cy, cz) = (cell(at.x), cell(at.y), cell(at.z));
    let f = at.map(|v| v - v.floor());
    let (u, v, w) = (fade(f.x), fade(f.y), fade(f.z));
    let corner = |i: usize, j: usize, k: usize| {
        let h = p(p(p(cx + i) + cy + j) + cz + k) as u8;
        gradient(h, f.x - i as f64, f.y - j as f64, f.z - k as f64)
    };
    let row = |j, k| lerp(corner(0, j, k), corner(1, j, k), u);
    lerp(lerp(row(0, 0), row(1, 0), v), lerp(row(0, 1), row(1, 1), v), w)
}

/// 3D simplex noise using the shared permutation table, about -1 to 1.
pub fn simplex(at: V3) -> f64 {
    const F3: f64 = 1.0 / 3.0;
    const G3: f64 = 1.0 / 6.0;
    let s = (at.x + at.y + at.z) * F3;
    let (i, j, k) = ((at.x + s).floor(), (at.y + s).floor(), (at.z + s).floor());
    let t = (i + j + k) * G3;
    let (x0, y0, z0) = (at.x - (i - t), at.y - (j - t), at.z - (k - t));
    let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
        if y0 >= z0 {
            (1, 0, 0, 1, 1, 0)
        } else if x0 >= z0 {
            (1, 0, 0, 1, 0, 1)
        } else {
            (0, 0, 1, 1, 0, 1)
        }
    } else if y0 < z0 {
        (0, 0, 1, 0, 1, 1)
    } else if x0 < z0 {
        (0, 1, 0, 0, 1, 1)
    } else {
        (0, 1, 0, 1, 1, 0)
    };
    let (ii, jj, kk) = (i as i64 as usize & 255, j as i64 as usize & 255, k as i64 as usize & 255);
    let p = |n: usize| PERM[n & 255] as usize;
    let contrib = |dx: f64, dy: f64, dz: f64, oi: usize, oj: usize, ok: usize| {
        let w = 0.6 - dx * dx - dy * dy - dz * dz;
        if w <= 0.0 {
            return 0.0;
        }
        let h = p(p(p(ii + oi) + jj + oj) + kk + ok) as u8;
        let w2 = w * w;
        w2 * w2 * gradient(h, dx, dy, dz)
    };
    let n0 = contrib(x0, y0, z0, 0, 0, 0);
    let n1 = contrib(x0 - f64::from(i1) + G3, y0 - f64::from(j1) + G3, z0 - f64::from(k1) + G3, i1 as usize, j1 as usize, k1 as usize);
    let n2 = contrib(
        x0 - f64::from(i2) + 2.0 * G3,
        y0 - f64::from(j2) + 2.0 * G3,
        z0 - f64::from(k2) + 2.0 * G3,
        i2 as usize,
        j2 as usize,
        k2 as usize,
    );
    let n3 = contrib(x0 - 1.0 + 3.0 * G3, y0 - 1.0 + 3.0 * G3, z0 - 1.0 + 3.0 * G3, 1, 1, 1);
    (32.0 * (n0 + n1 + n2 + n3)).clamp(-1.0, 1.0)
}

/// Three noises that do not go together, from one place.
pub fn perlin3(at: V3) -> V3 {
    let second = at + v3(100_000.5, 300_000.25, 9_000_001.0);
    v3(perlin(at), perlin(second), perlin(second + v3(10_000.0, 10_000.5, 99_999.0)))
}

fn corner(x: i32, y: i32, z: i32) -> i32 {
    let at = x.wrapping_add(y.wrapping_shl(10)).wrapping_add(z.wrapping_shl(20));
    (at.wrapping_mul(0xcc9e_2d51_u32 as i32) & 0x7fff_ffff).rotate_left(15).wrapping_mul(0x1b87_3593) & 0x7fff_ffff
}
fn value_hash(x: i32, y: i32, z: i32) -> f64 {
    let h = corner(x, y, z).rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64_u32 as i32);
    let m = ((h ^ (h >> 16)) & 0x7fff_ffff).wrapping_mul(0x04b2_ae35);
    f64::from((m ^ (m >> 16)) & 0xffff) / 65535.0
}
/// One hash gives the three parts, from three of its bytes.
fn vector_hash(x: i32, y: i32, z: i32) -> V3 {
    let m = (corner(x, y, z).rotate_left(13) & 0x7fff_ffff).wrapping_mul(0x04b2_ae35);
    let m = m ^ (m >> 16);
    V3::of(|i| f64::from((m >> (8 * i)) & 255) * 2.0 / 255.0 - 1.0)
}

/// The engine's value lattice, -1 to 1.
pub fn value_noise(at: V3) -> f64 {
    let (x, y, z) = (at.x.floor(), at.y.floor(), at.z.floor());
    let (ix, iy, iz) = (x as i64 as i32, y as i64 as i32, z as i64 as i32);
    let row = |j, k| lerp(value_hash(ix, j, k), value_hash(ix.wrapping_add(1), j, k), at.x - x);
    let plane = |k| lerp(row(iy, k), row(iy.wrapping_add(1), k), at.y - y);
    (lerp(plane(iz), plane(iz.wrapping_add(1)), at.z - z) - 0.5) * 2.0
}

pub fn value_vector(at: V3) -> V3 {
    let (x, y, z) = (at.x.floor(), at.y.floor(), at.z.floor());
    let (ix, iy, iz) = (x as i64 as i32, y as i64 as i32, z as i64 as i32);
    let row = |j, k| vector_hash(ix, j, k).lerp(vector_hash(ix.wrapping_add(1), j, k), at.x - x);
    let plane = |k| row(iy, k).lerp(row(iy.wrapping_add(1), k), at.y - y);
    plane(iz).lerp(plane(iz.wrapping_add(1)), at.z - z)
}

/// Places as 8.8 fixed point, out of the bits of a float: the lattice repeats every 256 units.
fn curl_sample(at: V3) -> V3 {
    let fixed = |v: f64| ((v + 32768.0) as f32).to_bits() & 0xffff;
    let (bx, by, bz) = (fixed(at.x), fixed(at.y), fixed(at.z));
    let perm = |table: usize, i: u32| u32::from(PERM[table * 256 + (i & 255) as usize]);
    let of = |cell: u32| {
        let i = perm(2, cell) as usize * 12;
        V3::of(|k| f64::from(f32::from_le_bytes(CURL[i + k * 4..i + k * 4 + 4].try_into().unwrap())))
    };
    let (ix, iy, iz) = (bx >> 8, by >> 8, bz >> 8);
    let part = |b: u32| f64::from(b & 255) / 256.0;
    let cell = |i: u32, j: u32, k: u32| of(perm(1, perm(0, ix + i) + iy + j) + iz + k);
    let row = |j, k| cell(0, j, k).lerp(cell(1, j, k), part(bx));
    let plane = |k| row(0, k).lerp(row(1, k), part(by));
    plane(0).lerp(plane(1), part(bz))
}

pub fn curl(at: V3) -> V3 {
    let b = at + v3(43.256, -67.89, 1338.2);
    let c = b + v3(-129.856, -967.23, 2338.98);
    let (a, b, c) = (curl_sample(at), curl_sample(b), curl_sample(c));
    v3(c.y - b.z, a.z - c.x, b.x - a.y)
}

/// The way to the nearest feature point of the 27 cells round a place.
pub fn worley(at: V3, jitter: f64, seed: f64) -> V3 {
    let seed = (seed as f32).to_bits() as i32;
    let base = at.map(f64::floor);
    let (ix, iy, iz) = (base.x as i64 as i32, base.y as i64 as i32, base.z as i64 as i32);
    let mut best = V3::default();
    let mut near = f64::INFINITY;
    for n in 0..27 {
        let (i, j, k) = (n / 9 - 1, n / 3 % 3 - 1, n % 3 - 1);
        let h = corner(ix.wrapping_add(i), iy.wrapping_add(j), iz.wrapping_add(k)) ^ seed;
        let h = (h.rotate_left(13) & 0x7fff_ffff).wrapping_mul(0x04b2_ae35);
        let h = h ^ (h >> 16);
        let cell = v3(f64::from(i), f64::from(j), f64::from(k));
        let to = V3::of(|a| f64::from((h >> (8 * a)) & 255) / 255.0 * jitter) + cell - (at - base);
        if to.squared() < near {
            near = to.squared();
            best = to;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        a.far(b) < 1e-9
    }

    #[test]
    fn a_model_takes_its_side_from_the_normal_as_the_game_does() {
        // straight up with its top along the normal: a quarter turn round
        let stood = Quat::modelled(UP, true);
        assert!(close(stood.turn(FORWARD), v3(0.0, 1.0, 0.0)));
        assert!(close(stood.turn(UP), UP));
        for n in [v3(0.6, 0.0, 0.8), v3(0.0, 1.0, 0.0), v3(-0.48, 0.6, 0.64), -UP] {
            assert!(close(Quat::modelled(n, true).turn(UP), n), "{n:?}");
            assert!(close(Quat::modelled(n, false).turn(FORWARD), n), "{n:?}");
        }
    }

    #[test]
    fn the_shortest_turn_takes_one_direction_to_the_other() {
        for to in [UP, -UP, FORWARD, v3(0.6, 0.0, -0.8)] {
            assert!(close(Quat::between(UP, to).turn(UP), to), "{to:?}");
        }
    }

    #[test]
    fn turns_go_the_way_the_game_names_them() {
        let quarter = std::f64::consts::FRAC_PI_2;
        // yaw turns forward to the left, pitch takes it down
        assert!(close(Quat::angles(0.0, quarter, 0.0).turn(FORWARD), v3(0.0, 1.0, 0.0)));
        assert!(close(Quat::angles(quarter, 0.0, 0.0).turn(FORWARD), v3(0.0, 0.0, -1.0)));
        let q = Quat::angles(0.3, -1.2, 0.7);
        assert!(close(q.euler(), v3(0.3, -1.2, 0.7)), "{:?}", q.euler());
        let same = Quat::axes(q.turn(FORWARD), q.turn(v3(0.0, 1.0, 0.0)), q.turn(UP));
        assert!(close(same.turn(ONE), q.turn(ONE)));
        let place = Place { at: v3(1.0, 2.0, 3.0), turn: q };
        assert!(close(place.inward(place.out(v3(4.0, 5.0, 6.0))), v3(4.0, 5.0, 6.0)));
        assert!(close(Quat::facing(v3(0.0, 3.0, 0.0)).turn(FORWARD), v3(0.0, 1.0, 0.0)));
    }

    #[test]
    fn noise_stays_in_its_bounds_and_moves() {
        let mut seen = Vec::new();
        for i in 0..500 {
            let at = v3(f64::from(i) * 0.37 - 80.0, f64::from(i) * 0.11, f64::from(i) * -0.23);
            for n in [perlin(at), simplex(at), value_noise(at)] {
                assert!((-1.001..=1.001).contains(&n), "{n}");
            }
            // simplex is continuous across small steps
            assert!((simplex(at) - simplex(at + v3(1e-4, 0.0, 0.0))).abs() < 0.05);
            assert!(curl(at).length() < 4.0);
            assert!(worley(at, 0.875, 1.0).length() < 1.8);
            seen.push(perlin(at));
        }
        seen.dedup();
        assert!(seen.len() > 450);
        assert!((0.0..1.0).contains(&hash(-3, 400)));
    }
}
