//! What a particle function's parameters are worth: a number or a vector written in the file, drawn
//! at random, or taken from the particle, the system's age or a control point.

use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::math::{bias, curl, ease, hash, lerp, part, perlin, remap, saturate, simplex, v3, worley, Place, Quat, ONE, V3};
use super::state::{field, Particle, Scope};

/// Classes and value types no code here reads, by how many times they were met.
pub type Unknown = BTreeMap<String, usize>;

/// What reading a system leaves behind: numbers for its random draws, and what it could not read.
#[derive(Default)]
pub struct Reading {
    salt: Cell<i64>,
    pub unknown: RefCell<Unknown>,
}

impl Reading {
    pub fn miss(&self, what: &str) {
        *self.unknown.borrow_mut().entry(what.to_string()).or_default() += 1;
    }
    fn salt(&self, by: i64) -> i64 {
        self.salt.set(self.salt.get() + by);
        self.salt.get()
    }
}

/// One function of a system: its parameters by their names in the file.
#[derive(Clone, Copy)]
pub struct Def<'a> {
    pub map: &'a Map<String, Value>,
    pub reading: &'a Reading,
}

fn numbers(value: &Value) -> Option<Vec<f64>> {
    value.as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect())
}
fn triple(value: Option<&Value>, or: V3) -> V3 {
    value.and_then(numbers).map_or(or, |n| V3::of(|i| n.get(i).copied().unwrap_or(0.0)))
}

impl<'a> Def<'a> {
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        self.map.get(key).filter(|v| !v.is_null())
    }
    pub fn inner(&self, key: &str) -> Option<Def<'a>> {
        Some(Def { map: self.get(key)?.as_object()?, reading: self.reading })
    }
    pub fn class(&self) -> &'a str {
        self.text("_class")
    }
    pub fn text(&self, key: &str) -> &'a str {
        self.get(key).and_then(Value::as_str).unwrap_or("")
    }
    pub fn num(&self, key: &str, or: f64) -> f64 {
        self.get(key).and_then(Value::as_f64).unwrap_or(or)
    }
    pub fn int(&self, key: &str, or: i32) -> i32 {
        self.num(key, f64::from(or)) as i32
    }
    pub fn flag(&self, key: &str, or: bool) -> bool {
        match self.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(v) => v.as_f64().map_or(or, |n| n != 0.0),
            None => or,
        }
    }
    pub fn vec(&self, key: &str, or: V3) -> V3 {
        triple(self.get(key), or)
    }
    /// A colour of bytes, 0 to 1.
    pub fn color(&self, key: &str) -> V3 {
        triple(self.get(key), v3(255.0, 255.0, 255.0)) * (1.0 / 255.0)
    }
    pub fn field(&self, key: &str, or: u8) -> u8 {
        self.get(key).and_then(Value::as_f64).map_or(or, |n| n as u8)
    }
    pub fn number(&self, key: &str, or: f64) -> Number {
        Number::read(self.get(key), or, self.reading)
    }
    pub fn vector(&self, key: &str, or: V3) -> Vector {
        Vector::read(self.get(key), or, self.reading)
    }
    /// The control point a transform names, or the plain number older files have.
    pub fn point(&self, key: &str, plain: &str) -> i32 {
        let or = self.int(plain, 0);
        self.inner(key).map_or(or, |d| d.int("m_nControlPoint", or))
    }
    /// The same for a class whose plain field is not zero when left out.
    pub fn point_or(&self, key: &str, plain: &str, or: i32) -> i32 {
        self.inner(key).map_or_else(|| self.int(plain, or), |d| d.int("m_nControlPoint", 0))
    }
    pub fn method(&self) -> Method {
        Method::read(self.text("m_nSetMethod"))
    }
    pub fn off(&self) -> bool {
        self.flag("m_bDisableOperator", false)
    }
}

/// How a new value goes over the one there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Method {
    Set,
    ScaleInitial,
    AddInitial,
    ScaleCurrent,
    AddCurrent,
    Ramp,
}

impl Method {
    fn read(name: &str) -> Method {
        match name {
            "PARTICLE_SET_SCALE_INITIAL_VALUE" => Method::ScaleInitial,
            "PARTICLE_SET_ADD_TO_INITIAL_VALUE" => Method::AddInitial,
            "PARTICLE_SET_SCALE_CURRENT_VALUE" => Method::ScaleCurrent,
            "PARTICLE_SET_ADD_TO_CURRENT_VALUE" => Method::AddCurrent,
            "PARTICLE_SET_RAMP_CURRENT_VALUE" => Method::Ramp,
            _ => Method::Set,
        }
    }
    pub fn scales(self) -> bool {
        matches!(self, Method::ScaleInitial | Method::ScaleCurrent)
    }
    pub fn from_first(self) -> bool {
        matches!(self, Method::ScaleInitial | Method::AddInitial)
    }
    pub fn number(self, p: &Particle, f: u8, value: f64, dt: f64) -> f64 {
        match self {
            Method::Set => value,
            Method::ScaleInitial => p.first.number(f) * value,
            Method::AddInitial => p.first.number(f) + value,
            Method::ScaleCurrent => p.now.number(f) * value,
            Method::AddCurrent => p.now.number(f) + value,
            Method::Ramp => p.now.number(f) + value * dt,
        }
    }
    pub fn vector(self, p: &Particle, f: u8, value: V3, dt: f64) -> V3 {
        match self {
            Method::Set => value,
            Method::ScaleInitial => p.first.vector(f) * value,
            Method::AddInitial => p.first.vector(f) + value,
            Method::ScaleCurrent => p.now.vector(f) * value,
            Method::AddCurrent => p.now.vector(f) + value,
            Method::Ramp => p.now.vector(f) + value * dt,
        }
    }
}

struct Key {
    x: f64,
    y: f64,
    arriving: f64,
    leaving: f64,
}

/// What is done to a value read from somewhere.
enum Mapping {
    Same,
    /// one value within a range, another outside it
    Notch {
        range: (f64, f64),
        inside: f64,
        outside: f64,
    },
    Times(f64),
    Remap([f64; 4]),
    /// Hermite between its keys, the end keys' values beyond them; a looped one wraps in its domain.
    /// It never leaves the height of its domain, however far the slopes would throw it
    Curve {
        keys: Vec<Key>,
        height: Option<(f64, f64)>,
        wraps: Option<(f64, f64)>,
    },
}

impl Mapping {
    fn read(d: Def) -> Mapping {
        match d.text("m_nMapType") {
            "PF_MAP_TYPE_MULT" => Mapping::Times(d.num("m_flMultFactor", 1.0)),
            "PF_MAP_TYPE_REMAP" | "PF_MAP_TYPE_REMAP_BIASED" => {
                let [a, b, c, e] = [("m_flInput0", 0.0), ("m_flInput1", 1.0), ("m_flOutput0", 0.0), ("m_flOutput1", 1.0)].map(|(k, or)| d.num(k, or));
                Mapping::Remap(if a > b { [b, a, e, c] } else { [a, b, c, e] })
            }
            "PF_MAP_TYPE_CURVE" => {
                let Some(curve) = d.inner("m_Curve") else { return Mapping::Same };
                let keys: Vec<Key> = curve
                    .get("m_spline")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|k| {
                        let k = Def { map: k.as_object()?, reading: d.reading };
                        let [x, y, arriving, leaving] =
                            ["x", "y", "m_flSlopeIncoming", "m_flSlopeOutgoing"].map(|n| k.num(n, 0.0));
                        Some(Key { x, y, arriving, leaving })
                    })
                    .collect();
                if keys.is_empty() {
                    return Mapping::Same;
                }
                let (least, most) = (curve.vec("m_vDomainMins", V3::default()), curve.vec("m_vDomainMaxs", V3::default()));
                let (from, to) = (least.x, most.x);
                let wraps = d.text("m_nInputMode") == "PF_INPUT_MODE_LOOPED" && to > from;
                let height = (most.y > least.y).then_some((least.y, most.y));
                Mapping::Curve { keys, height, wraps: wraps.then_some((from, to - from)) }
            }
            "PF_MAP_TYPE_NOTCHED" => Mapping::Notch {
                range: (d.num("m_flNotchedRangeMin", 0.0), d.num("m_flNotchedRangeMax", 1.0)),
                inside: d.num("m_flNotchedOutputInside", 1.0),
                outside: d.num("m_flNotchedOutputOutside", 0.0),
            },
            "" | "PF_MAP_TYPE_DIRECT" => Mapping::Same,
            other => {
                d.reading.miss(other);
                Mapping::Same
            }
        }
    }

    fn of(&self, x: f64) -> f64 {
        match self {
            Mapping::Same => x,
            Mapping::Times(k) => x * k,
            Mapping::Notch { range, inside, outside } => {
                if (range.0..=range.1).contains(&x) {
                    *inside
                } else {
                    *outside
                }
            }
            Mapping::Remap([a, b, c, d]) if a == b => {
                if x >= *b {
                    *d
                } else {
                    *c
                }
            }
            Mapping::Remap([a, b, c, d]) => remap(x, *a, *b, *c, *d),
            Mapping::Curve { keys, height, wraps } => {
                let x = wraps.map_or(x, |(from, span)| from + (x - from).rem_euclid(span));
                let next = keys.iter().position(|k| k.x >= x).unwrap_or(keys.len());
                if next == 0 {
                    return keys[0].y;
                }
                let Some(b) = keys.get(next) else { return keys[next - 1].y };
                let a = &keys[next - 1];
                let h = b.x - a.x;
                if h <= 0.0 {
                    return b.y;
                }
                let t = (x - a.x) / h;
                let (t2, t3) = (t * t, t * t * t);
                let y = (2.0 * t3 - 3.0 * t2 + 1.0) * a.y
                    + (t3 - 2.0 * t2 + t) * h * a.leaving
                    + (3.0 * t2 - 2.0 * t3) * b.y
                    + (t3 - t2) * h * b.arriving;
                height.map_or(y, |(least, most)| y.clamp(least, most))
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoiseType {
    Perlin,
    Simplex,
    Worley,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoiseTurb {
    None,
    Highlight,
    Contrast,
    Feedback,
    Loopy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoiseModifier {
    None,
    Lines,
    Rings,
    Clumps,
}

/// Valve's exact formulas for the non-default noise types, turbulence modes and modifiers are
/// unpublished; these preserve continuity, the [0, 1] unit range, and each mode's visual shape.
struct NoiseSpec {
    field: u8,
    scale: f64,
    rate: V3,
    off: f64,
    octaves: i32,
    from: f64,
    to: f64,
    kind: NoiseType,
    turb: NoiseTurb,
    modifier: NoiseModifier,
    turb_scale: f64,
    turb_mix: f64,
}

impl NoiseSpec {
    fn sample(&self, p: Option<&Particle>, s: &Scope) -> f64 {
        let base = |q: V3| match self.kind {
            NoiseType::Perlin => perlin(q),
            NoiseType::Simplex => simplex(q),
            NoiseType::Worley => 1.0 - 2.0 * worley(q, 0.875, 0.0).length().min(1.0),
        };
        let pos = p.map_or(V3::default(), |p| p.now.vector(self.field));
        let mut at = (pos + self.rate * s.node().age) * self.scale + ONE * self.off;
        let t_scale = if self.turb_scale > 0.0 { self.turb_scale } else { 1.0 };
        let t_mix = if self.turb_mix > 0.0 { saturate(self.turb_mix) } else { 0.5 };
        if self.turb == NoiseTurb::Loopy {
            at += curl(at * t_scale) * t_mix;
        }
        let (mut sum, mut whole, mut k) = (0.0, 0.0, 1.0);
        for _ in 0..self.octaves {
            let v = base(at);
            sum += v * k;
            whole += k;
            k *= 0.5;
            at = if self.turb == NoiseTurb::Feedback { at * 2.0 + ONE * (v * t_scale) } else { at * 2.0 };
        }
        let mut u = saturate(sum / whole * 0.5 + 0.5);
        u = match self.turb {
            NoiseTurb::Highlight => lerp(u, ease(u).powi(2), t_mix),
            NoiseTurb::Contrast => lerp(u, ease(ease(u)), t_mix),
            NoiseTurb::None | NoiseTurb::Feedback | NoiseTurb::Loopy => u,
        };
        u = match self.modifier {
            NoiseModifier::None => u,
            NoiseModifier::Lines => 1.0 - (2.0 * u - 1.0).abs(),
            NoiseModifier::Rings => 0.5 - 0.5 * (u * std::f64::consts::TAU * 2.0).cos(),
            NoiseModifier::Clumps => ease(saturate((2.0 * u - 1.0).abs())),
        };
        lerp(self.from, self.to, saturate(u))
    }
}

enum Source {
    Attribute(u8),
    Age,
    Life,
    SystemAge,
    Point(i32, usize),
    Born,
    Speed,
    /// where it is among the particles alive: the first is 0, the last 1
    Order {
        reverse: bool,
    },
    Part(u8, usize),
    PointSpeed(i32),
    PointChangeAge(i32),
    SnapshotCount(i32),
    Noise(Box<NoiseSpec>),
}

#[derive(Clone, Copy, PartialEq)]
enum Lean {
    None,
    Standard(f64),
    Gain(f64),
    Exponential(f64),
}

impl Lean {
    fn of(self, x: f64) -> f64 {
        // the parameter runs from -1 to 1, 0 leaving the value as it is
        let by = |p: f64| saturate((p + 1.0) * 0.5);
        match self {
            Lean::None => x,
            Lean::Exponential(p) => {
                let e = if p >= 0.0 { 1.0 - saturate(p) } else { 20.0 - saturate(p + 1.0) * 19.0 };
                if e <= 0.0 || x >= 1.0 {
                    1.0
                } else {
                    x.max(0.0).powf(e.min(20.0))
                }
            }
            Lean::Standard(p) | Lean::Gain(p) if by(p) <= 0.0 || by(p) >= 1.0 => by(p),
            Lean::Standard(p) => bias(x, by(p)),
            Lean::Gain(p) if x < 0.5 => bias(x + x, by(p)) * 0.5,
            Lean::Gain(p) => 1.0 - bias(2.0 - x - x, by(p)) * 0.5,
        }
    }
}

struct Draw {
    from: f64,
    to: f64,
    /// a new draw each time it is asked, not one for the particle's life
    varying: bool,
    lean: Lean,
    flips: bool,
    salt: i64,
}

enum Kind {
    Fixed(f64),
    Random(Draw),
    From(Source, Mapping),
}

pub struct Number(Kind);

impl Number {
    /// The number when it is the same for every particle.
    pub fn plain(&self) -> Option<f64> {
        match self.0 {
            Kind::Fixed(value) => Some(value),
            _ => None,
        }
    }
    pub fn fixed(value: f64) -> Number {
        Number(Kind::Fixed(value))
    }

    fn read(value: Option<&Value>, or: f64, reading: &Reading) -> Number {
        let Some(value) = value else { return Number::fixed(or) };
        let Some(map) = value.as_object() else { return Number::fixed(value.as_f64().unwrap_or(or)) };
        let d = Def { map, reading };
        let source = match d.text("m_nType") {
            "PF_TYPE_LITERAL" => return Number::fixed(d.num("m_flLiteralValue", 0.0)),
            // KV3 omits the default enum value (PF_TYPE_LITERAL) when only m_flLiteralValue is written
            "" => return Number::fixed(d.num("m_flLiteralValue", or)),
            kind @ ("PF_TYPE_RANDOM_UNIFORM" | "PF_TYPE_RANDOM_BIASED") => {
                let by = d.num("m_flBiasParameter", 0.0);
                let lean = match d.text("m_nBiasType") {
                    _ if kind == "PF_TYPE_RANDOM_UNIFORM" => Lean::None,
                    "PF_BIAS_TYPE_EXPONENTIAL" => Lean::Exponential(by),
                    "PF_BIAS_TYPE_GAIN" => Lean::Gain(by),
                    _ => Lean::Standard(by),
                };
                return Number(Kind::Random(Draw {
                    from: d.num("m_flRandomMin", 0.0),
                    to: d.num("m_flRandomMax", 1.0),
                    varying: d.text("m_nRandomMode") == "PF_RANDOM_MODE_VARYING",
                    lean,
                    flips: d.flag("m_bHasRandomSignFlip", false),
                    salt: reading.salt(1),
                }));
            }
            "PF_TYPE_PARTICLE_FLOAT" | "PF_TYPE_PARTICLE_INITIAL_FLOAT" => {
                Source::Attribute(d.field("m_nScalarAttribute", field::RADIUS))
            }
            "PF_TYPE_PARTICLE_AGE" => Source::Age,
            "PF_TYPE_PARTICLE_AGE_NORMALIZED" => Source::Life,
            "PF_TYPE_COLLECTION_AGE" => Source::SystemAge,
            "PF_TYPE_CONTROL_POINT_COMPONENT" => {
                Source::Point(d.int("m_nControlPoint", 0), d.int("m_nVectorComponent", 0).clamp(0, 2) as usize)
            }
            "PF_TYPE_PARTICLE_NUMBER" => Source::Born,
            "PF_TYPE_PARTICLE_SPEED" => Source::Speed,
            "PF_TYPE_PARTICLE_NUMBER_NORMALIZED" => Source::Order { reverse: d.flag("m_bReverseOrder", false) },
            "PF_TYPE_PARTICLE_VECTOR_COMPONENT" => Source::Part(
                d.field("m_nVectorAttribute", field::COLOR),
                d.int("m_nVectorComponent", 0).clamp(0, 2) as usize,
            ),
            "PF_TYPE_CONTROL_POINT_SPEED" => Source::PointSpeed(d.int("m_nControlPoint", 0)),
            "PF_TYPE_CONTROL_POINT_CHANGE_AGE" => Source::PointChangeAge(d.int("m_nControlPoint", 0)),
            "PF_TYPE_SNAPSHOT_COUNT" => Source::SnapshotCount(d.int("m_nControlPoint", 0)),
            "PF_TYPE_PARTICLE_NOISE" => {
                let kind = match d.text("m_nNoiseType") {
                    "" | "PF_NOISE_TYPE_PERLIN" => NoiseType::Perlin,
                    "PF_NOISE_TYPE_SIMPLEX" => NoiseType::Simplex,
                    "PF_NOISE_TYPE_WORLEY" => NoiseType::Worley,
                    other => {
                        reading.miss(other);
                        NoiseType::Perlin
                    }
                };
                let turb = match d.text("m_nNoiseTurbulence") {
                    "" | "PF_NOISE_TURB_NONE" => NoiseTurb::None,
                    "PF_NOISE_TURB_HIGHLIGHT" => NoiseTurb::Highlight,
                    "PF_NOISE_TURB_CONTRAST" => NoiseTurb::Contrast,
                    "PF_NOISE_TURB_FEEDBACK" => NoiseTurb::Feedback,
                    "PF_NOISE_TURB_LOOPY" => NoiseTurb::Loopy,
                    other => {
                        reading.miss(other);
                        NoiseTurb::None
                    }
                };
                let modifier = match d.text("m_nNoiseModifier") {
                    "" | "PF_NOISE_MODIFIER_NONE" => NoiseModifier::None,
                    "PF_NOISE_MODIFIER_LINES" => NoiseModifier::Lines,
                    "PF_NOISE_MODIFIER_RINGS" => NoiseModifier::Rings,
                    "PF_NOISE_MODIFIER_CLUMPS" => NoiseModifier::Clumps,
                    other => {
                        reading.miss(other);
                        NoiseModifier::None
                    }
                };
                Source::Noise(Box::new(NoiseSpec {
                    field: d.field("m_nNoiseInputVectorAttribute", field::POSITION),
                    scale: d.num("m_flNoiseScale", 0.1),
                    rate: d.vec("m_vecNoiseOffsetRate", V3::default()),
                    off: d.num("m_flNoiseOffset", 0.0),
                    octaves: d.int("m_nNoiseOctaves", 1).clamp(1, 8),
                    from: d.num("m_flNoiseOutputMin", 0.0),
                    to: d.num("m_flNoiseOutputMax", 1.0),
                    kind,
                    turb,
                    modifier,
                    turb_scale: d.num("m_flNoiseTurbulenceScale", 1.25),
                    turb_mix: d.num("m_flNoiseTurbulenceMix", 0.5),
                }))
            }
            other => {
                reading.miss(if other.is_empty() { "a number of no type" } else { other });
                return Number::fixed(d.num("m_flLiteralValue", or));
            }
        };
        Number(Kind::From(source, Mapping::read(d)))
    }

    /// For the whole system, with no particle to ask.
    pub fn system(&self, s: &Scope) -> f64 {
        self.of(None, s)
    }
    pub fn get(&self, p: &Particle, s: &Scope) -> f64 {
        self.of(Some(p), s)
    }
    fn of(&self, p: Option<&Particle>, s: &Scope) -> f64 {
        match &self.0 {
            Kind::Fixed(value) => *value,
            Kind::Random(d) => {
                // one drawn once stays what it is, for a particle and for the whole system: drawn anew
                // for each frame, the pictures of the rays over the hero flickered
                let draw = |salt| match d.varying {
                    false => hash(p.map_or(0, |p| p.born) + s.node().seed, salt),
                    true => s.random(),
                };
                let value = lerp(d.from, d.to, d.lean.of(draw(d.salt)));
                if d.flips && draw(d.salt + 37) < 0.5 {
                    -value
                } else {
                    value
                }
            }
            Kind::From(source, mapping) => mapping.of(match source {
                Source::SystemAge => s.node().since(),
                // a number, not a place: one never given is nothing, and the econ effects turn their gem's
                // colour on by such a point
                Source::Point(point, part) => s.worth(*point).at(*part),
                Source::Attribute(f) => p.map_or(0.0, |p| p.now.number(*f)),
                Source::Age => p.map_or(0.0, |p| p.age),
                Source::Life => p.map_or(0.0, Particle::part),
                Source::Born => p.map_or(0.0, |p| p.born as f64),
                Source::Order { reverse } => {
                    let last = s.node().alive.saturating_sub(1).max(1) as f64;
                    let at = p.map_or(0.0, |p| saturate(p.index as f64 / last));
                    if *reverse {
                        1.0 - at
                    } else {
                        at
                    }
                }
                Source::Part(f, part) => p.map_or(0.0, |p| p.now.vector(*f).at(*part)),
                Source::PointSpeed(point) => s.world.speeds.get(point).copied().unwrap_or(0.0),
                Source::PointChangeAge(point) => {
                    (s.world.age - s.world.changed_at.get(point).copied().unwrap_or(0.0)).max(0.0)
                }
                Source::SnapshotCount(point) => s.snapshot(*point).map_or(0.0, |snap| snap.points.len() as f64),
                Source::Noise(spec) => spec.sample(p, s),
                Source::Speed => p.map_or(0.0, |p| p.now.pos.far(p.now.prev) / s.node().before.max(1e-6)),
            }),
        }
    }
}

enum Way {
    Fixed(V3),
    Attribute { field: u8, scale: V3, first: bool },
    Point(i32, V3),
    Between(i32, i32, V3),
    InPoint(i32, V3),
    Along(i32, V3),
    Random { from: V3, to: V3, plus: Option<(u8, V3)>, salt: i64 },
    Parts(Box<[Number; 3]>),
    Line { by: Box<Number>, from: f64, to: f64, ends: (V3, V3), open: bool },
    Colours { by: Box<Number>, from: f64, to: f64, stops: Vec<(f64, V3)> },
    Camera,
}

pub struct Vector(Way);

impl Vector {
    pub fn fixed(value: V3) -> Vector {
        Vector(Way::Fixed(value))
    }

    fn read(value: Option<&Value>, or: V3, reading: &Reading) -> Vector {
        let Some(value) = value else { return Vector::fixed(or) };
        let Some(map) = value.as_object() else { return Vector::fixed(triple(Some(value), or)) };
        let d = Def { map, reading };
        let point = d.int("m_nControlPoint", 0);
        let scale = d.vec("m_vCPValueScale", ONE);
        let zero = V3::default();
        Vector(match d.text("m_nType") {
            "PVEC_TYPE_LITERAL" => Way::Fixed(d.vec("m_vLiteralValue", zero)),
            "PVEC_TYPE_LITERAL_COLOR" => Way::Fixed(d.color("m_LiteralColor")),
            kind @ ("PVEC_TYPE_PARTICLE_VECTOR" | "PVEC_TYPE_PARTICLE_INITIAL_VECTOR") => Way::Attribute {
                field: d.field("m_nVectorAttribute", field::COLOR),
                scale: d.vec("m_vVectorAttributeScale", ONE),
                first: kind == "PVEC_TYPE_PARTICLE_INITIAL_VECTOR",
            },
            "PVEC_TYPE_CP_VALUE" => Way::Point(point, scale),
            "PVEC_TYPE_CP_DELTA" => Way::Between(point, d.int("m_nDeltaControlPoint", 0), scale),
            "PVEC_TYPE_CP_RELATIVE_POSITION" => Way::InPoint(point, d.vec("m_vCPRelativePosition", zero)),
            "PVEC_TYPE_CP_RELATIVE_DIR" => Way::Along(point, d.vec("m_vCPRelativeDir", v3(1.0, 0.0, 0.0))),
            kind @ ("PVEC_TYPE_RANDOM_UNIFORM" | "PVEC_TYPE_RANDOM_UNIFORM_OFFSET") => Way::Random {
                from: d.vec("m_vRandomMin", zero),
                to: d.vec("m_vRandomMax", zero),
                // "offset" is from what the particle already has there
                plus: (kind == "PVEC_TYPE_RANDOM_UNIFORM_OFFSET").then(|| {
                    (d.field("m_nVectorAttribute", field::COLOR), d.vec("m_vVectorAttributeScale", ONE))
                }),
                salt: reading.salt(3),
            },
            "PVEC_TYPE_FLOAT_COMPONENTS" => Way::Parts(Box::new(
                ["m_FloatComponentX", "m_FloatComponentY", "m_FloatComponentZ"].map(|k| d.number(k, 0.0)),
            )),
            kind @ ("PVEC_TYPE_FLOAT_INTERP_CLAMPED" | "PVEC_TYPE_FLOAT_INTERP_OPEN") => Way::Line {
                by: Box::new(d.number("m_FloatInterp", 0.0)),
                from: d.num("m_flInterpInput0", 0.0),
                to: d.num("m_flInterpInput1", 1.0),
                ends: (d.vec("m_vInterpOutput0", zero), d.vec("m_vInterpOutput1", ONE)),
                open: kind == "PVEC_TYPE_FLOAT_INTERP_OPEN",
            },
            "PVEC_TYPE_FLOAT_INTERP_GRADIENT" => {
                let mut stops: Vec<(f64, V3)> = d
                    .inner("m_Gradient")
                    .and_then(|g| g.get("m_Stops"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|stop| {
                        let stop = Def { map: stop.as_object()?, reading };
                        Some((stop.num("m_flPosition", 0.0), stop.color("m_Color")))
                    })
                    .collect();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (from, to) = (d.num("m_flInterpInput0", 0.0), d.num("m_flInterpInput1", 1.0));
                Way::Colours { by: Box::new(d.number("m_FloatInterp", 0.0)), from, to, stops }
            }
            "PVEC_TYPE_CLOSEST_CAMERA_POSITION" => Way::Camera,
            other => {
                reading.miss(if other.is_empty() { "a vector of no type" } else { other });
                Way::Fixed(d.vec("m_vLiteralValue", or))
            }
        })
    }

    pub fn system(&self, s: &Scope) -> V3 {
        self.of(None, s)
    }
    pub fn get(&self, p: &Particle, s: &Scope) -> V3 {
        self.of(Some(p), s)
    }
    fn of(&self, p: Option<&Particle>, s: &Scope) -> V3 {
        match &self.0 {
            Way::Fixed(value) => *value,
            Way::Attribute { field, scale, first } => {
                p.map_or(V3::default(), |p| if *first { p.first } else { p.now }.vector(*field) * *scale)
            }
            Way::Point(point, scale) => s.worth(*point) * *scale,
            Way::Between(a, b, scale) => (s.point(*a).at - s.point(*b).at) * *scale,
            Way::InPoint(point, at) => s.point(*point).out(*at),
            Way::Along(point, way) => s.point(*point).turn.turn(*way),
            Way::Random { from, to, plus, salt } => {
                let draw = |k: i64| hash(p.map_or(0, |p| p.born) + s.node().seed, salt + k);
                let base = plus.zip(p).map_or(V3::default(), |((field, scale), p)| p.now.vector(field) * scale);
                from.mix(*to, v3(draw(0), draw(1), draw(2))) + base
            }
            Way::Parts(parts) => V3::of(|i| parts[i].of(p, s)),
            Way::Line { by, from, to, ends, open } => {
                let t = if from == to { 0.0 } else { (by.of(p, s) - from) / (to - from) };
                ends.0.lerp(ends.1, if *open { t } else { saturate(t) })
            }
            Way::Colours { by, from, to, stops } => {
                let t = if from == to { 0.0 } else { saturate((by.of(p, s) - from) / (to - from)) };
                let next = stops.iter().position(|stop| t <= stop.0).unwrap_or(stops.len());
                match (next.checked_sub(1).map(|i| stops[i]), stops.get(next)) {
                    (Some(a), Some(b)) => a.1.lerp(b.1, part(t, a.0, b.0)),
                    (Some(only), None) => only.1,
                    (None, Some(only)) => only.1,
                    (None, None) => ONE,
                }
            }
            Way::Camera => s.world.camera,
        }
    }
}

/// A quadratic curve between two control points (the files' CPathParameters).
pub struct Path {
    pub start: i32,
    pub end: i32,
    middle: i32,
    midpoint: f64,
    bulge: f64,
    bulge_by: i32,
    offsets: [V3; 3],
}

impl Path {
    pub fn read(d: Def) -> Path {
        let empty = Map::new();
        // the constraint to a path spells it out
        let p = d.inner("m_PathParams").or_else(|| d.inner("m_PathParameters")).unwrap_or(Def { map: &empty, reading: d.reading });
        Path {
            start: p.int("m_nStartControlPointNumber", 0),
            end: p.int("m_nEndControlPointNumber", 0),
            middle: p.int("m_nMidControlPointNumber", -1),
            midpoint: p.num("m_flMidPoint", 0.5),
            bulge: p.num("m_flBulge", 0.0),
            bulge_by: p.int("m_nBulgeControl", 0),
            offsets: ["m_vStartPointOffset", "m_vMidPointOffset", "m_vEndOffset"].map(|k| p.vec(k, V3::default())),
        }
    }

    /// Its three points between two control points of the system.
    pub fn between(&self, s: &Scope, start: i32, end: i32) -> [V3; 3] {
        let a = s.point(start).at + self.offsets[0];
        let b = s.point(end).at + self.offsets[2];
        if self.middle > -1 {
            return [a, s.point(self.middle).at * 2.0 - (a + b) * 0.5 + self.offsets[1], b];
        }
        let mut middle = a.lerp(b, self.midpoint);
        if self.bulge_by != 0 {
            let forward = s.point(if self.bulge_by == 2 { end } else { start }).forward();
            let (way, length) = (b - a, a.far(b));
            if length > 1e-6 {
                middle += forward * (length * self.bulge * (1.0 - (way.dot(forward) / length).abs()));
            }
        } else {
            middle += V3::of(|i| lerp(-self.bulge, self.bulge, hash(s.node().seed, 201 + i as i64)));
        }
        [a, middle + self.offsets[1], b]
    }
}

pub fn along([a, middle, b]: [V3; 3], t: f64) -> V3 {
    a.lerp(middle, t).lerp(middle.lerp(b, t), t)
}

/// How strong a function is now: its strength within the window it fades in and out of.
pub struct Strength {
    of: Number,
    /// start and end of fading in, start and end of fading out
    window: [f64; 4],
    ends: bool,
    period: f64,
}

impl Strength {
    pub fn read(d: Def) -> Strength {
        let [a, b, c, e] =
            ["m_flOpStartFadeInTime", "m_flOpEndFadeInTime", "m_flOpStartFadeOutTime", "m_flOpEndFadeOutTime"]
                .map(|k| d.num(k, 0.0));
        let b = b.max(a);
        let c = c.max(b);
        Strength {
            of: d.number("m_flOpStrength", 1.0),
            window: [a, b, c, e.max(c)],
            ends: e > 0.0,
            period: d.num("m_flOpFadeOscillatePeriod", 0.0),
        }
    }

    pub fn now(&self, s: &Scope) -> f64 {
        let whole = self.of.system(s);
        let [a, b, c, e] = self.window;
        if whole <= 0.0 || e <= 0.0 {
            return whole;
        }
        let age = s.node().age;
        let t = if self.period > 0.0 { (age / self.period).fract() } else { age };
        if a > t || (self.ends && e < t) {
            return 0.0;
        }
        let mut k = 1.0f64;
        if b > t && b > a {
            k = k.min((t - a) / (b - a));
        }
        if t > c && e > c {
            k = k.min((e - t) / (e - c));
        }
        whole * k
    }
}

/// A turn by angles in degrees as the files have them: pitch, yaw, roll.
pub fn degrees(angles: V3) -> Quat {
    let a = angles.map(f64::to_radians);
    Quat::angles(a.x, a.y, a.z)
}

pub fn placed(at: V3) -> Place {
    Place { at, turn: Quat::default() }
}
