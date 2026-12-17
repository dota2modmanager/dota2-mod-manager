//! Particles that are models: leaves, butterflies, stones. One draw of a mesh shows all of them, each
//! with bones and a colour of its own, in buffers only they use.

use std::ops::Range;
use std::rc::Rc;

use crate::animation::{Animations, Stand};
use crate::assembly::{instance, still, Assembly, Files, BONES, FRAME, INSTANCES};
use crate::material::{ConstantBlock, Frame};
use crate::model::Model;
use crate::particle::card::{shown, tint, Tint, DIMMEST, WHITE};
use crate::particle::math::{hash, Quat, UP, V3};
use crate::particle::state::{field, Particle, Scope};
use crate::particle::value::{degrees, Def, Number, Strength, Vector};
use crate::pose::{joined, playing, resting, rows, skin, Playing, Rows};
use crate::scene::{Binding, Resource};
use crate::Result;

/// More than this many of one system are not drawn: no hero has as many.
const MOST: usize = 256;
/// The bytes of a matrix and of what the shaders read of an instance.
const ROWS: usize = 48;
const WORDS: usize = 32;
/// Source 2 sentinel for an unassigned particle attribute field (`PARTICLE_ATTRIBUTE_19`).
const NONE: u8 = 19;

/// A model a flock is made of, as its file has it.
pub struct Carved {
    model: Model,
    motions: Animations,
    /// The mask drawn when no particle overrides body groups.
    default_mask: u64,
    /// True when the model's own default mask hid every near mesh (Earthshaker's TI9 rocks).
    all_empty: bool,
}

impl Carved {
    pub fn read(files: &Files, path: &str) -> Option<Carved> {
        let file = (files.game)(&format!("{path}_c"))?;
        let model = Model::read_with(&file, files.game).ok()?;
        let motions = Animations::read_with(&file, files.game)
            .ok()
            .and_then(|v| v.into_iter().next())
            .unwrap_or_default();
        Self::from_model(model, motions)
    }

    fn from_model(mut model: Model, motions: Animations) -> Option<Carved> {
        // keep all near meshes so per-particle body group choices can draw any of them
        model.meshes.retain(|m| m.near());
        let (default_mask, all_empty) = if model.meshes.iter().any(|m| m.shown(model.mesh_groups)) {
            (model.mesh_groups, false)
        } else {
            // Earthshaker's TI9 rocks: every body group is empty until the particle names one, and a
            // particle that sets no group names the first
            let first = model.meshes.iter().map(|m| m.group_mask).min().unwrap_or(0);
            (first, true)
        };
        // a face this small is not seen to move
        model.meshes.iter_mut().for_each(|m| m.face = None);
        (!model.meshes.is_empty()).then_some(Carved { model, motions, default_mask, all_empty })
    }

    /// Indices of meshes drawn under `mask`.
    fn meshes_for(&self, mask: u64) -> Vec<usize> {
        self.model
            .meshes
            .iter()
            .enumerate()
            .filter(|(_, m)| if self.all_empty && mask == self.default_mask { m.group_mask == mask } else { m.shown(mask) })
            .map(|(i, _)| i)
            .collect()
    }

    /// Its bones at a frame of a sequence; with no such motion as it was made.
    fn stands(&self, sequence: usize, frame: f64, force_loop: bool) -> Vec<Rows> {
        let motions = &self.motions;
        let seq = motions.sequences.get(sequence);
        let clip = seq.and_then(|s| motions.clips.get(*s.clips.first()?));
        let Some((seq, clip)) = seq.zip(clip).filter(|(_, c)| c.frames > 1 && c.fps > 0.0) else {
            return resting(&self.model.bones);
        };
        let last = (clip.frames - 1) as f64;
        let frame = sample_frame(frame, last, force_loop || seq.looping || clip.looping);
        playing(&self.model.bones, Playing { motions, clip, seconds: frame / clip.fps })
    }
}

/// Where the draws of one mesh group (or the default mesh set) lie in the scene.
struct Spot {
    meshes: Vec<usize>,
    /// None for the fixed default set; Some(mask) when each particle picks a mesh group mask.
    group_mask: Option<u64>,
    draws: Range<usize>,
    bones: usize,
    instances: usize,
    /// Constant buffers driven by `m_MaterialVars`, shared across all instances of a draw.
    constants: Vec<(usize, ConstantBlock)>,
    room: usize,
}

/// A material variable driven by a particle field (`m_MaterialVars`).
#[derive(Debug, Clone, PartialEq)]
struct MaterialVar {
    name: String,
    field: u8,
}

impl MaterialVar {
    fn read(d: &Def) -> Vec<MaterialVar> {
        d.get("m_MaterialVars")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let map = v.as_object()?;
                let entry = Def { map, reading: d.reading };
                let name = entry.text("m_strVariable");
                if name.is_empty() {
                    return None;
                }
                // files that omit m_nVariableField write to field 18 (FLOAT)
                Some(MaterialVar { name: name.into(), field: entry.field("m_nVariableField", field::FLOAT) })
            })
            .collect()
    }

    fn value(&self, p: &Particle) -> [f32; 4] {
        let clean = |v: f64| if v.is_finite() { v as f32 } else { 0.0 };
        if field::is_vector(self.field) {
            let v = p.now.vector(self.field);
            [clean(v.x), clean(v.y), clean(v.z), 0.0]
        } else {
            [clean(p.now.number(self.field)); 4]
        }
    }
}

struct Kind {
    carved: Rc<Carved>,
    /// How often it is picked, next to the others.
    share: f64,
    spots: Vec<Spot>,
}

/// How each particle chooses which body/mesh group of a single model to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupMode {
    Default,
    BodyGroup { group: Option<u8>, submodel: Option<u8> },
    RawIndex(u8),
    RawMask(u8),
}

/// Which way a model looks.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Faces {
    /// As it was made.
    Ahead,
    /// Its front along the particle's normal.
    Normal,
    /// Its top along it.
    Up,
}

/// A renderer of models of a system.
pub struct Flock {
    kinds: Vec<Kind>,
    /// Field picking the model in `m_ModelList` when there is more than one, instead of chance.
    numbered: Option<u8>,
    group_mode: GroupMode,
    material: Option<String>,
    look: Number,
    strength: Strength,
    faces: Faces,
    radius: Number,
    sized: bool,
    scale: Vector,
    offset: Vector,
    turn: Vector,
    alpha: Number,
    color: Vector,
    tint: Tint,
    plain: bool,
    activity: String,
    /// Particle field choosing the animation sequence when `m_ActivityName` is not matched.
    anim_field: Option<u8>,
    /// Whether `m_bForceLoopingAnimation` forces non-looping sequences to loop.
    looping: bool,
    /// Frames a second.
    rate: Number,
    /// What the rate is multiplied by: a small one beats its wings as fast as a large one only with
    /// the rate its file gives it.
    paced: Option<u8>,
    /// What names the frame, for one that does not run on by itself.
    frame: Option<u8>,
    /// Material variables driven by particle attributes (`m_MaterialVars`).
    vars: Vec<MaterialVar>,
}

/// What of a flock goes to the GPU: for which draws, how many, and the beginnings of its buffers.
pub struct Filled<'a> {
    pub draws: Range<usize>,
    pub count: u32,
    pub buffers: Vec<(usize, &'a [u8])>,
}

impl Flock {
    /// Why its particles are not drawn here, if they are not. `carved` gives a model by its path.
    pub fn read(d: &Def, carved: &mut dyn FnMut(&str) -> Option<Rc<Carved>>) -> std::result::Result<Flock, &'static str> {
        if d.flag("m_bOnlyRenderInEffectsBloomPass", false) {
            return Err("models only the glow shows");
        }
        let list = d.get("m_ModelList").and_then(|v| v.as_array()).into_iter().flatten();
        let kinds: Vec<Kind> = list
            .filter_map(|m| {
                let share = m["m_flRelativeProbabilityOfSpawn"].as_f64().unwrap_or(1.0);
                Some(Kind { carved: carved(m["m_model"].as_str()?)?, share, spots: Vec::new() })
            })
            .collect();
        if kinds.is_empty() {
            return Err("models that cannot be read");
        }
        let valid = |key: &str| d.get(key).map(|_| d.field(key, NONE)).filter(|&f| f != NONE);
        let (body_field, sub_field) = (valid("m_nBodyGroupField"), valid("m_nSubModelField"));
        let sub_type = d.text("m_nSubModelFieldType");
        let raw_group = d.flag("m_bUseRawMeshGroup", false);
        let numbered = (kinds.len() > 1).then_some(sub_field).flatten();
        let group_mode = if kinds.len() > 1 || sub_type == "SUBMODEL_IGNORED_USE_MODEL_DEFAULT_MESHGROUP_MASK" {
            GroupMode::Default
        } else if sub_type == "SUBMODEL_AS_MESHGROUP_MASK" {
            sub_field.map_or(GroupMode::Default, GroupMode::RawMask)
        } else if raw_group || sub_type == "SUBMODEL_AS_MESHGROUP_INDEX" {
            sub_field.map_or(GroupMode::Default, GroupMode::RawIndex)
        } else if body_field.is_some() || sub_field.is_some() {
            GroupMode::BodyGroup { group: body_field, submodel: sub_field }
        } else {
            GroupMode::Default
        };
        let anim_field = match d.get("m_nAnimationField") {
            Some(_) => Some(d.field("m_nAnimationField", NONE)).filter(|&f| f != NONE),
            None => Some(field::SEQUENCE),
        };
        let one = V3 { x: 1.0, y: 1.0, z: 1.0 };
        Ok(Flock {
            kinds,
            numbered,
            group_mode,
            material: Some(d.text("m_hOverrideMaterial").to_string()).filter(|m| !m.is_empty()),
            look: d.number("m_nSkin", 0.0),
            strength: Strength::read(*d),
            faces: match (d.flag("m_bIgnoreNormal", false), d.flag("m_bOrientZ", false)) {
                (true, _) => Faces::Ahead,
                (_, true) => Faces::Up,
                _ => Faces::Normal,
            },
            radius: d.number("m_flRadiusScale", 1.0),
            sized: !d.flag("m_bIgnoreRadius", false),
            scale: d.vector("m_vecComponentScale", one),
            offset: d.vector("m_vecLocalOffset", V3::default()),
            turn: d.vector("m_vecLocalRotation", V3::default()),
            alpha: d.number("m_flAlphaScale", 1.0),
            color: d.vector("m_vecColorScale", WHITE),
            tint: tint(d.text("m_nColorBlendType")),
            plain: d.flag("m_bSuppressTint", false),
            activity: d.text("m_ActivityName").into(),
            anim_field,
            looping: d.flag("m_bForceLoopingAnimation", false),
            rate: d.number("m_flAnimationRate", 30.0),
            paced: d
                .flag("m_bScaleAnimationRate", false)
                .then(|| d.field("m_nAnimationScaleField", field::RADIUS))
                .filter(|&f| f != NONE),
            frame: d
                .flag("m_bManualAnimFrame", false)
                .then(|| d.field("m_nManualFrameField", field::FRAME))
                .filter(|&f| f != NONE),
            vars: MaterialVar::read(d),
        })
    }

    /// Gives every kind its draws in the scene, with none of them in it yet. Says why, if a part of one
    /// cannot be drawn; the rest is.
    pub(crate) fn assemble(&mut self, a: &mut Assembly, room: usize) -> Result<()> {
        let room = room.clamp(1, MOST);
        let mut whole = Ok(());
        // the look is one for all of them: nothing in the game gives each its own
        let look = self.look.plain().unwrap_or(0.0).max(0.0) as usize;
        let group_mode = self.group_mode;
        for kind in &mut self.kinds {
            let model = &kind.carved.model;
            let groups = spot_groups(group_mode, &kind.carved);
            kind.spots.clear();
            for (group_mask, meshes) in groups {
                if meshes.is_empty() {
                    continue;
                }
                let each: usize = meshes.iter().map(|&mi| still().len() + model.meshes[mi].bones.len()).sum();
                let bones = a.buffer(vec![0; room * each * ROWS]);
                let instances = a.buffer(vec![0; room * meshes.len() * WORDS]);
                let mut common = a.common.clone();
                common.retain(|b| b.set != FRAME || (b.binding != BONES && b.binding != INSTANCES));
                for (binding, buffer) in [(BONES, bones), (INSTANCES, instances)] {
                    common.push(Binding { set: FRAME, binding, resource: Resource::Storage(buffer) });
                }
                let first = a.scene.draws.len();
                let mut constants = Vec::new();
                for (slot, &mi) in meshes.iter().enumerate() {
                    let mesh = &model.meshes[mi];
                    let numbers: Vec<u32> = (0..room).map(|n| (n * meshes.len() + slot) as u32).collect();
                    for draw in &mesh.draws {
                        let name = match &self.material {
                            Some(name) => name,
                            None => model.material(&draw.material, look),
                        };
                        let res = if self.vars.is_empty() {
                            a.draw(mesh, draw, name, common.clone(), &numbers)
                        } else {
                            a.draw_dynamic(mesh, draw, name, common.clone(), &numbers).map(|u| constants.extend(u))
                        };
                        whole = whole.and(res);
                    }
                }
                let draws = first..a.scene.draws.len();
                a.scene.draws[draws.clone()].iter_mut().for_each(|d| d.instances = 0);
                kind.spots.push(Spot { meshes, group_mask, draws, bones, instances, constants, room });
            }
        }
        whole
    }

    /// The mesh-group mask a particle selects for `carved`.
    fn particle_mask(&self, carved: &Carved, p: &Particle) -> u64 {
        if let Some(name) = &p.mesh_group {
            let needle = name.to_lowercase();
            if let Some(bit) = carved.model.mesh_group_names.iter().position(|g| {
                let g = g.to_lowercase();
                g == needle || g.strip_prefix(&needle).is_some_and(|r| r.starts_with("_#&") || r.starts_with("_@"))
            }) {
                if bit < 64 {
                    return 1u64 << bit;
                }
            }
        }
        match self.group_mode {
            GroupMode::Default => carved.default_mask,
            GroupMode::RawMask(f) => {
                let v = p.now.number(f);
                if v.is_finite() && v >= 0.0 { v as u64 } else { carved.default_mask }
            }
            GroupMode::RawIndex(f) => {
                let v = p.now.number(f);
                if !v.is_finite() || v < 0.0 {
                    return carved.default_mask;
                }
                let idx = v.trunc() as usize;
                if idx < 64 { 1u64 << idx } else { carved.default_mask }
            }
            GroupMode::BodyGroup { group, submodel } => {
                if carved.model.body_groups.is_empty() {
                    return carved.default_mask;
                }
                let read = |f: Option<u8>| -> usize {
                    let v = f.map_or(0.0, |f| p.now.number(f));
                    if v.is_finite() && v >= 0.0 { v.round() as usize } else { 0 }
                };
                let (bg, sm) = (read(group), read(submodel));
                let Some(g) = carved.model.body_groups.get(bg) else { return carved.default_mask };
                let Some(&choice) = g.choices.get(sm) else { return carved.default_mask };
                let mask = (carved.model.mesh_groups & !g.mask) | choice;
                if carved.all_empty && group.is_none() && !carved.model.meshes.iter().any(|m| m.shown(mask)) {
                    carved.default_mask
                } else {
                    mask
                }
            }
        }
    }

    /// Which of the kinds a particle is.
    fn pick(&self, p: &Particle, seed: i64) -> usize {
        if let Some(f) = self.numbered {
            let v = p.now.number(f);
            let idx = if v.is_finite() && v >= 0.0 { v as usize } else { 0 };
            return idx.min(self.kinds.len() - 1);
        }
        let mut left = hash(p.born, seed) * self.kinds.iter().map(|k| k.share).sum::<f64>();
        let found = self.kinds.iter().position(|k| {
            left -= k.share;
            left < 0.0
        });
        found.unwrap_or(0)
    }

    /// Where a model stands: turned, sized and moved.
    fn placed(&self, p: &Particle, s: &Scope) -> Option<Rows> {
        let size = if self.sized { p.now.radius * self.radius.get(p, s) } else { self.radius.get(p, s) };
        let scale = self.scale.get(p, s) * size;
        let fine = [scale, p.now.pos].iter().all(|v| v.length().is_finite());
        if !fine || scale.length() < 1e-6 {
            return None;
        }
        let way = match self.faces {
            Faces::Ahead => Quat::default(),
            Faces::Normal => Quat::facing(p.now.normal),
            Faces::Up => Quat::between(UP, p.now.normal),
        };
        let own = way.then(Quat::angles(p.now.pitch, p.now.yaw, p.now.roll));
        let turn = own.then(degrees(self.turn.get(p, s)));
        let at = p.now.pos + own.turn(self.offset.get(p, s) * size);
        let place = Stand {
            position: [at.x, at.y, at.z].map(|v| v as f32),
            rotation: turn.0.map(|v| v as f32),
            scale: 1.0,
        };
        let [x, y, z] = [scale.x, scale.y, scale.z].map(|v| v as f32);
        Some(joined(&rows(&place), &[x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0]))
    }

    /// Its colour as the shaders unpack it.
    fn painted(&self, p: &Particle, s: &Scope, alpha: f64) -> u32 {
        let color = if self.plain { WHITE } else { self.tint.on(p.now.color, self.color.get(p, s)) };
        u32::from_le_bytes(shown(color, alpha).map(|v| (v * 255.0).round() as u8))
    }

    /// Its sequence and the frame of it.
    fn moment(&self, carved: &Carved, p: &Particle, s: &Scope) -> (usize, f64) {
        let sequences = &carved.motions.sequences;
        let by_particle = p
            .seq_name
            .as_deref()
            .and_then(|name| sequences.iter().position(|q| q.name.eq_ignore_ascii_case(name)));
        let named = by_particle.or_else(|| sequences.iter().position(|q| q.activities.contains(&self.activity)));
        let sequence = named.unwrap_or_else(|| {
            let raw = self.anim_field.map_or(0.0, |f| p.now.number(f));
            let idx = if raw.is_finite() && raw >= 0.0 { raw as usize } else { 0 };
            idx % sequences.len().max(1)
        });
        let elapsed = if by_particle.is_some() { (p.age - p.seq_start).max(0.0) } else { p.age };
        let frame = match self.frame {
            Some(f) => p.now.number(f),
            None => elapsed * self.rate.get(p, s) * self.paced.map_or(1.0, |f| p.now.number(f)),
        };
        (sequence, if frame.is_finite() { frame } else { 0.0 })
    }

    /// Hands over the particles as they are now, kind by kind and group by group.
    pub fn fill(&self, ps: &[Particle], s: &Scope, give: &mut dyn FnMut(Filled) -> Result<()>) -> Result<()> {
        let (there, seed) = (self.strength.now(s) > 0.0, s.node().seed);
        for (i, kind) in self.kinds.iter().enumerate() {
            for spot in &kind.spots {
                let (mut bones, mut instances, mut count, mut first) = (Vec::new(), Vec::new(), 0, None);
                for p in ps.iter().filter(|p| there && self.pick(p, seed) == i) {
                    if let Some(gm) = spot.group_mask {
                        let mask = self.particle_mask(&kind.carved, p);
                        if gm != 0 && mask != 0 && gm & mask == 0 {
                            continue;
                        }
                    }
                    let alpha = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s);
                    if count == spot.room || alpha.is_nan() || alpha < DIMMEST {
                        continue;
                    }
                    let Some(root) = self.placed(p, s) else { continue };
                    first.get_or_insert(p);
                    let (sequence, frame) = self.moment(&kind.carved, p, s);
                    let stands = kind.carved.stands(sequence, frame, self.looping);
                    let color = self.painted(p, s, alpha);
                    for &mi in &spot.meshes {
                        let mesh = &kind.carved.model.meshes[mi];
                        let words = instance(color, (bones.len() / ROWS) as u32, mesh);
                        instances.extend(words.into_iter().flat_map(u32::to_le_bytes));
                        put(&mut bones, &still());
                        put(&mut bones, &skin(mesh, &stands, &root));
                    }
                    count += 1;
                }
                let mut extra = Vec::new();
                // material constants are per draw, so the first drawn particle sets them for the mesh
                if let Some(p) = first.filter(|_| !spot.constants.is_empty()) {
                    let mut values: Vec<_> = self.vars.iter().map(|v| (v.name.clone(), v.value(p))).collect();
                    values.extend(Frame::default().values);
                    let frame = Frame { values, time: s.node().age as f32, ..Frame::default() };
                    for (buffer, block) in &spot.constants {
                        extra.push((*buffer, block.bytes(&frame)?));
                    }
                }
                let mut buffers = vec![(spot.bones, bones.as_slice()), (spot.instances, instances.as_slice())];
                buffers.extend(extra.iter().map(|(b, bytes)| (*b, bytes.as_slice())));
                give(Filled { draws: spot.draws.clone(), count: count as u32, buffers })?;
            }
        }
        Ok(())
    }
}

fn sample_frame(frame: f64, last: f64, loops: bool) -> f32 {
    (if loops { frame.rem_euclid(last) } else { frame.clamp(0.0, last) }) as f32
}

fn spot_groups(group_mode: GroupMode, carved: &Carved) -> Vec<(Option<u64>, Vec<usize>)> {
    let model = &carved.model;
    if group_mode != GroupMode::Default {
        let mut order: Vec<u64> = Vec::new();
        let mut by_mask: Vec<Vec<usize>> = Vec::new();
        for (i, mesh) in model.meshes.iter().enumerate() {
            match order.iter().position(|&m| m == mesh.group_mask) {
                Some(slot) => by_mask[slot].push(i),
                None => {
                    order.push(mesh.group_mask);
                    by_mask.push(vec![i]);
                }
            }
        }
        if order.len() > 1 {
            return order.into_iter().zip(by_mask).map(|(m, list)| (Some(m), list)).collect();
        }
    }
    vec![(None, carved.meshes_for(carved.default_mask))]
}

fn put(out: &mut Vec<u8>, matrices: &[Rows]) {
    out.extend(matrices.as_flattened().iter().flat_map(|v| v.to_le_bytes()));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Mesh;
    use crate::particle::math::v3;
    use crate::particle::state::Fields;
    use crate::particle::value::Reading;

    fn mesh(name: &str, lod_mask: u64, group_mask: u64) -> Mesh {
        Mesh { name: name.into(), lod_mask, group_mask, ..Mesh::default() }
    }

    #[test]
    fn material_vars_read_explicit_and_default_fields_and_skip_empty_entries() {
        let raw = json!({
            "m_ModelList": [{ "m_model": "models/test.vmdl" }],
            "m_MaterialVars": [
                { "m_strVariable": "$HEIGHT" },
                { "m_strVariable": "$ALPHA", "m_nVariableField": 26 },
                { "m_strVariable": "$COLOR", "m_nVariableField": 6 },
                {}
            ]
        });
        let reading = Reading::default();
        let d = Def { map: raw.as_object().unwrap(), reading: &reading };
        let dummy = Rc::new(Carved { model: Model::default(), motions: Animations::default(), default_mask: 0, all_empty: false });
        let flock = Flock::read(&d, &mut |_| Some(dummy.clone())).unwrap();
        assert_eq!(
            flock.vars,
            vec![
                MaterialVar { name: "$HEIGHT".into(), field: field::FLOAT },
                MaterialVar { name: "$ALPHA".into(), field: field::FLOAT1 },
                MaterialVar { name: "$COLOR".into(), field: field::COLOR },
            ]
        );

        let mut fields = Fields::default();
        fields.set(field::FLOAT, 0.5);
        fields.set(field::FLOAT1, 0.25);
        fields.put(field::COLOR, v3(0.2, 0.4, 0.8));
        let p = Particle::new(fields, 0, 0.0);
        assert_eq!(flock.vars[0].value(&p), [0.5; 4]);
        assert_eq!(flock.vars[1].value(&p), [0.25; 4]);
        assert_eq!(flock.vars[2].value(&p), [0.2, 0.4, 0.8, 0.0]);
    }

    #[test]
    fn carved_shows_its_first_choice_when_every_body_group_is_empty() {
        let rock = Model {
            mesh_groups: 0x15,
            meshes: vec![
                mesh("rock_04", 0xff, 0x2),
                mesh("rock_05", 0xff, 0x8),
                mesh("rock_06", 0xff, 0x20),
                mesh("rock_far", 0x2, 0x40),
            ],
            ..Model::default()
        };
        let carved = Carved::from_model(rock, Animations::default()).unwrap();
        let names: Vec<&str> =
            carved.meshes_for(carved.default_mask).into_iter().map(|i| carved.model.meshes[i].name.as_str()).collect();
        assert_eq!(names, ["rock_04"]);

        let normal = Model {
            mesh_groups: 0x3,
            meshes: vec![mesh("shown_a", 0x3, 0x1), mesh("shown_b", 0x3, 0x2), mesh("hidden", 0x3, 0x4)],
            ..Model::default()
        };
        let carved = Carved::from_model(normal, Animations::default()).unwrap();
        let names: Vec<&str> =
            carved.meshes_for(carved.default_mask).into_iter().map(|i| carved.model.meshes[i].name.as_str()).collect();
        assert_eq!(names, ["shown_a", "shown_b"]);
    }

    #[test]
    fn body_group_and_submodel_fields_partition_spots_and_route_particles() {
        use crate::model::BodyGroup;
        use crate::particle::state::World;

        let model = Model {
            mesh_groups: 0x1,
            body_groups: vec![
                BodyGroup { mask: 0x7, choices: vec![0x1, 0x2, 0x4] },
                BodyGroup { mask: 0x18, choices: vec![0x8, 0x10] },
            ],
            meshes: vec![
                mesh("m0", 0xff, 0x1),
                mesh("m1", 0xff, 0x2),
                mesh("m2", 0xff, 0x4),
                mesh("m3", 0xff, 0x8),
                mesh("m4", 0xff, 0x10),
            ],
            ..Model::default()
        };
        let carved = Rc::new(Carved::from_model(model, Animations::default()).unwrap());
        let raw = json!({
            "m_ModelList": [{ "m_model": "models/test.vmdl" }],
            "m_nBodyGroupField": 18,
            "m_nSubModelField": 9,
        });
        let reading = Reading::default();
        let d = Def { map: raw.as_object().unwrap(), reading: &reading };
        let mut flock = Flock::read(&d, &mut |_| Some(carved.clone())).unwrap();
        let groups = spot_groups(flock.group_mode, &carved);
        assert_eq!(groups.len(), 5);

        // attach synthetic spots directly (no Vulkan Assembly needed) and verify fill routes particles
        flock.kinds[0].spots = groups
            .into_iter()
            .enumerate()
            .map(|(i, (group_mask, meshes))| Spot {
                meshes,
                group_mask,
                draws: i..i + 1,
                bones: i * 2,
                instances: i * 2 + 1,
                constants: Vec::new(),
                room: 16,
            })
            .collect();

        let make = |born: i64, bg: f64, sm: f64| {
            let mut f = Fields::default();
            f.set(field::FLOAT, bg);
            f.set(field::SEQUENCE, sm);
            Particle::new(f, born, 0.0)
        };
        let ps = vec![make(0, 0.0, 2.0), make(1, 0.0, 2.0), make(2, 1.0, 1.0), make(3, 99.0, 99.0)];
        let mut world = World::new(1);
        world.nodes.push(Default::default());
        let scope = Scope { world: &mut world, me: 0, dt: 0.02, strength: 1.0 };
        let mut counts = Vec::new();
        flock.fill(&ps, &scope, &mut |f| {
            counts.push(f.count);
            Ok(())
        }).unwrap();
        // p0, p1 -> group 0 choice 2 (mask 0x4 -> spot 2);
        // p2 -> group 1 choice 1 (mask 0x1 | 0x10 -> spots 0 and 4);
        // p3 -> out-of-bounds falls back to default_mask 0x1 (spot 0).
        assert_eq!(counts, [2, 0, 2, 0, 1]);
    }

    #[test]
    fn raw_mesh_group_and_mask_modes_select_expected_masks() {
        let model = Model {
            mesh_groups: 0x1,
            meshes: vec![mesh("a", 0xff, 0x1), mesh("b", 0xff, 0x2), mesh("c", 0xff, 0x4)],
            ..Model::default()
        };
        let carved = Rc::new(Carved::from_model(model, Animations::default()).unwrap());
        let reading = Reading::default();

        let raw_idx = json!({
            "m_ModelList": [{ "m_model": "models/test.vmdl" }],
            "m_nSubModelField": 9,
            "m_bUseRawMeshGroup": true,
        });
        let flock = Flock::read(&Def { map: raw_idx.as_object().unwrap(), reading: &reading }, &mut |_| Some(carved.clone())).unwrap();
        let mut f = Fields::default();
        f.set(field::SEQUENCE, 2.0);
        assert_eq!(flock.particle_mask(&carved, &Particle::new(f, 0, 0.0)), 0x4);
        f.set(field::SEQUENCE, 70.0); // >= 64 falls back safely without overflow
        assert_eq!(flock.particle_mask(&carved, &Particle::new(f, 1, 0.0)), 0x1);

        let raw_mask = json!({
            "m_ModelList": [{ "m_model": "models/test.vmdl" }],
            "m_nSubModelField": 18,
            "m_nSubModelFieldType": "SUBMODEL_AS_MESHGROUP_MASK",
        });
        let flock = Flock::read(&Def { map: raw_mask.as_object().unwrap(), reading: &reading }, &mut |_| Some(carved.clone())).unwrap();
        let mut f = Fields::default();
        f.set(field::FLOAT, 5.0);
        assert_eq!(flock.particle_mask(&carved, &Particle::new(f, 0, 0.0)), 0x5);
    }

    #[test]
    fn submodel_animation_scale_and_looping_handle_none_field_and_non_looping_clips() {
        use crate::animation::Sequence;
        use crate::particle::state::World;

        let mut motions = Animations::default();
        motions.sequences = vec![
            Sequence { name: "s0".into(), activities: vec![], looping: false, clips: vec![] },
            Sequence { name: "s1".into(), activities: vec![], looping: false, clips: vec![] },
        ];
        let dummy = Rc::new(Carved { model: Model::default(), motions, default_mask: 0, all_empty: false });
        let reading = Reading::default();

        // Multi-model list picks by non-SEQUENCE m_nSubModelField
        let multi = json!({
            "m_ModelList": [{ "m_model": "a.vmdl" }, { "m_model": "b.vmdl" }],
            "m_nSubModelField": 18,
        });
        let flock = Flock::read(&Def { map: multi.as_object().unwrap(), reading: &reading }, &mut |_| Some(dummy.clone())).unwrap();
        let mut f = Fields::default();
        f.set(field::FLOAT, 1.0);
        assert_eq!(flock.pick(&Particle::new(f, 0, 0.0), 0), 1);

        // m_nAnimationField reads specified field; field 19 (NONE) on m_nAnimationScaleField does not freeze rate
        let anim = json!({
            "m_ModelList": [{ "m_model": "a.vmdl" }],
            "m_nAnimationField": 18,
            "m_bScaleAnimationRate": true,
            "m_nAnimationScaleField": 19,
            "m_flAnimationRate": 10.0,
        });
        let flock = Flock::read(&Def { map: anim.as_object().unwrap(), reading: &reading }, &mut |_| Some(dummy.clone())).unwrap();
        let mut world = World::new(1);
        world.nodes.push(Default::default());
        let scope = Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 };
        let (seq, frame) = flock.moment(&dummy, &Particle::new(f, 0, 0.5), &scope);
        assert_eq!(seq, 1);
        assert!((frame - 5.0).abs() < 1e-6, "field 19 must not multiply rate by 0: {frame}");
        assert!(!flock.looping);
        assert_eq!(sample_frame(7.0, 4.0, flock.looping), 4.0);

        let looping = json!({
            "m_ModelList": [{ "m_model": "a.vmdl" }],
            "m_bForceLoopingAnimation": true,
        });
        let flock_loop = Flock::read(&Def { map: looping.as_object().unwrap(), reading: &reading }, &mut |_| Some(dummy.clone())).unwrap();
        assert!(flock_loop.looping);
        assert_eq!(sample_frame(7.0, 4.0, flock_loop.looping), 3.0);
    }

    #[test]
    fn named_mesh_group_and_sequence_override_model_defaults() {
        let model = Model {
            meshes: vec![mesh("a", 1, 0x1), mesh("b", 1, 0x2)],
            mesh_groups: 0x1,
            mesh_group_names: vec!["default_@0_#&rock0".into(), "default_@1_#&rock1".into()],
            ..Model::default()
        };
        let mut motions = Animations::default();
        motions.sequences = vec![
            crate::animation::Sequence { name: "bind".into(), activities: vec![], looping: true, clips: vec![] },
            crate::animation::Sequence { name: "idle_a".into(), activities: vec![], looping: true, clips: vec![] },
        ];
        let carved = Rc::new(Carved::from_model(model, motions).unwrap());
        let raw = json!({ "m_ModelList": [{ "m_model": "models/test.vmdl" }], "m_flAnimationRate": 10.0 });
        let reading = Reading::default();
        let d = Def { map: raw.as_object().unwrap(), reading: &reading };
        let flock = Flock::read(&d, &mut |_| Some(carved.clone())).unwrap();
        let mut world = crate::particle::state::World::new(1);
        world.nodes.push(Default::default());
        let scope = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
        let mut p = Particle::new(Fields::default(), 0, 1.5);
        p.mesh_group = Some("default_@1".into());
        p.seq_name = Some("idle_a".into());
        p.seq_start = 0.5;
        assert_eq!(flock.particle_mask(&carved, &p), 0x2);
        let (seq, frame) = flock.moment(&carved, &p, &scope);
        assert_eq!(seq, 1);
        assert!((frame - 10.0).abs() < 1e-6, "frame counts from seq_start: {frame}");
    }
}
