//! A `Scene` out of the game's files: the meshes of the hero and of what it wears, each drawn with
//! the shaders, constants and pictures its material asks for.

use std::collections::HashMap;

use ash::vk;

use crate::backdrop::{fade, Backdrop};
use crate::effects::Effects;
use crate::face::Moved;
use crate::library::Library;
use crate::material::{ConstantBlock, Frame, Material, Program, TextureFrom};
use crate::model::{Field, Mesh, MeshDraw, Model, VertexBuffer};
use crate::pose::Rows;
use crate::scene::{Attribute, Binding, Draw, Image, Resource, Sampler, Scene, Shader, Shadow, Shape, State, Stream};
use crate::spirv::{blooming, Interface};
use crate::stage::{Stage, SHADOW_SIDE};
use crate::texture;
use crate::vcs::Input;
use crate::{Error, Result};

/// The sets the shaders expect: the vertex shader's own, the pixel shader's own, and the frame's.
pub(crate) const VERTEX: u32 = 0;
pub(crate) const PIXEL: u32 = 1;
pub(crate) const FRAME: u32 = 3;
pub(crate) const BONES: u32 = 30;
pub(crate) const INSTANCES: u32 = 40;
/// Ahead of an instance's bones lie its scale and its place in the picture of the faces.
const BEFORE_BONES: usize = 2;
/// The game marks the bone offsets so; the shaders read the 24 bits below.
const OFFSET_MARK: u32 = 0x7f00_0000;
const UNTOUCHED: u32 = 0xffff_ffff;
/// The stream of what a whole instance shares: its number, then a zero and a white for the fields
/// a shader asks for and a mesh does not have.
const SHARED: u32 = 15;
const ZERO_AT: u32 = 16;
const WHITE_AT: u32 = 32;
const SHARED_SIZE: u32 = 48;
/// The picture a shader asks the game's code for to see what is drawn behind.
const BEHIND: &str = "FrameBufferCopyTexture";
/// The stream of a vertex's number in its mesh, for a mesh with a face.
const NUMBERS: u32 = 14;
/// Where a pixel shader looks for the picture of the light, and where for the layer's switches.
const SHADOWS: u32 = 32;

/// How far the light's picture is pushed from the light, so that nothing darkens itself: the constant part
/// and the one that grows with the slope. The game's `r_dota_slopescaledepthbias`.
const SHADOW_BIAS: [f32; 2] = [0.0, 4.5];
const LAYER: u32 = 2;
/// Where the vertex shader looks for the faces, in its own set.
const FACES: u32 = 33;

/// The buffers of a scene that change from frame to frame: the camera's, and the bones of all
/// figures, as `Stage::view` and `bones` give them.
pub const VIEW_BUFFER: usize = 1;
pub const BONES_BUFFER: usize = 3;
/// Where the page's mask is over the picture (`backdrop::fade`).
pub const FADE_BUFFER: usize = 5;
/// The light's camera, there only in a scene with shadows.
pub const LAMP_BUFFER: usize = 6;
/// The picture that does too: the faces of all figures, as `faces` gives it.
pub const FACES_IMAGE: usize = 0;

/// Where the files come from. Paths are the game's own, with forward slashes.
pub struct Files<'a> {
    pub game: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// `shaders/vfx/...` out of `shaders_vulkan_dir.vpk`.
    pub shaders: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// The player's `materialsystem2.dll`.
    pub material_system: &'a [u8],
}

/// A model where it stands.
pub struct Figure<'a> {
    pub model: &'a Model,
    /// The bone matrices of each mesh, as `pose::skin` gives them.
    pub skins: Vec<Vec<Rows>>,
    /// How far the vertices of each mesh move for its face; None for a mesh at rest or without one.
    pub faces: Vec<Option<Moved>>,
    /// Which of the model's material groups it wears.
    pub look: usize,
    /// The meshes not drawn, by name in lower case; None leaves it to the model's own choice.
    pub hidden: Option<&'a [String]>,
    /// The name of a material that is not drawn, whatever wears it.
    pub stand_in: Option<&'a str>,
}

impl Figure<'_> {
    fn shows(&self, mesh: &Mesh) -> bool {
        match self.hidden {
            Some(hidden) => mesh.near() && !hidden.contains(&mesh.name.to_lowercase()),
            None => mesh.shown(self.model.mesh_groups),
        }
    }

    /// The meshes that are drawn, each with its bones and its face.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (&Mesh, &[Rows], Option<&Moved>)> {
        let parts = self.model.meshes.iter().zip(&self.skins).zip(&self.faces);
        parts.filter(|((m, _), _)| self.shows(m)).map(|((m, s), f)| (m, s.as_slice(), f.as_ref()))
    }
}

/// The size of the picture of the faces: they lie under one another, the normals in the right half.
pub fn faces_size(figures: &[Figure]) -> [u32; 2] {
    let all = || figures.iter().flat_map(Figure::shown).filter_map(|(m, ..)| m.face.as_ref());
    let wide = all().map(|f| f.width).max().unwrap_or(1);
    [wide as u32 * 2, all().map(|f| f.height).sum::<usize>().max(1) as u32]
}

/// The faces of every mesh drawn, as the vertex shader reads them: half floats, four to a pixel.
pub fn faces(figures: &[Figure]) -> Vec<u8> {
    let [wide, tall] = faces_size(figures).map(|v| v as usize);
    let mut out = vec![0; wide * tall * 8];
    let mut top = 0;
    for (mesh, _, moved) in figures.iter().flat_map(Figure::shown) {
        let Some(face) = &mesh.face else { continue };
        for (side, values) in moved.into_iter().flatten().enumerate() {
            for (i, value) in values.iter().enumerate().filter(|(_, v)| **v != [0.0; 4]) {
                let at = ((top + i / face.width) * wide + side * wide / 2 + i % face.width) * 8;
                for (to, v) in out[at..at + 8].as_chunks_mut::<2>().0.iter_mut().zip(value) {
                    *to = half(*v).to_le_bytes();
                }
            }
        }
        top += face.height;
    }
    out
}

/// The nearest half float towards zero; one too small for it is zero.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let power = (bits >> 23 & 0xff) as i32 - 112;
    match power {
        ..1 => sign,
        31.. => sign | 0x7bff,
        _ => sign | (power as u16) << 10 | (bits >> 13 & 0x3ff) as u16,
    }
}

/// What lies ahead of the bones of a mesh that has no face: its scale is one.
pub(crate) fn still() -> [Rows; BEFORE_BONES] {
    let mut before = [[0.0; 12]; BEFORE_BONES];
    (before[0][2], before[0][3]) = (1.0, 1.0);
    before
}

/// What the shaders read of one instance of a mesh: its colour, and where its matrices begin.
pub(crate) fn instance(color: u32, offset: u32, mesh: &Mesh) -> [u32; 8] {
    // a shader with no weights takes its one matrix right at the mark
    let mark = if mesh.weights == 0 { offset + BEFORE_BONES as u32 } else { offset };
    [color, OFFSET_MARK | mark, offset, UNTOUCHED, UNTOUCHED, 0, 0, 0]
}

/// The bones of every mesh drawn, as the shaders read them.
pub fn bones(figures: &[Figure]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut top = 0;
    for (mesh, skin, _) in figures.iter().flat_map(Figure::shown) {
        let mut before = still();
        if let Some(face) = &mesh.face {
            (before[1][3], before[1][7]) = (face.width as f32, top as f32);
            top += face.height;
        }
        out.extend(before.iter().flat_map(|rows| floats(rows)));
        out.extend(skin.iter().flat_map(|rows| floats(rows)));
    }
    out
}

/// The switches of both shaders of a card.
type CardSwitches = [Vec<(&'static str, i64)>; 2];

/// The vertex and the pixel shader of a draw, each with the constants that may change by the frame.
type Stages = [(Program, Option<ConstantBlock>); 2];

pub(crate) struct Assembly<'a> {
    pub files: &'a Files<'a>,
    pub library: &'a mut Library,
    pub scene: Scene,
    pictures: HashMap<(String, bool), usize>,
    /// Bound the same way in every draw.
    pub common: Vec<Binding>,
    pub viewport: [f32; 4],
    /// The shaders of the cards made so far, by their switches.
    pub card_shaders: Vec<(CardSwitches, [usize; 2])>,
    /// The solid parts once more, for the lights of the effects; None where nothing is lit.
    pub(crate) lit: Option<crate::lamps::Lit>,
    /// The solid parts of the pedestal, for what the effects lay on it; None where nothing does.
    pub(crate) ground: Option<Vec<Draw>>,
}

impl<'a> Assembly<'a> {
    /// One that adds to a scene made elsewhere (the map's), its draws sharing `common`.
    pub(crate) fn onto(files: &'a Files<'a>, library: &'a mut Library, scene: Scene, viewport: [f32; 4]) -> Assembly<'a> {
        Assembly { files, library, scene, pictures: HashMap::new(), common: vec![], viewport, card_shaders: vec![], lit: None, ground: None }
    }
}

fn lacking<T>(what: impl Into<String>) -> Result<T> {
    Err(Error::Scene(what.into()))
}

/// The whole frame, a picture of `size`. `viewport` is the part of it to draw in: x, y, width, height.
pub fn assemble(
    files: &Files,
    library: &mut Library,
    backdrop: Option<&Backdrop>,
    figures: &[Figure],
    effects: &mut Effects,
    stage: &Stage,
    (size, viewport): ((u32, u32), [f32; 4]),
) -> Result<Scene> {
    let scene = Scene { width: size.0, height: size.1, ..Scene::default() };
    let mut a = Assembly { files, library, scene, pictures: HashMap::new(), common: vec![], viewport, card_shaders: vec![], lit: None, ground: None };
    let sheet = faces_size(figures);
    a.image(Image {
        format: vk::Format::R16G16B16A16_SFLOAT,
        shape: Shape::Flat,
        width: sheet[0],
        height: sheet[1],
        mips: vec![faces(figures)],
    });
    let view = stage.view([size.0 as f32, size.1 as f32], viewport, sheet, 0.0);
    // the third is the layer's: its first number turns shadows on
    let shadows = f32::from(u8::from(stage.shadows));
    for (binding, bytes) in [stage.light(), view, floats(&[shadows, 0.0, 0.0, 1.0])].into_iter().enumerate() {
        let buffer = a.buffer(bytes);
        a.common.push(Binding { set: FRAME, binding: binding as u32, resource: Resource::Uniform(buffer) });
    }

    let mut shown = Vec::new();
    let (mut offset, mut instances) = (0, Vec::new());
    for figure in figures {
        for (mesh, skin, _) in figure.shown() {
            instances.extend(instance(UNTOUCHED, offset, mesh).into_iter().flat_map(u32::to_le_bytes));
            offset += (BEFORE_BONES + skin.len()) as u32;
            shown.push((figure, mesh));
        }
    }
    for (binding, bytes) in [(BONES, bones(figures)), (INSTANCES, instances)] {
        let buffer = a.buffer(bytes);
        a.common.push(Binding { set: FRAME, binding, resource: Resource::Storage(buffer) });
    }
    // behind everyone, and after the buffers the frames look for by their numbers
    let home = &stage.camera;
    a.buffer(fade(home, home, [viewport[2], viewport[3]]));
    let dark = stage.view_of_lamp(sheet, 0.0).map(|view| a.shadows(view));
    let behind = backdrop.map(|b| (b.soft, a.backdrop(b)));
    let first = a.scene.draws.len();
    if effects.lights() {
        a.light();
    }
    a.ground = effects.on_floor().then(Vec::new);
    for (i, (figure, mesh)) in shown.into_iter().enumerate() {
        for draw in &mesh.draws {
            let name = figure.model.material(&draw.material, figure.look);
            let short = name.rsplit('/').next().and_then(|n| n.strip_suffix(".vmat"));
            if short.is_some() && short == figure.stand_in {
                continue;
            }
            let common = a.common.clone();
            a.draw(mesh, draw, name, common, &[i as u32]).map_err(|e| Error::Scene(format!("{name}: {e}")))?;
        }
    }
    solid_first(&mut a.scene.draws[first..]);
    if let Some(dark) = dark {
        a.cast(first, dark);
    }
    effects.lay_floors(&mut a);
    effects.lamps = a.lay_lights();
    effects.assemble(&mut a);
    if let Some((true, behind)) = behind {
        a.fade(behind);
    }
    Ok(a.scene)
}

/// What lets light through goes over what is behind it, so all of the solid has to be there before it.
/// It leaves no depth of its own, and a solid part drawn later would cover it. A solid part that bends
/// what is behind it (the glass of Ethereal Blade) comes between the two.
fn solid_first(draws: &mut [Draw]) {
    let bends = |d: &Draw| d.bindings.iter().any(|b| b.resource == Resource::Behind);
    draws.sort_by_key(|d| (d.state.blend.is_some(), bends(d)));
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Keeps what is drawn over a surface a second time from sinking into it.
const OVER_ITSELF: [f32; 2] = [-1.0, -0.5];

/// The constant buffers whose expressions may change per frame.
type Updates = Vec<(usize, ConstantBlock)>;

/// The `TEXCOORD` that carries the instance's number.
const INSTANCE_FIELD: u32 = 13;

/// The order the game's shaders declare the fields of a vertex in, which is the order of their
/// locations. Read off the game's Vulkan vertex shaders on 2026-12-12; the ground's, `multiblend`,
/// has its further coordinates ahead of the normal and does not fit.
fn rank(input: &Input) -> usize {
    const ORDER: [(&str, u32); 12] = [
        ("POSITION", 0),
        ("TEXCOORD", 0),
        ("COLOR", 0),
        ("NORMAL", 0),
        ("TANGENT", 0),
        ("TEXCOORD", 1),
        ("TEXCOORD", 2),
        ("TEXCOORD", 3),
        ("BLENDINDICES", 0),
        ("BLENDWEIGHT", 0),
        ("TEXCOORD", INSTANCE_FIELD),
        ("TEXCOORD", INSTANCE_FIELD + 1),
    ];
    ORDER.iter().position(|o| *o == (input.semantic.as_str(), input.index)).unwrap_or(ORDER.len())
}

fn format(dxgi: u32) -> Result<vk::Format> {
    Ok(match dxgi {
        2 => vk::Format::R32G32B32A32_SFLOAT,
        6 => vk::Format::R32G32B32_SFLOAT,
        10 => vk::Format::R16G16B16A16_SFLOAT,
        11 => vk::Format::R16G16B16A16_UNORM,
        12 => vk::Format::R16G16B16A16_UINT,
        13 => vk::Format::R16G16B16A16_SNORM,
        14 => vk::Format::R16G16B16A16_SINT,
        16 => vk::Format::R32G32_SFLOAT,
        28 => vk::Format::R8G8B8A8_UNORM,
        30 => vk::Format::R8G8B8A8_UINT,
        31 => vk::Format::R8G8B8A8_SNORM,
        34 => vk::Format::R16G16_SFLOAT,
        35 => vk::Format::R16G16_UNORM,
        37 => vk::Format::R16G16_SNORM,
        41 => vk::Format::R32_SFLOAT,
        42 => vk::Format::R32_UINT,
        other => return lacking(format!("a vertex field of DXGI format {other}")),
    })
}

fn field<'a>(buffer: &'a VertexBuffer, input: &Input) -> Option<&'a Field> {
    buffer.fields.iter().find(|f| {
        let name = f.semantic.to_ascii_uppercase();
        // some files write BLENDWEIGHTS
        f.index == input.index && (name == input.semantic || name.strip_suffix('S') == Some(&input.semantic))
    })
}

/// A picture of one pixel.
pub(crate) fn pixel(format: vk::Format, bytes: [u8; 4], shape: Shape) -> Image {
    Image { format, shape, width: 1, height: 1, mips: vec![bytes.repeat(shape.layers() as usize)] }
}

/// What a draw into the light's picture has in place of its own bindings: the camera, the layer, and a
/// picture where it would read the one being drawn.
type Dark = [(u32, Resource); 3];

impl Assembly<'_> {
    /// The light's picture, still empty.
    fn shadows(&mut self, view: Vec<u8>) -> Dark {
        let format = vk::Format::D32_SFLOAT;
        let camera = self.buffer(view);
        debug_assert_eq!(camera, LAMP_BUFFER);
        let layer = self.buffer(floats(&[0.0, 0.0, 0.0, 1.0]));
        let image = self.image(Image { format, shape: Shape::Flat, width: SHADOW_SIDE, height: SHADOW_SIDE, mips: vec![vec![]] });
        self.common.push(Binding { set: FRAME, binding: SHADOWS, resource: Resource::Image { image, format, opaque: false } });
        self.scene.shadow = Some(Shadow { image, draws: vec![] });
        let light = self.image(pixel(format, 1f32.to_le_bytes(), Shape::Flat));
        let light = Resource::Image { image: light, format, opaque: false };
        [(VIEW_BUFFER as u32, Resource::Uniform(camera)), (LAYER, Resource::Uniform(layer)), (SHADOWS, light)]
    }

    /// Everything solid drawn so far, from the `first` on, throws a shadow.
    fn cast(&mut self, first: usize, dark: Dark) {
        let side = SHADOW_SIDE as f32;
        let solid = self.scene.draws[first..].iter().filter(|d| d.state.blend.is_none() && !d.glow);
        let draws: Vec<Draw> = solid
            .map(|d| {
                let mut d = d.clone();
                d.state.viewport = [0.0, 0.0, side, side];
                d.state.depth_bias = SHADOW_BIAS;
                for b in d.bindings.iter_mut().filter(|b| b.set == FRAME) {
                    if let Some((_, other)) = dark.iter().find(|(at, _)| *at == b.binding) {
                        b.resource = *other;
                    }
                }
                d
            })
            .collect();
        if let Some(shadow) = &mut self.scene.shadow {
            shadow.draws = draws;
        }
    }

    pub fn buffer(&mut self, bytes: Vec<u8>) -> usize {
        self.scene.buffers.push(bytes);
        self.scene.buffers.len() - 1
    }

    pub fn image(&mut self, image: Image) -> usize {
        self.scene.images.push(image);
        self.scene.images.len() - 1
    }

    pub fn sampler(&mut self, sampler: &Sampler) -> usize {
        self.scene.samplers.iter().position(|s| s == sampler).unwrap_or_else(|| {
            self.scene.samplers.push(sampler.clone());
            self.scene.samplers.len() - 1
        })
    }

    fn shader(&mut self, program: &Program, side: &Interface) -> usize {
        self.scene.shaders.push(Shader { spirv: program.spirv.clone(), entry: side.entry.clone() });
        self.scene.shaders.len() - 1
    }

    /// Both stages of a material and how it goes over what is behind, for a mesh with so many bones to a vertex.
    fn stages(
        &mut self,
        material: &Material,
        mesh: &Mesh,
        packed: bool,
        dynamic: bool,
        forward: bool,
    ) -> Result<(Stages, State)> {
        let shaders = self.library.shaders(material.shader(), self.files)?;
        let on = |name: &str, value: usize| (name.to_string(), value as i64);
        let frame = Frame {
            switches: vec![
                on("S_MODE_FORWARD", usize::from(forward)),
                on("S_MODE_DEFERRED", usize::from(!forward)),
                on("S_SHADER_QUALITY", 1),
                on("D_NORMAL_MAP", 1),
                on("D_GLOBAL_LIGHT_SHADOWS", usize::from(self.scene.shadow.is_some())),
                on("D_FORCE_FOG_IN_FORWARD", 1),
                on("D_BLEND_WEIGHT_COUNT", mesh.weights),
                on("D_MORPH", usize::from(mesh.face.is_some())),
                on("D_COMPRESSED_NORMALS_AND_TANGENTS", usize::from(packed)),
            ],
            ..Frame::default()
        };
        let build = |shader| -> Result<(Program, Option<ConstantBlock>)> {
            if dynamic {
                let (program, block) = material.stage(shader, &shaders.features, &frame)?;
                Ok((program, (!block.is_empty() && block.is_dynamic()).then_some(block)))
            } else {
                Ok((material.program(shader, &shaders.features, &frame)?, None))
            }
        };
        let state = material.state(&shaders.states, &shaders.features, &frame, self.viewport)?;
        Ok(([build(&shaders.vertex)?, build(&shaders.pixel)?], state))
    }

    /// `bindings` are those every draw has; `instances` the numbers of what it draws, one after another.
    pub(crate) fn draw(
        &mut self,
        mesh: &Mesh,
        draw: &MeshDraw,
        material: &str,
        bindings: Vec<Binding>,
        instances: &[u32],
    ) -> Result<()> {
        self.draw_inner(mesh, draw, material, bindings, instances, false)?;
        Ok(())
    }

    /// Like `draw`, returning the constant buffers whose expressions may change per frame.
    pub(crate) fn draw_dynamic(
        &mut self,
        mesh: &Mesh,
        draw: &MeshDraw,
        material: &str,
        bindings: Vec<Binding>,
        instances: &[u32],
    ) -> Result<Vec<(usize, ConstantBlock)>> {
        self.draw_inner(mesh, draw, material, bindings, instances, true)
    }

    fn draw_inner(
        &mut self,
        mesh: &Mesh,
        draw: &MeshDraw,
        material: &str,
        mut bindings: Vec<Binding>,
        instances: &[u32],
        dynamic: bool,
    ) -> Result<Vec<(usize, ConstantBlock)>> {
        let Some(file) = (self.files.game)(&format!("{material}_c")) else { return lacking("no such file") };
        let material = Material::read(&file)?;
        if !self.library.shaders(material.shader(), self.files)?.in_scene {
            return Ok(Vec::new());
        }
        let mut buffers = Vec::new();
        for &(i, at) in &draw.vertex_buffers {
            let Some(b) = mesh.vertex_buffers.get(i) else { return lacking("no vertices") };
            let start = at as i64 + i64::from(draw.base_vertex) * i64::from(b.stride);
            let bytes = usize::try_from(start).ok().and_then(|s| b.data.get(s..));
            let Some(bytes) = bytes else { return lacking("the vertices run past their buffer") };
            buffers.push((b, bytes));
        }
        let fields = || buffers.iter().flat_map(|b| &b.0.fields);
        let packed = fields().any(|f| f.semantic.eq_ignore_ascii_case("NORMAL") && f.dxgi == 42);
        let ([(vertex, vertex_block), (pixel, pixel_block)], state) = self.stages(&material, mesh, packed, dynamic, true)?;
        let sides = [Interface::read(&vertex.spirv), Interface::read(&pixel.spirv)];

        let attributes =
            attributes(&vertex, &sides[0], &buffers.iter().map(|b| b.0).collect::<Vec<_>>(), mesh.face.is_some())?;
        let mut streams = Vec::new();
        for (binding, (b, bytes)) in buffers.iter().enumerate() {
            let buffer = self.buffer(bytes.to_vec());
            streams.push(Stream { binding: binding as u32, buffer, stride: b.stride, per_instance: false });
        }
        if let (Some(_), Some(&(i, at))) = (&mesh.face, draw.vertex_buffers.first()) {
            let buffer = self.buffer(numbers(mesh, i, at, draw.base_vertex));
            streams.push(Stream { binding: NUMBERS, buffer, stride: 4, per_instance: false });
        }
        let mut shared = Vec::new();
        for number in instances {
            let from = shared.len();
            shared.extend(number.to_le_bytes());
            shared.resize(from + WHITE_AT as usize, 0);
            shared.extend(floats(&[1.0; 4]));
        }
        let buffer = self.buffer(shared);
        streams.push(Stream { binding: SHARED, buffer, stride: SHARED_SIZE, per_instance: true });

        let Some(indices) = mesh.index_buffers.get(draw.index_buffer) else { return lacking("no indices") };
        let from = draw.first_index as usize * indices.width;
        let Some(bytes) = indices.data.get(from..from + draw.index_count as usize * indices.width) else {
            return lacking("the indices run past their buffer");
        };
        let index_buffer = self.buffer(bytes.to_vec());

        let given = bindings.clone();
        let mut updates = Vec::new();
        for (set, program, block, side) in
            [(VERTEX, &vertex, vertex_block, &sides[0]), (PIXEL, &pixel, pixel_block, &sides[1])]
        {
            if let (Some(buffer), Some(block)) = (self.bind(&mut bindings, set, program, side)?, block) {
                updates.push((buffer, block));
            }
        }
        let ready = Draw {
            vertex_shader: self.shader(&vertex, &sides[0]),
            pixel_shader: self.shader(&pixel, &sides[1]),
            streams,
            attributes,
            index_buffer,
            index_width: indices.width as u32,
            index_count: draw.index_count,
            instances: instances.len() as u32,
            bindings,
            state,
            glow: false,
        };
        let again = self.lit(&material, &ready);
        let layout: Vec<_> = buffers.iter().map(|b| b.0).collect();
        // without its glow the part is still worth drawing
        let glows = match blooms(&material) && ready.state.blend.is_none() {
            true => self.glows(&material, mesh, (&layout, packed, dynamic), given, &ready).unwrap_or_default(),
            false => Default::default(),
        };
        updates.extend(glows.1);
        self.stand_on(&material, &ready);
        self.scene.draws.push(ready);
        self.scene.draws.extend(again);
        self.scene.draws.extend(glows.0);
        Ok(updates)
    }

    /// What of a material blooms. The game keeps that in the G-buffer, so it comes of the shader's variant
    /// that fills it; the colour a material shifts there tints the bloom alone, not the lit surface.
    fn glows(
        &mut self,
        material: &Material,
        mesh: &Mesh,
        (layout, packed, dynamic): (&[&VertexBuffer], bool, bool),
        mut bindings: Vec<Binding>,
        lit: &Draw,
    ) -> Result<(Vec<Draw>, Updates)> {
        let ([(vertex, vertex_block), (pixel, pixel_block)], state) =
            self.stages(material, mesh, packed, dynamic, false)?;
        let sides = [Interface::read(&vertex.spirv), Interface::read(&pixel.spirv)];
        let attributes = attributes(&vertex, &sides[0], layout, mesh.face.is_some())?;
        let mut updates = Vec::new();
        for (set, program, block, side) in
            [(VERTEX, &vertex, vertex_block, &sides[0]), (PIXEL, &pixel, pixel_block, &sides[1])]
        {
            if let (Some(buffer), Some(block)) = (self.bind(&mut bindings, set, program, side)?, block) {
                updates.push((buffer, block));
            }
        }
        let vertex_shader = self.shader(&vertex, &sides[0]);
        let Some(spirv) = blooming(&pixel.spirv) else { return Ok((vec![], vec![])) };
        let glow = Draw {
            vertex_shader,
            pixel_shader: self.shader(&Program { spirv, ..pixel.clone() }, &sides[1]),
            attributes,
            bindings,
            state: State { depth_write: false, blend: None, depth_bias: OVER_ITSELF, ..state },
            glow: true,
            ..lit.clone()
        };
        Ok((vec![glow], updates))
    }

    fn bind(&mut self, out: &mut Vec<Binding>, own: u32, program: &Program, side: &Interface) -> Result<Option<usize>> {
        let free = |out: &[Binding], set, binding| !out.iter().any(|b| (b.set, b.binding) == (set, binding));
        let constants = (!program.constants.is_empty()).then(|| {
            let buffer = self.buffer(program.constants.clone());
            out.push(Binding { set: own, binding: 0, resource: Resource::Uniform(buffer) });
            buffer
        });
        for &(set, binding, shape) in &side.pictures {
            if !free(out, set, binding) {
                continue;
            }
            if (set, binding) == (VERTEX, FACES) {
                let format = self.scene.images[FACES_IMAGE].format;
                let resource = Resource::Image { image: FACES_IMAGE, format, opaque: false };
                out.push(Binding { set, binding, resource });
                continue;
            }
            let slot = program.textures.iter().find(|t| (t.set, t.binding) == (set, binding));
            if slot.is_some_and(|t| matches!(&t.from, TextureFrom::Code(name) if name == BEHIND)) {
                out.push(Binding { set, binding, resource: Resource::Behind });
                continue;
            }
            let image = match slot.map(|t| (&t.from, t.srgb)) {
                Some((TextureFrom::File(name, _), srgb)) if self.has(name, srgb) => self.picture(name, srgb)?,
                // a mod can name a texture an update took out of the game
                Some((TextureFrom::File(_, color) | TextureFrom::Plain(color), _)) => {
                    let bytes = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    self.image(pixel(vk::Format::R8G8B8A8_UNORM, bytes, shape))
                }
                // where no shadow falls the game gives a map of one pixel, all light
                _ if (set, binding) == (FRAME, SHADOWS) => self.image(pixel(vk::Format::D32_SFLOAT, 1f32.to_le_bytes(), shape)),
                // and no cloud passes over a hero: the shaders read two of the numbers of that picture
                _ if set == FRAME => self.image(pixel(vk::Format::R8G8B8A8_UNORM, [255; 4], shape)),
                _ => self.image(pixel(vk::Format::R8G8B8A8_UNORM, [0; 4], shape)),
            };
            let format = self.scene.images[image].format;
            out.push(Binding { set, binding, resource: Resource::Image { image, format, opaque: false } });
        }
        for (set, binding, sampler) in &program.samplers {
            if free(out, *set, *binding) {
                let resource = Resource::Sampler(self.sampler(sampler));
                out.push(Binding { set: *set, binding: *binding, resource });
            }
        }
        Ok(constants)
    }

    fn has(&self, name: &str, srgb: bool) -> bool {
        self.pictures.contains_key(&(name.to_string(), srgb)) || (self.files.game)(&format!("{name}_c")).is_some()
    }

    pub fn picture(&mut self, name: &str, srgb: bool) -> Result<usize> {
        let key = (name.to_string(), srgb);
        if let Some(&i) = self.pictures.get(&key) {
            return Ok(i);
        }
        let Some(file) = (self.files.game)(&format!("{name}_c")) else {
            return Err(Error::Texture(format!("the game has no {name}")));
        };
        let i = self.image(texture::read(&file, srgb)?);
        self.pictures.insert(key, i);
        Ok(i)
    }
}

/// Whether a material has a glow of its own round it, past what it draws.
fn blooms(material: &Material) -> bool {
    let named = match material.shader() {
        "hero" => "g_flBloomScale",
        "global_lit_simple" => "g_flSpecularBloom",
        _ => return false,
    };
    material.float(named) > 0.0
}

/// The number of each vertex of a draw, from its first: they run on from one buffer of the mesh to
/// the next.
fn numbers(mesh: &Mesh, buffer: usize, at: u64, base: i32) -> Vec<u8> {
    let own = &mesh.vertex_buffers[buffer];
    let before: usize = mesh.vertex_buffers[..buffer].iter().map(|b| b.count).sum();
    let first = (at / u64::from(own.stride.max(1))).saturating_add_signed(base.into()) as usize;
    (first..own.count).flat_map(|i| ((before + i) as f32).to_le_bytes()).collect()
}

/// Where the vertex shader finds each field it takes.
fn attributes(
    program: &Program,
    side: &Interface,
    buffers: &[&VertexBuffer],
    numbered: bool,
) -> Result<Vec<Attribute>> {
    let mut inputs = program.inputs.clone();
    // `cables` names none: it takes a corner, then the number of the instance
    if inputs.is_empty() && side.inputs.len() == 2 {
        let named = |semantic: &str, index| Input { semantic: semantic.into(), index };
        inputs = vec![named("POSITION", 0), named("TEXCOORD", INSTANCE_FIELD)];
    }
    inputs.sort_by_key(rank);
    if inputs.len() != side.inputs.len() {
        return lacking(format!("the shader names {inputs:?} and takes {:?}", side.inputs));
    }
    let place = |(input, &location): (&Input, &u32)| {
        if (input.semantic.as_str(), input.index) == ("TEXCOORD", INSTANCE_FIELD) {
            return Ok(Attribute { location, binding: SHARED, format: vk::Format::R32_UINT, offset: 0 });
        }
        if numbered && (input.semantic.as_str(), input.index) == ("TEXCOORD", INSTANCE_FIELD + 1) {
            return Ok(Attribute { location, binding: NUMBERS, format: vk::Format::R32_SFLOAT, offset: 0 });
        }
        let found = buffers.iter().enumerate().find_map(|(i, b)| Some((i as u32, field(b, input)?)));
        Ok(match found {
            Some((binding, f)) => Attribute { location, binding, format: format(f.dxgi)?, offset: f.offset },
            None => {
                let offset = if input.semantic == "COLOR" { WHITE_AT } else { ZERO_AT };
                Attribute { location, binding: SHARED, format: vk::Format::R32G32B32A32_SFLOAT, offset }
            }
        })
    };
    inputs.iter().zip(&side.inputs).map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Blend;

    #[test]
    fn see_through_parts_go_last_and_keep_their_order() {
        let over = Blend {
            op: vk::BlendOp::ADD,
            color: [vk::BlendFactor::ONE; 2],
            alpha: [vk::BlendFactor::ONE; 2],
        };
        let draw = |index_count, blend: Option<Blend>| Draw {
            vertex_shader: 0,
            pixel_shader: 0,
            streams: vec![],
            attributes: vec![],
            index_buffer: 0,
            index_width: 2,
            index_count,
            instances: 1,
            bindings: vec![],
            state: State { viewport: [0.0; 4], cull_back: true, depth_test: true, depth_write: blend.is_none(), depth_bias: [0.0; 2], blend },
            glow: false,
        };
        let mut draws = [draw(1, Some(over)), draw(2, None), draw(3, Some(over)), draw(4, None)];
        draws[1].bindings.push(Binding { set: 0, binding: 0, resource: Resource::Behind });
        solid_first(&mut draws);
        assert_eq!(draws.map(|d| d.index_count), [4, 2, 1, 3]);
    }
}
