//! What particle functions read and write: particles, control points, the systems of an effect and
//! the model it is on.

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use super::math::{v3, Place, Quat, UP, V3};
use super::value::placed;
use crate::pose::Rows;
use crate::prop::Box3;

/// The game draws its hero page 120 times a second. A speed or the length of a trail that the files set
/// per step and not per second is meant for that; a preview that draws less often would stretch them.
pub const GAME_STEP: f64 = 1.0 / 120.0;

/// The numbers the files give a particle's attributes.
pub mod field {
    pub const POSITION: u8 = 0;
    pub const LIFE: u8 = 1;
    pub const PREVIOUS: u8 = 2;
    pub const RADIUS: u8 = 3;
    pub const ROLL: u8 = 4;
    pub const ROLL_SPEED: u8 = 5;
    pub const COLOR: u8 = 6;
    pub const ALPHA: u8 = 7;
    pub const CREATED: u8 = 8;
    pub const SEQUENCE: u8 = 9;
    pub const TRAIL: u8 = 10;
    pub const NUMBER: u8 = 11;
    pub const YAW: u8 = 12;
    pub const SEQUENCE2: u8 = 13;
    pub const ON_HITBOX: u8 = 15;
    pub const ALPHA2: u8 = 16;
    pub const SCRATCH: u8 = 17;
    pub const FLOAT: u8 = 18;
    pub const PITCH: u8 = 20;
    pub const NORMAL: u8 = 21;
    pub const GLOW: u8 = 22;
    pub const GLOW_ALPHA: u8 = 23;
    pub const FLOAT1: u8 = 26;
    pub const FLOAT2: u8 = 27;
    pub const SCRATCH2: u8 = 30;
    pub const FORCE: u8 = 34;
    pub const FRAME: u8 = 38;
    pub const EXTRA1: u8 = 39;
    pub const EXTRA2: u8 = 40;

    /// Written in degrees, kept in radians.
    pub fn is_angle(f: u8) -> bool {
        matches!(f, ROLL | ROLL_SPEED | YAW | PITCH)
    }
    pub fn is_vector(f: u8) -> bool {
        matches!(f, POSITION | PREVIOUS | COLOR | ON_HITBOX | SCRATCH | NORMAL | GLOW | SCRATCH2)
    }
}

/// The attributes of a particle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fields {
    pub pos: V3,
    pub prev: V3,
    pub color: V3,
    pub normal: V3,
    pub life: f64,
    pub radius: f64,
    pub roll: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub roll_speed: f64,
    pub alpha: f64,
    pub alpha2: f64,
    pub created: f64,
    pub sequence: f64,
    pub sequence2: f64,
    pub trail: f64,
    pub number: f64,
    pub floats: [f64; 3],
    pub scratch: [V3; 2],
    pub on_hitbox: V3,
    pub glow: V3,
    pub glow_alpha: f64,
    pub force_scale: f64,
    pub frame: f64,
    pub extra: [f64; 2],
}

impl Default for Fields {
    fn default() -> Fields {
        let (zero, white) = (V3::default(), v3(1.0, 1.0, 1.0));
        Fields {
            pos: zero,
            prev: zero,
            color: white,
            normal: UP,
            life: 1.0,
            radius: 5.0,
            roll: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            roll_speed: 0.0,
            alpha: 1.0,
            alpha2: 1.0,
            created: 0.0,
            sequence: 0.0,
            sequence2: 0.0,
            trail: 0.1,
            number: 0.0,
            floats: [0.0; 3],
            scratch: [zero; 2],
            on_hitbox: zero,
            glow: white,
            glow_alpha: 1.0,
            force_scale: 1.0,
            frame: 0.0,
            extra: [0.0; 2],
        }
    }
}

impl Fields {
    fn number_at(&mut self, f: u8) -> Option<&mut f64> {
        Some(match f {
            field::LIFE => &mut self.life,
            field::RADIUS => &mut self.radius,
            field::ROLL => &mut self.roll,
            field::ROLL_SPEED => &mut self.roll_speed,
            field::ALPHA => &mut self.alpha,
            field::CREATED => &mut self.created,
            field::SEQUENCE => &mut self.sequence,
            field::TRAIL => &mut self.trail,
            field::NUMBER => &mut self.number,
            field::YAW => &mut self.yaw,
            field::SEQUENCE2 => &mut self.sequence2,
            field::ALPHA2 => &mut self.alpha2,
            field::FLOAT => &mut self.floats[0],
            field::FLOAT1 => &mut self.floats[1],
            field::FLOAT2 => &mut self.floats[2],
            field::PITCH => &mut self.pitch,
            field::GLOW_ALPHA => &mut self.glow_alpha,
            field::FORCE => &mut self.force_scale,
            field::FRAME => &mut self.frame,
            field::EXTRA1 => &mut self.extra[0],
            field::EXTRA2 => &mut self.extra[1],
            _ => return None,
        })
    }
    fn vector_at(&mut self, f: u8) -> Option<&mut V3> {
        Some(match f {
            field::POSITION => &mut self.pos,
            field::PREVIOUS => &mut self.prev,
            field::COLOR => &mut self.color,
            field::NORMAL => &mut self.normal,
            field::SCRATCH => &mut self.scratch[0],
            field::SCRATCH2 => &mut self.scratch[1],
            field::ON_HITBOX => &mut self.on_hitbox,
            field::GLOW => &mut self.glow,
            _ => return None,
        })
    }
    pub fn number(mut self, f: u8) -> f64 {
        self.number_at(f).map_or(0.0, |v| *v)
    }
    pub fn vector(mut self, f: u8) -> V3 {
        self.vector_at(f).map_or(V3::default(), |v| *v)
    }
    pub fn set(&mut self, f: u8, value: f64) {
        let value = if matches!(f, field::SEQUENCE | field::SEQUENCE2) { value.round() } else { value };
        if let Some(at) = self.number_at(f).filter(|_| f != field::NUMBER) {
            *at = value;
        }
    }
    pub fn put(&mut self, f: u8, value: V3) {
        if f == field::NORMAL && value.squared() == 0.0 {
            return;
        }
        if let Some(at) = self.vector_at(f) {
            *at = value;
        }
    }
}

/// What a particle holds on to as the model moves.
#[derive(Debug, Clone)]
pub enum Hold {
    None,
    /// A point of a snapshot
    Snapshot(Rc<Snapshot>, usize),
    /// A bone, with the particle's place in its space
    Bone(usize, V3),
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub now: Fields,
    /// as it was born
    pub first: Fields,
    pub velocity: V3,
    pub force: V3,
    pub age: f64,
    /// which one of the system's it is, from its first
    pub born: i64,
    /// its place among the particles alive
    pub index: usize,
    pub dead: bool,
    pub hold: Hold,
    /// put on a point of a model by its heaviest bone: what sets where it was says that from the particle
    pub from_itself: bool,
    /// its place in a control point's space, and along a path
    pub rigid: Option<V3>,
    pub along: Option<f64>,
    /// what an end cap takes a value from
    pub capped: Option<f64>,
    /// the `born` id of the parent particle this particle is paired with
    pub parent_born: Option<i64>,
    /// named model sequence and the particle age at which it began
    pub seq_name: Option<String>,
    pub seq_start: f64,
    pub seq_remapped: bool,
    /// named model mesh group chosen for this particle
    pub mesh_group: Option<String>,
}

impl Particle {
    pub fn new(now: Fields, born: i64, age: f64) -> Particle {
        Particle {
            now,
            first: now,
            velocity: V3::default(),
            force: V3::default(),
            age,
            born,
            index: 0,
            dead: false,
            hold: Hold::None,
            rigid: None,
            from_itself: false,
            along: None,
            capped: None,
            parent_born: None,
            seq_name: None,
            seq_start: 0.0,
            seq_remapped: false,
            mesh_group: None,
        }
    }
    /// How far through its life it is.
    pub fn part(&self) -> f64 {
        self.age / self.now.life.max(1e-4)
    }
    pub fn shift(&mut self, by: V3) {
        self.now.pos += by;
        self.now.prev += by;
    }
    pub fn put_at(&mut self, at: V3) {
        self.now.pos = at;
        self.now.prev = at;
    }
}

/// Points a system's particles are born on.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub points: Vec<Point>,
    /// whether it was made on the item as the item's file has it, known once it is asked for
    pub on_item: OnceCell<bool>,
}

#[derive(Debug, Default)]
pub struct Point {
    pub at: V3,
    pub color: Option<V3>,
    pub radius: Option<f64>,
    pub normal: Option<V3>,
    pub alpha: Option<f64>,
    pub weights: Vec<(String, f64)>,
}

impl Snapshot {
    pub fn is_skinned(&self) -> bool {
        self.points.iter().any(|p| !p.weights.is_empty())
    }
}

/// A box of the model's: the bone it is on, and its corners in the bone's space.
pub struct HitBox {
    pub bone: String,
    pub min: V3,
    pub max: V3,
}

/// The bones of an item the hero wears. Its effects' snapshots are made on the item's model, whose
/// bones were not always where the hero's were. Some items were turned after their snapshot was made
/// (Nether Lord's Hat): the points of those lie where the hero's bones were.
#[derive(Default)]
pub struct Worn {
    pub bones: HashMap<String, usize>,
    pub stands: Vec<Rows>,
    pub inverse: Vec<Rows>,
    /// how far its meshes reached as it was made
    pub reach: Option<Box3>,
}

impl Worn {
    /// Whether a place in the space of the item's file is on the item, or next to it.
    fn near(&self, at: V3) -> bool {
        let Some([least, most]) = self.reach else { return false };
        let air = (0..3).map(|i| most[i] - least[i]).fold(0.0, f32::max) * 0.1;
        (0..3).all(|i| (f64::from(least[i] - air)..=f64::from(most[i] + air)).contains(&at.at(i)))
    }
}

/// The model an effect is on, as it stands now.
#[derive(Default)]
pub struct Body {
    /// the item the effect belongs to, None for an effect of the hero's own
    pub worn: Option<Worn>,
    /// bones by lower-case name
    pub bones: HashMap<String, usize>,
    /// the joints particles may be born on
    pub joints: Vec<usize>,
    pub stands: Vec<Rows>,
    /// the way back from where each bone was when the model was made
    pub inverse: Vec<Rows>,
    pub hitboxes: HashMap<String, Vec<HitBox>>,
    /// the whole model as it was made, by the bone that carries it: for one without hitboxes
    pub whole: Option<(usize, V3, V3)>,
    /// the boxes and the joints are the worn item's, whose bones go after the hero's
    pub on_item: bool,
}

/// The set of boxes over a model's surface, for particles born on its mesh.
pub const MESH_SET: &str = "mm_mesh";

pub fn through(m: &Rows, v: V3) -> V3 {
    let row =
        |r: usize| f64::from(m[r]) * v.x + f64::from(m[r + 1]) * v.y + f64::from(m[r + 2]) * v.z + f64::from(m[r + 3]);
    v3(row(0), row(4), row(8))
}

/// A direction turned by a matrix.
fn turned(m: &Rows, v: V3) -> V3 {
    let row = |r: usize| f64::from(m[r]) * v.x + f64::from(m[r + 1]) * v.y + f64::from(m[r + 2]) * v.z;
    v3(row(0), row(4), row(8))
}

/// Where a matrix puts things, and how it turns them.
pub fn place(m: &Rows) -> Place {
    let axis = |c: usize| v3(f64::from(m[c]), f64::from(m[c + 4]), f64::from(m[c + 8])).unit();
    Place { at: axis_at(m), turn: Quat::axes(axis(0), axis(1), axis(2)) }
}
fn axis_at(m: &Rows) -> V3 {
    v3(f64::from(m[3]), f64::from(m[7]), f64::from(m[11]))
}

/// Where a bone is now, and the way back from where it was made.
fn carrier<'a>(
    bones: &HashMap<String, usize>,
    stands: &'a [Rows],
    inverse: &'a [Rows],
    name: &str,
) -> Option<(&'a Rows, &'a Rows)> {
    let bone = *bones.get(name)?;
    Some((stands.get(bone)?, inverse.get(bone)?))
}

impl Body {
    /// How many times its size the hero stands, by the bone that carries all the others.
    pub fn scale(&self) -> f64 {
        self.stands.first().map_or(1.0, |m| turned(m, v3(1.0, 0.0, 0.0)).length())
    }
    /// Where the bone that carries all the others is now, and the way back from where it was made.
    fn whole_model(&self) -> Option<(&Rows, &Rows)> {
        Some((self.stands.first()?, self.inverse.first()?))
    }
    pub fn bone(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        let of_item = self.worn.as_ref().filter(|_| self.on_item).and_then(|w| w.bones.get(&name));
        of_item.map(|i| i + self.stands.len()).or_else(|| self.bones.get(&name).copied())
    }
    fn stand(&self, bone: usize) -> Option<&Rows> {
        self.stands.get(bone).or_else(|| self.worn.as_ref()?.stands.get(bone - self.stands.len()))
    }
    /// Where every bone is now, the hero's and then the item's.
    pub fn all_stands(&self) -> impl Iterator<Item = &Rows> {
        self.stands.iter().chain(self.worn.iter().flat_map(|w| &w.stands))
    }
    /// A place of the model as it was made, in a bone's space.
    pub fn held_bone(&self, bone: usize, at: V3) -> V3 {
        let back = self.inverse.get(bone);
        let back = back.or_else(|| self.worn.as_ref()?.inverse.get(bone - self.inverse.len()));
        back.map_or(at, |m| through(m, at))
    }
    /// A point of a bone's space where it is now.
    pub fn out(&self, bone: usize, at: V3) -> V3 {
        self.stand(bone).map_or(at, |m| through(m, at))
    }
    pub fn inward(&self, bone: usize, at: V3) -> V3 {
        self.stand(bone).map_or(at, |m| through(&crate::pose::undone(m), at))
    }
    pub fn turn(&self, bone: usize) -> Quat {
        self.stand(bone).map_or_else(Quat::default, |m| place(m).turn)
    }
    /// Whether the points of a snapshot lie on the worn item as its file has it, and not as the
    /// hero's bones would have held it.
    fn made_on_item(&self, snapshot: &Snapshot) -> bool {
        let Some(worn) = &self.worn else { return false };
        let turned = |p: &Point| {
            let (name, _) = p.weights.first()?;
            let (_, hero) = carrier(&self.bones, &self.stands, &self.inverse, name)?;
            let (_, item) = carrier(&worn.bones, &worn.stands, &worn.inverse, name)?;
            Some(through(&crate::pose::undone(item), through(hero, p.at)))
        };
        let count = |near: &dyn Fn(&Point) -> bool| snapshot.points.iter().filter(|p| near(p)).count();
        count(&|p| worn.near(p.at)) >= count(&|p| turned(p).is_some_and(|at| worn.near(at)))
    }

    /// The bones that carry a point of a snapshot, with the part each has in it: where one is now and
    /// the way back from where the snapshot was made. A rigid point has only the heaviest.
    fn carriers(&self, snapshot: &Snapshot, i: usize, rigid: bool) -> Vec<(f64, &Rows, &Rows)> {
        let on_item = *snapshot.on_item.get_or_init(|| self.made_on_item(snapshot));
        let worn = self.worn.as_ref().filter(|_| on_item);
        let all = snapshot.points[i].weights.iter().filter(|(_, w)| w.is_finite() && *w > 0.0);
        let mut all: Vec<_> = all
            .filter_map(|(name, weight)| {
                let of_item = worn.and_then(|w| carrier(&w.bones, &w.stands, &w.inverse, name));
                let (now, back) = of_item.or_else(|| carrier(&self.bones, &self.stands, &self.inverse, name))?;
                Some((*weight, now, back))
            })
            .collect();
        if rigid {
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            all.truncate(1);
        }
        all
    }

    /// A point of a snapshot, carried by its bones.
    pub fn held(&self, snapshot: &Snapshot, i: usize, rigid: bool) -> V3 {
        let (at, all) = (snapshot.points[i].at, self.carriers(snapshot, i, rigid));
        if all.is_empty() {
            return at;
        }
        let total: f64 = all.iter().map(|c| c.0).sum();
        all.iter().fold(V3::default(), |sum, (w, now, back)| sum + through(now, through(back, at)) * (*w / total))
    }

    /// Whether a world-space point lies inside any hitbox (or their combined bounding box) of `set`.
    pub fn in_hitboxes(&self, set: &str, at: V3, bound_box: bool) -> bool {
        let Some(boxes) = self.hitboxes.get(set).filter(|b| !b.is_empty()) else { return false };
        if bound_box {
            let mut lo = v3(f64::INFINITY, f64::INFINITY, f64::INFINITY);
            let mut hi = v3(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for b in boxes {
                let bone = self.bone(&b.bone);
                for corner in 0..8 {
                    let c = v3(
                        if corner & 1 == 0 { b.min.x } else { b.max.x },
                        if corner & 2 == 0 { b.min.y } else { b.max.y },
                        if corner & 4 == 0 { b.min.z } else { b.max.z },
                    );
                    let w = bone.map_or(c, |i| self.out(i, c));
                    lo = v3(lo.x.min(w.x), lo.y.min(w.y), lo.z.min(w.z));
                    hi = v3(hi.x.max(w.x), hi.y.max(w.y), hi.z.max(w.z));
                }
            }
            return (0..3).all(|i| (lo.at(i)..=hi.at(i)).contains(&at.at(i)));
        }
        boxes.iter().any(|b| {
            let local = self.bone(&b.bone).map_or(at, |i| self.inward(i, at));
            (0..3).all(|i| (b.min.at(i)..=b.max.at(i)).contains(&local.at(i)))
        })
    }

    /// Which way the surface looks at a point of a snapshot, turned by its bones.
    fn held_normal(&self, snapshot: &Snapshot, i: usize, n: V3, rigid: bool) -> V3 {
        let all = self.carriers(snapshot, i, rigid);
        let sum = all.iter().fold(V3::default(), |sum, (w, now, back)| sum + turned(now, turned(back, n)) * *w);
        if sum.squared() > 0.0 { sum.unit() } else { n.unit() }
    }
}

/// Sampled pose of a `C_OP_RenderModels` particle, used by `C_OP_SetControlPointsToModelParticles`.
#[derive(Default)]
pub struct ModelSample {
    pub place: Option<Place>,
    pub body: Option<Body>,
}

pub type ModelSampler = Rc<dyn Fn(&Particle, &Scope, Option<&str>, bool) -> ModelSample>;

/// One system of an effect: the effect's own or a child's.
#[derive(Default)]
pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub group: i32,
    /// behaviour version of the file
    pub version: i32,
    pub max: usize,
    pub own: HashMap<i32, Place>,
    /// control points it was given of its own, in place of the effect's
    pub given: HashMap<i32, Place>,
    /// control points whose turn the parent gave
    pub turned: Vec<i32>,
    /// the points on its control points
    pub snapshots: BTreeMap<i32, Rc<Snapshot>>,
    pub particles: Vec<Particle>,
    /// how many there are while a step has them
    pub alive: usize,
    pub age: f64,
    /// when its emitters began
    pub start: f64,
    /// the step before this one
    pub before: f64,
    pub seed: i64,
    /// it waits for its parent to play it
    pub waits: bool,
    /// its emitters have given all they had
    pub spent: bool,
    pub stopped: bool,
    /// when its last act began, if it has one
    pub ended: Option<f64>,
    pub restart_at: Option<f64>,
    /// its emitters start over before the next step
    pub rewind: bool,
    /// what happened to its particles in the last update, for the systems under it
    pub news: News,
    /// what happened to its parent's, until a step of its own takes it
    pub heard: News,
    /// the particle of the parent's that the one being born comes from
    pub source: Option<Particle>,
    /// attachment/skeleton sampler for this system's `C_OP_RenderModels`, if any
    pub model_sampler: Option<ModelSampler>,
}

/// Particles that were born and that died, as they were at the end of that step.
#[derive(Default, Clone)]
pub struct News {
    pub born: Vec<Particle>,
    pub died: Vec<Particle>,
}

impl Node {
    /// How long ago it was last started.
    pub fn since(&self) -> f64 {
        self.age - self.start
    }
}

/// A pixel-visibility probe asked for by one system: `(system, control point, proxy radius)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VisKey {
    pub system: usize,
    pub cp: i32,
    /// `f32::to_bits` of the positive proxy radius.
    pub radius: u32,
}

impl VisKey {
    pub fn new(system: usize, cp: i32, radius: f32) -> VisKey {
        VisKey { system, cp, radius: radius.to_bits() }
    }
}

/// All the systems of an effect, and what they share.
pub struct World {
    pub nodes: Vec<Node>,
    /// the control points the effect was given
    pub points: HashMap<i32, Place>,
    /// how fast each of those moves
    pub speeds: HashMap<i32, f64>,
    /// velocity vector of each control point
    pub velocities: HashMap<i32, V3>,
    /// elapsed world time when each control point last moved
    pub changed_at: HashMap<i32, f64>,
    /// elapsed effect time
    pub age: f64,
    /// how far the whole stage has been turned (`Effect::turn_stage`), its particles with it
    pub facing: Quat,
    /// camera position in world space
    pub camera: V3,
    pub body: Body,
    /// per-control-point model skeletons published by `C_OP_SetControlPointsToModelParticles` (`m_bSkin`)
    pub cp_bodies: HashMap<i32, Body>,
    /// smoothed pixel-visibility share (0..=1) per probe, kept across frames
    pub visibility: HashMap<VisKey, f64>,
    random: Cell<u64>,
}

impl World {
    pub fn new(seed: u64) -> World {
        World {
            nodes: Vec::new(),
            points: HashMap::new(),
            speeds: HashMap::new(),
            velocities: HashMap::new(),
            changed_at: HashMap::new(),
            age: 0.0,
            facing: Quat::default(),
            camera: V3::default(),
            body: Body::default(),
            cp_bodies: HashMap::new(),
            visibility: HashMap::new(),
            random: Cell::new(seed ^ 0x9e37_79b9_7f4a_7c15),
        }
    }

    /// The stage's turn since it faced `then`. The particles have had it already, so an operator that
    /// moves them by how far something went since the last step turns what it remembers by this
    /// first, or they would turn twice.
    pub fn turned_since(&self, then: Quat) -> Quat {
        if then == self.facing { Quat::default() } else { self.facing.then(then.back()) }
    }

    /// 0 to 1 (splitmix64).
    pub fn random(&self) -> f64 {
        let state = self.random.get().wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.random.set(state);
        let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Stops a system and all under it.
    pub fn stop(&mut self, system: usize, last_act: bool) {
        let node = &mut self.nodes[system];
        if !node.stopped {
            node.stopped = true;
            node.ended = last_act.then_some(node.age);
        }
        for child in node.children.clone() {
            self.stop(child, last_act);
        }
    }

    /// Plays a system and all under it from the beginning.
    pub fn play(&mut self, system: usize) {
        let node = &mut self.nodes[system];
        (node.waits, node.spent, node.stopped, node.ended) = (false, false, false, None);
        (node.start, node.rewind) = (node.age, true);
        for child in node.children.clone() {
            // one that waits has a parent of its own to play it
            if !self.nodes[child].waits {
                self.play(child);
            }
        }
    }

    /// Nothing is left of a system and all under it, and nothing more will come until it is played.
    pub fn over(&self, system: usize) -> bool {
        let node = &self.nodes[system];
        node.waits || node.spent && node.particles.is_empty() && node.children.iter().all(|&c| self.over(c))
    }

    fn lineage(&self, node: usize) -> impl Iterator<Item = &Node> {
        std::iter::successors(self.nodes.get(node), |n| n.parent.and_then(|p| self.nodes.get(p)))
    }
}

/// A system at work: the world it is in, and the step it takes.
pub struct Scope<'a> {
    pub world: &'a mut World,
    pub me: usize,
    /// seconds of the step, and how strong the function at work is
    pub dt: f64,
    pub strength: f64,
}

impl Scope<'_> {
    pub fn node(&self) -> &Node {
        &self.world.nodes[self.me]
    }
    pub fn random(&self) -> f64 {
        self.world.random()
    }
    pub fn between(&self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }
    pub fn in_box(&self, a: V3, b: V3) -> V3 {
        a.mix(b, v3(self.random(), self.random(), self.random()))
    }
    /// A direction, and how far from the middle a random point of a ball was.
    pub fn in_ball(&self) -> (V3, f64) {
        loop {
            let v = self.in_box(v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0));
            let squared = v.squared();
            if squared <= 1.0 && squared > 1e-8 {
                return (v.unit(), squared.cbrt());
            }
        }
    }

    fn given(&self, i: i32) -> Option<Place> {
        let own = self.world.lineage(self.me).find_map(|n| n.own.get(&i).or_else(|| n.given.get(&i)));
        own.or_else(|| self.world.points.get(&i)).copied()
    }
    /// A control point: the system's own, else its parent's, else the effect's, else its first.
    pub fn point(&self, i: i32) -> Place {
        self.given(i).or_else(|| self.world.points.get(&0).copied()).unwrap_or_default()
    }
    /// Whether a control point has been set explicitly on this system, a parent, or the effect.
    pub fn has_point(&self, i: i32) -> bool {
        self.given(i).is_some()
    }
    /// The value of a control point: nothing for one never given.
    pub fn worth(&self, i: i32) -> V3 {
        self.given(i).unwrap_or_default().at
    }
    pub fn move_point(&mut self, i: i32, at: V3) {
        let prev = self.given(i).map(|p| p.at);
        self.world.nodes[self.me].own.entry(i).or_default().at = at;
        if prev.is_some_and(|p| p.far(at) > 1e-6) {
            let now = self.world.age;
            self.world.changed_at.insert(i, now);
        }
    }
    /// Its value set, its turn kept.
    pub fn set_point(&mut self, i: i32, at: V3) {
        let prev = self.given(i).map(|p| p.at);
        let turn = self.point(i).turn;
        self.world.nodes[self.me].own.insert(i, Place { at, turn });
        if prev.is_some_and(|p| p.far(at) > 1e-6) {
            let now = self.world.age;
            self.world.changed_at.insert(i, now);
        }
    }
    pub fn turn_point(&mut self, i: i32, turn: Quat) {
        let at = self.point(i).at;
        self.world.nodes[self.me].own.entry(i).or_insert(placed(at)).turn = turn;
    }
    pub fn turned_by_parent(&self, i: i32) -> bool {
        self.node().turned.contains(&i)
    }
    /// The children of a group.
    pub fn children(&self, group: i32) -> Vec<usize> {
        let nodes = &self.world.nodes;
        self.node().children.iter().copied().filter(|&c| nodes[c].group == group).collect()
    }
    pub fn give_child(&mut self, child: usize, i: i32, at: V3, turn: Option<Quat>, keep: bool) {
        let node = &mut self.world.nodes[child];
        let point = node.own.entry(i).or_default();
        point.at = at;
        if let Some(turn) = turn {
            point.turn = turn;
            if keep && !node.turned.contains(&i) {
                node.turned.push(i);
            }
        }
    }
    /// The snapshot on a control point: the one furthest up the parents first, else the nearest of any.
    pub fn snapshot(&self, point: i32) -> Option<Rc<Snapshot>> {
        let line = || self.world.lineage(self.me);
        let on = line().filter_map(|n| n.snapshots.get(&point)).last();
        on.or_else(|| line().find_map(|n| n.snapshots.values().next())).cloned()
    }
    /// Where a point of a snapshot is: carried by its bones, or in a control point's space.
    pub fn on_snapshot(&self, snapshot: &Snapshot, i: usize, point: i32) -> V3 {
        self.on_snapshot_with(snapshot, i, point, false)
    }

    /// Where a point of a snapshot is, with rigid (single heaviest bone) or smooth skinning.
    pub fn on_snapshot_with(&self, snapshot: &Snapshot, i: usize, point: i32, rigid: bool) -> V3 {
        let p = &snapshot.points[i];
        let body = self.world.cp_bodies.get(&point).unwrap_or(&self.world.body);
        if p.weights.is_empty() {
            // points whose bones have no name are still the model's: the first control point is a hand
            // or an eye (the glow of Apocalypse Unbound's head)
            let whole = body.whole_model().filter(|_| !self.has_point(point));
            return whole.map_or_else(|| self.point(point).out(p.at), |(now, back)| through(now, through(back, p.at)));
        }
        body.held(snapshot, i, rigid)
    }

    /// The unit normal of a snapshot point in world space, if the point carries one.
    pub fn on_snapshot_normal(&self, snapshot: &Snapshot, i: usize, point: i32, rigid: bool) -> Option<V3> {
        let p = &snapshot.points[i];
        let n = p.normal.filter(|n| n.squared() > 0.0)?;
        let body = self.world.cp_bodies.get(&point).unwrap_or(&self.world.body);
        let way = if !p.weights.is_empty() {
            body.held_normal(snapshot, i, n, rigid)
        } else if let Some((now, back)) = body.whole_model().filter(|_| !self.has_point(point)) {
            turned(now, turned(back, n)).unit()
        } else {
            self.point(point).turn.turn(n).unit()
        };
        (way.squared() > 0.0).then_some(way)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bone_s_place_comes_back_out_of_its_matrix() {
        let turn = Quat::angles(0.4, 1.1, -0.6);
        let axes = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), UP].map(|a| turn.turn(a) * 2.0);
        let m: Rows =
            std::array::from_fn(|i| if i % 4 == 3 { [7.0, 8.0, 9.0][i / 4] } else { axes[i % 4].at(i / 4) as f32 });
        let got = place(&m);
        assert!(got.at.far(v3(7.0, 8.0, 9.0)) < 1e-6);
        assert!(got.forward().far(turn.turn(v3(1.0, 0.0, 0.0))) < 1e-6);
    }

    #[test]
    fn a_point_of_an_item_s_snapshot_is_carried_by_the_item_s_bones() {
        let at = |x: f32| [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let bones = |name: &str| HashMap::from([(name.to_string(), 0)]);
        let mut body = Body { bones: bones("leg"), stands: vec![at(5.0)], inverse: vec![at(-3.0)], ..Body::default() };
        let made_at = |x: f64| {
            let point = Point { at: v3(x, 0.0, 0.0), weights: vec![("leg".to_string(), 1.0)], ..Point::default() };
            Snapshot { points: vec![point], ..Snapshot::default() }
        };
        assert_eq!(body.held(&made_at(3.0), 0, false).x, 5.0);
        // the item's leg was made elsewhere, and stands where the hero's does
        body.worn = Some(Worn { bones: bones("leg"), stands: vec![at(5.0)], inverse: vec![at(-9.0)], reach: Some([[8.0, -1.0, -1.0], [10.0, 1.0, 1.0]]) });
        assert_eq!(body.held(&made_at(9.0), 0, false).x, 5.0);
        // a snapshot made before the item was moved
        assert_eq!(body.held(&made_at(3.0), 0, false).x, 5.0);
        // a bone only the hero has
        body.worn.as_mut().unwrap().bones = bones("other");
        assert_eq!(body.held(&made_at(3.0), 0, false).x, 5.0);
    }

    #[test]
    fn attributes_are_read_back_as_written() {
        let mut fields = Fields::default();
        for f in 0..=40 {
            if field::is_vector(f) {
                fields.put(f, v3(1.0, 2.0, f64::from(f)));
                assert_eq!(fields.vector(f).z, f64::from(f));
            } else {
                fields.set(f, f64::from(f) + 0.25);
            }
        }
        assert_eq!((fields.radius, fields.sequence, fields.number), (3.25, 9.0, 0.0));
    }
}
