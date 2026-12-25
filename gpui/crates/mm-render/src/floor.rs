//! The pictures some effects throw on the floor (`C_OP_RenderProjected`): the dark round Enigma, the red
//! ring under Riki. The game lays them over the solid part of the world by its depth, never on a hero unless
//! asked; here the pedestal is drawn once more for each, with a shader of our own (shaders/floor.frag).

use ash::vk;

use crate::assembly::Assembly;
use crate::expression::srgb_to_linear;
use crate::material::Material;
use crate::particle::card::{tint, Tint, WHITE};
use crate::particle::state::{Particle, Scope};
use crate::particle::value::{Def, Number, Strength, Vector};
use crate::scene::{Binding, Blend, Draw, Resource, Shader};

/// So many at once from one renderer, and the size of their buffer.
const MOST: usize = 16;
const HEAD: usize = 32;
const SIZE: usize = HEAD + MOST * 48;
/// The set of the pixel shader and what it reads there.
const PIXEL: u32 = 1;
const SPOTS: u32 = 0;
const BETWEEN: u32 = 16;
const PAINT: u32 = 30;

/// A renderer whose particles lie on the floor.
pub(crate) struct Floor {
    strength: Strength,
    radius: Number,
    alpha: Number,
    roll: Number,
    color: Vector,
    tint: Tint,
    flip: bool,
    depth: [f32; 2],
    material: String,
    /// The buffer it fills, once it has a place in the scene, and the part of it that stays.
    pub place: Option<(usize, [u8; HEAD])>,
}

impl Floor {
    /// None for one that names no picture or does not lie on the world.
    pub fn read(d: &Def) -> Option<Floor> {
        let several = d.map.get("m_vecProjectedMaterials").and_then(|v| v.as_array());
        let first = several.and_then(|all| all.first()).and_then(|m| m.get("m_hMaterial")).and_then(|m| m.as_str());
        let material = first.unwrap_or(d.text("m_hProjectedMaterial"));
        if material.is_empty() || !d.flag("m_bProjectWorld", true) {
            return None;
        }
        let depth = |key, otherwise| if d.flag("m_bEnableProjectedDepthControls", false) { d.num(key, otherwise) } else { otherwise };
        Some(Floor {
            strength: Strength::read(*d),
            radius: d.number("m_flRadiusScale", 1.0),
            alpha: d.number("m_flAlphaScale", 1.0),
            roll: d.number("m_flRollScale", 1.0),
            color: d.vector("m_vecColorScale", WHITE),
            tint: tint(d.text("m_nColorBlendType")),
            flip: d.flag("m_bFlipHorizontal", false),
            depth: [depth("m_flMinProjectionDepth", -128.0) as f32, depth("m_flMaxProjectionDepth", 128.0) as f32],
            material: material.to_string(),
            place: None,
        })
    }

    /// The particles as the shader takes them, after the part of the buffer that stays.
    pub fn fill(&self, particles: &[Particle], s: &Scope, mut head: [u8; HEAD]) -> Vec<u8> {
        let mut spots: Vec<[f32; 12]> = Vec::new();
        if self.strength.now(s) > 0.0 {
            for p in particles {
                let side = p.now.radius * self.radius.get(p, s);
                let alpha = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s);
                let color = self.tint.on(p.now.color, self.color.get(p, s)).map(|c| srgb_to_linear(c.clamp(0.0, 1.0) as f32).into());
                let (at, turn) = (p.now.pos, p.now.roll * self.roll.get(p, s));
                let [down, up] = self.depth.map(f64::from);
                let spot = [at.x, at.y, at.z, side, turn.cos(), turn.sin(), down, up, color.x, color.y, color.z, alpha].map(|v| v as f32);
                if side > 0.0 && alpha > 0.0 && spot.iter().all(|v| v.is_finite()) {
                    spots.push(spot);
                }
            }
        }
        spots.truncate(MOST);
        head[..4].copy_from_slice(&(spots.len() as u32).to_le_bytes());
        let mut out = head.to_vec();
        out.extend(spots.iter().flatten().flat_map(|v| v.to_le_bytes()));
        out.resize(SIZE, 0);
        out
    }
}

impl Assembly<'_> {
    /// Keeps a solid part of the pedestal for what will lie on it.
    pub(crate) fn stand_on(&mut self, material: &Material, draw: &Draw) {
        let has = |binding| draw.bindings.iter().any(|b| (b.set, b.binding) == (PIXEL, binding));
        if material.shader() == "global_lit_simple" && draw.state.blend.is_none() && has(BETWEEN) && has(PAINT) {
            if let Some(ground) = &mut self.ground {
                ground.push(draw.clone());
            }
        }
    }

    /// Lays one on the pedestal. Why not, when its picture asks for more than the shader here does.
    pub(crate) fn lay(&mut self, floor: &mut Floor) -> Result<(), &'static str> {
        let ground = self.ground.clone().unwrap_or_default();
        if ground.is_empty() {
            return Ok(());
        }
        let file = (self.files.game)(&format!("{}_c", floor.material)).ok_or("a floor picture the game has not")?;
        let material = Material::read(&file).map_err(|_| "a floor picture with a material not read here")?;
        let more = ["F_USE_SHEETS", "F_MOD_2X", "F_REFRACT", "F_SPRAY_FEATURES", "F_FALLOFF"];
        if material.shader() != "projected_dota" || more.iter().any(|f| material.switch(f) > 0) {
            return Err("a floor picture with more to it");
        }
        let image = self.picture(material.texture_file("g_tColor").ok_or("a floor picture of nothing")?, true);
        let image = image.map_err(|_| "a floor picture not read here")?;
        let format = self.scene.images[image].format;
        let added = material.switch("F_ADDITIVE_BLENDING") > 0;
        let slope = if material.switch("F_SLOPED") > 0 {
            [material.float("g_flSolidRange"), material.float("g_flAlphaRange").max(0.001)]
        } else {
            [0.0; 2]
        };
        let mut head = [0; HEAD];
        let numbers = [0, u32::from(added), u32::from(floor.flip), 0, slope[0].to_bits(), slope[1].to_bits(), 0, 0];
        for (to, n) in head.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
            *to = n.to_le_bytes();
        }
        let mut bytes = head.to_vec();
        bytes.resize(SIZE, 0);
        let buffer = self.buffer(bytes);
        let code: &[u8] = include_bytes!("shaders/floor.frag.spv");
        let spirv = code.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
        self.scene.shaders.push(Shader { spirv, entry: "main".into() });
        let shader = self.scene.shaders.len() - 1;
        for mut draw in ground {
            draw.pixel_shader = shader;
            draw.bindings.retain(|b| b.set != PIXEL || b.binding == BETWEEN);
            draw.bindings.extend([
                Binding { set: PIXEL, binding: SPOTS, resource: Resource::Uniform(buffer) },
                Binding { set: PIXEL, binding: PAINT, resource: Resource::Image { image, format, opaque: false } },
            ]);
            draw.state.depth_write = false;
            draw.state.blend = Some(Blend {
                op: vk::BlendOp::ADD,
                color: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
                alpha: [vk::BlendFactor::ZERO, vk::BlendFactor::ONE],
            });
            self.scene.draws.push(draw);
        }
        floor.place = Some((buffer, head));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_particle_lies_on_the_floor_by_its_radius_and_depth() {
        let reading = Default::default();
        let read = |map: serde_json::Value| Floor::read(&Def { map: map.as_object().unwrap(), reading: &reading });
        assert!(read(json!({ "m_bProjectWorld": false, "m_hProjectedMaterial": "a.vmat" })).is_none());
        // Riki's names it in a list, Enigma's alone; the depth counts only when it is switched on
        let riki = read(json!({ "m_vecProjectedMaterials": [{ "m_hMaterial": "b.vmat" }], "m_flMinProjectionDepth": -512.0 })).unwrap();
        assert_eq!((riki.material.as_str(), riki.depth), ("b.vmat", [-128.0, 128.0]));
        let enigma = json!({ "m_hProjectedMaterial": "a.vmat", "m_bEnableProjectedDepthControls": true, "m_flMinProjectionDepth": -512.0 });
        let enigma = read(enigma).unwrap();
        let mut world = crate::particle::state::World::new(1);
        world.nodes.push(Default::default());
        let mut p = Particle::new(Default::default(), 0, 0.0);
        (p.now.radius, p.now.alpha, p.now.alpha2) = (33.0, 0.5, 1.0);
        let mut faded = Particle::new(Default::default(), 1, 0.0);
        (faded.now.radius, faded.now.alpha) = (33.0, 0.0);
        let s = Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 };
        let out = enigma.fill(&[p, faded], &s, [0; HEAD]);
        let number = |i: usize| f32::from_le_bytes(out[HEAD + i * 4..HEAD + i * 4 + 4].try_into().unwrap());
        assert_eq!((out.len(), out[0]), (SIZE, 1));
        assert_eq!([3, 6, 7, 11].map(number), [33.0, -512.0, 128.0, 0.5]);
    }
}
