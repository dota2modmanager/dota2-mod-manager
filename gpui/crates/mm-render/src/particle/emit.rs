//! Emitters: how many particles are born in a step, and how old each of them is at its end.

use super::math::{perlin, v3};
use super::state::{Particle, Scope};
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
    Burst {
        count: Number,
        start: Number,
        snapshot: i32,
        parent_scale: Number,
        per_frame: usize,
        remaining: Option<usize>,
        done: bool,
    },
}

/// What of the parent's particles an emitter answers.
#[derive(Clone, Copy)]
enum Event {
    Born,
    Died,
}

pub struct Emitter {
    kind: Kind,
    event: Option<Event>,
    /// how many of the parent's it answers in an update, if not all
    most: usize,
    /// how many it bears for each
    each: f64,
    /// its rate is for each of the parent's that live, times this
    share: f64,
}

/// One to be born: how old it is, and the parent's particle it comes from.
pub struct Birth {
    pub age: f64,
    pub source: Option<Particle>,
}

impl Emitter {
    pub fn read(d: Def) -> Option<Emitter> {
        let kind = match d.class() {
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
                parent_scale: d.number("m_flParentParticleScale", 0.0),
                per_frame: usize::try_from(d.int("m_nMaxEmittedPerFrame", -1))
                    .ok()
                    .filter(|n| *n > 0)
                    .unwrap_or(usize::MAX),
                remaining: None,
                done: false,
            },
            _ => return None,
        };
        let each = d.num("m_flInitFromKilledParentParticles", 0.0);
        let answers = each > 0.0 || d.flag("m_bInitFromKilledParentParticles", false);
        Some(Emitter {
            kind,
            event: answers.then(|| match d.text("m_nEventType") {
                "PARTICLE_EVENT_TYPE_MASK_SPAWNED" => Event::Born,
                _ => Event::Died,
            }),
            most: usize::try_from(d.int("m_nLimitPerUpdate", 0)).ok().filter(|n| *n > 0).unwrap_or(usize::MAX),
            each: if each > 0.0 { each } else { 1.0 },
            share: d.num("m_flScalePerParentParticle", 0.0),
        })
    }

    /// Starts over.
    pub fn rewind(&mut self) {
        match &mut self.kind {
            Kind::Keep { owed, .. } => *owed = 0.0,
            Kind::Flow { flow, .. } => flow.rewind(0.0),
            Kind::Noise { flow, .. } => flow.rewind(1.0),
            Kind::Burst { remaining, done, .. } => {
                *remaining = None;
                *done = false;
            }
        }
    }

    /// It bears no more until it starts over. One that answers its parent's particles always may.
    pub fn done(&self) -> bool {
        self.event.is_none()
            && match &self.kind {
                Kind::Keep { .. } => false,
                Kind::Flow { flow, .. } | Kind::Noise { flow, .. } => flow.done,
                Kind::Burst { done, .. } => *done,
            }
    }

    /// Those born in this step; `alive` is how many there are.
    pub fn step(&mut self, s: &Scope, alive: usize) -> Vec<Birth> {
        match self.event {
            Some(event) => self.answer(s, event),
            None => self.ages(s, alive).into_iter().map(|age| Birth { age, source: None }).collect(),
        }
    }

    /// For everything that happened to the parent's particles as many as the emitter gives at once.
    fn answer(&self, s: &Scope, event: Event) -> Vec<Birth> {
        let news = &s.node().heard;
        let sources = match event {
            Event::Born => &news.born,
            Event::Died => &news.died,
        };
        let (count, start) = match &self.kind {
            Kind::Flow { rate, flow } => (rate.system(s), &flow.start),
            Kind::Burst { count, start, .. } => (count.system(s), start),
            Kind::Keep { count, start, .. } => (count.system(s), start),
            Kind::Noise { high, flow, .. } => (high.system(s), &flow.start),
        };
        if sources.is_empty() || s.node().since() < start.system(s) {
            return Vec::new();
        }
        let count = ((count * self.each).max(0.0) as usize).min(s.node().max);
        let sources = sources.iter().take(self.most);
        let births = sources.flat_map(|q| std::iter::repeat_n(q, count));
        births.take(s.node().max).map(|q| Birth { age: 0.0, source: Some(q.clone()) }).collect()
    }

    fn ages(&mut self, s: &Scope, alive: usize) -> Vec<f64> {
        let share = match s.node().parent {
            Some(parent) if self.share != 0.0 => self.share * s.world.nodes[parent].particles.len() as f64,
            _ => 1.0,
        };
        let mut ages = Vec::new();
        let max = s.node().max;
        match &mut self.kind {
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
            Kind::Flow { rate, flow } => flow.step(s, |_| rate.system(s) * share, &mut ages),
            Kind::Noise { scale, low, high, offset, flow } => {
                let rate = |now: f64| {
                    let t = (now + *offset) * scale.system(s);
                    let (low, high) = (low.system(s), high.system(s));
                    low + 0.5 * (high - low) * (1.0 + perlin(v3(t, t, t)))
                };
                flow.step(s, rate, &mut ages);
            }
            Kind::Burst { count, start, snapshot, parent_scale, per_frame, remaining, done } => {
                let late = s.node().age - s.node().start - start.system(s);
                if *done || late < 0.0 {
                    return ages;
                }
                let first = remaining.is_none();
                let left = remaining.get_or_insert_with(|| {
                    let points = (*snapshot >= 0).then(|| s.snapshot(*snapshot)).flatten();
                    let total = points.map_or_else(
                        || {
                            let mut n = count.system(s);
                            let scale = parent_scale.system(s);
                            if scale != 0.0 {
                                if let Some(parent) = s.node().parent {
                                    n *= scale * s.world.nodes[parent].particles.len() as f64;
                                }
                            }
                            if n.is_finite() { n.max(0.0) as usize } else { 0 }
                        },
                        |p| p.points.len(),
                    );
                    total.min(max)
                });
                let batch = (*left).min(*per_frame);
                *left -= batch;
                if *left == 0 {
                    *done = true;
                }
                ages.resize(batch, if first { late } else { 0.0 });
            }
        }
        ages
    }
}
