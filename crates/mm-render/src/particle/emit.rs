//! Emitters: how many particles are born in a step, and how old each of them is at its end.

use super::math::{perlin, v3};
use super::state::Scope;
use super::value::{Def, Number};

/// Particles born over time, at a rate.
struct Flow {
    start: Number,
    lasts: Number,
    owed: f64,
    given: f64,
    done: bool,
}

impl Flow {
    fn read(d: Def, owed: f64) -> Flow {
        let (start, lasts) = (d.number("m_flStartTime", 0.0), d.number("m_flEmissionDuration", 0.0));
        Flow { start, lasts, owed, given: 0.0, done: false }
    }
    fn rewind(&mut self, owed: f64) {
        (self.owed, self.given, self.done) = (owed, 0.0, false);
    }
    fn step(&mut self, s: &Scope, rate: impl Fn(f64) -> f64, ages: &mut Vec<f64>) {
        if self.done {
            return;
        }
        let now = s.node().age - s.node().start;
        let (start, lasts) = (self.start.system(s), self.lasts.system(s));
        if start > now {
            return;
        }
        let (mut a, mut b) = (now - s.dt, now);
        if lasts != 0.0 {
            a = a.max(start);
            b = b.min(start + lasts);
        }
        if b > a {
            self.owed += rate(now).max(0.0) * (b - a);
            let to = (self.owed + 0.001).floor();
            let count = to - self.given;
            if count > 0.0 {
                self.given = to;
                let step = (b - a) / count;
                let most = s.node().max as f64;
                ages.extend((0..count.min(most) as usize).map(|i| now - (a + (i + 1) as f64 * step).min(b)));
            }
        }
        self.done = lasts != 0.0 && now > start + lasts;
    }
}

// an effect has a handful of these
#[allow(clippy::large_enum_variant)]
enum Kind {
    Keep { count: Number, start: Number, rate: Number, owed: f64 },
    Flow { rate: Number, flow: Flow },
    Noise { scale: Number, low: Number, high: Number, offset: f64, flow: Flow },
    Burst { count: Number, start: Number, snapshot: i32, done: bool },
}

pub struct Emitter(Kind);

impl Emitter {
    pub fn read(d: Def) -> Option<Emitter> {
        Some(Emitter(match d.class() {
            "C_OP_MaintainEmitter" => Kind::Keep {
                count: d.number("m_nParticlesToMaintain", 100.0),
                start: d.number("m_flStartTime", 0.0),
                rate: d.number("m_flEmissionRate", 0.0),
                owed: 0.0,
            },
            "C_OP_ContinuousEmitter" => Kind::Flow { rate: d.number("m_flEmitRate", 100.0), flow: Flow::read(d, 0.0) },
            "C_OP_NoiseEmitter" => Kind::Noise {
                scale: d.number("m_flNoiseScale", 0.1),
                low: d.number("m_flOutputMin", 0.0),
                high: d.number("m_flOutputMax", 100.0),
                offset: d.num("m_flOffset", 0.0),
                flow: Flow::read(d, 1.0),
            },
            "C_OP_InstantaneousEmitter" => Kind::Burst {
                count: d.number("m_nParticlesToEmit", 100.0),
                start: d.number("m_flStartTime", 0.0),
                snapshot: d.int("m_nSnapshotControlPoint", -1),
                done: false,
            },
            _ => return None,
        }))
    }

    /// Starts over.
    pub fn rewind(&mut self) {
        match &mut self.0 {
            Kind::Keep { owed, .. } => *owed = 0.0,
            Kind::Flow { flow, .. } => flow.rewind(0.0),
            Kind::Noise { flow, .. } => flow.rewind(1.0),
            Kind::Burst { done, .. } => *done = false,
        }
    }

    /// The ages of those born in this step; `alive` is how many there are.
    pub fn step(&mut self, s: &Scope, alive: usize) -> Vec<f64> {
        let mut ages = Vec::new();
        let max = s.node().max;
        match &mut self.0 {
            Kind::Keep { count, start, rate, owed } => {
                if s.node().age < start.system(s) {
                    return ages;
                }
                let mut missing = (count.system(s).max(0.0) as usize).min(max).saturating_sub(alive);
                let rate = rate.system(s);
                if missing > 0 && rate > 0.0 {
                    *owed += rate * s.dt;
                    let whole = owed.floor();
                    *owed -= whole;
                    missing = missing.min(whole as usize);
                }
                ages.resize(missing, 0.0);
            }
            Kind::Flow { rate, flow } => flow.step(s, |_| rate.system(s), &mut ages),
            Kind::Noise { scale, low, high, offset, flow } => {
                let rate = |now: f64| {
                    let t = (now + *offset) * scale.system(s);
                    let (low, high) = (low.system(s), high.system(s));
                    low + 0.5 * (high - low) * (1.0 + perlin(v3(t, t, t)))
                };
                flow.step(s, rate, &mut ages);
            }
            Kind::Burst { count, start, snapshot, done } => {
                let late = s.node().age - s.node().start - start.system(s);
                if *done || late < 0.0 {
                    return ages;
                }
                *done = true;
                let points = (*snapshot >= 0).then(|| s.snapshot(*snapshot)).flatten();
                let count = points.map_or_else(|| count.system(s).max(0.0) as usize, |p| p.points.len());
                ages.resize(count.min(max), late);
            }
        }
        ages
    }
}
