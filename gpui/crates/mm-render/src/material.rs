//! A material (`.vmat_c`) turned into what its shader takes: the variant, the constants, the
//! textures and how they are sampled.

use ash::vk;
use mm_core::loadout_material::{read_loadout_material, NativeMaterial};
use mm_core::material::{attribute_token, material_expressions, Expression};

use crate::expression::{self, Inputs, Value};
use crate::scene::{Blend, Sampler, State};
use crate::states::States;
use crate::tables::{Combo, Register, Variable};
use crate::vcs::{Input, ShaderFile};
use crate::{Error, Result};

/// Where the shaders' texture and sampler slots start among the bindings of a descriptor set.
const TEXTURES: u32 = 30;
const SAMPLERS: u32 = 14;
/// What the game filters textures with unless a shader asks otherwise; its setting goes up to 16.
const ANISOTROPY: f32 = 4.0;

#[derive(Clone)]
pub struct Material {
    given: NativeMaterial,
    /// Parameters a program of the material's own works out.
    expressions: Vec<Expression>,
}

/// What a stage needs to rebuild its constant buffer when dynamic material attributes change.
#[derive(Clone)]
pub struct ConstantBlock {
    material: Material,
    variables: Vec<Variable>,
    features: Vec<String>,
    places: Vec<(usize, u16)>,
    size: usize,
}

impl ConstantBlock {
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// True when a constant may read `Frame::values` or `Frame::time`.
    pub fn is_dynamic(&self) -> bool {
        !self.material.expressions.is_empty()
            || self.places.iter().any(|&(index, _)| {
                self.variables.get(index).is_some_and(|v| !v.from_code.is_empty() || v.expression.is_some())
            })
    }

    pub fn bytes(&self, frame: &Frame) -> Result<Vec<u8>> {
        let given = Given { material: &self.material, variables: &self.variables, features: &self.features, frame };
        let mut out = vec![0; self.size];
        fill_constants(&mut out, &self.places, &given)?;
        Ok(out)
    }
}

/// What the game's code decides and the material does not.
#[derive(Debug, Clone)]
pub struct Frame {
    /// Values by the name the shaders ask for (`$cloakfactor`). One nobody gives is zero where the
    /// shader takes it as it is, and the material's own number where an expression asks first.
    pub values: Vec<(String, Value)>,
    /// Switches that are not the material's: `S_MODE_FORWARD`, `S_SHADER_QUALITY`, the `D_...` ones.
    pub switches: Vec<(String, i64)>,
    pub time: f32,
}

impl Default for Frame {
    /// A hero no spell is drawn over.
    fn default() -> Frame {
        Frame { values: vec![("$detail2tint".into(), [0.0; 4])], switches: vec![], time: 0.0 }
    }
}

/// One stage of a material, ready for a draw.
#[derive(Debug, Clone)]
pub struct Program {
    pub spirv: Vec<u32>,
    /// The constant buffer, binding 0 of the stage's own set; empty when the variant has none.
    pub constants: Vec<u8>,
    pub textures: Vec<TextureSlot>,
    pub samplers: Vec<(u32, u32, Sampler)>,
    /// For a vertex shader, the fields it takes of a vertex.
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextureSlot {
    pub set: u32,
    pub binding: u32,
    pub from: TextureFrom,
    pub srgb: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TextureFrom {
    /// A `.vtex` of the game, and the shader's own colour for when there is no such file.
    File(String, Value),
    /// The material names none: the shader's own colour for it.
    Plain(Value),
    /// The game's code supplies it, under this name.
    Code(String),
}

impl Material {
    pub fn read(file: &[u8]) -> Result<Material> {
        let Some(given) = read_loadout_material(Some(file)) else {
            return Err(Error::Material("not a material this reader knows".into()));
        };
        Ok(Material { given, expressions: material_expressions(file).map_err(Error::Material)? })
    }

    /// The shader's name without its extension, `hero`.
    pub fn shader(&self) -> &str {
        self.given.shader.strip_suffix(".vfx").unwrap_or(&self.given.shader)
    }

    pub fn switch(&self, name: &str) -> i64 {
        self.given.ints.get(name).map_or(0, |v| *v as i64)
    }

    pub fn float(&self, name: &str) -> f32 {
        self.given.floats.get(name).map_or(0.0, |v| *v as f32)
    }

    pub fn texture_file(&self, name: &str) -> Option<&str> {
        self.given.textures.get(name).map(String::as_str)
    }

    /// `features` is the list out of the shader's `_features.vcs`.
    pub fn program(&self, shader: &ShaderFile, features: &[String], frame: &Frame) -> Result<Program> {
        let (out, _) = self.build(shader, features, frame)?;
        Ok(out)
    }

    /// Like `program`, and keeps what is needed to refill the constant buffer each frame.
    pub fn stage(&self, shader: &ShaderFile, features: &[String], frame: &Frame) -> Result<(Program, ConstantBlock)> {
        let (out, places) = self.build(shader, features, frame)?;
        let block = ConstantBlock {
            material: self.clone(),
            variables: shader.variables().to_vec(),
            features: features.to_vec(),
            places,
            size: out.constants.len(),
        };
        Ok((out, block))
    }

    /// How its pixels go over those behind, as the shader's files have it for the variant.
    pub fn state(&self, states: &States, features: &[String], frame: &Frame, viewport: [f32; 4]) -> Result<State> {
        let Some((mut s, own)) = states.of(|c| self.wanted(c, features, frame)) else {
            return Err(Error::Material("the shader has no state for its variant".into()));
        };
        let given = Given { material: self, variables: &states.variables, features, frame };
        for v in own {
            let value = given.value(v)?[0] as u32;
            match v.name.as_str() {
                "BlendEnable" => s.blend = value != 0,
                "SrcBlend" => s.source = value,
                "DstBlend" => s.target = value,
                "DepthEnable" => s.depth_test = value != 0,
                "DepthWriteEnable" => s.depth_write = value != 0,
                "CullMode" => s.cull = value,
                _ => {}
            }
        }
        let blend = Blend {
            op: vk::BlendOp::ADD,
            color: [factor(s.source), factor(s.target)],
            // what covers the picture; the game keeps something of its own there
            alpha: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
        };
        Ok(State {
            viewport,
            cull_back: s.cull != 0,
            depth_test: s.depth_test,
            depth_write: s.depth_write,
            depth_bias: [0.0; 2],
            blend: s.blend.then_some(blend),
        })
    }

    /// The value a switch of the shader takes: the material's, or the game's code's.
    fn wanted(&self, c: &Combo, features: &[String], frame: &Frame) -> i64 {
        match c.feature.and_then(|f| features.get(f)) {
            Some(f) => self.switch(f),
            None => frame.switches.iter().find(|s| s.0 == c.name).map_or(c.min, |s| s.1),
        }
    }

    fn build(&self, shader: &ShaderFile, features: &[String], frame: &Frame) -> Result<(Program, Vec<(usize, u16)>)> {
        let switches = shader.switches(|c| self.wanted(c, features, frame));
        let variant = shader.compiled(&switches)?;
        let given = Given { material: self, variables: shader.variables(), features, frame };

        let mut out = Program {
            spirv: variant.spirv,
            constants: vec![0; variant.constants],
            textures: vec![],
            samplers: vec![],
            inputs: variant.inputs.to_vec(),
        };
        let mut places = Vec::new();
        let mut normals = Vec::new();
        for place in variant.places {
            let Some(v) = shader.variables().get(place.variable) else {
                return Err(Error::Material("the shader uses a variable it does not list".into()));
            };
            let Some(at) = place.at else { continue };
            match v.register {
                Register::Integer | Register::Float => places.push((place.variable, at)),
                Register::Texture => {
                    normals.push(v.name.starts_with("g_tNormal"));
                    out.textures.push(TextureSlot {
                        set: place.set,
                        binding: TEXTURES + u32::from(at),
                        from: self.texture(v),
                        srgb: v.bits & 1 != 0,
                    })
                }
                Register::SamplerState => {
                    let (set, binding) = (place.set, SAMPLERS + u32::from(at));
                    let known = out.samplers.iter().position(|s| (s.0, s.1) == (set, binding));
                    let i = known.unwrap_or_else(|| {
                        out.samplers.push((set, binding, usual_sampler()));
                        out.samplers.len() - 1
                    });
                    set_state(&mut out.samplers[i].2, v)?;
                }
                Register::State | Register::Other => {}
            }
        }
        if let Some((_, on)) = switches.iter().find(|s| s.0 == "D_NORMAL_MAP") {
            seat_normals(&mut out.textures, &normals, *on != 0);
        }
        fill_constants(&mut out.constants, &places, &given)?;
        Ok((out, places))
    }

    fn texture(&self, v: &Variable) -> TextureFrom {
        if !v.from_code.is_empty() {
            return TextureFrom::Code(v.from_code.clone());
        }
        match self.given.textures.get(&v.name) {
            Some(t) if !t.is_empty() => TextureFrom::File(t.clone(), v.default),
            _ => TextureFrom::Plain(v.default),
        }
    }
}

/// The file has one list of places for every variant, and numbers it as if there were no normal maps: a
/// map shares its place with the picture after it. With the maps on each takes a place of its own and
/// moves what comes after it on by one; with them off the variant has none.
fn seat_normals(textures: &mut Vec<TextureSlot>, normals: &[bool], on: bool) {
    let listed: Vec<(u32, u32, bool)> = textures.iter().zip(normals).map(|(t, n)| (t.set, t.binding, *n)).collect();
    let before = |i: usize| {
        let (set, at, normal) = listed[i];
        let maps = listed.iter().enumerate().filter(|(_, m)| m.2 && m.0 == set);
        maps.filter(|&(k, m)| m.1 < at || m.1 == at && (!normal || k < i)).count() as u32
    };
    if on {
        textures.iter_mut().enumerate().for_each(|(i, t)| t.binding += before(i));
    } else {
        let mut normals = normals.iter();
        textures.retain(|_| normals.next() != Some(&true));
    }
}

/// A factor of blending by the number the game gives it.
fn factor(number: u32) -> vk::BlendFactor {
    use vk::BlendFactor as F;
    match number {
        0 => F::ZERO,
        2 => F::SRC_COLOR,
        3 => F::ONE_MINUS_SRC_COLOR,
        4 => F::SRC_ALPHA,
        5 => F::ONE_MINUS_SRC_ALPHA,
        6 => F::DST_ALPHA,
        7 => F::ONE_MINUS_DST_ALPHA,
        8 => F::DST_COLOR,
        9 => F::ONE_MINUS_DST_COLOR,
        _ => F::ONE,
    }
}

fn fill_constants(out: &mut [u8], places: &[(usize, u16)], given: &Given) -> Result<()> {
    for &(index, at) in places {
        let Some(v) = given.variables.get(index) else {
            return Err(Error::Material("the shader uses a variable it does not list".into()));
        };
        let value = given.value(v)?;
        for (i, x) in value.into_iter().take(v.components).enumerate() {
            let from = (usize::from(at) + i) * 4;
            let Some(to) = out.get_mut(from..from + 4) else {
                return Err(Error::Material(format!("{} lies past the constants", v.name)));
            };
            let integer = v.register == Register::Integer;
            to.copy_from_slice(&if integer { (x as i32).to_le_bytes() } else { x.to_le_bytes() });
        }
    }
    Ok(())
}

struct Given<'a> {
    material: &'a Material,
    variables: &'a [Variable],
    features: &'a [String],
    frame: &'a Frame,
}

impl Given<'_> {
    fn value(&self, v: &Variable) -> Result<Value> {
        if !v.from_code.is_empty() {
            return Ok(self.attribute(attribute_token(&v.from_code)).unwrap_or_default());
        }
        match &v.expression {
            Some(code) => expression::evaluate(code, self),
            None => Ok(self.plain(v)),
        }
    }

    /// The material's own value, or the shader's default.
    fn plain(&self, v: &Variable) -> Value {
        let m = self.material;
        // an expression the machine cannot run leaves the number the material was saved with
        if let Some(e) = m.expressions.iter().find(|e| e.name == v.name) {
            if let Ok(value) = expression::evaluate(&e.code, self) {
                return value;
            }
        }
        if let Some(x) = m.given.floats.get(&v.name).or(m.given.ints.get(&v.name)) {
            return [*x as f32; 4];
        }
        match m.given.vectors.get(&v.name) {
            Some(x) => std::array::from_fn(|i| x.get(i).map_or(0.0, |v| *v as f32)),
            None => v.default,
        }
    }
}

impl Inputs for Given<'_> {
    fn parameter(&self, token: u32) -> Option<Value> {
        self.variables.iter().find(|v| attribute_token(&v.name) == token).map(|v| self.plain(v))
    }

    fn attribute(&self, token: u32) -> Option<Value> {
        self.frame.values.iter().find(|v| attribute_token(&v.0) == token).map(|v| v.1)
    }

    fn feature(&self, index: usize) -> i64 {
        self.features.get(index).map_or(0, |f| self.material.switch(f))
    }

    fn time(&self) -> f32 {
        self.frame.time
    }
}

fn usual_sampler() -> Sampler {
    Sampler {
        filter: vk::Filter::LINEAR,
        mip_filter: vk::SamplerMipmapMode::LINEAR,
        address: [vk::SamplerAddressMode::REPEAT; 3],
        anisotropy: ANISOTROPY,
        compare: None,
        border: vk::BorderColor::FLOAT_TRANSPARENT_BLACK,
    }
}

/// One state of a sampler, in the numbers the shader files use (Direct3D's, for the filter).
fn set_state(s: &mut Sampler, v: &Variable) -> Result<()> {
    let value = v.default[0] as u32;
    let unknown = || Err(Error::Material(format!("sampler state {} = {value} is not known here yet", v.name)));
    match v.bits {
        0 => {
            let linear = |bit: u32| value & bit != 0;
            s.filter = if linear(4) { vk::Filter::LINEAR } else { vk::Filter::NEAREST };
            s.mip_filter = if linear(1) { vk::SamplerMipmapMode::LINEAR } else { vk::SamplerMipmapMode::NEAREST };
            s.anisotropy = if linear(0x40) { ANISOTROPY } else { 0.0 };
        }
        1..=3 => {
            s.address[usize::from(v.bits) - 1] = match value {
                0 => vk::SamplerAddressMode::REPEAT,
                1 => vk::SamplerAddressMode::MIRRORED_REPEAT,
                2 => vk::SamplerAddressMode::CLAMP_TO_EDGE,
                3 => vk::SamplerAddressMode::CLAMP_TO_BORDER,
                _ => return unknown(),
            }
        }
        4 if v.default[0] > 0.5 => s.border = vk::BorderColor::FLOAT_OPAQUE_WHITE,
        10 if value == 3 => s.compare = Some(vk::CompareOp::LESS_OR_EQUAL),
        10 => return unknown(),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, components: usize, default: [f32; 4]) -> Variable {
        Variable {
            name: name.into(),
            register: Register::Float,
            components,
            default,
            from_code: String::new(),
            expression: None,
            bits: 0,
        }
    }

    fn read_attr(name: &str) -> Vec<u8> {
        let mut code = vec![0x19];
        code.extend(attribute_token(name).to_le_bytes());
        code.push(0x00);
        code
    }

    #[test]
    fn a_normal_map_takes_a_place_of_its_own() {
        let slot = |binding| TextureSlot { set: 1, binding, from: TextureFrom::Plain([0.0; 4]), srgb: false };
        let normals = [false, true, false, false];
        let all = || [30, 32, 32, 33].map(slot).to_vec();
        let (mut on, mut off) = (all(), all());
        seat_normals(&mut on, &normals, true);
        seat_normals(&mut off, &normals, false);
        assert_eq!(on.iter().map(|t| t.binding).collect::<Vec<_>>(), [30, 32, 33, 34]);
        assert_eq!(off.iter().map(|t| t.binding).collect::<Vec<_>>(), [30, 32, 33]);
    }

    #[test]
    fn a_constant_block_recomputes_dynamic_expressions_from_frame_values() {
        let material = Material {
            given: NativeMaterial::default(),
            expressions: vec![
                Expression { name: "g_flDetailBlendFactor".into(), code: read_attr("$BLEND") },
                Expression { name: "g_vSpecularColor".into(), code: read_attr("$SPECULAR") },
            ],
        };
        let block = ConstantBlock {
            material,
            variables: vec![var("g_flDetailBlendFactor", 1, [0.0; 4]), var("g_vSpecularColor", 3, [1.0; 4])],
            features: vec![],
            places: vec![(0, 0), (1, 1)],
            size: 16,
        };
        assert!(block.is_dynamic());
        let frame = Frame {
            values: vec![("$BLEND".into(), [0.75; 4]), ("$SPECULAR".into(), [0.2, 0.4, 0.6, 0.0])],
            ..Frame::default()
        };
        let bytes = block.bytes(&frame).unwrap();
        let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        assert_eq!(floats, [0.75, 0.2, 0.4, 0.6]);
    }
}
