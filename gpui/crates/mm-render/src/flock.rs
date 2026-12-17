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

/// A model a flock is made of, as its file has it.
pub struct Carved {
    model: Model,
    motions: Animations,
}

impl Carved {
    pub fn read(files: &Files, path: &str) -> Option<Carved> {
        let file = (files.game)(&format!("{path}_c"))?;
        let model = Model::read(&file).ok()?;
        Self::from_model(model, Animations::read(&file).unwrap_or_default())
    }

    fn from_model(mut model: Model, motions: Animations) -> Option<Carved> {
        let groups = model.mesh_groups;
        if model.meshes.iter().any(|m| m.shown(groups)) {
            model.meshes.retain(|m| m.shown(groups));
        } else {
            // Earthshaker's TI9 rocks: every body group is empty until the particle names one, and a
            // particle that sets no group names the first
            let first = model.meshes.iter().filter(|m| m.near()).map(|m| m.group_mask).min();
            model.meshes.retain(|m| m.near() && Some(m.group_mask) == first);
        }
        // a face this small is not seen to move
        model.meshes.iter_mut().for_each(|m| m.face = None);
        (!model.meshes.is_empty()).then_some(Carved { model, motions })
    }

    /// Its bones at a frame of a sequence; with no such motion as it was made.
    fn stands(&self, sequence: usize, frame: f64) -> Vec<Rows> {
        let motions = &self.motions;
        let clip = motions.sequences.get(sequence).and_then(|s| motions.clips.get(*s.clips.first()?));
        let Some(clip) = clip.filter(|c| c.frames > 1 && c.fps > 0.0) else { return resting(&self.model.bones) };
        let frame = frame.rem_euclid((clip.frames - 1) as f64) as f32;
        playing(&self.model.bones, Playing { motions, clip, seconds: frame / clip.fps })
    }
}

/// Where the draws of a kind lie in the scene.
struct Spot {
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
    spot: Option<Spot>,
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
    /// The particle's own number picks the kind, not chance.
    numbered: bool,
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
                Some(Kind { carved: carved(m["m_model"].as_str()?)?, share, spot: None })
            })
            .collect();
        if kinds.is_empty() {
            return Err("models that cannot be read");
        }
        let one = V3 { x: 1.0, y: 1.0, z: 1.0 };
        Ok(Flock {
            kinds,
            numbered: d.field("m_nSubModelField", 0) == field::SEQUENCE,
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
            rate: d.number("m_flAnimationRate", 30.0),
            paced: d.flag("m_bScaleAnimationRate", false).then(|| d.field("m_nAnimationScaleField", field::RADIUS)),
            frame: d
                .flag("m_bManualAnimFrame", false)
                .then(|| d.field("m_nManualFrameField", field::FRAME)),
            vars: MaterialVar::read(d),
        })
    }

    /// Gives every kind its draws in the scene, with none of them in it yet. Says why, if a part of one
    /// cannot be drawn; the rest is.
    pub(crate) fn assemble(&mut self, a: &mut Assembly, room: usize) -> Result<()> {
        let room = room.clamp(1, MOST);
        let mut whole = Ok(());
        for kind in &mut self.kinds {
            let model = &kind.carved.model;
            let each: usize = model.meshes.iter().map(|m| still().len() + m.bones.len()).sum();
            let bones = a.buffer(vec![0; room * each * ROWS]);
            let instances = a.buffer(vec![0; room * model.meshes.len() * WORDS]);
            let mut common = a.common.clone();
            common.retain(|b| b.set != FRAME || (b.binding != BONES && b.binding != INSTANCES));
            for (binding, buffer) in [(BONES, bones), (INSTANCES, instances)] {
                common.push(Binding { set: FRAME, binding, resource: Resource::Storage(buffer) });
            }
            // the look is one for all of them: nothing in the game gives each its own
            let look = self.look.plain().unwrap_or(0.0).max(0.0) as usize;
            let first = a.scene.draws.len();
            let mut constants = Vec::new();
            for (i, mesh) in model.meshes.iter().enumerate() {
                let numbers: Vec<u32> = (0..room).map(|n| (n * model.meshes.len() + i) as u32).collect();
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
            kind.spot = Some(Spot { draws, bones, instances, constants, room });
        }
        whole
    }

    /// Which of the kinds a particle is.
    fn pick(&self, p: &Particle, seed: i64) -> usize {
        if self.numbered {
            return (p.now.sequence.max(0.0) as usize).min(self.kinds.len() - 1);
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
        let named = sequences.iter().position(|q| q.activities.contains(&self.activity));
        let sequence = named.unwrap_or_else(|| p.now.sequence.max(0.0) as usize % sequences.len().max(1));
        let frame = match self.frame {
            Some(f) => p.now.number(f),
            None => p.age * self.rate.get(p, s) * self.paced.map_or(1.0, |f| p.now.number(f)),
        };
        (sequence, if frame.is_finite() { frame } else { 0.0 })
    }

    /// Hands over the particles as they are now, kind by kind.
    pub fn fill(&self, ps: &[Particle], s: &Scope, give: &mut dyn FnMut(Filled) -> Result<()>) -> Result<()> {
        let (there, seed) = (self.strength.now(s) > 0.0, s.node().seed);
        for (i, kind) in self.kinds.iter().enumerate() {
            let Some(spot) = &kind.spot else { continue };
            let (mut bones, mut instances, mut count, mut first) = (Vec::new(), Vec::new(), 0, None);
            for p in ps.iter().filter(|p| there && self.pick(p, seed) == i) {
                let alpha = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s);
                if count == spot.room || alpha.is_nan() || alpha < DIMMEST {
                    continue;
                }
                let Some(root) = self.placed(p, s) else { continue };
                first.get_or_insert(p);
                let (sequence, frame) = self.moment(&kind.carved, p, s);
                let stands = kind.carved.stands(sequence, frame);
                let color = self.painted(p, s, alpha);
                for mesh in &kind.carved.model.meshes {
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
        Ok(())
    }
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
        let dummy = Rc::new(Carved { model: Model::default(), motions: Animations::default() });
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
        let names: Vec<&str> = carved.model.meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["rock_04"]);

        let normal = Model {
            mesh_groups: 0x3,
            meshes: vec![mesh("shown_a", 0x3, 0x1), mesh("shown_b", 0x3, 0x2), mesh("hidden", 0x3, 0x4)],
            ..Model::default()
        };
        let carved = Carved::from_model(normal, Animations::default()).unwrap();
        let names: Vec<&str> = carved.model.meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["shown_a", "shown_b"]);
    }
}
