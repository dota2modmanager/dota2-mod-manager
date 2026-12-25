//! The cards of the particles in a scene: a draw of the game's `spritecard` shader for each renderer,
//! with room for as many cards as its system may have particles.

use ash::vk;

use crate::assembly::{Assembly, FRAME, PIXEL, VERTEX};
use crate::particle::card::{Card, Over, PIXEL_SIZE, VERTEX_SIZE};
use crate::particle::layer::{stand_in, Texture, GRADIENT};
use crate::particle::sheet::WIDTH;
use crate::scene::{Attribute, Binding, Blend, Draw, Image, Resource, Sampler, Shader, Shape, State, Stream};
use crate::spirv::Interface;
use crate::Result;

/// The shader's name.
pub const CARDS: &str = "spritecard";

/// Where the shader looks for what it draws with; its file does not say. Constants of the vertex
/// shader's own lie after the pixel shader's, which both read.
const OWN_CONSTANTS: u32 = 1;
const SHEETS: u32 = 30;
const SHEET_SAMPLER: u32 = 14;
/// The textures of the layers, and how they are read: over and over, or once.
const LAYERS: [u32; 5] = [31, 33, 34, 35, 36];
/// The first layer once more, where a card looks for it that bends what is behind it or darkens it.
const FIRST_AGAIN: u32 = 32;
/// What is behind, for one that bends it.
const BEHIND: u32 = 34;
const BEHIND_SAMPLER: u32 = 16;
/// How far the solid part of the scene is, for one with soft edges.
const SOLID: u32 = 38;
const WRAPPED: u32 = 15;
const CLAMPED: u32 = 17;

const CORNERS: u32 = 0;
const EACH: u32 = 1;

/// Where a card lies in the scene.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub draw: usize,
    /// The buffers of its cards and of the constants of both shaders.
    pub cards: usize,
    pub pixel: usize,
    pub vertex: usize,
    /// The height of the picture of its sheets.
    pub tall: usize,
}

fn sampler(address: vk::SamplerAddressMode, filter: vk::Filter) -> Sampler {
    Sampler {
        filter,
        mip_filter: vk::SamplerMipmapMode::LINEAR,
        address: [address; 3],
        anisotropy: 0.0,
        compare: None,
        border: vk::BorderColor::FLOAT_TRANSPARENT_BLACK,
    }
}

fn blend(over: Over) -> Blend {
    use vk::BlendFactor as F;
    match over {
        Over::Alpha(_) => Blend {
            op: vk::BlendOp::ADD,
            color: [F::ONE, F::ONE_MINUS_SRC_ALPHA],
            alpha: [F::ONE, F::ONE_MINUS_SRC_ALPHA],
        },
        Over::Modulate => {
            Blend { op: vk::BlendOp::ADD, color: [F::DST_COLOR, F::SRC_COLOR], alpha: [F::ZERO, F::ONE] }
        }
        // the factors have no say in it
        Over::Lighten => Blend { op: vk::BlendOp::MAX, color: [F::ONE, F::ONE], alpha: [F::ONE, F::ONE] },
    }
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl Assembly<'_> {
    /// Both shaders of a card, the same for all cards with the same switches.
    fn card_shaders(&mut self, card: &Card) -> Result<[usize; 2]> {
        let switches = card.switches();
        if let Some((_, known)) = self.card_shaders.iter().find(|(s, _)| *s == switches) {
            return Ok(*known);
        }
        let files = self.library.shaders(CARDS, self.files)?;
        let mut made = [0; 2];
        for (i, file) in [&files.vertex, &files.pixel].into_iter().enumerate() {
            let spirv = file.compiled(&switches[i])?.spirv;
            let entry = Interface::read(&spirv).entry;
            self.scene.shaders.push(Shader { spirv, entry });
            made[i] = self.scene.shaders.len() - 1;
        }
        self.card_shaders.push((switches, made));
        Ok(made)
    }

    fn layer_picture(&mut self, card: &Card, layer: usize) -> Result<usize> {
        let l = &card.layers[layer];
        match &l.texture {
            Texture::Gradient(pixels) => Ok(self.image(Image {
                format: if l.raw { vk::Format::R8G8B8A8_UNORM } else { vk::Format::R8G8B8A8_SRGB },
                shape: Shape::Flat,
                width: GRADIENT as u32,
                height: 1,
                mips: vec![pixels.clone()],
            })),
            Texture::File(name) => match self.picture(name, !l.raw) {
                // what is laid over darkens with a picture it was not made for
                Err(e) if card.over == Over::Modulate => Err(e),
                Err(_) => self.picture(stand_in(name), !l.raw),
                found => found,
            },
        }
    }

    /// A draw for a card, with no cards in it yet.
    pub fn card(&mut self, card: &Card, room: usize) -> Result<Spot> {
        let shaders = self.card_shaders(card)?;
        let layers = (0..card.layers.len()).map(|i| self.layer_picture(card, i)).collect::<Result<Vec<_>>>()?;
        let (sheets, tall) = card.sheets().unwrap_or_else(|| (vec![0.0; WIDTH as usize * 4], 1));
        let sheets = self.image(Image {
            format: vk::Format::R32G32B32A32_SFLOAT,
            shape: Shape::Flat,
            width: WIDTH,
            height: tall,
            mips: vec![bytes(&sheets)],
        });

        let (stride, fields) = card.fields();
        let (corners, triangles) = card.mesh();
        let corners = self.buffer(bytes(&corners));
        let cards = self.buffer(vec![0; room.max(1) * stride as usize]);
        let index_count = triangles.len() as u32;
        let index_buffer = self.buffer(triangles.into_iter().flat_map(u16::to_le_bytes).collect());
        let pixel = self.buffer(vec![0; PIXEL_SIZE]);
        let vertex = self.buffer(vec![0; VERTEX_SIZE]);

        let mut bindings = self.common.clone();
        let mut bind = |set, binding, resource| bindings.push(Binding { set, binding, resource });
        bind(VERTEX, 0, Resource::Uniform(pixel));
        bind(VERTEX, OWN_CONSTANTS, Resource::Uniform(vertex));
        bind(PIXEL, 0, Resource::Uniform(pixel));
        let format = vk::Format::R32G32B32A32_SFLOAT;
        bind(VERTEX, SHEETS, Resource::Image { image: sheets, format, opaque: false });
        if card.bend.is_some() {
            bind(FRAME, BEHIND, Resource::Behind);
        }
        if card.soft.is_some() {
            bind(FRAME, SOLID, Resource::Solid);
        }
        let again = layers.first().filter(|_| card.bend.is_some() || card.over == Over::Modulate);
        let again = again.map(|image| (FIRST_AGAIN, image));
        for (binding, &image) in LAYERS.into_iter().zip(&layers).chain(again) {
            let format = self.scene.images[image].format;
            bind(PIXEL, binding, Resource::Image { image, format, opaque: false });
        }
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        for (set, binding, address, filter) in [
            (VERTEX, SHEET_SAMPLER, edge, vk::Filter::NEAREST),
            (PIXEL, WRAPPED, vk::SamplerAddressMode::REPEAT, vk::Filter::LINEAR),
            (PIXEL, CLAMPED, edge, vk::Filter::LINEAR),
            (FRAME, BEHIND_SAMPLER, edge, vk::Filter::LINEAR),
        ] {
            if binding == BEHIND_SAMPLER && card.bend.is_none() {
                continue;
            }
            let resource = Resource::Sampler(self.sampler(&sampler(address, filter)));
            bindings.push(Binding { set, binding, resource });
        }
        // whatever else the shaders name is there to be named, not to be seen
        for shader in shaders {
            for (set, binding, shape) in Interface::read(&self.scene.shaders[shader].spirv).pictures {
                if bindings.iter().any(|b| (b.set, b.binding) == (set, binding)) {
                    continue;
                }
                let (format, color) = match set {
                    FRAME => (vk::Format::D32_SFLOAT, 1f32.to_le_bytes()),
                    _ => (vk::Format::R8G8B8A8_UNORM, [255; 4]),
                };
                let image = self.image(crate::assembly::pixel(format, color, shape));
                bindings.push(Binding { set, binding, resource: Resource::Image { image, format, opaque: false } });
            }
        }

        let field = |&(location, floats, offset): &(u32, u32, u32)| Attribute {
            location,
            binding: EACH,
            format: if floats == 4 { vk::Format::R32G32B32A32_SFLOAT } else { vk::Format::R32G32B32_SFLOAT },
            offset,
        };
        let corner = Attribute { location: 0, binding: CORNERS, format: vk::Format::R32G32_SFLOAT, offset: 0 };
        self.scene.draws.push(Draw {
            vertex_shader: shaders[0],
            pixel_shader: shaders[1],
            streams: vec![
                Stream { binding: CORNERS, buffer: corners, stride: 8, per_instance: false },
                Stream { binding: EACH, buffer: cards, stride, per_instance: true },
            ],
            attributes: std::iter::once(corner).chain(fields.iter().map(field)).collect(),
            index_buffer,
            index_width: 2,
            index_count,
            instances: 0,
            bindings,
            state: State {
                viewport: self.viewport,
                cull_back: false,
                depth_test: !card.through,
                depth_write: false,
                depth_bias: [0.0; 2],
                blend: Some(blend(card.over)),
            },
            glow: card.glow,
        });
        Ok(Spot { draw: self.scene.draws.len() - 1, cards, pixel, vertex, tall: tall as usize })
    }
}
