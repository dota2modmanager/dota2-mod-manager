//! The particles of a dressed hero: each effect on what wears it, its control points where the file
//! puts them, its cards in the scene.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use mm_core::hero_abilities::{swapped_effect_path, AbilityEffect, ControlPoint, HeroAbility};
use mm_core::hero_preview_fx::PlannedFx;
use mm_core::loadout_sheet::loadout_sheet;
use mm_core::model_hitboxes::{surface_boxes, SurfaceBox};
use mm_core::particle_spec::{model_attachments_with, model_hitbox_sets_with, particle_def};
use mm_core::particle_surface::PICK_SET;
use serde_json::{Map, Value};

use crate::animation::Stand;
use crate::assembly::{Assembly, Files};
use crate::blob::Blob;
use crate::cards::Spot;
use crate::cable::Cable;
use crate::flock::{self, Carved, Flock};
use crate::gems::{gem_point, Gem};
use crate::floor::Floor;
use crate::lamps::{self, Lamp};
use crate::prop::{made, widened, Box3};
use crate::model::{Bone, Model};
use crate::particle::card::{renderers, Card};
use crate::particle::layer::Texture;
use crate::particle::math::{v3, Place, Quat, V3};
use crate::particle::sheet::Sheet;
use crate::particle::state::{place, through, Body, HitBox, Worn, MESH_SET};
use crate::particle::value::{Def, Reading};
use crate::particle::{Effect, VisibilityRequest};
use crate::pose::{joined, resting, rows, undone, Rows};
use crate::renderer::Probe;
use crate::scene::Scene;
use crate::{Renderer, Result};

/// The control points of a gem: its colour, and whether there is one.
const GEM: [i32; 2] = [15, 16];

/// One bone an attachment hangs on.
pub(crate) struct Influence {
    pub(crate) bone: String,
    pub(crate) at: Rows,
    pub(crate) weight: f64,
}

pub(crate) struct Attachment {
    pub(crate) name: String,
    pub(crate) influences: Vec<Influence>,
    pub(crate) unturned: bool,
}

/// What of a model the effects on it need.
#[derive(Default)]
pub struct Wearer {
    attachments: Vec<Attachment>,
    bones: HashMap<String, usize>,
    /// the way back from where each bone was when the model was made
    inverse: Vec<Rows>,
    /// how far its meshes reached then
    reach: Option<Box3>,
}

fn numbers<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let list: Vec<f32> = v.as_array()?.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
    list.try_into().ok()
}

fn vector(v: &Value) -> V3 {
    let [x, y, z] = numbers::<3>(v).unwrap_or_default().map(f64::from);
    v3(x, y, z)
}

pub(crate) fn attachment(v: &Value) -> Attachment {
    let influence = |(i, bone): (usize, &Value)| {
        let position = numbers(&v["offsets"][i]).unwrap_or_default();
        let rotation = numbers(&v["rotations"][i]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        Some(Influence {
            bone: bone.as_str()?.to_lowercase(),
            at: rows(&Stand { position, rotation, scale: 1.0 }),
            weight: v["weights"][i].as_f64().unwrap_or(if i == 0 { 1.0 } else { 0.0 }),
        })
    };
    Attachment {
        name: v["name"].as_str().unwrap_or_default().to_lowercase(),
        influences: v["bones"].as_array().into_iter().flatten().enumerate().filter_map(influence).collect(),
        unturned: v["ignoreRotation"].as_bool().unwrap_or(false),
    }
}

fn by_name(bones: &[Bone]) -> HashMap<String, usize> {
    bones.iter().enumerate().map(|(i, b)| (b.name.to_lowercase(), i)).collect()
}

impl Wearer {
    pub fn read(file: &[u8], model: &Model, mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> Wearer {
        Wearer {
            attachments: model_attachments_with(Some(file), &mut read).iter().map(attachment).collect(),
            bones: by_name(&model.bones),
            reach: made(&model.meshes),
            inverse: resting(&model.bones).iter().map(undone).collect(),
        }
    }
}

/// Everyone effects may be on: the hero, then the items.
pub struct Wearers<'a>(pub Vec<&'a Wearer>);

pub(crate) fn eval_attachment<'a>(a: &Attachment, bone: impl Fn(&str) -> Option<&'a Rows>) -> Option<Place> {
    let at = |i: &Influence| Some(place(&joined(bone(&i.bone)?, &i.at)));
    if a.influences.len() == 1 && !a.unturned {
        return at(&a.influences[0]);
    }
    let (mut sum, mut turn, mut total) = (V3::default(), [0.0; 4], 0.0);
    for (p, weight) in a.influences.iter().filter(|i| i.weight > 0.0).filter_map(|i| Some((at(i)?, i.weight))) {
        let along: f64 = turn.iter().zip(p.turn.0).map(|(a, b)| a * b).sum();
        let sign = if along < 0.0 { -weight } else { weight };
        sum += p.at * weight;
        turn.iter_mut().zip(p.turn.0).for_each(|(a, b)| *a += b * sign);
        total += weight;
    }
    if total <= 0.0 {
        return at(a.influences.first()?);
    }
    let turn = if a.unturned { Quat::default() } else { Quat(turn).unit() };
    Some(Place { at: sum * (1.0 / total), turn })
}

impl Wearers<'_> {
    /// Where an attachment is now. `by` is who wears the effect; a bone the hero has and the item
    /// does not is the hero's.
    fn attached(&self, stands: &[Vec<Rows>], name: &str, by: usize, entity: &str) -> Option<Place> {
        let named = |i: usize| Some((i, self.0.get(i)?.attachments.iter().find(|a| a.name == name)?));
        let (owner, a) = match entity {
            "parent" => named(0),
            "self_with_wearables" => named(by).or_else(|| (1..self.0.len()).find_map(named)).or_else(|| named(0)),
            _ => named(by).or_else(|| named(0)),
        }?;
        eval_attachment(a, |bn| {
            let of = |i: usize| stands.get(i)?.get(*self.0.get(i)?.bones.get(bn)?);
            of(owner).or_else(|| of(0))
        })
    }
}

/// What a file says of where one of its control points is.
struct Driver {
    point: i32,
    kind: String,
    attachment: String,
    entity: String,
    offset: V3,
    /// Where it was when the effect began, for one that stays there.
    fixed: Option<Option<Place>>,
}

impl Driver {
    fn read(v: &Value) -> Driver {
        let text = |key: &str| v[key].as_str().unwrap_or_default();
        let (named, attachment) = (text("m_iAttachType").to_uppercase(), text("m_attachmentName").to_lowercase());
        let kind = match named.as_str() {
            "" if attachment.is_empty() => "ABSORIGIN_FOLLOW",
            "" => "POINT_FOLLOW",
            named => named.strip_prefix("PATTACH_").unwrap_or(named),
        };
        Driver {
            point: v["m_iControlPoint"].as_i64().unwrap_or(0) as i32,
            kind: kind.into(),
            attachment,
            entity: text("m_entityName").into(),
            offset: vector(&v["m_vecOffset"]),
            fixed: None,
        }
    }

    /// On an attachment it names, not on the model's origin.
    fn hangs(&self) -> bool {
        !self.attachment.is_empty() && (self.kind.contains("POINT") || self.kind.contains("CENTER"))
    }

    /// Where it is now; None when what it names is nowhere.
    fn now(&self, all: &Wearers, stands: &[Vec<Rows>], by: usize, origin: Place) -> Option<Place> {
        if self.kind == "WORLDORIGIN" {
            // often a value, not a place, so the hero's turn is not for it
            return Some(Place { at: origin.at + self.offset, ..origin });
        }
        let at = if self.hangs() { all.attached(stands, &self.attachment, by, &self.entity)? } else { origin };
        Some(Place { at: at.at + at.turn.turn(self.offset), ..at })
    }

    fn place(&mut self, all: &Wearers, stands: &[Vec<Rows>], by: usize, origin: Place) -> Option<Place> {
        if self.kind.contains("FOLLOW") || self.kind == "WORLDORIGIN" {
            return self.now(all, stands, by, origin);
        }
        if self.fixed.is_none() {
            self.fixed = Some(self.now(all, stands, by, origin));
        }
        self.fixed.flatten()
    }
}

/// The control points a system's file sets up for being looked at.
fn drivers(tree: &Map<String, Value>) -> Vec<Driver> {
    let all = || tree.get("m_controlPointConfigurations").and_then(Value::as_array).into_iter().flatten();
    let wanted = all().find(|c| c["m_name"] == "preview").or_else(|| all().next());
    wanted.and_then(|c| c["m_drivers"].as_array()).into_iter().flatten().map(Driver::read).collect()
}

/// Whether `wearer` has a point the effect hangs on; None for an effect that names no point.
pub(crate) fn hangs_on(def: &Value, wearer: &Wearer) -> Option<bool> {
    let mut named = drivers(def["tree"].as_object()?).into_iter().filter(Driver::hangs).peekable();
    named.peek()?;
    Some(named.any(|d| wearer.attachments.iter().any(|a| a.name == d.attachment)))
}

struct Drawn {
    system: usize,
    card: Card,
    spot: Option<Spot>,
}

struct Running {
    effect: Effect,
    /// Who wears it, the hero first.
    by: usize,
    drivers: Vec<Driver>,
    /// The points children have of their own, by system.
    children: Vec<(usize, Vec<Driver>)>,
    cards: Vec<Drawn>,
    /// Those that are models, by system.
    flocks: Vec<(usize, Flock)>,
    /// Those strung on a tube, by system.
    cables: Vec<(usize, Cable)>,
    /// Those that melt together, by system.
    blobs: Vec<(usize, Blob)>,
    /// Those that light what is round them, by system.
    lamps: Vec<(usize, Lamp)>,
    /// Those that lie on the floor, by system.
    floors: Vec<(usize, Floor)>,
    /// The colour of the gem it goes by.
    gem: Option<[f64; 3]>,
    /// Where one placed on the map stands (its point 0), in place of the hero's origin.
    placed: Option<Place>,
    /// Where the attachments of the model a placed one is on stand, by name: its points follow them.
    marks: HashMap<String, Place>,
    /// Whether it runs and is drawn: a map's effect far from the camera is neither.
    active: bool,
    /// Taken away, near or not.
    off: bool,
    /// The moment of a clip that starts it; None for one that is there all along.
    cue: Option<Waiting>,
    /// An ability's effect, started at its cast moment with synthetic control points.
    ability: Option<AbilityCue>,
    /// Whether it has run since it was made or came back into view, so it is not seen starting.
    warm: bool,
}

/// A moment of a clip of the one who wears an effect.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub clip: String,
    /// Seconds into the clip.
    pub at: f32,
    /// How long the clip is, for one that goes round.
    pub round: Option<f32>,
    /// Seconds into the clip when the effect ends, if the clip says so.
    pub until: Option<f32>,
    /// The effect ends when the clip does.
    pub ends: bool,
}

/// What a wearer plays now, and how long it has.
pub(crate) type Playing<'a> = Option<(&'a str, f32)>;

impl Moment {
    /// How many times it has come by now, while its clip plays.
    fn come(&self, now: Playing) -> Option<i64> {
        let (_, seconds) = now.filter(|(clip, _)| *clip == self.clip)?;
        let since = seconds - self.at;
        Some(match self.round.filter(|r| *r > 0.0) {
            _ if since < 0.0 => 0,
            Some(round) => 1 + (since / round) as i64,
            None => 1,
        })
    }
}

impl Moment {
    /// Whether the clip is where it stops the effect.
    fn past(&self, now: Playing) -> bool {
        let Some((_, seconds)) = now.filter(|(clip, _)| *clip == self.clip) else { return false };
        let within = self.round.filter(|r| *r > 0.0).map_or(seconds, |r| seconds % r);
        self.until.is_some_and(|until| within >= until)
    }
}

/// An effect kept for its moment.
struct Waiting {
    moment: Moment,
    /// How many times the moment had come at the last look; None while another clip played.
    come: Option<i64>,
    def: Value,
    lengths: HashMap<String, Vec<f64>>,
}

/// Distance in Dota units to the invisible target to the hero's right.
const ABILITY_TARGET_DIST: f64 = 155.0;

/// An ability particle system spawned at `spec.moment` with synthetic control points.
struct AbilityCue {
    spec: AbilityEffect,
    directional: bool,
    fired: bool,
    last_time: f32,
    def: Value,
    lengths: HashMap<String, Vec<f64>>,
}

fn resolve_ability_cp(
    cp: &ControlPoint,
    origin: Place,
    cast_dir: V3,
    all: &Wearers,
    stands: &[Vec<Rows>],
    elapsed: f64,
    travel: f32,
) -> Place {
    let cast_turn = origin.turn;
    match cp {
        ControlPoint::Hero(Some(att)) => {
            let at = all
                .attached(stands, &att.to_lowercase(), 0, "self_with_wearables")
                .map_or(origin.at + v3(0.0, 0.0, 70.0), |p| p.at);
            Place { at, turn: cast_turn }
        }
        ControlPoint::Hero(None) => Place { at: origin.at + v3(0.0, 0.0, 65.0), turn: cast_turn },
        ControlPoint::HeroGround => Place { at: origin.at, turn: cast_turn },
        ControlPoint::Target { z } => {
            Place { at: origin.at + cast_dir * ABILITY_TARGET_DIST + v3(0.0, 0.0, f64::from(*z)), turn: cast_turn }
        }
        ControlPoint::Travelling { z } => {
            let t = if travel > 0.0 { (elapsed / f64::from(travel)).clamp(0.0, 1.0) } else { 1.0 };
            let start = origin.at + v3(0.0, 0.0, f64::from(*z));
            let end = origin.at + cast_dir * ABILITY_TARGET_DIST + v3(0.0, 0.0, f64::from(*z));
            Place { at: start.lerp(end, t), turn: cast_turn }
        }
        ControlPoint::Forward { distance, z } => {
            Place { at: origin.at + cast_dir * f64::from(*distance) + v3(0.0, 0.0, f64::from(*z)), turn: cast_turn }
        }
        ControlPoint::SkyAboveTarget { height } => Place {
            at: origin.at + cast_dir * ABILITY_TARGET_DIST + v3(0.0, 0.0, f64::from(*height)),
            turn: cast_turn,
        },
        ControlPoint::Velocity { speed } => Place { at: cast_dir * f64::from(*speed), turn: Quat::default() },
        ControlPoint::Vector(v) => Place { at: v3(f64::from(v[0]), f64::from(v[1]), f64::from(v[2])), turn: Quat::default() },
    }
}

impl Running {
    fn respawn(&mut self, def: &Value, lengths: &HashMap<String, Vec<f64>>) {
        let mut fresh = Effect::read(def, &|t| lengths.get(t).cloned().unwrap_or_default(), 1);
        fresh.world.camera = self.effect.world.camera;
        std::mem::swap(&mut fresh.world.body, &mut self.effect.world.body);
        for (new, old) in fresh.world.nodes.iter_mut().zip(&mut self.effect.world.nodes) {
            new.model_sampler = old.model_sampler.take();
        }
        self.effect = fresh;
        self.drivers.iter_mut().chain(self.children.iter_mut().flat_map(|c| &mut c.1)).for_each(|d| d.fixed = None);
        self.active = true;
    }

    /// Starts it when its moment comes, and ends it with its clip if it is to end so.
    fn hear(&mut self, plays: &[Playing]) {
        let Some(cue) = &mut self.cue else { return };
        let now = plays.get(self.by).copied().flatten();
        let come = cue.moment.come(now);
        let before = std::mem::replace(&mut cue.come, come);
        if come.is_some_and(|n| n > 0 && before.unwrap_or(0) != n) {
            let def = cue.def.clone();
            let lengths = cue.lengths.clone();
            self.respawn(&def, &lengths);
        } else if (come.is_none() && before.is_some() && cue.moment.ends) || cue.moment.past(now) {
            self.effect.stop();
        }
    }

    /// Starts, stops or resets an ability effect according to `ability_time` (seconds into the cycle).
    fn hear_ability(&mut self, ability_time: Option<f32>) {
        let Some(ab) = &mut self.ability else { return };
        let Some(t) = ability_time else {
            if self.active {
                self.effect.stop();
                self.active = false;
            }
            ab.fired = false;
            ab.last_time = -1.0;
            return;
        };
        if t < ab.last_time {
            ab.fired = false;
            self.active = false;
        }
        ab.last_time = t;
        if !ab.fired && t >= ab.spec.moment {
            ab.fired = true;
            let def = ab.def.clone();
            let lengths = ab.lengths.clone();
            self.respawn(&def, &lengths);
        } else if ab.fired && ab.spec.until.is_some_and(|u| t >= u) {
            self.effect.stop();
        }
    }
}

/// The effects of everything worn.
#[derive(Default)]
pub struct Effects {
    running: Vec<Running>,
    /// Why some renderers draw nothing, and how many of each there are.
    pub undrawn: BTreeMap<String, usize>,
    /// The cards of the one being filled.
    cards: Vec<u8>,
    /// How far the stage was turned at the last update, in radians.
    turned: f64,
    /// The effects drawn together, each list one effect's copies (the map's: a flame on every
    /// lamp), which share one draw for each of their renderers; empty for each drawn alone.
    groups: Vec<Vec<usize>>,
    /// The cards of a group, put together.
    joined: Vec<u8>,
    /// The buffer of the scene that takes the lights; None where nothing is lit.
    pub(crate) lamps: Option<usize>,
}

/// The pixel-visibility probes asked for across all effects in one frame.
pub(crate) struct VisibilityPlan {
    per_effect: Vec<Vec<VisibilityRequest>>,
    pub probes: Vec<Probe>,
    /// True when at least one probe has never received an answer yet.
    pub first: bool,
}

/// What a scene or a renderer takes for one card: how many, then its buffers.
struct Filled<'a> {
    spot: Spot,
    count: u32,
    cards: &'a [u8],
    pixel: &'a [u8],
    vertex: &'a [u8],
}

/// The model particles are born on, as it was made.
pub fn body(file: &[u8], bones: &[Bone]) -> Body {
    body_with(file, bones, |_: &str| None)
}

/// The model particles are born on, reading external `.vmesh_c` files when it has no embedded MDAT.
pub fn body_with(file: &[u8], bones: &[Bone], mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> Body {
    let joints: Vec<_> = (0..bones.len()).filter(|&i| bones[i].name.ends_with("_JNT")).collect();
    let hitbox = |v: &Value| {
        Some(HitBox { bone: v["bone"].as_str()?.into(), min: vector(&v["min"]), max: vector(&v["max"]) })
    };
    let sets = model_hitbox_sets_with(Some(file), &mut read);
    let set = |(name, boxes): (&String, &Value)| {
        (name.clone(), boxes.as_array().into_iter().flatten().filter_map(hitbox).collect())
    };
    let stands = resting(bones);
    Body {
        worn: None,
        bones: by_name(bones),
        joints: if joints.is_empty() { (0..bones.len()).collect() } else { joints },
        inverse: stands.iter().map(undone).collect(),
        stands,
        hitboxes: sets.as_object().into_iter().flatten().map(set).collect(),
        ..Body::default()
    }
}

/// Whether the effect's own point is on the hero and not on the item it came with.
fn on_hero(def: &Value) -> bool {
    let Some(tree) = def["tree"].as_object() else { return false };
    drivers(tree).iter().any(|d| d.point == 0 && d.entity == "parent")
}

/// The hitbox sets a system and its children name that are made from a model's surface.
fn surface_sets(def: &Value, out: &mut BTreeSet<String>) {
    for op in ["m_Initializers", "m_Operators"].iter().filter_map(|k| def["tree"][k].as_array()).flatten() {
        if op["m_bUseMesh"] == true {
            out.insert(MESH_SET.into());
        }
        if let Some(set) = op["m_HitboxSetName"].as_str().filter(|n| n.starts_with(PICK_SET)) {
            out.insert(set.to_lowercase());
        }
    }
    def["children"].as_array().into_iter().flatten().for_each(|c| surface_sets(c, out));
}

/// Makes ready a model for the effect `def`: `body` is the hero's, `item` the one that wears it, as
/// its file and what is known of it.
pub(crate) fn fitted(
    mut body: Body,
    hero: (&[u8], &Wearer),
    item: Option<(&[u8], &[Bone], &Wearer)>,
    def: &Value,
    mut read: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Body {
    let (mut file, mut of) = hero;
    let mut before = 0;
    if let Some((own, bones, wearer)) = item {
        body.worn = Some(Worn {
            bones: wearer.bones.clone(),
            inverse: wearer.inverse.clone(),
            reach: wearer.reach,
            stands: Vec::new(),
        });
        if !on_hero(def) {
            let made = body_with(own, bones, &mut read);
            before = body.inverse.len();
            body.joints = made.joints.iter().map(|i| i + before).collect();
            body.hitboxes = made.hitboxes;
            body.on_item = true;
            (file, of) = (own, wearer);
        }
    }
    if let Some([least, most]) = of.reach {
        let [least, most] = [least, most].map(|v| V3::of(|i| f64::from(v[i])));
        let middle = (least + most) * 0.5;
        // the bone in the middle of it carries the whole
        let near = |back: &Rows| through(&undone(back), V3::default()).far(middle);
        let bone = (0..of.inverse.len()).min_by(|&a, &b| near(&of.inverse[a]).total_cmp(&near(&of.inverse[b])));
        body.whole = bone.map(|i| (i + before, least, most));
    }
    let mut sets = BTreeSet::new();
    surface_sets(def, &mut sets);
    sets.retain(|set| !body.hitboxes.contains_key(set));
    if !sets.is_empty() {
        let boxes = surface_boxes(file).unwrap_or_default();
        for set in sets.into_iter().filter(|_| !boxes.is_empty()) {
            let made = |b: &SurfaceBox| HitBox { bone: b.bone.clone(), min: V3::of(|i| b.min[i]), max: V3::of(|i| b.max[i]) };
            body.hitboxes.insert(set, boxes.iter().map(made).collect());
        }
    }
    body
}

impl Effects {
    /// `planned` says who wears each effect, the hero 0; `body` makes the hero's model as it was
    /// made. `moments` says of each what starts it, nothing for one there all along. With `split` the children of an item's effect have control points of their own.
    pub fn read(
        files: &Files,
        planned: &[(usize, &PlannedFx)],
        moments: &[Option<Moment>],
        body: &dyn Fn(usize, &Value) -> Body,
        wearer_models: &[&str],
        split: bool,
        gems: &[Gem],
    ) -> Effects {
        let sheets: RefCell<HashMap<String, Sheet>> = RefCell::default();
        let sheet = |texture: &str| {
            let read = || Sheet::read(&loadout_sheet((files.game)(&format!("{texture}_c")).as_deref()));
            sheets.borrow_mut().entry(texture.to_string()).or_insert_with(read).clone()
        };
        let mut models: HashMap<String, Option<Rc<Carved>>> = HashMap::new();
        let mut carved = |path: &str| {
            models.entry(path.to_string()).or_insert_with(|| Carved::read(files, path).map(Rc::new)).clone()
        };
        let mut out = Effects::default();
        for (i, (by, fx)) in planned.iter().enumerate() {
            let asked: RefCell<HashMap<String, Vec<f64>>> = RefCell::default();
            let lengths = |texture: &str| {
                asked.borrow_mut().entry(texture.to_string()).or_insert_with(|| sheet(texture).lengths()).clone()
            };
            let mut effect = Effect::read(&fx.def, &lengths, i as u64 + 1);
            effect.world.body = body(*by, &fx.def);
            let count = effect.systems().count();
            let root_drivers = if count > 0 { drivers(effect.tree(0)) } else { Vec::new() };
            let (mut cards, mut flocks) = (Vec::new(), Vec::new());
            let (mut cables, mut blobs, mut lamps, mut floors) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for system in 0..count {
                let sys_drivers = if system > 0 { drivers(effect.tree(system)) } else { Vec::new() };
                let cp_model_path = |cp: i32| -> Option<&str> {
                    let drv = sys_drivers.iter().chain(&root_drivers).find(|d| d.point == cp);
                    let path = match drv.map(|d| d.entity.as_str()) {
                        Some("parent") => wearer_models.first().copied(),
                        Some("self" | "self_with_wearables" | "") => {
                            wearer_models.get(*by).or_else(|| wearer_models.first()).copied()
                        }
                        None if cp == 0 => wearer_models.get(*by).or_else(|| wearer_models.first()).copied(),
                        _ => None,
                    };
                    path.filter(|p| !p.is_empty())
                };
                let reading = Reading::default();
                for map in renderers(effect.tree(system)) {
                    let d = Def { map, reading: &reading };
                    if d.class() == "C_OP_RenderModels" {
                        match Flock::read_with(&d, &mut carved, &cp_model_path) {
                            _ if d.off() => {}
                            Ok(flock) => flocks.push((system, flock)),
                            Err(why) => *out.undrawn.entry(why.into()).or_default() += 1,
                        }
                        continue;
                    }
                    if d.class() == "C_OP_RenderCables" {
                        match Cable::read(&d) {
                            _ if d.off() => {}
                            Ok(cable) => cables.push((system, cable)),
                            Err(why) => *out.undrawn.entry(why.into()).or_default() += 1,
                        }
                        continue;
                    }
                    if d.class() == "C_OP_RenderBlobs" {
                        match Blob::read(&d) {
                            _ if d.off() => {}
                            Ok(blob) => blobs.push((system, blob)),
                            Err(why) => *out.undrawn.entry(why.into()).or_default() += 1,
                        }
                        continue;
                    }
                    if d.class() == "C_OP_RenderProjected" {
                        floors.extend(Floor::read(&d).filter(|_| !d.off()).map(|floor| (system, floor)));
                        continue;
                    }
                    if d.class() == "C_OP_RenderDeferredLight" {
                        if !d.off() {
                            lamps.push((system, Lamp::read(&d)));
                        }
                        continue;
                    }
                    match Card::read(&d) {
                        Some(Ok(mut card)) => {
                            let sheeted = card.takes_sheets();
                            for l in card.layers.iter_mut().filter(|_| sheeted) {
                                if let Texture::File(name) = &l.texture {
                                    l.sheet = sheet(name);
                                }
                            }
                            cards.push(Drawn { system, card, spot: None });
                        }
                        Some(Err(why)) => *out.undrawn.entry(why.into()).or_default() += 1,
                        None => {}
                    }
                }
            }
            for (system, flock) in &flocks {
                effect.world.nodes[*system].model_sampler.get_or_insert_with(|| flock.sampler());
            }
            let own = |system| {
                let mut own = drivers(effect.tree(system));
                own.retain(|d| d.hangs() && !GEM.contains(&d.point));
                (system, own)
            };
            let children = if split && *by > 0 { (1..count).map(own).collect() } else { Vec::new() };
            let drivers = root_drivers;
            let gem = fx.def["path"].as_str().and_then(|path| gem_point(gems, path));
            let cue = moments.get(i).cloned().flatten().map(|moment| Waiting {
                moment,
                come: None,
                def: fx.def.clone(),
                lengths: asked.into_inner(),
            });
            let (placed, marks, active, off, warm) = (None, HashMap::new(), cue.is_none(), false, true);
            let running = Running {
                effect, by: *by, drivers, children, cards, flocks, cables, blobs, lamps, floors, gem, placed, marks, active, off, cue, ability: None, warm,
            };
            out.running.push(running);
        }
        out
    }

    /// Loads one chosen ability's particle effects on demand (resolving cosmetic swaps from
    /// `swaps`) and appends them to this set, inactive until `ability_time` reaches their moment.
    pub fn add_ability(
        &mut self,
        files: &Files,
        ability: &HeroAbility,
        swaps: &HashMap<String, String>,
        body: &dyn Fn(usize, &Value) -> Body,
        wearer_models: &[&str],
        gems: &[Gem],
    ) {
        if ability.effects.is_empty() {
            return;
        }
        let mut read = |path: &str| {
            let lower = path.to_lowercase();
            if let Some(stem) = lower.strip_suffix("_c") {
                if let Some(rep) = swaps.get(stem) {
                    if let Some(bytes) = (files.game)(&format!("{rep}_c")) {
                        return Some(bytes);
                    }
                }
            }
            (files.game)(path)
        };
        let mut planned: Vec<(AbilityEffect, PlannedFx)> = Vec::new();
        let mut budget: i64 = 512;
        for spec in &ability.effects {
            let path = swapped_effect_path(&spec.path, swaps);
            if let Some(def) = particle_def(&mut read, path, &mut budget, 0, &HashMap::new()) {
                planned.push((spec.clone(), PlannedFx { part: -1, def }));
            }
        }
        if planned.is_empty() {
            return;
        }
        let refs: Vec<(usize, &PlannedFx)> = planned.iter().map(|(_, fx)| (0usize, fx)).collect();
        let moments: Vec<Option<Moment>> = vec![None; refs.len()];
        let built = Effects::read(files, &refs, &moments, body, wearer_models, false, gems);
        for (why, n) in built.undrawn {
            *self.undrawn.entry(why).or_default() += n;
        }
        let sheets: RefCell<HashMap<String, Sheet>> = RefCell::default();
        let sheet = |texture: &str| {
            let read = || Sheet::read(&loadout_sheet((files.game)(&format!("{texture}_c")).as_deref()));
            sheets.borrow_mut().entry(texture.to_string()).or_insert_with(read).clone()
        };
        for (mut r, (spec, fx)) in built.running.into_iter().zip(planned) {
            let mut lengths = HashMap::new();
            for drawn in &r.cards {
                for l in &drawn.card.layers {
                    if let Texture::File(name) = &l.texture {
                        lengths.entry(name.clone()).or_insert_with(|| sheet(name).lengths());
                    }
                }
            }
            r.active = false;
            r.ability = Some(AbilityCue {
                spec,
                directional: ability.directional,
                fired: false,
                last_time: -1.0,
                def: fx.def,
                lengths,
            });
            self.running.push(r);
        }
    }

    /// Deactivates any loaded ability effects without rebuilding the scene.
    pub(crate) fn clear_abilities(&mut self) {
        for r in &mut self.running {
            if let Some(ab) = &mut r.ability {
                r.effect.stop();
                r.active = false;
                ab.fired = false;
                ab.last_time = -1.0;
            }
        }
    }

    /// How far the particles reach now.
    pub fn reach(&self) -> Option<Box3> {
        let all = self.running.iter().flat_map(|r| r.effect.systems()).flat_map(|(_, node)| &node.particles);
        all.filter(|p| p.now.alpha > 0.02).fold(None, |all, p| {
            let at = p.now.pos;
            // a glow spreads far past what is seen of it
            widened(all, [at.x, at.y, at.z].map(|v| v as f32), p.now.radius as f32 * 0.6)
        })
    }

    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// Whether any of them lights what is round it.
    pub(crate) fn lights(&self) -> bool {
        self.running.iter().any(|r| !r.lamps.is_empty())
    }

    /// Whether any of them lies on the floor.
    pub(crate) fn on_floor(&self) -> bool {
        self.running.iter().any(|r| !r.floors.is_empty())
    }

    /// Gives those that lie on the floor their place in the scene.
    pub(crate) fn lay_floors(&mut self, a: &mut Assembly) {
        for (_, floor) in self.running.iter_mut().flat_map(|r| &mut r.floors) {
            if let Err(why) = a.lay(floor) {
                *self.undrawn.entry(why.into()).or_default() += 1;
            }
        }
    }

    /// What lies on the floor now, by its buffer.
    fn laid(&mut self) -> Vec<(usize, Vec<u8>)> {
        let mut out = Vec::new();
        for r in &mut self.running {
            for (system, floor) in &r.floors {
                let Some((buffer, head)) = floor.place else { continue };
                r.effect.ask(*system, |particles, s| {
                    out.push((buffer, floor.fill(if r.active { particles } else { &[] }, s, head)));
                });
            }
        }
        out
    }

    /// The buffer of the lights and what goes into it now.
    fn lit(&mut self) -> Option<(usize, Vec<u8>)> {
        let buffer = self.lamps?;
        let mut all = Vec::new();
        for r in self.running.iter_mut().filter(|r| r.active) {
            for (system, lamp) in &r.lamps {
                r.effect.ask(*system, |particles, s| lamp.fill(particles, s, &mut all));
            }
        }
        Some((buffer, lamps::bytes(&mut all)))
    }

    /// How many particles there are now.
    pub fn count(&self) -> usize {
        self.running.iter().map(|r| r.effect.count()).sum()
    }

    /// Gives every card its place in the scene. One that cannot be drawn is left out and counted.
    /// Draws the copies of an effect together: `keys` names each effect, the same name for its
    /// copies. Before assemble.
    pub fn group_alike(&mut self, keys: &[String]) {
        let mut by: HashMap<&str, usize> = HashMap::new();
        self.groups.clear();
        for (i, key) in keys.iter().enumerate().take(self.running.len()) {
            let alike = |g: &Vec<usize>| self.running[g[0]].cards.len() == self.running[i].cards.len();
            match by.get(key.as_str()).copied().filter(|&g| alike(&self.groups[g])) {
                Some(g) => self.groups[g].push(i),
                None => {
                    by.insert(key, self.groups.len());
                    self.groups.push(vec![i]);
                }
            }
        }
    }

    pub(crate) fn assemble(&mut self, a: &mut Assembly) {
        let groups: Vec<Vec<usize>> = if self.groups.is_empty() {
            (0..self.running.len()).map(|i| vec![i]).collect()
        } else {
            self.groups.clone()
        };
        for g in &groups {
            for k in 0..self.running[g[0]].cards.len() {
                let room: usize = g.iter().map(|&i| self.running[i].effect.world.nodes[self.running[i].cards[k].system].max).sum();
                match a.card(&self.running[g[0]].cards[k].card, room) {
                    Ok(spot) => g.iter().for_each(|&i| self.running[i].cards[k].spot = Some(spot)),
                    Err(e) => *self.undrawn.entry(e.to_string()).or_default() += 1,
                }
            }
        }
        for running in &mut self.running {
            for (system, flock) in &mut running.flocks {
                let room = running.effect.world.nodes[*system].max;
                if let Err(e) = flock.assemble(a, room) {
                    *self.undrawn.entry(e.to_string()).or_default() += 1;
                }
            }
            for (system, cable) in &mut running.cables {
                let room = running.effect.world.nodes[*system].max;
                if let Err(e) = cable.assemble(a, room) {
                    *self.undrawn.entry(e.to_string()).or_default() += 1;
                }
            }
            for (system, blob) in &mut running.blobs {
                let room = running.effect.world.nodes[*system].max;
                if let Err(e) = blob.assemble(a, room) {
                    *self.undrawn.entry(e.to_string()).or_default() += 1;
                }
            }
        }
    }

    /// Stands the `i`th where the map placed it: at `at` (inches), turned by the game's pitch, yaw
    /// and roll in degrees.
    pub fn place(&mut self, i: usize, at: [f64; 3], turn: [f64; 3]) {
        let [p, y, rl] = turn.map(f64::to_radians);
        self.place_at(i, Place { at: v3(at[0], at[1], at[2]), turn: Quat::angles(p, y, rl) }, HashMap::new());
    }

    /// Stands the `i`th at a place of the world, its points on a model's attachments (`marks`, where
    /// each stands in the world) as its drivers name them.
    pub fn place_at(&mut self, i: usize, at: Place, marks: HashMap<String, Place>) {
        if let Some(r) = self.running.get_mut(i) {
            r.placed = Some(at);
            r.marks = marks;
            r.warm = false;
        }
    }

    /// Goes on by a time for the map's placed effects: those `near` says are close run and are
    /// drawn, the rest wait undrawn. One that comes into view first runs `warm_up` seconds, as the
    /// game's have been running all along.
    pub fn update_placed(&mut self, seconds: f64, near: impl Fn([f64; 3]) -> bool, warm_up: f64) {
        const STEP: f64 = 1.0 / 15.0;
        for r in &mut self.running {
            let Some(at) = r.placed else { continue };
            r.active = !r.off && near([at.at.x, at.at.y, at.at.z]);
            if !r.active {
                r.warm = false;
                continue;
            }
            let world = &mut r.effect.world;
            world.points.clear();
            world.points.insert(0, at);
            for d in &r.drivers {
                world.points.insert(d.point, r.marks.get(&d.attachment).copied().unwrap_or(at));
            }
            if !r.warm {
                r.warm = true;
                let mut left = warm_up;
                while left > 0.0 {
                    r.effect.update(STEP.min(left));
                    left -= STEP;
                }
            }
            r.effect.update(seconds);
        }
    }

    /// Takes the `i`th away, or brings it back.
    pub fn set_off(&mut self, i: usize, off: bool) {
        if let Some(r) = self.running.get_mut(i) {
            r.off = off;
        }
    }

    /// How many effects there are.
    pub fn len(&self) -> usize {
        self.running.len()
    }

    /// How many of the effects run now.
    pub fn active(&self) -> usize {
        self.running.iter().filter(|r| r.active).count()
    }

    /// Updates the camera position read by `PVEC_TYPE_CLOSEST_CAMERA_POSITION`.
    pub fn set_camera(&mut self, at: [f32; 3]) {
        let pos = v3(f64::from(at[0]), f64::from(at[1]), f64::from(at[2]));
        for r in &mut self.running {
            r.effect.world.camera = pos;
        }
    }

    /// Collects the distinct occlusion probes needed by assembled cards across all effects.
    pub(crate) fn visibility_plan(&mut self) -> VisibilityPlan {
        let mut per_effect = Vec::with_capacity(self.running.len());
        let mut probes = Vec::new();
        let mut first = false;
        for r in &mut self.running {
            let reqs = r
                .effect
                .visibility_requests(r.cards.iter().filter(|d| d.spot.is_some()).map(|d| (d.system, &d.card)));
            if r.effect.has_unanswered_visibility(&reqs) {
                first = true;
            }
            probes.extend(reqs.iter().map(|q| Probe { center: q.at, radius: q.radius }));
            per_effect.push(reqs);
        }
        VisibilityPlan { per_effect, probes, first }
    }

    /// Feeds measured visible shares back into each effect's smoothed visibility state.
    pub(crate) fn apply_visibility(&mut self, plan: &VisibilityPlan, shares: &[f64], dt: f64) {
        let mut at = 0;
        for (r, reqs) in self.running.iter_mut().zip(&plan.per_effect) {
            let end = (at + reqs.len()).min(shares.len());
            r.effect.apply_visibility(reqs, &shares[at..end], dt);
            at = end;
        }
    }

    /// Clears cached shares so the next measured frame jumps straight to its answers.
    pub(crate) fn clear_visibility(&mut self) {
        for r in &mut self.running {
            r.effect.clear_visibility();
        }
    }

    /// Goes on by a time. `stands` are everyone's bones on the stage, the hero's first, and `root` is
    /// where the hero's origin is.
    /// The clips begin anew: every moment of them is still to come.
    pub(crate) fn start_over(&mut self) {
        for r in &mut self.running {
            if let Some(ab) = &mut r.ability {
                ab.fired = false;
                ab.last_time = -1.0;
                r.active = false;
                continue;
            }
            let Some(cue) = &mut r.cue else { continue };
            if cue.come.take().is_some() && cue.moment.ends {
                r.effect.stop();
            }
        }
    }

    pub(crate) fn update_with_ability(
        &mut self,
        seconds: f64,
        all: &Wearers,
        stands: &[Vec<Rows>],
        root: &Rows,
        plays: &[Playing],
        ability_time: Option<f32>,
    ) {
        let origin = place(root);
        let angle = f64::from(root[4]).atan2(f64::from(root[0]));
        let by = (angle - self.turned + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        self.turned = angle;
        for r in &mut self.running {
            r.hear(plays);
            r.hear_ability(ability_time);
            if !r.active {
                continue;
            }
            if by != 0.0 {
                r.effect.turn_stage(by);
            }
            let world = &mut r.effect.world;
            world.points.clear();
            world.points.insert(0, origin);
            for i in GEM {
                world.points.insert(i, Place::default());
            }
            let (mut lost, mut anchor) = (Vec::new(), None);
            for d in &mut r.drivers {
                let Some(at) = d.place(all, stands, r.by, origin) else {
                    lost.push(d.point);
                    continue;
                };
                world.points.insert(d.point, at);
                if d.hangs() && (d.point == 0 || anchor.is_none()) {
                    anchor = Some(at);
                }
            }
            // the game puts one whose attachment the hero has not at his origin; on a thing shown
            // alone it is near the one that is somewhere, or a rope would stretch across the scene
            let lone = all.0.len() == 1;
            if let Some(at) = anchor {
                world.points.extend(lost.into_iter().map(|i| (i, if lone { at } else { origin })));
            }
            if let Some(ab) = &r.ability {
                let cast_dir = if ab.directional {
                    origin.turn.turn(v3(1.0, 0.0, 0.0))
                } else {
                    origin.turn.turn(v3(0.0, 1.0, 0.0))
                };
                let elapsed = ability_time.map_or(0.0, |t| f64::from((t - ab.spec.moment).max(0.0)));
                for (cp_idx, cp) in &ab.spec.points {
                    let at = resolve_ability_cp(cp, origin, cast_dir, all, stands, elapsed, ab.spec.travel);
                    world.points.insert(*cp_idx, at);
                }
            }
            // over what the file says, which is how it looks without one
            if let Some([x, y, z]) = r.gem {
                for (i, at) in GEM.into_iter().zip([V3 { x, y, z }, V3 { x: 1.0, y: 1.0, z: 0.0 }]) {
                    world.points.insert(i, Place { at, ..Place::default() });
                }
            }
            for (system, drivers) in &mut r.children {
                let placed = drivers.iter_mut().filter_map(|d| Some((d.point, d.place(all, stands, r.by, origin)?)));
                world.nodes[*system].given = placed.collect();
            }
            if let Some(hero) = stands.first() {
                world.body.stands.clone_from(hero);
            }
            if let (1.., Some(item), Some(now)) = (r.by, all.0.get(r.by), stands.get(r.by)) {
                let worn = world.body.worn.get_or_insert_with(|| Worn {
                    bones: item.bones.clone(),
                    inverse: item.inverse.clone(),
                    reach: item.reach,
                    stands: Vec::new(),
                });
                worn.stands.clone_from(now);
            }
            r.effect.update(seconds);
        }
    }

    fn fill(&mut self, mut give: impl FnMut(Filled) -> Result<()>) -> Result<()> {
        let cards = &mut self.cards;
        if !self.groups.is_empty() {
            let (running, joined) = (&mut self.running, &mut self.joined);
            for g in &self.groups {
                for k in 0..running[g[0]].cards.len() {
                    let Some(spot) = running[g[0]].cards[k].spot else { continue };
                    joined.clear();
                    let (mut count, mut constants) = (0, None);
                    for &i in g {
                        let r = &mut running[i];
                        if !r.active {
                            continue;
                        }
                        let drawn = &r.cards[k];
                        r.effect.ask(drawn.system, |particles, s| {
                            count += drawn.card.fill(particles, s, cards);
                            joined.extend_from_slice(cards);
                            constants.get_or_insert_with(|| drawn.card.constants(s, spot.tall));
                        });
                    }
                    match &constants {
                        Some((pixel, vertex)) => give(Filled { spot, count, cards: joined, pixel, vertex })?,
                        None => give(Filled { spot, count: 0, cards: &[], pixel: &[], vertex: &[] })?,
                    }
                }
            }
            return Ok(());
        }
        for r in &mut self.running {
            for drawn in &r.cards {
                let Some(spot) = drawn.spot else { continue };
                if !r.active {
                    give(Filled { spot, count: 0, cards: &[], pixel: &[], vertex: &[] })?;
                    continue;
                }
                r.effect.ask(drawn.system, |particles, s| {
                    let count = drawn.card.fill(particles, s, cards);
                    let (pixel, vertex) = drawn.card.constants(s, spot.tall);
                    give(Filled { spot, count, cards, pixel: &pixel, vertex: &vertex })
                })?;
            }
        }
        Ok(())
    }

    fn fill_flocks(&mut self, give: &mut dyn FnMut(flock::Filled) -> Result<()>) -> Result<()> {
        for r in &mut self.running {
            if !r.active {
                for (_, flock) in &r.flocks {
                    flock.empty(give)?;
                }
                continue;
            }
            for (system, flock) in &r.flocks {
                r.effect.ask(*system, |particles, s| flock.fill(particles, s, give))?;
            }
            for (system, cable) in &r.cables {
                r.effect.ask(*system, |particles, s| cable.fill(particles, s, give))?;
            }
            for (system, blob) in &r.blobs {
                r.effect.ask(*system, |particles, s| blob.fill(particles, s, give))?;
            }
        }
        Ok(())
    }

    /// The particles as they are now, into the scene they were assembled for.
    pub(crate) fn fill_scene(&mut self, scene: &mut Scene) -> Result<()> {
        for (buffer, bytes) in self.laid().into_iter().chain(self.lit()) {
            scene.buffers[buffer].copy_from_slice(&bytes);
        }
        self.fill(|f| {
            scene.draws[f.spot.draw].instances = f.count;
            if f.count == 0 {
                return Ok(());
            }
            scene.buffers[f.spot.cards][..f.cards.len()].copy_from_slice(f.cards);
            scene.buffers[f.spot.pixel].copy_from_slice(f.pixel);
            scene.buffers[f.spot.vertex].copy_from_slice(f.vertex);
            Ok(())
        })?;
        self.fill_flocks(&mut |f| {
            scene.draws[f.draws].iter_mut().for_each(|d| d.instances = f.count);
            for (buffer, bytes) in f.buffers {
                scene.buffers[buffer][..bytes.len()].copy_from_slice(bytes);
            }
            Ok(())
        })
    }

    /// The same, into the renderer made of that scene.
    pub(crate) fn show(&mut self, renderer: &mut Renderer) -> Result<()> {
        for (buffer, bytes) in self.laid().into_iter().chain(self.lit()) {
            renderer.set_buffer(buffer, &bytes)?;
        }
        self.fill(|f| {
            renderer.set_instances(f.spot.draw, f.count);
            if f.count == 0 {
                return Ok(());
            }
            renderer.fill_buffer(f.spot.cards, f.cards)?;
            renderer.set_buffer(f.spot.pixel, f.pixel)?;
            renderer.set_buffer(f.spot.vertex, f.vertex)
        })?;
        self.fill_flocks(&mut |f| {
            f.draws.for_each(|draw| renderer.set_instances(draw, f.count));
            for (buffer, bytes) in f.buffers {
                renderer.fill_buffer(buffer, bytes)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_comes_once_each_time_the_clip_goes_round() {
        let round = Moment { clip: "stand".into(), at: 1.0, round: Some(4.0), until: Some(3.0), ends: true };
        let at = |t: f32| round.come(Some(("stand", t)));
        assert_eq!([at(0.5), at(1.0), at(4.5), at(5.5)], [Some(0), Some(1), Some(1), Some(2)]);
        assert_eq!(round.come(Some(("rare", 2.0))), None);
        let past = |t: f32| round.past(Some(("stand", t)));
        assert_eq!([past(2.9), past(3.5), past(5.0)], [false, true, false]);
        let once = Moment { round: None, ..round.clone() };
        assert_eq!(once.come(Some(("stand", 50.0))), Some(1));
    }
}
