//! The small lights some effects throw on the hero (`C_OP_RenderDeferredLight`): Magnus' hammer lights
//! his beard. The game adds each over the solid part of the picture, and so does a second draw of
//! every part here, with a shader of our own (shaders/lamps.frag).

use ash::vk;

use crate::assembly::Assembly;
use crate::expression::srgb_to_linear;
use crate::material::Material;
use crate::particle::card::{tint, Tint, WHITE};
use crate::particle::state::{Particle, Scope};
use crate::particle::value::{Def, Number, Strength, Vector};
use crate::scene::{Binding, Blend, Draw, Resource, Shader};

/// So many lights at once, and the size of their buffer: how many there are, then each one's two vectors.
const MOST: usize = 32;
const SIZE: usize = 16 + MOST * 32;
/// The set of the pixel shader and what it reads there.
const PIXEL: u32 = 1;
const THING: u32 = 0;
const LAMPS: u32 = 1;
const BETWEEN: u32 = 16;
const PAINT: u32 = 30;

/// One light: where it is, how far it reaches, its colour, and over what part of its reach it fades.
type Light = [f32; 8];

/// A renderer whose particles are lights.
pub(crate) struct Lamp {
    strength: Strength,
    radius: Number,
    alpha: Number,
    color: Vector,
    tint: Tint,
    fades: f32,
}

impl Lamp {
    pub fn read(d: &Def) -> Lamp {
        Lamp {
            strength: Strength::read(*d),
            radius: d.number("m_flRadiusScale", 1.0),
            alpha: d.number("m_flAlphaScale", 1.0),
            color: d.vector("m_vecColorScale", WHITE),
            tint: tint(d.text("m_nColorBlendType")),
            fades: (1.0 - d.num("m_flStartFalloff", 0.25) as f32).clamp(0.01, 1.0),
        }
    }

    pub fn fill(&self, particles: &[Particle], s: &Scope, out: &mut Vec<Light>) {
        if self.strength.now(s) <= 0.0 {
            return;
        }
        for p in particles {
            let reach = (p.now.radius * self.radius.get(p, s)) as f32;
            let bright = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s);
            // the game keeps the colour in bytes and takes them through the curve of sRGB
            let color = self.tint.on(p.now.color, self.color.get(p, s)).map(|c| srgb_to_linear(c.clamp(0.0, 1.0) as f32).into());
            let (at, color) = (p.now.pos, color * bright);
            let light = [at.x, at.y, at.z, 0.0, color.x, color.y, color.z, 0.0].map(|v| v as f32);
            if reach > 0.0 && bright > 0.0 && light.iter().all(|v| v.is_finite()) {
                let [x, y, z, _, r, g, b, _] = light;
                out.push([x, y, z, reach, r, g, b, self.fades]);
            }
        }
    }
}

/// The lights as the shader takes them: those that light the most, when there are too many.
pub(crate) fn bytes(lights: &mut Vec<Light>) -> Vec<u8> {
    if lights.len() > MOST {
        let most = |l: &Light| l[3] * l[4].max(l[5]).max(l[6]);
        lights.sort_by(|a, b| most(b).total_cmp(&most(a)));
        lights.truncate(MOST);
    }
    let mut out = (lights.len() as u32).to_le_bytes().to_vec();
    out.resize(16, 0);
    out.extend(lights.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out.resize(SIZE, 0);
    out
}

/// What a scene with lights gathers while its figures are drawn.
pub(crate) struct Lit {
    pub buffer: usize,
    /// By the shader of the thing: a hero's, a pedestal's.
    shaders: [(&'static str, usize); 2],
    /// What waits for the last of the solid parts; None once they are all there, and what comes later (the
    /// models an effect is made of) is lit at once.
    draws: Option<Vec<Draw>>,
}

impl Assembly<'_> {
    /// From here on every solid part drawn is there once more for the lights.
    pub(crate) fn light(&mut self) {
        let compiled: [(_, &[u8]); 2] = [
            ("hero", include_bytes!("shaders/lamps.frag.spv")),
            ("global_lit_simple", include_bytes!("shaders/lamps_simple.frag.spv")),
        ];
        let shaders = compiled.map(|(of, code)| {
            let spirv = code.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
            self.scene.shaders.push(Shader { spirv, entry: "main".into() });
            (of, self.scene.shaders.len() - 1)
        });
        self.lit = Some(Lit { buffer: self.buffer(bytes(&mut vec![])), shaders, draws: Some(vec![]) });
    }

    /// The same part for the lights, to be drawn right after it, unless it waits. None for what is
    /// drawn with a shader not known here.
    pub(crate) fn lit(&mut self, material: &Material, draw: &Draw) -> Option<Draw> {
        let lit = self.lit.as_ref()?;
        let (lamps, shader) = (lit.buffer, lit.shaders.iter().find(|s| s.0 == material.shader())?.1);
        let has = |binding| draw.bindings.iter().any(|b| (b.set, b.binding) == (PIXEL, binding));
        if draw.state.blend.is_some() || !has(PAINT) || !has(BETWEEN) {
            return None;
        }
        let least: f32 = if material.switch("F_ALPHA_TEST") > 0 { 0.5 } else { -1.0 };
        let thing = self.buffer([least, 0.0, 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes).collect());
        let mut again = draw.clone();
        again.pixel_shader = shader;
        again.bindings.retain(|b| b.set != PIXEL || matches!(b.binding, PAINT | BETWEEN));
        again.bindings.extend([(THING, thing), (LAMPS, lamps)].map(|(binding, buffer)| Binding {
            set: PIXEL,
            binding,
            resource: Resource::Uniform(buffer),
        }));
        again.state.depth_write = false;
        again.state.blend = Some(Blend {
            op: vk::BlendOp::ADD,
            color: [vk::BlendFactor::ONE; 2],
            alpha: [vk::BlendFactor::ZERO, vk::BlendFactor::ONE],
        });
        match self.lit.as_mut().and_then(|l| l.draws.as_mut()) {
            Some(waiting) => {
                waiting.push(again);
                None
            }
            None => Some(again),
        }
    }

    /// Lays the lights over the solid part, and says where they are.
    pub(crate) fn lay_lights(&mut self) -> Option<usize> {
        let lit = self.lit.as_mut()?;
        self.scene.draws.extend(lit.draws.take().unwrap_or_default());
        Some(lit.buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_lights_are_kept() {
        let light = |reach: f32| [0.0, 0.0, 0.0, reach, 1.0, 0.5, 0.0, 0.75];
        let mut many: Vec<Light> = (1..=40).map(|i| light(i as f32)).collect();
        let out = bytes(&mut many);
        assert_eq!((out.len(), out[0]), (SIZE, 32));
        assert_eq!((many[0][3], many[31][3]), (40.0, 9.0));
        assert_eq!(bytes(&mut vec![]), vec![0; SIZE]);
    }
}
