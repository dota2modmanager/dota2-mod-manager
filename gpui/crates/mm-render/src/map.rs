//! The whole map in 3D for the own map and Optimization windows (5.x catalog/decor/map-view.ts):
//! the light copy of the map's world that mm_core::map_scene makes, seen as the game's camera sees it.
//!
//! The copy is ~21 000 objects. One whose model the map uses once is baked into the map's space and
//! merged with the others that wear its material (map-merge.ts), so a frame is a few hundred draws
//! and not ~21 000; a model the map places many times (trees, rocks) is kept once and drawn with each
//! copy's place in a second stream. Each draw keeps its material's path, which is how a group of the
//! Optimization window takes it away.
//!
//! The scene is the copy's own: metres, +y up, +x north (the game's +y), +z the game's +x.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ash::vk;
use serde_json::Value;

use crate::gpu::Gpu;
use crate::renderer::Renderer;
use crate::scene::{Attribute, Binding, Blend, Draw, Image, Resource, Sampler, Scene, Shader, Shape, State, Stream};
use crate::{Error, Result};

/// One of the game's units (an inch) in the scene's metres.
pub const INCH: f32 = 0.0254;
/// The game's camera looks down this far (dota_camera_pitch_max).
const PITCH: f32 = 60.0;
/// The game's vertical view at its widest player zoom (fov 70), from a RenderDoc frame.
const VFOV_AT_70: f32 = 66.0;
/// The zoom the view starts at: a player's, as the game opens.
pub const START_ZOOM: f32 = 0.5;
/// How far the wheel moves the zoom a notch.
pub const NOTCH: f32 = 0.05;
/// The map's world_bounds (default_ents.vents), in the game's units: x west to east, y south to north.
const WORLD_MIN: [f32; 2] = [-8448.0, -9472.0];
const WORLD_MAX: [f32; 2] = [8448.0, 8448.0];
/// The height of the lanes, in the game's units: where the camera looks before the ground is known.
const GROUND: f32 = 128.0;
const NEAR: f32 = 1.0;

/// A corner: position, normal (snorm8 × 4), first UV, the copy's tint (unorm8 × 4).
const CORNER: usize = 28;
/// A copy: three rows of its place, then its tint.
const COPY: usize = 64;
const VIEW_SIZE: usize = 128;
/// The view's buffer, which every draw shares.
const VIEW: usize = 0;

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn smooth(x: f32) -> f32 {
    (3.0 - 2.0 * x) * x * x
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// RemapValClamped: x from [a, b] onto [c, d].
fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    c + (d - c) * clamp01((x - a) / (b - a))
}

/// The camera's distance to what it looks at, in inches (dota_camera_distance_min, _distance, _teamspec).
pub fn distance_at(z: f32) -> f32 {
    if z <= 0.5 {
        lerp(1134.0, 1200.0, clamp01(2.0 * z))
    } else {
        lerp(1200.0, 2600.0, clamp01(2.0 * z - 1.0))
    }
}

/// The game's fov setting at a zoom.
pub fn fov_at(z: f32) -> f32 {
    let s = smooth(clamp01(z));
    if z <= 0.5 {
        remap(s, 0.0, 0.5, 45.0, 70.0)
    } else {
        remap(s, 0.5, 1.0, 70.0, 55.0)
    }
}

/// How high the view is, in degrees, for the game's fov setting: the same width in tangent as 70 to 66°.
pub fn vertical_fov(fov: f32) -> f32 {
    let t = |d: f32| (d.to_radians() / 2.0).tan();
    (2.0 * (t(VFOV_AT_70) * t(fov) / t(70.0)).atan()).to_degrees()
}

/// The far plane, in inches (dota_camera_zfar_zoomed_in / _out).
pub fn far_at(z: f32) -> f32 {
    remap(z, 0.0, 0.5, 3300.0, 4800.0)
}

/// The fog's start and end in inches, over a zone whose own are 3000 and 5000.
fn fog_at(z: f32) -> [f32; 2] {
    let (start, end) = (3000.0, 5000.0);
    let s = smooth(clamp01(z));
    if z <= 0.5 {
        [remap(s, 0.0, 0.5, 2000.0, start), remap(s, 0.0, 0.5, 2500.0, end)]
    } else {
        [remap(s, 0.5, 1.0, start, 4500.0), remap(s, 0.5, 1.0, end, 6000.0)]
    }
}

/// What one frame of the map shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapShot {
    /// The point on the ground the camera looks at, in the scene's metres.
    pub target: [f32; 3],
    /// 0 to 1: up to 0.5 a player's, beyond a spectator's.
    pub zoom: f32,
    pub width: u32,
    pub height: u32,
    /// How much of Dota's light is on: 1, or lower in the dusk and the dark looks (map_optimize.rs
    /// LIGHT_DUSK, LIGHT_DARK).
    pub light: f32,
}

impl MapShot {
    /// Where the camera looks at first: the middle of the map, on the lanes.
    pub fn start(width: u32, height: u32) -> MapShot {
        MapShot { target: [0.0, GROUND * INCH, 0.0], zoom: START_ZOOM, width, height, light: 1.0 }
    }

    /// Where the camera stands: south of the target, up at the game's pitch.
    pub fn eye(&self) -> [f32; 3] {
        let d = distance_at(self.zoom) * INCH;
        let p = PITCH.to_radians();
        [self.target[0] - d * p.cos(), self.target[1] + d * p.sin(), self.target[2]]
    }

    /// The target moved by `north` and `east` metres, kept inside the map's bounds.
    pub fn moved(mut self, north: f32, east: f32) -> MapShot {
        self.target[0] = (self.target[0] + north).clamp(WORLD_MIN[1] * INCH, WORLD_MAX[1] * INCH);
        self.target[2] = (self.target[2] + east).clamp(WORLD_MIN[0] * INCH, WORLD_MAX[0] * INCH);
        self
    }

    /// How many metres of the ground a pixel of the picture covers near the target: a drag moves
    /// the map under the pointer by about this much a pixel.
    pub fn metres_a_pixel(&self) -> f32 {
        let tall = 2.0 * distance_at(self.zoom) * INCH * (vertical_fov(fov_at(self.zoom)).to_radians() / 2.0).tan();
        tall / self.height.max(1) as f32
    }

    /// Projection times view, by columns as GLSL reads a mat4.
    fn onto(&self) -> [f32; 16] {
        let eye = self.eye();
        let front = unit(sub(self.target, eye));
        let right = unit(cross(front, [0.0, 1.0, 0.0]));
        let up = cross(right, front);
        let aspect = self.width.max(1) as f32 / self.height.max(1) as f32;
        let f = 1.0 / (vertical_fov(fov_at(self.zoom)).to_radians() / 2.0).tan();
        let far = far_at(self.zoom) * INCH * 1.5;
        let depth = far / (NEAR - far);
        // rows of the view, the camera looking down its -z
        let view = [
            [right[0], right[1], right[2], -dot(right, eye)],
            [up[0], up[1], up[2], -dot(up, eye)],
            [-front[0], -front[1], -front[2], dot(front, eye)],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let lens = [
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, depth, depth * NEAR],
            [0.0, 0.0, -1.0, 0.0],
        ];
        let mut out = [0.0; 16];
        for c in 0..4 {
            for r in 0..4 {
                out[c * 4 + r] = (0..4).map(|k| lens[r][k] * view[k][c]).sum();
            }
        }
        out
    }

    fn view(&self) -> Vec<u8> {
        let eye = self.eye();
        let sun = unit([-0.35, 0.85, -0.4]);
        let fog = fog_at(self.zoom).map(|v| v * INCH);
        let mut out = Vec::with_capacity(VIEW_SIZE);
        let mut put = |values: &[f32]| out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        put(&self.onto());
        let l = self.light;
        put(&[sun[0], sun[1], sun[2], 0.85 * l]);
        put(&[eye[0], eye[1], eye[2], 0.75 * l]);
        put(&[fog[0], fog[1], 0.6, 0.0]);
        put(&[0.32 * l, 0.36 * l, 0.42 * l, 1.0]);
        out
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 0.0 {
        a.map(|v| v / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn scene_error<T>(why: impl Into<String>) -> Result<T> {
    Err(Error::Scene(why.into()))
}

fn index(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| n as usize)
}

fn list<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn floats<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    (a.len() >= N).then(|| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32))
}

/// The light copy, its views unpacked as they are asked for.
struct Glb {
    json: Value,
    bin: Vec<u8>,
    views: HashMap<usize, Arc<Vec<u8>>>,
}

impl Glb {
    fn read(bytes: &[u8]) -> Result<Glb> {
        let (json, bin) = mm_core::glb_embed::read_glb(bytes).map_err(Error::Scene)?;
        Ok(Glb { json, bin, views: HashMap::new() })
    }

    /// A buffer view's bytes, unpacked when EXT_meshopt_compression packed it.
    fn view(&mut self, i: usize) -> Result<Arc<Vec<u8>>> {
        if let Some(v) = self.views.get(&i) {
            return Ok(v.clone());
        }
        let Some(view) = list(&self.json, "bufferViews").get(i) else { return scene_error(format!("map: no view {i}")) };
        let range = |v: &Value| {
            let at = v.get("byteOffset").and_then(index).unwrap_or(0);
            at..at + v.get("byteLength").and_then(index).unwrap_or(0)
        };
        let bytes = match view.pointer("/extensions/EXT_meshopt_compression") {
            Some(m) => {
                let Some(packed) = self.bin.get(range(m)) else { return scene_error("map: a packed view past the end") };
                let count = m.get("count").and_then(index).unwrap_or(0);
                let stride = m.get("byteStride").and_then(index).unwrap_or(4);
                match m.get("mode").and_then(Value::as_str) {
                    Some("ATTRIBUTES") => mm_core::meshopt::decode_vertex_buffer(count, stride, packed),
                    Some(mode) => {
                        let list = if mode == "TRIANGLES" {
                            mm_core::meshopt::decode_index_buffer(count, packed)
                        } else {
                            mm_core::meshopt::decode_index_sequence(count, packed)
                        };
                        list.map(|l| match stride {
                            2 => l.iter().flat_map(|&n| (n as u16).to_le_bytes()).collect(),
                            _ => l.iter().flat_map(|&n| n.to_le_bytes()).collect(),
                        })
                    }
                    None => Err("map: a packed view of no mode".into()),
                }
                .map_err(Error::Scene)?
            }
            None => match self.bin.get(range(view)) {
                Some(b) => b.to_vec(),
                None => return scene_error("map: a view past the end"),
            },
        };
        let bytes = Arc::new(bytes);
        self.views.insert(i, bytes.clone());
        Ok(bytes)
    }

    /// An accessor's floats, `N` an element.
    fn floats<const N: usize>(&mut self, a: usize) -> Result<Vec<[f32; N]>> {
        let Some(acc) = list(&self.json, "accessors").get(a).cloned() else { return scene_error(format!("map: no accessor {a}")) };
        if acc.get("componentType").and_then(Value::as_u64) != Some(5126) {
            return scene_error("map: an attribute not of floats");
        }
        let v = acc.get("bufferView").and_then(index).ok_or(Error::Scene("map: an accessor of no view".into()))?;
        let stride = list(&self.json, "bufferViews")[v].get("byteStride").and_then(index).unwrap_or(N * 4).max(N * 4);
        let (at, count) = (acc.get("byteOffset").and_then(index).unwrap_or(0), acc.get("count").and_then(index).unwrap_or(0));
        let bytes = self.view(v)?;
        if count > 0 && bytes.len() < at + (count - 1) * stride + N * 4 {
            return scene_error("map: an accessor past its view");
        }
        Ok((0..count)
            .map(|i| {
                let s = at + i * stride;
                std::array::from_fn(|k| f32::from_le_bytes(bytes[s + 4 * k..s + 4 * k + 4].try_into().unwrap_or_default()))
            })
            .collect())
    }

    fn indices(&mut self, a: usize) -> Result<Vec<u32>> {
        let Some(acc) = list(&self.json, "accessors").get(a).cloned() else { return scene_error(format!("map: no accessor {a}")) };
        let v = acc.get("bufferView").and_then(index).ok_or(Error::Scene("map: indices of no view".into()))?;
        let (at, count) = (acc.get("byteOffset").and_then(index).unwrap_or(0), acc.get("count").and_then(index).unwrap_or(0));
        let bytes = self.view(v)?;
        let width = match acc.get("componentType").and_then(Value::as_u64) {
            Some(5121) => 1,
            Some(5123) => 2,
            _ => 4,
        };
        let Some(raw) = bytes.get(at..at + count * width) else { return scene_error("map: indices past their view") };
        Ok(match width {
            1 => raw.iter().map(|&b| u32::from(b)).collect(),
            2 => raw.as_chunks::<2>().0.iter().map(|c| u32::from(u16::from_le_bytes(*c))).collect(),
            _ => raw.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect(),
        })
    }

    /// A picture inside the file, as RGBA.
    fn picture(&mut self, image: usize) -> Option<(u32, u32, Vec<u8>)> {
        let v = list(&self.json, "images").get(image)?.get("bufferView").and_then(index)?;
        let bytes = self.view(v).ok()?;
        let rgba = image::load_from_memory(&bytes).ok()?.to_rgba8();
        Some((rgba.width(), rgba.height(), rgba.into_raw()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Opaque,
    /// Drawn where the picture's alpha is at least this.
    Mask(f32),
    Blend,
    /// Added onto what is behind (F_ADDITIVE_BLEND).
    Add,
}

struct Material {
    /// The vmat's path, lowercased.
    path: String,
    image: Option<usize>,
    color: [f32; 4],
    mode: Mode,
    /// The tint a copy of no tint of its own wears.
    tint: Option<[f32; 3]>,
}

impl Material {
    fn of(m: &Value) -> Material {
        let vmat = m.pointer("/extras/vmat");
        let path = vmat.and_then(|v| v.get("Name")).and_then(Value::as_str).unwrap_or_default().to_lowercase();
        let image = m.pointer("/pbrMetallicRoughness/baseColorTexture/index").and_then(index);
        let color = floats::<4>(m.pointer("/pbrMetallicRoughness/baseColorFactor")).unwrap_or([1.0; 4]);
        let additive = vmat.and_then(|v| v.pointer("/IntParams/F_ADDITIVE_BLEND")).and_then(Value::as_i64) == Some(1);
        let mode = match m.get("alphaMode").and_then(Value::as_str) {
            Some("MASK") => Mode::Mask(m.get("alphaCutoff").and_then(Value::as_f64).unwrap_or(0.5) as f32),
            Some("BLEND") if additive => Mode::Add,
            Some("BLEND") => Mode::Blend,
            _ => Mode::Opaque,
        };
        Material { path, image, color, mode, tint: floats::<3>(m.pointer("/extras/copyTint")) }
    }
}

/// One draw in the making: the corners and triangles of every object baked into it, or one model's
/// with its copies.
#[derive(Default)]
struct Part {
    material: usize,
    corners: Vec<u8>,
    indices: Vec<u32>,
    copies: Vec<u8>,
}

impl Part {
    fn corner(&mut self, position: [f32; 3], normal: [f32; 3], uv: [f32; 2], tint: [f32; 3]) {
        let snorm = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        let unorm = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.corners.extend(position.iter().flat_map(|v| v.to_le_bytes()));
        self.corners.extend([snorm(normal[0]), snorm(normal[1]), snorm(normal[2]), 0]);
        self.corners.extend(uv.iter().flat_map(|v| v.to_le_bytes()));
        self.corners.extend([unorm(tint[0]), unorm(tint[1]), unorm(tint[2]), 255]);
    }

    fn copy(&mut self, m: &[f32; 16], tint: [f32; 3]) {
        // glTF's matrix lies by columns; the shader takes rows
        for r in 0..3 {
            self.copies.extend([m[r], m[4 + r], m[8 + r], m[12 + r]].iter().flat_map(|v| v.to_le_bytes()));
        }
        self.copies.extend([tint[0], tint[1], tint[2], 1.0].iter().flat_map(|v| v.to_le_bytes()));
    }
}

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn placed(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}

fn turned(m: &[f32; 16], n: [f32; 3]) -> [f32; 3] {
    unit(std::array::from_fn(|r| m[r] * n[0] + m[4 + r] * n[1] + m[8 + r] * n[2]))
}

/// A picture's mips down to one pixel, each a box of four of the one above.
fn mips(width: u32, height: u32, rgba: Vec<u8>) -> Vec<Vec<u8>> {
    let mut out = vec![rgba];
    let (mut w, mut h) = (width as usize, height as usize);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let above = out.last().map(Vec::as_slice).unwrap_or_default();
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| u32::from(above[((yy.min(h - 1)) * w + xx.min(w - 1)) * 4 + c]);
                    let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                    next[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        out.push(next);
        (w, h) = (nw, nh);
    }
    out
}

fn bytes_of(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The parts of the map, as the GPU draws them.
fn build(glb: &[u8]) -> Result<(Scene, Vec<(String, u32)>)> {
    let mut glb = Glb::read(glb)?;
    let materials: Vec<Material> = list(&glb.json, "materials").iter().map(Material::of).collect();
    let nodes = list(&glb.json, "nodes").to_vec();
    let meshes = list(&glb.json, "meshes").to_vec();
    let mut uses: HashMap<usize, usize> = HashMap::new();
    for n in &nodes {
        if let Some(m) = n.get("mesh").and_then(index) {
            *uses.entry(m).or_default() += 1;
        }
    }
    // baked parts by material, copied ones by (mesh, primitive)
    let mut baked: BTreeMap<usize, Part> = BTreeMap::new();
    let mut copied: BTreeMap<(usize, usize), Part> = BTreeMap::new();
    for node in &nodes {
        let Some(mesh) = node.get("mesh").and_then(index) else { continue };
        let matrix = node
            .get("matrix")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 16)
            .map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32))
            .unwrap_or(IDENTITY);
        let own_tint = floats::<3>(node.pointer("/extras/tint"));
        let many = uses.get(&mesh).copied().unwrap_or(0) > 1;
        for (p, prim) in list(meshes.get(mesh).unwrap_or(&Value::Null), "primitives").iter().enumerate() {
            let Some(material) = prim.get("material").and_then(index).filter(|&m| m < materials.len()) else { continue };
            let tint = own_tint.or(materials[material].tint).unwrap_or([1.0; 3]);
            if many {
                if let Some(part) = copied.get_mut(&(mesh, p)) {
                    part.copy(&matrix, tint);
                    continue;
                }
            }
            let attr = |k: &str| prim.pointer(&format!("/attributes/{k}")).and_then(index);
            let Some(pos) = attr("POSITION") else { continue };
            let positions = glb.floats::<3>(pos)?;
            let normals = match attr("NORMAL") {
                Some(a) => glb.floats::<3>(a)?,
                None => vec![[0.0, 1.0, 0.0]; positions.len()],
            };
            let uvs = match attr("TEXCOORD_0") {
                Some(a) => glb.floats::<2>(a)?,
                None => vec![[0.0; 2]; positions.len()],
            };
            let indices = match prim.get("indices").and_then(index) {
                Some(a) => glb.indices(a)?,
                None => (0..positions.len() as u32).collect(),
            };
            if normals.len() < positions.len() || uvs.len() < positions.len() {
                return scene_error("map: a primitive's attributes of different lengths");
            }
            if many {
                let mut part = Part { material, ..Part::default() };
                for i in 0..positions.len() {
                    part.corner(positions[i], normals[i], uvs[i], [1.0; 3]);
                }
                part.indices = indices.into_iter().filter(|&i| (i as usize) < positions.len()).collect();
                part.copy(&matrix, tint);
                copied.insert((mesh, p), part);
            } else {
                let part = baked.entry(material).or_insert_with(|| Part { material, ..Part::default() });
                // only the corners the triangles use: primitives share one vertex buffer
                let mut moved = vec![u32::MAX; positions.len()];
                let mut next = (part.corners.len() / CORNER) as u32;
                for i in indices {
                    let Some(slot) = moved.get_mut(i as usize) else { continue };
                    if *slot == u32::MAX {
                        *slot = next;
                        next += 1;
                        let i = i as usize;
                        part.corner(placed(&matrix, positions[i]), turned(&matrix, normals[i]), uvs[i], tint);
                    }
                    part.indices.push(*slot);
                }
            }
        }
    }
    for part in baked.values_mut() {
        part.copy(&IDENTITY, [1.0; 3]);
    }

    let mut scene = Scene { width: 16, height: 16, ..Scene::default() };
    scene.buffers.push(vec![0; VIEW_SIZE]);
    scene.samplers.push(Sampler {
        filter: vk::Filter::LINEAR,
        mip_filter: vk::SamplerMipmapMode::LINEAR,
        address: [vk::SamplerAddressMode::REPEAT; 3],
        anisotropy: 8.0,
        compare: None,
        border: vk::BorderColor::FLOAT_TRANSPARENT_BLACK,
    });
    let words = |b: &[u8]| b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect::<Vec<u32>>();
    scene.shaders.push(Shader { spirv: words(include_bytes!("shaders/map.vert.spv")), entry: "main".into() });
    scene.shaders.push(Shader { spirv: words(include_bytes!("shaders/map.frag.spv")), entry: "main".into() });
    let white = |scene: &mut Scene| {
        scene.images.push(Image {
            format: vk::Format::R8G8B8A8_SRGB,
            shape: Shape::Flat,
            width: 1,
            height: 1,
            mips: vec![vec![255; 4]],
        });
        scene.images.len() - 1
    };
    let plain = white(&mut scene);
    let mut pictures: HashMap<usize, usize> = HashMap::new();

    let mut parts: Vec<Part> = baked.into_values().chain(copied.into_values()).collect();
    // what is seen through goes on what is behind it
    parts.sort_by_key(|p| matches!(materials[p.material].mode, Mode::Blend | Mode::Add));
    let mut kept = Vec::new();
    for part in parts {
        if part.indices.is_empty() {
            continue;
        }
        let material = &materials[part.material];
        let picture = match material.image.and_then(|t| list(&glb.json, "textures").get(t)?.get("source").and_then(index)) {
            Some(image) => match pictures.get(&image) {
                Some(&at) => at,
                None => {
                    let at = match glb.picture(image) {
                        Some((width, height, rgba)) => {
                            scene.images.push(Image {
                                format: vk::Format::R8G8B8A8_SRGB,
                                shape: Shape::Flat,
                                width,
                                height,
                                mips: mips(width, height, rgba),
                            });
                            scene.images.len() - 1
                        }
                        None => plain,
                    };
                    pictures.insert(image, at);
                    at
                }
            },
            None => plain,
        };
        let (cutoff, add) = match material.mode {
            Mode::Mask(c) => (c.max(0.01), 0.0),
            Mode::Add => (0.0, 1.0),
            _ => (0.0, 0.0),
        };
        let blend = match material.mode {
            Mode::Blend => Some(Blend {
                op: vk::BlendOp::ADD,
                color: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
                alpha: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
            }),
            Mode::Add => Some(Blend {
                op: vk::BlendOp::ADD,
                color: [vk::BlendFactor::ONE, vk::BlendFactor::ONE],
                alpha: [vk::BlendFactor::ZERO, vk::BlendFactor::ONE],
            }),
            _ => None,
        };
        let copies = (part.copies.len() / COPY) as u32;
        let index_count = part.indices.len() as u32;
        let first = scene.buffers.len();
        scene.buffers.push(part.corners);
        scene.buffers.push(part.indices.iter().flat_map(|i| i.to_le_bytes()).collect());
        scene.buffers.push(part.copies);
        let c = material.color;
        scene.buffers.push(bytes_of(&[c[0], c[1], c[2], c[3], cutoff, add, 0.0, 0.0]));
        let attribute = |location, binding, format, offset| Attribute { location, binding, format, offset };
        scene.draws.push(Draw {
            vertex_shader: 0,
            pixel_shader: 1,
            streams: vec![
                Stream { binding: 0, buffer: first, stride: CORNER as u32, per_instance: false },
                Stream { binding: 1, buffer: first + 2, stride: COPY as u32, per_instance: true },
            ],
            attributes: vec![
                attribute(0, 0, vk::Format::R32G32B32_SFLOAT, 0),
                attribute(1, 0, vk::Format::R8G8B8A8_SNORM, 12),
                attribute(2, 0, vk::Format::R32G32_SFLOAT, 16),
                attribute(3, 0, vk::Format::R8G8B8A8_UNORM, 24),
                attribute(4, 1, vk::Format::R32G32B32A32_SFLOAT, 0),
                attribute(5, 1, vk::Format::R32G32B32A32_SFLOAT, 16),
                attribute(6, 1, vk::Format::R32G32B32A32_SFLOAT, 32),
                attribute(7, 1, vk::Format::R32G32B32A32_SFLOAT, 48),
            ],
            index_buffer: first + 1,
            index_width: 4,
            index_count,
            instances: copies,
            bindings: vec![
                Binding { set: 0, binding: 0, resource: Resource::Uniform(VIEW) },
                Binding { set: 0, binding: 1, resource: Resource::Uniform(first + 3) },
                Binding {
                    set: 0,
                    binding: 2,
                    resource: Resource::Image { image: picture, format: vk::Format::R8G8B8A8_SRGB, opaque: false },
                },
                Binding { set: 0, binding: 3, resource: Resource::Sampler(0) },
            ],
            state: State {
                viewport: [0.0, 0.0, 16.0, 16.0],
                cull_back: false,
                depth_test: true,
                depth_write: blend.is_none(),
                blend,
            },
        });
        kept.push((material.path.clone(), copies));
    }
    Ok((scene, kept))
}

/// The map kept on the GPU and drawn again for each camera.
pub struct MapViewer {
    renderer: Renderer,
    /// Each draw's material path and how many copies it draws when shown.
    parts: Vec<(String, u32)>,
    size: (u32, u32),
    hidden: BTreeSet<String>,
}

impl MapViewer {
    /// The light copy of the map (decor:map's bytes) on the GPU.
    pub fn open(gpu: Arc<Gpu>, glb: &[u8]) -> Result<MapViewer> {
        let (scene, parts) = build(glb)?;
        let renderer = Renderer::new(gpu, &scene, 4)?;
        Ok(MapViewer { renderer, parts, size: (16, 16), hidden: BTreeSet::new() })
    }

    /// The paths of the materials the map wears, lowercased.
    pub fn materials(&self) -> BTreeSet<String> {
        self.parts.iter().map(|(p, _)| p.clone()).collect()
    }

    /// How many draw calls a frame takes when nothing is hidden.
    pub fn draws(&self) -> usize {
        self.parts.len()
    }

    /// What wears one of these materials (lowercased paths) is not drawn; the rest is.
    pub fn hide(&mut self, hidden: &BTreeSet<String>) {
        if *hidden == self.hidden {
            return;
        }
        for (i, (path, copies)) in self.parts.iter().enumerate() {
            self.renderer.set_instances(i, if hidden.contains(path) { 0 } else { *copies });
        }
        self.hidden = hidden.clone();
    }

    /// RGBA rows from the top, sRGB, the colour already multiplied by alpha.
    pub fn frame(&mut self, shot: &MapShot) -> Result<Vec<u8>> {
        let size = (shot.width.max(1), shot.height.max(1));
        if size != self.size {
            self.renderer.resize(size.0, size.1)?;
            self.size = size;
        }
        self.renderer.set_buffer(VIEW, &shot.view())?;
        self.renderer.render()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_follows_the_games_numbers() {
        assert!((distance_at(0.5) - 1200.0).abs() < 1e-3);
        assert!((distance_at(1.0) - 2600.0).abs() < 1e-3);
        assert!((fov_at(0.5) - 70.0).abs() < 1e-3);
        assert!((vertical_fov(70.0) - 66.0).abs() < 1e-3);
        // the camera stands south of the target and above it
        let shot = MapShot::start(1600, 900);
        let eye = shot.eye();
        assert!(eye[0] < shot.target[0] && eye[1] > shot.target[1]);
        assert_eq!(shot.moved(1e6, -1e6).target[0], WORLD_MAX[1] * INCH);
        assert_eq!(shot.moved(1e6, -1e6).target[2], WORLD_MIN[0] * INCH);
    }

    #[test]
    fn the_target_lands_in_the_middle_of_the_picture() {
        let shot = MapShot::start(1600, 900);
        let m = shot.onto();
        let t = shot.target;
        let clip: [f32; 4] = std::array::from_fn(|r| m[r] * t[0] + m[4 + r] * t[1] + m[8 + r] * t[2] + m[12 + r]);
        assert!((clip[0] / clip[3]).abs() < 1e-4 && (clip[1] / clip[3]).abs() < 1e-4);
        let depth = clip[2] / clip[3];
        assert!(depth > 0.0 && depth < 1.0);
    }

    #[test]
    fn a_mip_chain_ends_in_one_pixel() {
        let chain = mips(4, 2, vec![255; 4 * 2 * 4]);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[2], vec![255; 4]);
    }
}
