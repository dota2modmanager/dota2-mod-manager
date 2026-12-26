//! The game's particle systems (.vpcf): what its data says, worked out step by step. The particles
//! are drawn elsewhere; here is where each of them is, how large, and what colour.
//!
//! The rules are dota-loadout's (MIT, vendor/dota-loadout/src/fx.js), which has most of them from
//! Source 2 Viewer (MIT) and the rest from the game's own particles.dll.

mod born;
pub mod card;
mod emit;
mod init;
pub mod layer;
pub mod math;
mod op;
mod ride;
pub mod sheet;
pub mod state;
mod steer;
#[cfg(test)]
mod tail_tests;
pub mod value;

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::rc::Rc;

use emit::Emitter;
use init::{Init, Sheet};
use math::{v3, V3};
use op::Op;
use state::{field, Fields, News, Node, Particle, Point, Scope, Snapshot, VisKey, World};
use value::{Def, Reading, Strength};

pub use value::Unknown;

/// One pixel-visibility probe asked for by a system of an effect, at its control point's world place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibilityRequest {
    pub key: VisKey,
    pub at: [f32; 3],
    pub radius: f32,
    pub fade: f64,
}

/// The most particles a system of a file may have alive here.
const MOST: usize = 2000;

/// A function of a system, and when it works.
struct Part<T> {
    run: T,
    strength: Strength,
    /// only once the effect has stopped, or only before
    ended: Option<bool>,
}

impl<T> Part<T> {
    fn new(d: &Def, run: T) -> Part<T> {
        let ended = match d.text("m_nOpEndCapState") {
            "PARTICLE_ENDCAP_ENDCAP_ON" => Some(true),
            "PARTICLE_ENDCAP_ENDCAP_OFF" => Some(false),
            _ => None,
        };
        Part { run, strength: Strength::read(*d), ended }
    }
    /// How strong it is now, if it works at all.
    fn now(&self, s: &Scope) -> Option<f64> {
        let on = self.ended.is_none_or(|ended| ended == s.node().ended.is_some());
        on.then(|| self.strength.now(s)).filter(|k| *k > 0.0)
    }
}

enum Work {
    Run(Op),
    Move(ride::Movement),
}

struct Starter {
    run: Init,
    index: i32,
    writes: Vec<u8>,
    strength: Strength,
}

/// What works on a system's particles.
struct Machine {
    before: Vec<Part<Op>>,
    emitters: Vec<Part<Emitter>>,
    starters: Vec<Starter>,
    /// the first initializer that may write over another's work
    several_from: i32,
    forces: Vec<Part<Op>>,
    work: Vec<Part<Work>>,
    limits: Vec<Part<Op>>,
    /// its particles hang on one another
    chain: bool,
    /// how many times the limits are gone over while one still moves particles
    passes: i32,
    /// what a particle is before its initializers
    plain: Fields,
    max_step: f64,
    /// seconds it has run before it is first seen
    head_start: f64,
    /// seconds until it begins
    delay: f64,
    born: i64,
    /// how many it has from the start, before any emitter; none once they are there
    first: usize,
    tree: Map<String, Value>,
}

/// An effect: a system of a file with its children, running.
pub struct Effect {
    pub world: World,
    machines: Vec<Machine>,
    /// its control points a frame ago
    last: HashMap<i32, V3>,
    /// the classes and value types it has that nothing here reads
    pub unknown: Unknown,
}

fn list<'a>(tree: &'a Map<String, Value>, key: &str) -> impl Iterator<Item = &'a Map<String, Value>> {
    tree.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

fn snapshot(points: &Value) -> Snapshot {
    let triple = |v: Option<&Value>| {
        let a = v?.as_array()?;
        Some(V3::of(|i| a.get(i).and_then(Value::as_f64).unwrap_or(0.0)))
    };
    let point = |p: &Value| Point {
        at: triple(p.get("position")).unwrap_or_default(),
        color: triple(p.get("color")),
        radius: p.get("radius").and_then(Value::as_f64),
        normal: triple(p.get("normal")),
        alpha: p.get("alpha").and_then(Value::as_f64),
        weights: p
            .get("weights")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|w| Some((w.get(0)?.as_str()?.to_lowercase(), w.get(1)?.as_f64()?)))
            .collect(),
    };
    Snapshot { points: points.as_array().into_iter().flatten().map(point).collect(), ..Snapshot::default() }
}

impl Machine {
    fn read(tree: &Map<String, Value>, sheet: &Sheet, reading: &Reading) -> Machine {
        let d = Def { map: tree, reading };
        let parts =
            |key: &str| list(tree, key).map(|map| Def { map, reading }).filter(|d| !d.off()).collect::<Vec<_>>();
        let lock = parts("m_Operators")
            .iter()
            .find(|d| d.class() == "C_OP_PositionLock" && d.flag("m_bLockRot", false))
            .map(|d| d.point("m_TransformInput", "m_nControlPointNumber"));
        let missed = |d: &Def| reading.miss(d.class());
        let op = |d: &Def| {
            let found = op::read(*d).or_else(|| ride::read(*d)).or_else(|| steer::read(*d, lock));
            found.or_else(|| ride::force(*d)).or_else(|| {
                missed(d);
                None
            })
        };
        let ops = |key: &str| parts(key).iter().filter_map(|d| Some(Part::new(d, op(d)?))).collect::<Vec<_>>();
        let limits = ops("m_Constraints");
        let moves = |d: &&Def| d.class() == "C_OP_BasicMovement";
        let passes = parts("m_Operators").iter().filter(moves).map(|d| d.int("m_nMaxConstraintPasses", 3)).max();
        let starters = list(tree, "m_Initializers").enumerate().filter_map(|(i, map)| {
            let d = Def { map, reading };
            if d.off() || d.text("m_nOpEndCapState") == "PARTICLE_ENDCAP_ENDCAP_ON" {
                return None;
            }
            let Some(run) = init::read(d, sheet) else {
                missed(&d);
                return None;
            };
            Some(Starter { run, index: i as i32, writes: init::writes(d), strength: Strength::read(d) })
        });
        let alpha = d.get("m_ConstantColor").and_then(|c| c.get(3)).and_then(Value::as_f64).unwrap_or(255.0) / 255.0;
        Machine {
            before: ops("m_PreEmissionOperators"),
            emitters: parts("m_Emitters")
                .iter()
                .filter_map(|d| {
                    let emitter = Emitter::read(*d);
                    if emitter.is_none() {
                        missed(d);
                    }
                    Some(Part::new(d, emitter?))
                })
                .collect(),
            starters: starters.collect(),
            several_from: d.int("m_nFirstMultipleOverride_BackwardCompat", -1),
            forces: ops("m_ForceGenerators"),
            work: parts("m_Operators")
                .iter()
                .filter_map(|d| {
                    let work = match ride::Movement::read(*d) {
                        Some(moves) => Work::Move(moves),
                        None => Work::Run(op(d)?),
                    };
                    Some(Part::new(d, work))
                })
                .collect(),
            chain: parts("m_Constraints").iter().any(|d| d.class() == "C_OP_RopeSpringConstraint"),
            passes: if limits.is_empty() { 0 } else { passes.unwrap_or(1).max(1) },
            limits,
            plain: Fields {
                color: d.color("m_ConstantColor"),
                alpha,
                radius: d.num("m_flConstantRadius", 5.0),
                life: d.num("m_flConstantLifespan", 1.0),
                roll: d.num("m_flConstantRotation", 0.0).to_radians(),
                roll_speed: d.num("m_flConstantRotationSpeed", 0.0).to_radians(),
                sequence: d.num("m_nConstantSequenceNumber", 0.0),
                sequence2: d.num("m_nConstantSequenceNumber1", 0.0),
                normal: d.vec("m_ConstantNormal", v3(0.0, 0.0, 1.0)),
                ..Default::default()
            },
            max_step: d.num("m_flMaximumTimeStep", 0.1).max(0.001),
            head_start: d.num("m_flPreSimulationTime", 0.0),
            delay: 0.0,
            born: 0,
            first: usize::try_from(d.int("m_nInitialParticles", 0)).unwrap_or(0),
            tree: tree.clone(),
        }
    }

    /// One more particle, `age` old, if its initializers let it live.
    fn bear(&mut self, age: f64, index: usize, s: &mut Scope) -> Option<Particle> {
        let born = self.born;
        self.born += 1;
        let mut now = self.plain;
        now.pos = s.point(0).at;
        now.created = s.node().age - age;
        now.number = born as f64;
        let mut p = Particle::new(now, born, age);
        p.index = index;
        // below behaviour version 6 the first to write an attribute wins
        // the movement operator scales the last step by this step's time over the last one's
        let before = s.node().before;
        let before = if before > 0.0 { before } else { s.dt };
        let mut written = 1u64 << field::CREATED;
        let first_wins = s.node().version < 6;
        for starter in &mut self.starters {
            let single = first_wins && (self.several_from < 0 || starter.index < self.several_from);
            let writes = starter.writes.iter().fold(0, |bits, f| bits | 1u64 << f);
            if single && writes != 0 && written & writes == writes {
                continue;
            }
            s.strength = starter.strength.now(s);
            if s.strength <= 0.0 {
                continue;
            }
            p.first = p.now;
            let speed = p.velocity;
            (starter.run)(&mut p, s);
            // one that says where the particle was, and not how fast it goes, replaces its speed
            if p.velocity == speed && p.now.pos == p.first.pos && p.now.prev != p.first.prev && before > 0.0 {
                p.velocity = (p.now.pos - p.now.prev) * (1.0 / before);
            }
            if p.dead {
                return None;
            }
            written |= writes;
        }
        p.now.prev = p.now.pos - p.velocity * before;
        p.first = p.now;
        Some(p)
    }

    fn step(&mut self, ps: &mut Vec<Particle>, s: &mut Scope) {
        let age = s.node().age;
        for (i, p) in ps.iter_mut().enumerate() {
            (p.index, p.age) = (i, age - p.now.created);
        }
        s.world.nodes[s.me].alive = ps.len();
        let first_new = self.born;
        let run = |part: &mut Part<Op>, ps: &mut Vec<Particle>, s: &mut Scope| {
            let Some(k) = part.now(s) else { return false };
            s.strength = k;
            (part.run)(ps, s)
        };
        for part in &mut self.before {
            run(part, ps, s);
        }
        if std::mem::take(&mut s.world.nodes[s.me].rewind) {
            self.emitters.iter_mut().for_each(|e| e.run.rewind());
            // a new chain would hang on the end of the old one
            if self.chain {
                ps.clear();
            }
        }
        let first = std::mem::take(&mut self.first).min(s.node().max.saturating_sub(ps.len()));
        if first > 0 {
            s.world.nodes[s.me].alive = ps.len() + first;
            for _ in 0..first {
                ps.extend(self.bear(age, ps.len(), s));
            }
            s.world.nodes[s.me].alive = ps.len();
        }
        for i in 0..self.emitters.len() {
            let emitter = &mut self.emitters[i];
            if s.node().stopped || emitter.now(s).is_none() {
                continue;
            }
            let mut births = emitter.run.step(s, ps.len());
            births.truncate(s.node().max.saturating_sub(ps.len()));
            s.world.nodes[s.me].alive = ps.len() + births.len();
            for birth in births {
                s.world.nodes[s.me].source = birth.source;
                ps.extend(self.bear(birth.age, ps.len(), s));
            }
            s.world.nodes[s.me].alive = ps.len();
        }
        s.world.nodes[s.me].spent = self.emitters.iter().all(|e| e.run.done());
        for part in &mut self.work {
            let Some(k) = part.now(s) else { continue };
            match &mut part.run {
                Work::Run(op) => {
                    s.strength = k;
                    op(ps, s);
                }
                Work::Move(moves) => {
                    for force in &mut self.forces {
                        run(force, ps, s);
                    }
                    moves.run(ps, s);
                }
            }
        }
        // each limit once more whenever another one has moved particles
        let mut settled = vec![false; self.limits.len()];
        for _ in 0..self.passes {
            let mut moved = false;
            for i in 0..self.limits.len() {
                if !std::mem::replace(&mut settled[i], true) && run(&mut self.limits[i], ps, s) {
                    moved = true;
                    settled.fill(false);
                    settled[i] = true;
                }
            }
            if !moved {
                break;
            }
        }
        if !s.node().children.is_empty() {
            let news = &mut s.world.nodes[s.me].news;
            news.born.extend(ps.iter().filter(|p| p.born >= first_new).cloned());
            news.died.extend(ps.iter().filter(|p| p.dead).cloned());
        }
        s.world.nodes[s.me].heard = News::default();
        ps.retain(|p| !p.dead);
    }
}

impl Effect {
    /// An effect from what mm-core makes of its file (particle_spec::particle_def). `frames` gives
    /// how many frames each sequence of a texture has.
    pub fn read(def: &Value, frames: &dyn Fn(&str) -> Vec<f64>, seed: u64) -> Effect {
        let reading = Reading::default();
        let mut effect =
            Effect { world: World::new(seed), machines: Vec::new(), last: HashMap::new(), unknown: Unknown::new() };
        effect.add(def, None, frames, &reading);
        effect.unknown = reading.unknown.take();
        effect
    }

    fn add(&mut self, def: &Value, parent: Option<usize>, frames: &dyn Fn(&str) -> Vec<f64>, reading: &Reading) {
        let Some(tree) = def.get("tree").and_then(Value::as_object) else { return };
        let d = Def { map: tree, reading };
        let sheet =
            match list(tree, "m_Initializers").any(|i| i.get("_class") == Some(&"C_INIT_SequenceLifeTime".into())) {
                true => texture(tree).map_or_else(Vec::new, frames),
                false => Vec::new(),
            };
        let mut machine = Machine::read(tree, &Rc::new(sheet), reading);
        machine.delay = def.get("delay").and_then(Value::as_f64).unwrap_or(0.0);
        let max = d.num("m_nMaxParticles", 1000.0);
        let group = def.get("childGroup").and_then(Value::as_f64).filter(|g| *g != 0.0);
        let me = self.world.nodes.len();
        let seed = (self.world.random() * 1e6) as i64;
        self.world.nodes.push(Node {
            parent,
            group: group.unwrap_or_else(|| d.num("m_nGroupID", 0.0)) as i32,
            version: d.int("m_nBehaviorVersion", 0),
            max: if max > 0.0 { (max as usize).min(MOST) } else { 1000 },
            snapshots: def
                .get("snapshots")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(point, points)| Some((point.parse().ok()?, Rc::new(snapshot(points)))))
                .collect(),
            seed,
            ..Default::default()
        });
        self.machines.push(machine);
        if let Some(parent) = parent {
            self.world.nodes[parent].children.push(me);
        }
        for child in def.get("children").and_then(Value::as_array).into_iter().flatten() {
            if child.get("endcap") != Some(&Value::Bool(true)) {
                self.add(child, Some(me), frames, reading);
            }
        }
        // a group its parent plays one after another is silent until its turn
        let played = list(tree, "m_PreEmissionOperators").chain(list(tree, "m_Operators"));
        for map in played {
            let d = Def { map, reading };
            if d.class() != "C_OP_RepeatedTriggerChildGroup" || d.off() {
                continue;
            }
            let group = d.int("m_nChildGroupID", 1);
            for child in self.world.nodes[me].children.clone() {
                let node = &mut self.world.nodes[child];
                node.waits |= node.group == group;
            }
        }
    }

    /// The whole stage turned by `angle` about the vertical through the origin, as the hero is turned in
    /// the window: what was born in the world turns with it, or it would stay behind where the hero was.
    pub fn turn_stage(&mut self, angle: f64) {
        let q = math::Quat::about(v3(0.0, 0.0, 1.0), angle);
        for node in &mut self.world.nodes {
            let heard = node.heard.born.iter_mut().chain(&mut node.heard.died);
            for p in node.particles.iter_mut().chain(heard) {
                let (now, first) = (&mut p.now, &mut p.first);
                for f in [now, first] {
                    f.pos = q.turn(f.pos);
                    f.prev = q.turn(f.prev);
                    f.normal = q.turn(f.normal);
                }
                p.velocity = q.turn(p.velocity);
                p.force = q.turn(p.force);
            }
        }
        self.world.facing = q.then(self.world.facing).unit();
        // a turn of the stage is no speed of a control point
        self.last.values_mut().for_each(|at| *at = q.turn(*at));
    }

    /// Goes on by a time, its control points and the model as they are now.
    pub fn update(&mut self, seconds: f64) {
        if seconds <= 0.0 {
            return;
        }
        self.world.age += seconds;
        let now: HashMap<i32, V3> = self.world.points.iter().map(|(i, c)| (*i, c.at)).collect();
        let mut speeds = HashMap::with_capacity(now.len());
        let mut velocities = HashMap::with_capacity(now.len());
        for (i, at) in &now {
            let vel = self.last.get(i).map_or(V3::default(), |last| (*at - *last) * (1.0 / seconds));
            if self.last.get(i).is_some_and(|last| at.far(*last) > 1e-6) {
                self.world.changed_at.insert(*i, self.world.age);
            }
            speeds.insert(*i, vel.length());
            velocities.insert(*i, vel);
        }
        self.world.speeds = speeds;
        self.world.velocities = velocities;
        self.last = now;
        if !self.machines.is_empty() {
            self.update_one(0, seconds);
        }
    }

    fn update_one(&mut self, i: usize, seconds: f64) {
        if self.world.nodes[i].waits {
            return;
        }
        let machine = &mut self.machines[i];
        if machine.delay > 0.0 {
            machine.delay -= seconds;
            if machine.delay > 0.0 {
                return;
            }
        }
        let max = machine.max_step;
        let mut early = std::mem::take(&mut machine.head_start);
        while early > 1e-6 {
            early -= max;
            self.step(i, max);
        }
        let mut left = seconds.min(max * 10.0);
        while left > 1e-6 {
            let dt = left.min(max);
            left -= dt;
            self.step(i, dt);
        }
        let news = std::mem::take(&mut self.world.nodes[i].news);
        for child in self.world.nodes[i].children.clone() {
            self.world.nodes[child].heard = news.clone();
            self.update_one(child, seconds);
        }
    }

    fn step(&mut self, i: usize, dt: f64) {
        let node = &mut self.world.nodes[i];
        node.age += dt;
        let mut ps = std::mem::take(&mut node.particles);
        // a particle nothing moves keeps the way it was born with, which is of that step's length: read
        // by another step's it would be another speed, and the rays over the hero, drawn as long as
        // they are fast, flickered with every frame that came early or late
        let steady = (node.before > 0.0 && node.before != dt).then(|| dt / node.before);
        let ways: Vec<(u64, V3)> = steady.iter().flat_map(|_| &ps).map(|p| (p.born as u64, p.now.pos - p.now.prev)).collect();
        let mut scope = Scope { world: &mut self.world, me: i, dt, strength: 1.0 };
        self.machines[i].step(&mut ps, &mut scope);
        if let Some(by) = steady {
            let mut ways = ways.iter().peekable();
            for p in &mut ps {
                // those that died are gone from among them, the order stays
                while ways.next_if(|w| w.0 < p.born as u64).is_some() {}
                let Some((_, was)) = ways.next_if(|w| w.0 == p.born as u64) else { continue };
                let way = p.now.pos - p.now.prev;
                if (way - *was).length() <= was.length() * 1e-9 {
                    p.now.prev = p.now.pos - way * by;
                }
            }
        }
        let node = &mut self.world.nodes[i];
        node.particles = ps;
        node.before = dt;
        if node.restart_at.is_some_and(|at| node.age > at) {
            self.restart(i);
        }
    }

    fn restart(&mut self, i: usize) {
        let node = &mut self.world.nodes[i];
        node.restart_at = None;
        if !node.stopped {
            node.start = node.age;
            node.rewind = true;
            for child in node.children.clone() {
                self.restart(child);
            }
        }
    }

    /// No more particles are born; those alive live out their lives.
    pub fn stop(&mut self) {
        if !self.world.nodes.is_empty() {
            self.world.stop(0, true);
        }
    }

    /// Its systems: what each one's file says, and its particles now.
    pub fn systems(&self) -> impl Iterator<Item = (&Map<String, Value>, &Node)> {
        self.machines.iter().map(|m| &m.tree).zip(&self.world.nodes)
    }

    /// What a system's file says.
    pub fn tree(&self, system: usize) -> &Map<String, Value> {
        &self.machines[system].tree
    }

    /// Asks something of a system's particles, with what their numbers need to be worked out.
    pub fn ask<R>(&mut self, system: usize, what: impl FnOnce(&[Particle], &Scope) -> R) -> R {
        let node = &mut self.world.nodes[system];
        let (dt, ps) = (node.before, std::mem::take(&mut node.particles));
        let out = what(&ps, &Scope { world: &mut self.world, me: system, dt, strength: 1.0 });
        self.world.nodes[system].particles = ps;
        out
    }

    pub fn count(&self) -> usize {
        self.world.nodes.iter().map(|n| n.particles.len()).sum()
    }

    /// Distinct `(system, control point, proxy radius)` pixel-visibility probes asked for by `cards`,
    /// each at its control point's world position now.
    pub fn visibility_requests<'a>(
        &mut self,
        cards: impl IntoIterator<Item = (usize, &'a card::Card)>,
    ) -> Vec<VisibilityRequest> {
        let mut out: Vec<VisibilityRequest> = Vec::new();
        for (system, card) in cards {
            let Some((cp, radius, fade)) = card.visibility_ask() else { continue };
            let key = VisKey::new(system, cp, radius);
            if out.iter().any(|r| r.key == key) {
                continue;
            }
            let at = self.ask(system, |_, s| card.visibility_place(s.point(cp).at, s.world.camera));
            out.push(VisibilityRequest { key, at: [at.x as f32, at.y as f32, at.z as f32], radius, fade });
        }
        out
    }

    /// Feeds measured visible shares back into this effect's smoothed visibility state.
    pub fn apply_visibility(&mut self, requests: &[VisibilityRequest], shares: &[f64], dt: f64) {
        for (req, &share) in requests.iter().zip(shares) {
            let next = card::smooth_share(self.world.visibility.get(&req.key).copied(), share, dt, req.fade);
            self.world.visibility.insert(req.key, next);
        }
    }

    /// Whether any requested probe has not yet received an answer.
    pub fn has_unanswered_visibility(&self, requests: &[VisibilityRequest]) -> bool {
        requests.iter().any(|r| !self.world.visibility.contains_key(&r.key))
    }

    /// Drops stored shares so the next measured frame jumps straight to its answers.
    pub fn clear_visibility(&mut self) {
        self.world.visibility.clear();
    }
}

/// The texture a system's first renderer draws with.
fn texture(tree: &Map<String, Value>) -> Option<&str> {
    let first = list(tree, "m_Renderers").next()?;
    let layer = list(first, "m_vecTexturesInput").next().unwrap_or(first);
    layer.get("m_hTexture").and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particle::math::Place;
    use serde_json::json;

    fn effect(def: Value) -> Effect {
        Effect::read(&def, &|_| vec![1.0], 7)
    }

    fn one_shot(more: Value) -> Value {
        let mut tree = json!({
            "m_flConstantLifespan": 100.0,
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 1 }],
        });
        tree.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "tree": tree })
    }

    fn alive(effect: &Effect) -> Vec<usize> {
        effect.systems().map(|(_, node)| node.particles.len()).collect()
    }

    #[test]
    fn a_child_plays_again_only_when_it_is_over() {
        let trigger = json!({ "_class": "C_OP_RepeatedTriggerChildGroup", "m_flClusterRefireTime": 0.1 });
        let flow = |lasts: f64| json!({ "_class": "C_OP_ContinuousEmitter", "m_flEmitRate": 10, "m_flEmissionDuration": lasts });
        // one ends with its emitter and its last particle, one goes on for good
        for (lasts, again) in [(0.3, true), (0.0, false)] {
            let mut parent = one_shot(json!({ "m_PreEmissionOperators": [trigger] }));
            parent["children"] = json!([one_shot(json!({
                "m_nGroupID": 1, "m_flConstantLifespan": 0.2, "m_Emitters": [flow(lasts)], "m_Operators": [{ "_class": "C_OP_Decay" }],
            }))]);
            let mut effect = effect(parent);
            effect.update(0.1);
            let first = effect.world.nodes[1].start;
            (0..4).for_each(|_| effect.update(0.1));
            assert_eq!(effect.world.nodes[1].start, first);
            (0..8).for_each(|_| effect.update(0.1));
            assert_eq!(effect.world.nodes[1].start > first, again);
        }
    }

    #[test]
    fn a_group_is_played_one_child_at_a_time() {
        // group 1 is the one it plays unless it names another
        let trigger = json!({ "_class": "C_OP_RepeatedTriggerChildGroup", "m_flClusterRefireTime": 1.0 });
        let mut parent = one_shot(json!({ "m_PreEmissionOperators": [trigger] }));
        let of_one = || one_shot(json!({ "m_nGroupID": 1 }));
        parent["children"] = json!([of_one(), of_one(), one_shot(json!({}))]);
        let mut effect = effect(parent);
        effect.update(0.1);
        assert_eq!(alive(&effect), [1, 1, 0, 1]);
        for _ in 0..12 {
            effect.update(0.1);
        }
        assert_eq!(alive(&effect), [1, 1, 1, 1]);
    }

    #[test]
    fn a_child_takes_its_parents_size_unless_it_names_another_thing() {
        let radius = json!({ "_class": "C_INIT_InitFloat", "m_nOutputField": 3, "m_InputValue": 2.0 });
        let mut parent = one_shot(json!({ "m_Initializers": [radius] }));
        let takes = json!({ "_class": "C_OP_InheritFromParentParticles", "m_flScale": 20.0 });
        parent["children"] = json!([one_shot(json!({ "m_Operators": [takes] }))]);
        let mut effect = effect(parent);
        for _ in 0..3 {
            effect.update(0.1);
        }
        let p = &effect.systems().nth(1).unwrap().1.particles[0];
        assert_eq!((p.now.radius, p.now.color), (40.0, p.first.color));
    }

    #[test]
    fn what_a_system_draws_once_stays_and_what_varies_does_not() {
        let point = |mode: &str| {
            let x = json!({ "m_nType": "PF_TYPE_RANDOM_UNIFORM", "m_nRandomMode": mode, "m_flRandomMin": 0.0, "m_flRandomMax": 100.0 });
            let at = json!({ "m_nType": "PVEC_TYPE_FLOAT_COMPONENTS", "m_FloatComponentX": x });
            let sets = json!({ "_class": "C_OP_SetSingleControlPointPosition", "m_nCP1": 5, "m_vecCP1Pos": at, "m_bUseWorldLocation": true });
            let mut effect = effect(one_shot(json!({ "m_PreEmissionOperators": [sets] })));
            let mut seen = || {
                effect.update(0.1);
                effect.world.nodes[0].own[&5].at.x
            };
            (seen(), seen())
        };
        let ((a, b), (c, d)) = (point("PF_RANDOM_MODE_CONSTANT"), point("PF_RANDOM_MODE_VARYING"));
        assert!(a == b && a != 0.0 && c != d, "{a} {b} {c} {d}");
    }

    #[test]
    fn a_system_has_its_first_particles_without_an_emitter() {
        let mut effect = effect(one_shot(json!({ "m_Emitters": [], "m_nInitialParticles": 3, "m_nMaxParticles": 2 })));
        (0..3).for_each(|_| effect.update(0.1));
        assert_eq!(alive(&effect), [2]);
    }

    #[test]
    fn a_coin_that_lands_leaves_coins_of_its_size_there() {
        let limit = json!({ "_class": "C_OP_WorldTraceConstraint", "m_bKillonContact": true });
        let falls = json!({ "_class": "C_OP_BasicMovement", "m_Gravity": [0, 0, -1000] });
        let mut parent = one_shot(json!({ "m_flConstantRadius": 0.5, "m_Operators": [falls], "m_Constraints": [limit] }));
        let copy = |f: u8| json!({ "_class": "C_INIT_InitFromParentKilled", "m_nAttributeToCopy": f });
        let emitter = json!({ "_class": "C_OP_ContinuousEmitter", "m_flEmitRate": 3, "m_bInitFromKilledParentParticles": true });
        parent["children"] = json!([one_shot(json!({
            "m_Emitters": [emitter], "m_Initializers": [copy(field::POSITION), copy(field::RADIUS)],
        }))]);
        let mut effect = effect(parent);
        effect.world.points.insert(0, Place { at: math::v3(7.0, 0.0, 20.0), ..Place::default() });
        effect.update(0.02);
        assert_eq!(alive(&effect), [1, 0]);
        (0..30).for_each(|_| effect.update(0.02));
        assert_eq!(alive(&effect), [0, 3]);
        let landed = effect.world.nodes[1].particles[0].now;
        assert_eq!((landed.pos.x, landed.radius), (7.0, 0.5));
    }

    #[test]
    fn a_rate_for_each_of_the_parents_grows_with_them() {
        let born = |parents: i32| {
            let mut parent = one_shot(json!({}));
            parent["tree"]["m_Emitters"][0]["m_nParticlesToEmit"] = json!(parents);
            let emitter =
                json!({ "_class": "C_OP_ContinuousEmitter", "m_flEmitRate": 10, "m_flScalePerParentParticle": 1.0 });
            parent["children"] = json!([one_shot(json!({ "m_Emitters": [emitter] }))]);
            let mut effect = effect(parent);
            effect.update(0.1);
            alive(&effect)[1]
        };
        assert_eq!([0, 1, 4].map(born), [0, 1, 4]);
    }

    #[test]
    fn a_pull_weakens_by_whole_quarters_of_a_power() {
        let pull = json!({ "_class": "C_OP_AttractToControlPoint", "m_fForceAmount": 1720, "m_fFalloffPower": 0.175 });
        let falls = json!({ "_class": "C_OP_BasicMovement", "m_Gravity": [0, 0, -1200] });
        let mut effect = effect(one_shot(json!({ "m_ForceGenerators": [pull], "m_Operators": [falls] })));
        effect.world.points.insert(0, Place::default());
        effect.update(0.02);
        // hung high above, the point pulls what is left under it up against the fall
        effect.world.points.insert(0, Place { at: math::v3(0.0, 0.0, 200.0), ..Place::default() });
        (0..10).for_each(|_| effect.update(0.02));
        let up = effect.world.nodes[0].particles[0].now.pos.z;
        assert!(up > 1.0, "{up}");
    }

    #[test]
    fn a_child_that_stops_leaves_its_parent_going() {
        let stop = json!({ "_class": "C_OP_StopAfterCPDuration", "m_flDuration": 0.1 });
        let mut parent = one_shot(json!({}));
        parent["children"] = json!([one_shot(json!({ "m_PreEmissionOperators": [stop] }))]);
        let mut effect = effect(parent);
        (0..5).for_each(|_| effect.update(0.1));
        let stopped: Vec<_> = effect.systems().map(|(_, node)| node.stopped).collect();
        assert_eq!(stopped, [false, true]);
    }

    #[test]
    fn a_ball_of_points_is_as_dense_as_the_file_says_either_way() {
        let heights = |dense: Value| {
            let mut ball = json!({ "_class": "C_INIT_CreateSpiralSphere", "m_flInitialRadius": 8.0 });
            ball.as_object_mut().unwrap().extend(dense.as_object().unwrap().clone());
            let mut effect = effect(one_shot(json!({ "m_nMaxParticles": 4, "m_Initializers": [ball],
                "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }] })));
            effect.update(0.1);
            let z: Vec<_> = effect.world.nodes[0].particles.iter().map(|p| p.now.pos.z).collect();
            z
        };
        let all = [6.0, 2.0, -2.0, -6.0];
        assert_eq!(heights(json!({ "m_nDensity": 4 })), all);
        assert_eq!(heights(json!({ "m_flDensity": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 4.0 } })), all);
        assert_eq!(heights(json!({ "m_bUseParticleCount": true })), all);
    }

    #[test]
    fn a_gems_colour_comes_in_as_strongly_as_its_point_says() {
        let colour = |on: f64| {
            let remap = json!({ "_class": "C_INIT_RemapTransformToVector", "m_nFieldOutput": 6,
                "m_vInputMax": [255.0, 255.0, 255.0], "m_vOutputMax": [1.0, 1.0, 1.0], "m_TransformInput": { "m_nControlPoint": 15 },
                "m_flOpStrength": { "m_nType": "PF_TYPE_CONTROL_POINT_COMPONENT", "m_nControlPoint": 16 } });
            let mut effect = effect(one_shot(json!({ "m_ConstantColor": [255, 0, 0, 255], "m_Initializers": [remap] })));
            for (i, at) in [(15, V3 { x: 0.0, y: 255.0, z: 0.0 }), (16, V3 { x: on, y: 0.0, z: 0.0 })] {
                effect.world.points.insert(i, Place { at, ..Default::default() });
            }
            effect.update(0.1);
            let c = effect.systems().next().unwrap().1.particles[0].now.color;
            [c.x, c.y, c.z]
        };
        assert_eq!((colour(1.0), colour(0.0)), ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
        assert_eq!(colour(0.5), [0.5, 0.5, 0.0]);
    }

    #[test]
    fn a_number_read_from_a_point_never_given_is_nothing() {
        // the place of the effect is far from the middle of the world, and no number of anyone's
        let scale = json!({ "_class": "C_INIT_InitFloat", "m_nOutputField": 3, "m_nSetMethod": "PARTICLE_SET_SCALE_INITIAL_VALUE",
            "m_InputValue": { "m_nType": "PF_TYPE_CONTROL_POINT_COMPONENT", "m_nControlPoint": 26 },
            "m_flOpStrength": { "m_nType": "PF_TYPE_CONTROL_POINT_COMPONENT", "m_nControlPoint": 26 } });
        let mut effect = effect(one_shot(json!({ "m_flConstantRadius": 5.0, "m_Initializers": [scale] })));
        effect.world.points.insert(0, Place { at: V3 { x: 70.0, y: 0.0, z: 0.0 }, ..Default::default() });
        effect.update(0.1);
        assert_eq!(effect.systems().next().unwrap().1.particles[0].now.radius, 5.0);
    }

    #[test]
    fn a_pinned_particle_holds_until_it_is_pulled_too_far() {
        let held = |reach: f64| {
            let pin = json!({ "_class": "C_OP_PinParticleToCP", "m_nControlPointNumber": 3,
                "m_nPinBreakType": "PARTICLE_PIN_DISTANCE_CP", "m_flBreakDistance": reach });
            let mut effect = effect(one_shot(json!({ "m_Operators": [pin] })));
            effect.world.points.insert(3, Place { at: V3 { x: 5.0, y: 0.0, z: 0.0 }, ..Default::default() });
            effect.update(0.1);
            let x = effect.systems().next().unwrap().1.particles[0].now.pos.x;
            x
        };
        assert_eq!((held(10.0), held(1.0)), (5.0, 0.0));
    }

    #[test]
    fn skinned_snapshot_start_point_increment_and_seed_pick_expected_points() {
        let points = (0..6).map(|i| json!({ "position": [i as f64 * 10.0, 0.0, 0.0] })).collect::<Vec<_>>();
        let mut def = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 3 }],
            "m_Initializers": [{
                "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot",
                "m_nSnapshotControlPointNumber": 6,
                "m_nSnapShotStartPoint": 2,
                "m_flIncrement": 2.0,
            }],
        }));
        def["snapshots"] = json!({ "6": points });
        let mut e = effect(def);
        e.update(0.05);
        let xs: Vec<f64> = e.world.nodes[0].particles.iter().map(|p| p.now.pos.x).collect();
        // start=2, inc=2 over 6 points -> indices 2, 4, 0
        assert_eq!(xs, [20.0, 40.0, 0.0]);

        // fractional increment 0.5 repeats each point twice
        let mut frac = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }],
            "m_Initializers": [{
                "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot",
                "m_nSnapshotControlPointNumber": 6,
                "m_flIncrement": 0.5,
            }],
        }));
        frac["snapshots"] = json!({ "6": points });
        let mut e = effect(frac);
        e.update(0.05);
        let xs: Vec<f64> = e.world.nodes[0].particles.iter().map(|p| p.now.pos.x).collect();
        assert_eq!(xs, [0.0, 0.0, 10.0, 10.0]);

        // m_nRandomSeed makes two effects with different RNG seeds pick the exact same points
        let mut seeded = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 6 }],
            "m_Initializers": [{
                "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot",
                "m_nSnapshotControlPointNumber": 6,
                "m_bRandom": true,
                "m_nRandomSeed": 42,
            }],
        }));
        seeded["snapshots"] = json!({ "6": points });
        let mut a = Effect::read(&seeded, &|_| vec![1.0], 1);
        let mut b = Effect::read(&seeded, &|_| vec![1.0], 999);
        a.update(0.05);
        b.update(0.05);
        let xa: Vec<f64> = a.world.nodes[0].particles.iter().map(|p| p.now.pos.x).collect();
        let xb: Vec<f64> = b.world.nodes[0].particles.iter().map(|p| p.now.pos.x).collect();
        assert_eq!(xa, xb);
    }

    /// The flares of Marci's Lotus Keeper multiply their size by such a curve every frame: the slopes
    /// throw it to 1.22 between two keys of 1, and the screen went white within a second.
    #[test]
    fn a_curve_stays_within_the_height_of_its_domain() {
        let key = |x: f64, y: f64, slope: f64| {
            json!({ "x": x, "y": y, "m_flSlopeIncoming": slope, "m_flSlopeOutgoing": slope })
        };
        let mut e = effect(one_shot(json!({
            "m_flConstantRadius": 3.5,
            "m_Operators": [{
                "_class": "C_OP_SetFloat",
                "m_nSetMethod": "PARTICLE_SET_SCALE_CURRENT_VALUE",
                "m_InputValue": {
                    "m_nType": "PF_TYPE_COLLECTION_AGE",
                    "m_nMapType": "PF_MAP_TYPE_CURVE",
                    "m_Curve": {
                        "m_spline": [key(0.1, 1.0, 1.13), key(0.9, 1.0, -1.11)],
                        "m_vDomainMins": [0.0, 0.0],
                        "m_vDomainMaxs": [1.0, 1.0],
                    },
                },
            }],
        })));
        (0..60).for_each(|_| e.update(1.0 / 60.0));
        let radius = e.world.nodes[0].particles[0].now.radius;
        assert!((radius - 3.5).abs() < 1e-6, "{radius}");
    }

    /// A snapshot that names no bones is carried by the whole model, not by the hand or the eye its
    /// effect is on; a control point given for it still has the say.
    #[test]
    fn a_snapshot_without_bones_goes_with_the_model() {
        let moved = [1.0f32, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let still = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let born = |given: bool| {
            let mut def = one_shot(json!({
                "m_Initializers": [{
                    "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot",
                    "m_nSnapshotControlPointNumber": 6,
                }],
            }));
            def["snapshots"] = json!({ "6": [{ "position": [1.0, 0.0, 200.0] }] });
            let mut e = effect(def);
            e.world.body = state::Body { stands: vec![moved], inverse: vec![still], ..Default::default() };
            e.world.points.insert(0, Place { at: math::v3(500.0, 0.0, 0.0), ..Place::default() });
            if given {
                e.world.points.insert(6, Place { at: math::v3(0.0, 70.0, 0.0), ..Place::default() });
            }
            e.update(0.05);
            e.world.nodes[0].particles[0].now.pos
        };
        assert!(born(false).far(math::v3(11.0, 0.0, 200.0)) < 1e-6, "{:?}", born(false));
        assert!(born(true).far(math::v3(1.0, 70.0, 200.0)) < 1e-6, "{:?}", born(true));
    }

    #[test]
    fn skinned_snapshot_rigid_normal_radius_and_normal_velocity_work() {
        let bone_a = [0.0f32, -1.0, 0.0, 10.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]; // +90 deg Z, x=10
        let bone_b = [1.0f32, 0.0, 0.0, 20.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]; // identity, x=20
        let ident = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let body = || state::Body {
            bones: HashMap::from([("a".into(), 0), ("b".into(), 1)]),
            stands: vec![bone_a, bone_b],
            inverse: vec![ident, ident],
            ..Default::default()
        };
        let snap = json!([{
            "position": [0.0, 0.0, 0.0],
            "normal": [1.0, 0.0, 0.0],
            "radius": 17.5,
            "weights": [["a", 0.5], ["b", 0.5]],
        }]);
        let run = |rigid: bool, ignore_dt: bool| {
            let mut def = one_shot(json!({
                "m_Initializers": [{
                    "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot",
                    "m_bRigid": rigid,
                    "m_bSetNormal": true,
                    "m_bSetRadius": true,
                    "m_flMinNormalVelocity": 20.0,
                    "m_flMaxNormalVelocity": 20.0,
                    "m_bIgnoreDt": ignore_dt,
                }],
            }));
            // default m_nSnapshotControlPointNumber is 1: CP 1 must beat CP 0
            def["snapshots"] = json!({
                "0": [{ "position": [999.0, 0.0, 0.0] }],
                "1": snap,
            });
            let mut e = effect(def);
            e.world.body = body();
            e.update(0.05);
            e.world.nodes[0].particles[0].clone()
        };

        let rigid_p = run(true, false);
        // half on each bone, "rigid" or not: Sven's shoulder glow sat above its mouth by one of them
        assert!((rigid_p.now.pos.x - 15.0).abs() < 1e-6, "{:?}", rigid_p.now.pos);
        assert!((rigid_p.now.radius - 17.5).abs() < 1e-6);
        // bone a rotates +X to +Y, bone b leaves it
        let way = math::v3(1.0, 1.0, 0.0).unit();
        assert!(rigid_p.now.normal.far(way) < 1e-6, "{:?}", rigid_p.now.normal);
        assert!(rigid_p.velocity.far(way * 20.0) < 1e-6, "{:?}", rigid_p.velocity);
        assert!(((rigid_p.now.pos - rigid_p.now.prev).y - way.y).abs() < 1e-6);

        let smooth_p = run(false, false);
        assert!((smooth_p.now.pos.x - 15.0).abs() < 1e-6, "{:?}", smooth_p.now.pos);

        // m_bIgnoreDt makes it the way of one step of the game, however long ours is
        let fast_trail = run(true, true);
        assert!((fast_trail.velocity.y - 2400.0 * way.y).abs() < 1e-5);
    }

    #[test]
    fn where_a_rigid_particle_was_is_said_from_itself() {
        let run = |method: &str, rigid: bool| {
            let mut def = one_shot(json!({
                "m_nBehaviorVersion": 12,
                "m_Initializers": [
                    { "_class": "C_INIT_InitSkinnedPositionFromCPSnapshot", "m_bRigid": rigid },
                    { "_class": "C_INIT_InitVec", "m_nOutputField": 2, "m_nSetMethod": method,
                      "m_InputValue": { "m_nType": "PVEC_TYPE_LITERAL", "m_vLiteralValue": [0.0, 0.0, -1.0] } },
                ],
            }));
            def["snapshots"] = json!({ "1": [{ "position": [0.0, 0.0, 150.0] }] });
            let mut e = effect(def);
            e.update(0.05);
            let p = &e.world.nodes[0].particles[0];
            (p.now.prev - p.now.pos).z
        };
        // Huskar's helmet had its lava run down to his feet
        assert!((run("PARTICLE_SET_VALUE", true) + 1.0).abs() < 1e-6);
        assert!((run("PARTICLE_SET_VALUE", false) + 151.0).abs() < 1e-6);
        assert!((run("PARTICLE_SET_ADD_TO_INITIAL_VALUE", false) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn instantaneous_emitter_scales_by_parent_particle_count() {
        let born = |parents: i32| {
            let mut parent = one_shot(json!({}));
            parent["tree"]["m_Emitters"][0]["m_nParticlesToEmit"] = json!(parents);
            let emitter = json!({
                "_class": "C_OP_InstantaneousEmitter",
                "m_nParticlesToEmit": 1,
                "m_flParentParticleScale": 0.2,
            });
            parent["children"] = json!([one_shot(json!({ "m_Emitters": [emitter] }))]);
            let mut e = effect(parent);
            e.update(0.1);
            alive(&e)[1]
        };
        assert_eq!([0, 5, 16].map(born), [0, 1, 3]);
    }

    #[test]
    fn create_from_parent_particles_respects_increment_and_seed() {
        let mut parent = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }],
            "m_Initializers": [{
                "_class": "C_INIT_CreateSequentialPath",
                "m_flNumToAssign": 4.0,
                "m_PathParams": { "m_nStartControlPointNumber": 0, "m_nEndControlPointNumber": 1 },
            }],
        }));
        parent["children"] = json!([
            one_shot(json!({
                "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }],
                "m_Initializers": [{ "_class": "C_INIT_CreateFromParentParticles", "m_flIncrement": 2.0 }],
            })),
            one_shot(json!({
                "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 4 }],
                "m_Initializers": [{ "_class": "C_INIT_CreateFromParentParticles", "m_flIncrement": 0.5 }],
            })),
        ]);
        let mut e = effect(parent);
        e.world.points.insert(0, Place::default());
        e.world.points.insert(1, Place { at: math::v3(30.0, 0.0, 0.0), ..Default::default() });
        e.update(0.05);
        let step2: Vec<f64> = e.world.nodes[1].particles.iter().map(|p| p.now.pos.x).collect();
        let half: Vec<f64> = e.world.nodes[2].particles.iter().map(|p| p.now.pos.x).collect();
        assert_eq!(step2, [0.0, 20.0, 0.0, 20.0]);
        assert_eq!(half, [0.0, 0.0, 10.0, 10.0]);
    }

    #[test]
    fn inherit_from_parent_v2_handles_missing_parent_and_interpolation() {
        // Interpolation blends child position toward parent by 25% on the first step
        let mut parent = one_shot(json!({}));
        parent["children"] = json!([one_shot(json!({
            "m_Operators": [{
                "_class": "C_OP_InheritFromParentParticlesV2",
                "m_nFieldOutput": 0,
                "m_flInterpolation": 0.25,
            }],
        }))]);
        let mut e = effect(parent);
        e.world.points.insert(0, Place { at: math::v3(0.0, 0.0, 0.0), ..Default::default() });
        e.update(0.05);
        e.world.nodes[0].particles[0].now.pos = math::v3(100.0, 0.0, 0.0);
        e.update(0.05);
        assert!((e.world.nodes[1].particles[0].now.pos.x - 25.0).abs() < 1e-6);

        // MISSING_PARENT_KILL kills the child bound to a dead parent while keeping children of live parents
        let mut parent = one_shot(json!({
            "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
            "m_Operators": [{ "_class": "C_OP_Decay" }],
        }));
        parent["children"] = json!([
            one_shot(json!({
                "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
                "m_Initializers": [{ "_class": "C_INIT_CreateFromParentParticles" }],
                "m_Operators": [{
                    "_class": "C_OP_InheritFromParentParticlesV2",
                    "m_nFieldOutput": 0,
                    "m_nMissingParentBehavior": "MISSING_PARENT_KILL",
                }],
            })),
            one_shot(json!({
                "m_Emitters": [{ "_class": "C_OP_InstantaneousEmitter", "m_nParticlesToEmit": 2 }],
                "m_Initializers": [{ "_class": "C_INIT_CreateFromParentParticles" }],
                "m_Operators": [{
                    "_class": "C_OP_InheritFromParentParticlesV2",
                    "m_nFieldOutput": 0,
                    "m_nMissingParentBehavior": "MISSING_PARENT_FIND_NEW",
                }],
            })),
        ]);
        let mut e = effect(parent);
        e.update(0.05);
        assert_eq!(alive(&e), [2, 2, 2]);
        // kill parent particle 0, move parent particle 1 to x=50
        e.world.nodes[0].particles[0].now.life = 0.01;
        e.world.nodes[0].particles[1].now.pos = math::v3(50.0, 0.0, 0.0);
        e.update(0.05);
        // kill-child loses particle 0 (1 alive), find-new-child rebinds particle 0 to parent 1 (both at x=50)
        assert_eq!(alive(&e), [1, 1, 2]);
        assert!((e.world.nodes[2].particles[0].now.pos.x - 50.0).abs() < 1e-6);
    }

    #[test]
    fn pixel_visibility_requests_deduplicate_per_system_cp_radius_and_persist_smoothed_shares() {
        let mut parent = one_shot(json!({}));
        parent["children"] = json!([one_shot(json!({}))]);
        let mut e = effect(parent);
        e.world.points.insert(0, Place { at: math::v3(10.0, 20.0, 30.0), ..Default::default() });
        e.world.nodes[1].given.insert(0, Place { at: math::v3(40.0, 50.0, 60.0), ..Default::default() });

        let card = |vis: Value| {
            let reading = Reading::default();
            let raw = json!({ "_class": "C_OP_RenderSprites", "VisibilityInputs": vis });
            card::Card::read(&Def { map: raw.as_object().unwrap(), reading: &reading }).unwrap().unwrap()
        };
        let c_sys0_a = card(json!({ "m_nCPin": 0, "m_flProxyRadius": 4.0, "m_flInputPixelVisFade": 0.25 }));
        let c_sys0_dup = card(json!({ "m_nCPin": 0, "m_flProxyRadius": 4.0 }));
        let c_sys0_other_r = card(json!({ "m_nCPin": 0, "m_flProxyRadius": 8.0 }));
        let c_sys1 = card(json!({ "m_nCPin": 0, "m_flProxyRadius": 4.0, "m_flInputPixelVisFade": 0.5 }));
        let c_equal_in = card(json!({ "m_nCPin": 0, "m_flInputMin": 1.0, "m_flProxyRadius": 4.0 }));
        let c_no_cp = card(json!({ "m_flProxyRadius": 4.0 }));

        let reqs = e.visibility_requests([
            (0, &c_sys0_a),
            (0, &c_sys0_dup),
            (0, &c_sys0_other_r),
            (1, &c_sys1),
            (0, &c_equal_in),
            (0, &c_no_cp),
        ]);
        // two systems on CP 0 produce two requests; same (system, cp, radius) deduplicates;
        // different radius adds a third; InputMin == InputMax and missing CP add none
        assert_eq!(reqs.len(), 3);
        assert_eq!(reqs[0].key, VisKey::new(0, 0, 4.0));
        // the probe sits on the near side of its sphere: 4 toward the camera at the origin
        let near = |at: [f32; 3], [x, y, z]: [f64; 3]| {
            let k = 1.0 - 4.0 / (x * x + y * y + z * z).sqrt();
            at.iter().zip([x * k, y * k, z * k]).all(|(a, b)| (f64::from(*a) - b).abs() < 1e-4)
        };
        assert!(near(reqs[0].at, [10.0, 20.0, 30.0]), "{:?}", reqs[0].at);
        assert_eq!(reqs[1].key, VisKey::new(0, 0, 8.0));
        assert_eq!(reqs[2].key, VisKey::new(1, 0, 4.0));
        assert!(near(reqs[2].at, [40.0, 50.0, 60.0]), "{:?}", reqs[2].at);
        assert!(e.has_unanswered_visibility(&reqs));

        // first answer jumps straight to its measured value
        e.apply_visibility(&reqs, &[0.0, 0.5, 1.0], 0.01);
        assert!(!e.has_unanswered_visibility(&reqs));
        assert!((e.world.visibility[&reqs[0].key] - 0.0).abs() < 1e-9);
        assert!((e.world.visibility[&reqs[2].key] - 1.0).abs() < 1e-9);

        // smoothed shares survive effect.update and move toward new answers by dt / fade at most
        e.update(0.05);
        e.apply_visibility(&reqs, &[1.0, 0.5, 0.0], 0.05);
        // sys 0 fade = 0.25 -> max step 0.2; sys 1 fade = 0.5 -> max step 0.1
        assert!((e.world.visibility[&reqs[0].key] - 0.2).abs() < 1e-9);
        assert!((e.world.visibility[&reqs[1].key] - 0.5).abs() < 1e-9);
        assert!((e.world.visibility[&reqs[2].key] - 0.9).abs() < 1e-9);
    }
}
