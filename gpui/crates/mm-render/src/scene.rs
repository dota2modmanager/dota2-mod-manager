//! What to draw: buffers, pictures and shaders in lists, and draw calls naming them by their place
//! in those lists. Formats and states are Vulkan's own, since that is what the game's files and
//! shaders are written against.

use ash::vk;

#[derive(Debug, Default)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub buffers: Vec<Vec<u8>>,
    pub images: Vec<Image>,
    pub samplers: Vec<Sampler>,
    pub shaders: Vec<Shader>,
    pub draws: Vec<Draw>,
    /// What is drawn from the light before each frame; None leaves the scene without shadows.
    pub shadow: Option<Shadow>,
}

/// The picture of how far from the light the nearest thing lies.
#[derive(Debug)]
pub struct Shadow {
    /// Its place among the pictures of the scene: a square depth picture with no contents of its own.
    pub image: usize,
    pub draws: Vec<Draw>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Shape {
    #[default]
    Flat,
    /// Six faces of `width` by `height`, one after another in each mip.
    Cube,
    /// This many slices, halved with each mip like the sides.
    Volume(u32),
}

impl Shape {
    pub fn layers(self) -> u32 {
        if self == Shape::Cube {
            6
        } else {
            1
        }
    }

    pub fn depth(self, level: usize) -> u32 {
        match self {
            Shape::Volume(slices) => (slices >> level).max(1),
            _ => 1,
        }
    }
}

/// A picture as the GPU stores it, the largest mip first.
#[derive(Debug, Clone)]
pub struct Image {
    pub format: vk::Format,
    pub shape: Shape,
    pub width: u32,
    pub height: u32,
    pub mips: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sampler {
    pub filter: vk::Filter,
    pub mip_filter: vk::SamplerMipmapMode,
    pub address: [vk::SamplerAddressMode; 3],
    /// 0 is no anisotropic filtering.
    pub anisotropy: f32,
    /// A shadow sampler compares instead of reading.
    pub compare: Option<vk::CompareOp>,
    pub border: vk::BorderColor,
}

#[derive(Debug, Clone)]
pub struct Shader {
    pub spirv: Vec<u32>,
    pub entry: String,
}

#[derive(Debug, Clone)]
pub struct Draw {
    pub vertex_shader: usize,
    pub pixel_shader: usize,
    pub streams: Vec<Stream>,
    pub attributes: Vec<Attribute>,
    pub index_buffer: usize,
    /// 2 or 4 bytes an index.
    pub index_width: u32,
    pub index_count: u32,
    pub instances: u32,
    pub bindings: Vec<Binding>,
    pub state: State,
    /// Only its blurred light is seen, on top of the finished picture.
    pub glow: bool,
}

/// A vertex buffer; `binding` is the number the attributes name it by.
#[derive(Debug, Clone)]
pub struct Stream {
    pub binding: u32,
    pub buffer: usize,
    pub stride: u32,
    pub per_instance: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub location: u32,
    pub binding: u32,
    pub format: vk::Format,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub set: u32,
    pub binding: u32,
    pub resource: Resource,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Resource {
    Uniform(usize),
    Storage(usize),
    /// The format can differ from the picture's own: the game reads its masks without sRGB.
    Image {
        image: usize,
        format: vk::Format,
        /// Alpha read as 1, for the pictures whose alpha means nothing.
        opaque: bool,
    },
    Sampler(usize),
    /// What is drawn so far, the viewport of this draw in the top left corner.
    Behind,
    /// How far the solid part of the scene is at each pixel, for what grows thin close to it.
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// x, y, width, height in pixels of the scene.
    pub viewport: [f32; 4],
    pub cull_back: bool,
    /// Hidden by what is nearer; off, it goes over everything drawn before it.
    pub depth_test: bool,
    pub depth_write: bool,
    /// How far it is pulled to the eye before it is compared, in the depth's smallest steps and by its
    /// slope: what lies in the very plane of another surface has to win over it at every pixel.
    pub depth_bias: [f32; 2],
    pub blend: Option<Blend>,
}

/// Source and destination factors for the colour and for alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blend {
    pub op: vk::BlendOp,
    pub color: [vk::BlendFactor; 2],
    pub alpha: [vk::BlendFactor; 2],
}
