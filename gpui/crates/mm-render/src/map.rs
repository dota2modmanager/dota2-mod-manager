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
use crate::map_light::Lit;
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
/// Texels a side of the ground's heights (Heights): the map's 16000 inches at about 64 a texel.
const GROUND_SIDE: usize = 256;
/// How far round the target the camera's height takes the ground's mean (metres, about 150
/// inches). Matched by pair.sh frames: the lamp, the Radiant's Ancient and the Dire's lava line up
/// with the game's on the ground right under them (127, 256 and 136 inches); a 30 m mean put them
/// off. dota_camera_get_lookatpos's height (223, 267, 186) is not the camera's.
const GROUND_REACH: f32 = 3.8;
pub(crate) const NEAR: f32 = 1.0;
/// How far an overlay (F_OVERLAY) is pulled to the eye over the ground it is painted on, as the game's
/// own state for it has it (global_lit_simple.vfx under S_OVERLAY: DepthBias -10, slope -0.5).
/// Without it the two fought for every pixel, and the paths' cracks changed shape as the camera moved.
const OVERLAY_BIAS: [f32; 2] = [-10.0, -0.5];

/// A corner: position, normal (snorm8 × 4), first UV, the copy's tint (unorm8 × 4).
const CORNER: usize = 28;
/// A terrain blend's corner: CORNER, then its layer weights, their softness and its paint, a byte a
/// channel.
const GROUND_CORNER: usize = CORNER + 12;
/// A copy: three rows of its place, then its tint.
const COPY: usize = 64;
/// How many of the map's small lights a frame takes, the nearest the middle of the view: the
/// shaders' arrays (light.glsl View) are this long.
const LOCAL: usize = 48;
/// The view's buffer: light.glsl's View, two matrices, seventeen vectors and the small lights.
const VIEW_SIZE: usize = 2 * 64 + 17 * 16 + LOCAL * 2 * 16;
/// The texels a side of the sun's shadow map over the whole map: ~0.11 m each.
const SHADOW: u32 = 4096;
/// How far past the nearest thing to the sun a point must be to be in its shadow, and how far
/// along its normal it is moved first, in metres: no surface shadows itself.
const SHADOW_BIAS: f32 = 0.05;
const SHADOW_OFFSET: f32 = 0.12;
/// How low and how high the map's things go, in metres: the box the sun's view takes in.
const LOWEST: f32 = -10.0;
const HIGHEST: f32 = 45.0;
/// Texels a side of the water's heights' picture (light.glsl under_water).
const WATER_SIDE: u32 = 1024;
/// How deep under the water its murk turns full (g_flInvFogRange = 1/35 in a frame of the game).
const WATER_FOG: f32 = 35.0 * INCH;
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

/// The fog's start and end in inches at a zoom, over the zone's own (map-camera.ts fogAt): nearer
/// zoomed in, farther zoomed out.
pub fn fog_at(z: f32, start: f32, end: f32) -> [f32; 2] {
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
    /// Seconds the map has been open: the clouds drift by them.
    pub seconds: f32,
}

impl MapShot {
    /// Where the camera looks at first: the middle of the map, on the lanes.
    pub fn start(width: u32, height: u32) -> MapShot {
        MapShot { target: [0.0, GROUND * INCH, 0.0], zoom: START_ZOOM, width, height, light: 1.0, seconds: 0.0 }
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

    /// light.glsl's View: the camera, the zone's light where it stands, and the sun's shadow map
    /// (its matrix and its depth range in metres) once there is one.
    fn view(&self, lit: &Lit, clouds: bool, shadow: Option<&SunBox>, water: Option<&WaterLook>, locals: &[Local]) -> Vec<u8> {
        let eye = self.eye();
        let mut out = Vec::with_capacity(VIEW_SIZE);
        let mut put = |values: &[f32]| out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        let three = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        put(&self.onto());
        match shadow {
            Some((onto, range)) => {
                put(onto);
                put(&[1.0, SHADOW as f32, SHADOW_BIAS / range.max(1e-3), SHADOW_OFFSET]);
            }
            None => {
                put(&IDENTITY);
                put(&[0.0; 4]);
            }
        }
        put(&three(lit.sun_dir, lit.ambient_shadow));
        put(&three(lit.sun, if clouds { 1.0 } else { 0.0 }));
        put(&three(lit.ambient_dir, lit.cloud_scale));
        put(&three(lit.ambient, 0.0));
        put(&three(lit.shade_up, 0.0));
        put(&three(lit.shade_down, 0.0));
        put(&three(eye, 0.0));
        put(&lit.fog);
        put(&three(lit.fog_color, 1.0));
        put(&lit.clouds(self.seconds));
        match water {
            Some(w) => {
                put(&[1.0 / WATER_FOG, self.seconds, 0.0, 0.0]);
                put(&three(w.tint, 0.0));
                put(&three(std::array::from_fn(|i| w.fog[i] * lit.shadow[i]), 0.0));
                put(&w.area);
            }
            // the seconds run on for the glows without water too
            None => {
                put(&[0.0, self.seconds, 0.0, 0.0]);
                put(&[0.0; 12]);
            }
        }
        put(&three(lit.spec, lit.spec_alone));
        // the small lights nearest the middle of the view, by how far their reach falls short of it
        let mut near: Vec<(f32, &Local)> =
            locals.iter().map(|l| ((l.at[0] - self.target[0]).hypot(l.at[2] - self.target[2]) - l.at[3], l)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(LOCAL);
        put(&[near.len() as f32, 0.0, 0.0, 0.0]);
        for k in 0..LOCAL {
            put(&near.get(k).map_or([0.0; 4], |(_, l)| l.at));
        }
        for k in 0..LOCAL {
            put(&near.get(k).map_or([0.0; 4], |(_, l)| three(l.colour, 0.0)));
        }
        out
    }
}

/// One of the map's small lights (map_build.rs local_lights) in the scene: where it stands and how
/// far it reaches, in metres, and its colour as the game packs it, the bytes / 255 not linearised,
/// times its intensity (client.dll, read 2026-11-25 for map-light.ts).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub at: [f32; 4],
    pub colour: [f32; 3],
}

/// The small lights of a look's `local_lights` ([x, y, z, r, g, b, intensity, radius], inches and
/// 0-255), in the scene's axes.
pub fn locals_of(look: &Value) -> Vec<Local> {
    let list = look.get("local_lights").and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|l| {
            let v: Vec<f32> = l.as_array()?.iter().filter_map(Value::as_f64).map(|v| v as f32).collect();
            (v.len() >= 8 && v[7] > 0.0).then(|| Local {
                at: [v[1] * INCH, v[2] * INCH, v[0] * INCH, v[7] * INCH],
                colour: [v[3] / 255.0 * v[6], v[4] / 255.0 * v[6], v[5] / 255.0 * v[6]],
            })
        })
        .collect()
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
    /// A terrain blend's four layers, as the export keeps them (map_scene.rs).
    ground: Option<Ground>,
    /// The game's water.
    water: Option<Water>,
    glow: Option<Glow>,
    tint_mask: Option<TintMask>,
    /// Painted on the ground, in its very plane (F_OVERLAY).
    overlay: bool,
    /// A lawn's cards.
    grass: bool,
}

/// A prop tinted only where its mask lets it (global_lit_simple.vfx under F_TINT_MASK, read from
/// the game's bytecode for 5.x map-tint.ts):
///
///   albedo = colour × mix(g_vColorTint2, g_vColorTint × the copy's tint, tint mask.g)
///
/// Without it a Dire tower took its copy's near-black green all over.
struct TintMask {
    mask: usize,
    /// g_vColorTint and g_vColorTint2, linear.
    tint: [f32; 3],
    tint2: [f32; 3],
}

impl TintMask {
    fn of(m: &Value) -> Option<TintMask> {
        let mask = m.pointer("/extras/propTintMask").and_then(index)?;
        let vmat = m.pointer("/extras/vmat");
        let linear = |k: &str| {
            let v = floats::<3>(vmat.and_then(|v| v.pointer(&format!("/VectorParams/{k}")))).unwrap_or([1.0; 3]);
            v.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
        };
        Some(TintMask { mask, tint: linear("g_vColorTint"), tint2: linear("g_vColorTint2") })
    }
}

/// A glow (global_lit_simple.vfx under F_TRANSLUCENT and F_ADDITIVE_BLEND, not an overlay: the
/// river's edges, the light in the Dire's pit), read from the game's bytecode for 5.x map-glow.ts:
/// the export hands it its scroll picture (green the speed, alpha the opacity) as its colour, and
/// the colour itself (g_tColor) beside it (map_scene.rs glow_colour).
///
///   colour = g_tColor(uv + scroll direction × speed × g_flScrollUvSpeed × time) × tint, lit with
///            F_ALLOW_LIGHTING_ON_TRANSLUCENT
///   alpha  = scroll picture.a × g_flOpacityScale × |N · camera forward|^g_flAlphaAnglePower
///
/// F_SCROLL_UV 2 differs in one place (its bytecode beside 1's): the opacity is read at the
/// scrolled uv too, so it flows with the colour (the waterfall's riverflow).
struct Glow {
    colour: usize,
    /// UVs a second at full speed, the opacity, 1 when lit; the fade's power.
    block: [f32; 4],
    angle_power: f32,
    /// F_SCROLL_UV 2: the opacity scrolls with the colour.
    flows: bool,
}

impl Glow {
    fn of(m: &Value) -> Option<Glow> {
        let vmat = m.pointer("/extras/vmat")?;
        let on = |k: &str| vmat.pointer(&format!("/IntParams/{k}")).and_then(Value::as_i64) == Some(1);
        if !on("F_TRANSLUCENT") || !on("F_ADDITIVE_BLEND") || on("F_OVERLAY") {
            return None;
        }
        let colour = m.pointer("/extras/glowColour").and_then(index)?;
        let float = |k: &str, or: f32| vmat.pointer(&format!("/FloatParams/{k}")).and_then(Value::as_f64).map_or(or, |v| v as f32);
        let dir = floats::<2>(vmat.pointer("/VectorParams/g_vScrollUvDirection")).unwrap_or([0.0; 2]);
        let scroll = vmat.pointer("/IntParams/F_SCROLL_UV").and_then(Value::as_i64).unwrap_or(0);
        let speed = if scroll > 0 { float("g_flScrollUvSpeed", 0.0) } else { 0.0 };
        let lit = if on("F_ALLOW_LIGHTING_ON_TRANSLUCENT") { 1.0 } else { 0.0 };
        let angle_power = if on("F_ALPHA_ANGLE_POWER") { float("g_flAlphaAnglePower", 1.0) } else { 0.0 };
        Some(Glow { colour, block: [dir[0] * speed, dir[1] * speed, float("g_flOpacityScale", 1.0), lit], angle_power, flows: scroll == 2 })
    }
}

/// The game's water (water_dota.vfx, 5.x map-water.ts): the bed under it is tinted and clouded by
/// light.glsl's under_water; the water itself adds the shine of its waves (water.frag).
struct Water {
    /// water.frag's Water block, its flow picture's flag left for the map to set.
    block: Vec<u8>,
    /// Its normal and noise pictures (textures).
    normal: Option<usize>,
    noise: Option<usize>,
    /// The bed's tint under it and the murk it turns to, linear.
    tint: [f32; 3],
    fog: [f32; 3],
}

impl Water {
    fn of(m: &Value) -> Option<Water> {
        let vmat = m.pointer("/extras/vmat")?;
        if !vmat.get("ShaderName").and_then(Value::as_str)?.to_lowercase().contains("water") {
            return None;
        }
        let f = |k: &str, or: f32| vmat.pointer(&format!("/FloatParams/{k}")).and_then(Value::as_f64).map_or(or, |v| v as f32);
        let v = |k: &str, or: [f32; 3]| floats::<3>(vmat.pointer(&format!("/VectorParams/{k}"))).unwrap_or(or);
        let colour = |c: [f32; 3]| c.map(linear);
        let dir = v("g_vReflectionDir", [-0.256, -1.0, 0.349]);
        let flow = floats::<2>(vmat.pointer("/VectorParams/TextureFlow")).unwrap_or([0.5, 0.5]);
        let shine = colour(v("g_vReflectionColor", [0.231; 3]));
        // the material's scales are its pictures' sizes: the shader takes one over each
        let normal_size = f("g_flNormalUvScale", 500.0);
        let mut block = Vec::new();
        block.extend(bytes_of(&[
            f("g_flBumpStrength", 1.0),
            f("g_flFlowTimeScale", 1.0),
            f("g_flNormalFlowTimeIntervalInSeconds", 0.6),
            f("g_flNormalFlowUvScrollDistance", 0.18),
        ]));
        block.extend(bytes_of(&[
            f("g_flNoiseUvScale", 0.0005),
            f("g_flNoiseStrength", 2.0),
            1.0 / if normal_size == 0.0 { 500.0 } else { normal_size },
            f("g_flNormalFlowLerpExp", 1.0),
        ]));
        block.extend(bytes_of(&[shine[0], shine[1], shine[2], f("g_flReflectionPower", 2.4)]));
        block.extend(bytes_of(&[dir[0], dir[1], dir[2], 0.0]));
        block.extend(bytes_of(&[flow[0] * 2.0 - 1.0, flow[1] * 2.0 - 1.0, 0.0, 0.0]));
        Some(Water {
            block,
            normal: m.pointer("/extras/waterNormal").and_then(index),
            noise: m.pointer("/extras/waterNoise").and_then(index),
            tint: colour(v("g_vRefractionTint", [0.349, 0.663, 0.78])),
            fog: colour(v("g_vWaterFogColor", [0.259, 0.137, 0.051])),
        })
    }
}

/// Where in water.frag's block the flow picture's flag lies.
const HAS_FLOW: usize = 60;

/// The map's water as light.glsl takes it: the bed's tint and murk, and where its heights' picture
/// lies (x, z where it starts, one over its size, in metres).
#[derive(Debug, Clone, Copy)]
struct WaterLook {
    tint: [f32; 3],
    fog: [f32; 3],
    area: [f32; 4],
}

/// Heights seen from above: a texel each `side`-th of the box round the triangles, `pad` metres
/// wider, the highest of what lies over it; a texel past the edge takes its neighbour's (two
/// texels out), f32::MIN beyond.
struct Heights {
    lo: [f32; 2],
    size: [f32; 2],
    side: usize,
    height: Vec<f32>,
}

impl Heights {
    fn of(triangles: &[[[f32; 3]; 3]], side: usize, pad: f32) -> Option<Heights> {
        if triangles.is_empty() {
            return None;
        }
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in triangles.iter().flatten() {
            lo = [lo[0].min(p[0]), lo[1].min(p[2])];
            hi = [hi[0].max(p[0]), hi[1].max(p[2])];
        }
        let (lo, size) = ([lo[0] - pad, lo[1] - pad], [hi[0] - lo[0] + 2.0 * pad, hi[1] - lo[1] + 2.0 * pad]);
        let texel = [size[0] / side as f32, size[1] / side as f32];
        let mut height = vec![f32::MIN; side * side];
        for t in triangles {
            let q = t.map(|p| [(p[0] - lo[0]) / texel[0], (p[2] - lo[1]) / texel[1]]);
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if area.abs() < 1e-6 {
                continue;
            }
            let (x0, x1) = (q.iter().map(|v| v[0]).fold(f32::MAX, f32::min), q.iter().map(|v| v[0]).fold(f32::MIN, f32::max));
            let (y0, y1) = (q.iter().map(|v| v[1]).fold(f32::MAX, f32::min), q.iter().map(|v| v[1]).fold(f32::MIN, f32::max));
            for y in (y0.floor().max(0.0) as usize)..(y1.ceil().min(side as f32) as usize) {
                for x in (x0.floor().max(0.0) as usize)..(x1.ceil().min(side as f32) as usize) {
                    let c = [x as f32 + 0.5, y as f32 + 0.5];
                    let edge = |a: [f32; 2], b: [f32; 2]| ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) / area;
                    let w = [edge(q[1], q[2]), edge(q[2], q[0]), edge(q[0], q[1])];
                    if w.iter().any(|&w| w < -1e-4) {
                        continue;
                    }
                    let h = w[0] * t[0][1] + w[1] * t[1][1] + w[2] * t[2][1];
                    let at = &mut height[y * side + x];
                    *at = at.max(h);
                }
            }
        }
        for _ in 0..2 {
            let was = height.clone();
            for y in 0..side {
                for x in 0..side {
                    if was[y * side + x] > f32::MIN {
                        continue;
                    }
                    let mut best = f32::MIN;
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if (0..side as i64).contains(&nx) && (0..side as i64).contains(&ny) {
                            best = best.max(was[ny as usize * side + nx as usize]);
                        }
                    }
                    height[y * side + x] = best;
                }
            }
        }
        Some(Heights { lo, size, side, height })
    }

    /// The mean height of the texels within `reach` metres of (x, z), None where none has one.
    fn near(&self, x: f32, z: f32, reach: f32) -> Option<f32> {
        let texel = [self.size[0] / self.side as f32, self.size[1] / self.side as f32];
        let span = |v: f32, lo: f32, t: f32| {
            let (a, b) = (((v - reach - lo) / t).floor().max(0.0) as usize, ((v + reach - lo) / t).floor().max(0.0) as usize);
            a.min(self.side - 1)..=b.min(self.side - 1)
        };
        if x < self.lo[0] || z < self.lo[1] || x > self.lo[0] + self.size[0] || z > self.lo[1] + self.size[1] {
            return None;
        }
        let (mut sum, mut n) = (0.0, 0);
        for y in span(z, self.lo[1], texel[1]) {
            for xi in span(x, self.lo[0], texel[0]) {
                let h = self.height[y * self.side + xi];
                if h > f32::MIN {
                    sum += h;
                    n += 1;
                }
            }
        }
        (n > 0).then(|| sum / n as f32)
    }
}

/// The water's heights seen from above (Heights, WATER_SIDE a side, 2 m wider): in red and green
/// the height over LOWEST, 16 bits of HIGHEST - LOWEST; 0 where there is no water. Where two
/// waters lie over one texel the higher wins; a texel past the edge takes its neighbour's, so the
/// shore's bed is never left uncovered.
fn water_heights(triangles: &[[[f32; 3]; 3]]) -> Option<([f32; 4], Vec<u8>)> {
    let Heights { lo, size, side, height } = Heights::of(triangles, WATER_SIDE as usize, 2.0)?;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for h in height {
        let e = if h > f32::MIN { (((h - LOWEST) / (HIGHEST - LOWEST)) * 65535.0).round().clamp(1.0, 65535.0) as u16 } else { 0 };
        rgba.extend([(e >> 8) as u8, e as u8, 0, 255]);
    }
    Some(([lo[0], lo[1], 1.0 / size[0], 1.0 / size[1]], rgba))
}

/// A terrain blend: its layers' pictures (textures), tints, second tints, turns and scales, and the
/// tint mask that picks between the two tints.
struct Ground {
    layers: [usize; 4],
    tint: [[f32; 3]; 4],
    tint_b: [[f32; 3]; 4],
    turn: [f32; 4],
    scale: [f32; 4],
    mask: Option<usize>,
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

impl Ground {
    fn of(m: &Value) -> Option<Ground> {
        let layers = m.pointer("/extras/layers")?.as_array().filter(|l| l.len() == 4)?;
        let vmat = m.pointer("/extras/vmat");
        let mask = m.pointer("/extras/tintMask").and_then(index);
        let mut g = Ground { layers: [0; 4], tint: [[1.0; 3]; 4], tint_b: [[1.0; 3]; 4], turn: [0.0; 4], scale: [1.0; 4], mask };
        for (k, l) in layers.iter().enumerate() {
            g.layers[k] = l.get("texture").and_then(index)?;
            g.tint[k] = floats::<3>(l.get("tint")).unwrap_or([1.0; 3]);
            g.scale[k] = l.get("scale").and_then(Value::as_f64).filter(|s| *s > 0.0).unwrap_or(1.0) as f32;
            g.turn[k] = vmat.and_then(|v| v.pointer(&format!("/FloatParams/g_flTexCoordRotate{k}"))).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            // a layer's second tint, where its mask is dark; its first where there is no mask
            let b = mask.and_then(|_| floats::<3>(vmat.and_then(|v| v.pointer(&format!("/VectorParams/g_vColorTintB{k}")))));
            g.tint_b[k] = b.map_or(g.tint[k], |b| b.map(linear));
        }
        Some(g)
    }

    /// The Ground block ground.frag reads.
    fn block(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for t in self.tint.iter().chain(&self.tint_b) {
            out.extend(bytes_of(&[t[0], t[1], t[2], 1.0]));
        }
        for k in 0..4 {
            let a = self.turn[k].to_radians();
            // a layer's scale divides the map's UVs, as the game's Texture Scale does
            out.extend(bytes_of(&[a.cos(), a.sin(), 1.0 / self.scale[k], 0.0]));
        }
        out.extend(bytes_of(&[if self.mask.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]));
        out
    }
}

impl Material {
    fn of(m: &Value) -> Material {
        let vmat = m.pointer("/extras/vmat");
        let path = vmat.and_then(|v| v.get("Name")).and_then(Value::as_str).unwrap_or_default().to_lowercase();
        let image = m.pointer("/pbrMetallicRoughness/baseColorTexture/index").and_then(index);
        let mut color = floats::<4>(m.pointer("/pbrMetallicRoughness/baseColorFactor")).unwrap_or([1.0; 4]);
        let additive = vmat.and_then(|v| v.pointer("/IntParams/F_ADDITIVE_BLEND")).and_then(Value::as_i64) == Some(1);
        let mode = match m.get("alphaMode").and_then(Value::as_str) {
            Some("MASK") => Mode::Mask(m.get("alphaCutoff").and_then(Value::as_f64).unwrap_or(0.5) as f32),
            Some("BLEND") if additive => Mode::Add,
            Some("BLEND") => Mode::Blend,
            _ => Mode::Opaque,
        };
        let shader = vmat.and_then(|v| v.get("ShaderName")).and_then(Value::as_str);
        // the fog of war's shader draws nothing on a model: the dark terrains hide the bridges' slabs so
        let mode = if shader == Some("dota_fow.vfx") {
            color[3] = 0.0;
            Mode::Blend
        } else {
            mode
        };
        let water = Water::of(m);
        // the water adds its shine onto the bed under it
        let mode = if water.is_some() { Mode::Add } else { mode };
        // a terrain of the catalog puts out the game's marks on the ground by it
        let opacity = vmat.and_then(|v| v.pointer("/FloatParams/g_flOpacityScale")).and_then(Value::as_f64);
        if let (Mode::Blend, Some(scale)) = (&mode, opacity) {
            color[3] *= scale as f32;
        }
        // a lawn's cards (mm-core map_grass.rs): they sway, and fade as they get far
        let grass = shader == Some("grasstile_preview.vfx");
        let overlay = vmat.and_then(|v| v.pointer("/IntParams/F_OVERLAY")).and_then(Value::as_i64) == Some(1);
        Material { path, image, color, mode, overlay, tint: floats::<3>(m.pointer("/extras/copyTint")), ground: Ground::of(m), water, glow: Glow::of(m), tint_mask: TintMask::of(m), grass }
    }
}

/// One draw in the making: the corners and triangles of every object baked into it, or one model's
/// with its copies.
#[derive(Default)]
struct Part {
    material: usize,
    /// Its corners go with the wind, as far as their paint's alpha has it (map.vert).
    sways: bool,
    corners: Vec<u8>,
    indices: Vec<u32>,
    copies: Vec<u8>,
}

impl Part {
    /// One corner: `tint` its copy's (or 1 for a model drawn in copies), `paint` the colour and
    /// alpha painted on the vertex (F_PAINT_VERTEX_COLORS, COLOR_0; 1 without).
    fn corner(&mut self, position: [f32; 3], normal: [f32; 3], uv: [f32; 2], tint: [f32; 3], paint: [f32; 4], layered: Option<&[[f32; 4]; 3]>) {
        let snorm = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        let unorm = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.corners.extend(position.iter().flat_map(|v| v.to_le_bytes()));
        self.corners.extend([snorm(normal[0]), snorm(normal[1]), snorm(normal[2]), snorm(if self.sways { 1.0 } else { 0.0 })]);
        self.corners.extend(uv.iter().flat_map(|v| v.to_le_bytes()));
        self.corners.extend([unorm(tint[0] * paint[0]), unorm(tint[1] * paint[1]), unorm(tint[2] * paint[2]), unorm(paint[3])]);
        for v in layered.into_iter().flatten() {
            self.corners.extend(v.map(unorm));
        }
    }

    fn stride(&self, materials: &[Material]) -> usize {
        if materials[self.material].ground.is_some() { GROUND_CORNER } else { CORNER }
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

/// A texture's picture put into the scene once, as sRGB colour or as plain numbers (a mask).
fn texture(glb: &mut Glb, scene: &mut Scene, kept: &mut HashMap<(usize, bool), usize>, texture: usize, srgb: bool) -> Option<usize> {
    let image = list(&glb.json, "textures").get(texture)?.get("source").and_then(index)?;
    if let Some(&at) = kept.get(&(image, srgb)) {
        return Some(at);
    }
    let (width, height, rgba) = glb.picture(image)?;
    let format = if srgb { vk::Format::R8G8B8A8_SRGB } else { vk::Format::R8G8B8A8_UNORM };
    scene.images.push(Image { format, shape: Shape::Flat, width, height, mips: mips(width, height, rgba) });
    kept.insert((image, srgb), scene.images.len() - 1);
    Some(scene.images.len() - 1)
}

/// The map for the GPU, each draw's material path and copies, and whether it has its clouds' picture;
/// the same seen from the sun, which of its draws each of the map's is, and where the map keeps
/// what that draws.
struct Built {
    scene: Scene,
    parts: Vec<(String, u32)>,
    clouds: bool,
    sun: Scene,
    casts: Vec<Option<usize>>,
    shadow_image: usize,
    water: Option<WaterLook>,
    /// The ground's heights, for the camera's target (MapViewer::ground_at).
    ground: Option<Heights>,
}

/// The sun's buffer in the scene seen from it: its matrix and the mode (shadow.frag).
const SUN: usize = 0;
const SUN_SIZE: usize = 64 + 16;

/// The sun's buffer: the matrix and what shadow.frag writes (0 depth, 1 the draw, 2 the distance).
fn sun_block(onto: &[f32; 16], mode: f32) -> Vec<u8> {
    let mut out = bytes_of(onto);
    out.extend(bytes_of(&[mode, 0.0, 0.0, 0.0]));
    out
}

/// The sun's view matrix, by columns, and the depth range it spans, in metres.
type SunBox = ([f32; 16], f32);

/// The scene onto the sun's shadow map: an orthographic view down the sun's way that takes in the
/// whole map, by columns; and how deep it is, in metres.
fn sun_box(to_sun: [f32; 3]) -> SunBox {
    let down = unit(to_sun.map(|v| -v));
    let across = if down[0].abs() > 0.99 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let right = unit(cross(down, across));
    let up = cross(right, down);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for &x in &[WORLD_MIN[1] * INCH, WORLD_MAX[1] * INCH] {
        for &y in &[LOWEST, HIGHEST] {
            for &z in &[WORLD_MIN[0] * INCH, WORLD_MAX[0] * INCH] {
                for (k, axis) in [right, up, down].iter().enumerate() {
                    let v = dot(*axis, [x, y, z]);
                    lo[k] = lo[k].min(v);
                    hi[k] = hi[k].max(v);
                }
            }
        }
    }
    let span: [f32; 3] = std::array::from_fn(|k| (hi[k] - lo[k]).max(1e-3));
    let rows = [
        [right.map(|v| 2.0 * v / span[0]), [-2.0 * lo[0] / span[0] - 1.0; 3]],
        [up.map(|v| 2.0 * v / span[1]), [-2.0 * lo[1] / span[1] - 1.0; 3]],
        [down.map(|v| v / span[2]), [-lo[2] / span[2]; 3]],
    ];
    let mut out = IDENTITY;
    for (r, [axis, shift]) in rows.iter().enumerate() {
        for c in 0..3 {
            out[c * 4 + r] = axis[c];
        }
        out[12 + r] = shift[0];
    }
    (out, span[2])
}

/// The parts of the map, as the GPU draws them, and whether the map has its clouds' picture.
/// A shader's SPIR-V words: MM_MAP_SHADERS's copy where it has one (the live mode, MapViewer), else
/// the one built in.
fn spirv(name: &str, built_in: &[u8]) -> Vec<u32> {
    let own = std::env::var_os("MM_MAP_SHADERS").and_then(|d| std::fs::read(std::path::Path::new(&d).join(name)).ok());
    let bytes = own.as_deref().filter(|b| b.len() % 4 == 0 && b.len() > 20).unwrap_or(built_in);
    bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

/// A tree's stump and its close-up copy for the inspector, which each tree node of the export
/// brings and the game shows only when they are called for (5.x map-trees.ts hiddenPart): drawn,
/// every tree stood in a second, larger one.
///
/// And the lotus pool's lotuses (fountain_of_life_update.vmdl mesh groups mango1..6): its default
/// mesh group mask 5461 keeps each `mangoN_@0_#&empty`, and the game grows a lotus in as the
/// match goes on. Drawn, all six stood white in a pool the game starts empty.
fn hidden_part(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("_stump")
        || name.contains("_inspector")
        || name.contains(".mango")
}

fn build(glb: &[u8]) -> Result<Built> {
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
        if hidden_part(node.get("name").and_then(Value::as_str).unwrap_or_default()) {
            continue;
        }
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
            // a terrain blend's weights, softness and paint (_TEXCOORD_1, 2, 3)
            let mut layered: Vec<[[f32; 4]; 3]> = Vec::new();
            if materials[material].ground.is_some() {
                let mut three = Vec::new();
                for k in 1..=3 {
                    three.push(match attr(&format!("_TEXCOORD_{k}")) {
                        Some(a) => glb.floats::<4>(a)?,
                        None => vec![[0.0; 4]; positions.len()],
                    });
                }
                layered = (0..positions.len())
                    .map(|i| std::array::from_fn(|k| three[k].get(i).copied().unwrap_or([0.0; 4])))
                    .collect();
            }
            let layers_of = |i: usize| layered.get(i);
            // the colour painted on each vertex (map_scene.rs keeps it as COLOR_0), linear as the
            // game's vertex shader takes it (sRGB bytes); without it 1
            let painted = match attr("COLOR_0") {
                Some(a) if materials[material].ground.is_none() => glb.floats::<4>(a)?,
                _ => Vec::new(),
            };
            let paint_of = |i: usize| {
                painted.get(i).map_or([1.0; 4], |c| [linear(c[0]), linear(c[1]), linear(c[2]), c[3]])
            };
            if normals.len() < positions.len() || uvs.len() < positions.len() {
                return scene_error("map: a primitive's attributes of different lengths");
            }
            if many {
                let mut part = Part { material, sways: materials[material].grass, ..Part::default() };
                for i in 0..positions.len() {
                    part.corner(positions[i], normals[i], uvs[i], [1.0; 3], paint_of(i), layers_of(i));
                }
                part.indices = indices.into_iter().filter(|&i| (i as usize) < positions.len()).collect();
                part.copy(&matrix, tint);
                copied.insert((mesh, p), part);
            } else {
                let part = baked.entry(material).or_insert_with(|| Part { material, sways: materials[material].grass, ..Part::default() });
                // only the corners the triangles use: primitives share one vertex buffer
                let mut moved = vec![u32::MAX; positions.len()];
                let mut next = (part.corners.len() / part.stride(&materials)) as u32;
                for i in indices {
                    let Some(slot) = moved.get_mut(i as usize) else { continue };
                    if *slot == u32::MAX {
                        *slot = next;
                        next += 1;
                        let i = i as usize;
                        part.corner(placed(&matrix, positions[i]), turned(&matrix, normals[i]), uvs[i], tint, paint_of(i), layers_of(i));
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
    scene.shaders.push(Shader { spirv: spirv("map.vert.spv", include_bytes!("shaders/map.vert.spv")), entry: "main".into() });
    scene.shaders.push(Shader { spirv: spirv("map.frag.spv", include_bytes!("shaders/map.frag.spv")), entry: "main".into() });
    scene.shaders.push(Shader { spirv: spirv("ground.vert.spv", include_bytes!("shaders/ground.vert.spv")), entry: "main".into() });
    scene.shaders.push(Shader { spirv: spirv("ground.frag.spv", include_bytes!("shaders/ground.frag.spv")), entry: "main".into() });
    scene.shaders.push(Shader { spirv: spirv("water.frag.spv", include_bytes!("shaders/water.frag.spv")), entry: "main".into() });
    let white = |scene: &mut Scene, format: vk::Format| {
        scene.images.push(Image {
            format,
            shape: Shape::Flat,
            width: 1,
            height: 1,
            mips: vec![vec![255; 4]],
        });
        scene.images.len() - 1
    };
    let plain = white(&mut scene, vk::Format::R8G8B8A8_SRGB);
    let plain_mask = white(&mut scene, vk::Format::R8G8B8A8_UNORM);
    let mut pictures: HashMap<(usize, bool), usize> = HashMap::new();
    // the sun's shadow map, made by the scene seen from the sun (MapViewer::frame); until then all
    // zeros, which nothing is in front of
    scene.images.push(Image {
        format: vk::Format::R8G8B8A8_UNORM,
        shape: Shape::Flat,
        width: SHADOW,
        height: SHADOW,
        mips: vec![vec![0; (SHADOW * SHADOW * 4) as usize]],
    });
    let shadow_image = scene.images.len() - 1;
    let shadows = |binding| Binding { set: 0, binding, resource: Resource::Image { image: shadow_image, format: vk::Format::R8G8B8A8_UNORM, opaque: false } };
    // the scene seen from the sun: what does not let light through, a leaf cut by its picture's
    // alpha, which a small mip of it is enough for
    let mut sun = Scene { width: 1, height: 1, ..Scene::default() };
    sun.buffers.push(vec![0; SUN_SIZE]);
    sun.samplers.push(scene.samplers[0].clone());
    sun.shaders.push(Shader { spirv: spirv("shadow.vert.spv", include_bytes!("shaders/shadow.vert.spv")), entry: "main".into() });
    sun.shaders.push(Shader { spirv: spirv("shadow.frag.spv", include_bytes!("shaders/shadow.frag.spv")), entry: "main".into() });
    sun.images.push(Image { format: vk::Format::R8G8B8A8_SRGB, shape: Shape::Flat, width: 1, height: 1, mips: vec![vec![255; 4]] });
    let mut sun_pictures: HashMap<usize, usize> = HashMap::new();
    let mut casts = Vec::new();
    // the global light's clouds (map_scene.rs): plain numbers, two layers in red and green
    let cloud_texture = glb.json.pointer("/extras/clouds").and_then(index);
    let clouds = cloud_texture.and_then(|t| texture(&mut glb, &mut scene, &mut pictures, t, false));
    let cloud_image = clouds.unwrap_or(plain_mask);

    let mut parts: Vec<Part> = baked.into_values().chain(copied.into_values()).collect();
    // what is seen through goes on what is behind it
    parts.sort_by_key(|p| matches!(materials[p.material].mode, Mode::Blend | Mode::Add));
    // the water: its triangles' heights, the map's flow picture, a flat normal and a calm noise for a
    // water without its own
    let mut triangles = Vec::new();
    for part in parts.iter().filter(|p| materials[p.material].water.is_some()) {
        let stride = part.stride(&materials);
        let corner = |i: u32| -> [f32; 3] {
            let at = i as usize * stride;
            std::array::from_fn(|k| f32::from_le_bytes(part.corners[at + 4 * k..at + 4 * k + 4].try_into().unwrap_or_default()))
        };
        for copy in part.copies.as_chunks::<COPY>().0 {
            let row = |r: usize| -> [f32; 4] { std::array::from_fn(|k| f32::from_le_bytes(copy[16 * r + 4 * k..16 * r + 4 * k + 4].try_into().unwrap_or_default())) };
            let rows = [row(0), row(1), row(2)];
            let place = |p: [f32; 3]| rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
            for t in part.indices.as_chunks::<3>().0 {
                triangles.push(t.map(|i| place(corner(i))));
            }
        }
    }
    let heights = water_heights(&triangles);
    // the ground's heights, a texel about 1.6 m (64 inches) across the map, for the camera's target
    let mut ground_triangles = Vec::new();
    for part in parts.iter().filter(|p| materials[p.material].ground.is_some()) {
        let stride = part.stride(&materials);
        let corner = |i: u32| -> [f32; 3] {
            let at = i as usize * stride;
            std::array::from_fn(|k| f32::from_le_bytes(part.corners[at + 4 * k..at + 4 * k + 4].try_into().unwrap_or_default()))
        };
        for copy in part.copies.as_chunks::<COPY>().0 {
            let row = |r: usize| -> [f32; 4] { std::array::from_fn(|k| f32::from_le_bytes(copy[16 * r + 4 * k..16 * r + 4 * k + 4].try_into().unwrap_or_default())) };
            let rows = [row(0), row(1), row(2)];
            let place = |p: [f32; 3]| rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
            for t in part.indices.as_chunks::<3>().0 {
                ground_triangles.push(t.map(|i| place(corner(i))));
            }
        }
    }
    let ground = Heights::of(&ground_triangles, GROUND_SIDE, 0.0);
    drop(ground_triangles);
    let heights_image = match &heights {
        Some((_, rgba)) => {
            scene.images.push(Image { format: vk::Format::R8G8B8A8_UNORM, shape: Shape::Flat, width: WATER_SIDE, height: WATER_SIDE, mips: vec![rgba.clone()] });
            scene.images.len() - 1
        }
        None => {
            scene.images.push(Image { format: vk::Format::R8G8B8A8_UNORM, shape: Shape::Flat, width: 1, height: 1, mips: vec![vec![0; 4]] });
            scene.images.len() - 1
        }
    };
    let water = heights.map(|(area, _)| {
        let w = materials.iter().find_map(|m| m.water.as_ref());
        WaterLook { tint: w.map_or([1.0; 3], |w| w.tint), fog: w.map_or([0.0; 3], |w| w.fog), area }
    });
    let flow_texture = glb.json.pointer("/extras/waterFlow").and_then(index);
    let flow = flow_texture.and_then(|t| texture(&mut glb, &mut scene, &mut pictures, t, false));
    let pixel = |scene: &mut Scene, rgba: [u8; 4]| {
        scene.images.push(Image { format: vk::Format::R8G8B8A8_UNORM, shape: Shape::Flat, width: 1, height: 1, mips: vec![rgba.to_vec()] });
        scene.images.len() - 1
    };
    let flat = pixel(&mut scene, [128, 128, 255, 255]);
    let calm = pixel(&mut scene, [0, 0, 0, 255]);

    let mut kept = Vec::new();
    for part in parts {
        if part.indices.is_empty() {
            continue;
        }
        let material = &materials[part.material];
        let picture = material.image.map_or(plain, |t| texture(&mut glb, &mut scene, &mut pictures, t, true).unwrap_or(plain));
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
        let stride = part.stride(&materials) as u32;
        let copies = (part.copies.len() / COPY) as u32;
        let index_count = part.indices.len() as u32;
        let attribute = |location, binding, format, offset| Attribute { location, binding, format, offset };
        let streams = |first: usize| {
            vec![
                Stream { binding: 0, buffer: first, stride, per_instance: false },
                Stream { binding: 1, buffer: first + 2, stride: COPY as u32, per_instance: true },
            ]
        };
        let rows = |from: u32| (0..3).map(move |k| attribute(from + k, 1, vk::Format::R32G32B32A32_SFLOAT, 16 * k));
        // what lets light through is there only to be picked (shadow.frag, cut.w)
        let through = blend.is_some();
        casts.push(if material.water.is_none() {
            let first = sun.buffers.len();
            sun.buffers.push(part.corners.clone());
            sun.buffers.push(part.indices.iter().flat_map(|i| i.to_le_bytes()).collect());
            sun.buffers.push(part.copies.clone());
            let cutoff = if through { 0.1 } else { cutoff };
            sun.buffers.push(bytes_of(&[cutoff, material.color[3], (kept.len() + 1) as f32, if through { 1.0 } else { 0.0 }]));
            let leaf = match (material.mode, material.ground.is_none()) {
                (Mode::Mask(_), true) | (Mode::Blend | Mode::Add, true) => *sun_pictures.entry(picture).or_insert_with(|| {
                    let p = &scene.images[picture];
                    let skip = p.mips.len().saturating_sub(1).min(2);
                    sun.images.push(Image {
                        format: p.format,
                        shape: p.shape,
                        width: (p.width >> skip).max(1),
                        height: (p.height >> skip).max(1),
                        mips: p.mips[skip..].to_vec(),
                    });
                    sun.images.len() - 1
                }),
                _ => 0,
            };
            let mut attributes = vec![attribute(0, 0, vk::Format::R32G32B32_SFLOAT, 0), attribute(2, 0, vk::Format::R32G32_SFLOAT, 16)];
            attributes.extend(rows(4));
            sun.draws.push(Draw {
                vertex_shader: 0,
                pixel_shader: 1,
                streams: streams(first),
                attributes,
                index_buffer: first + 1,
                index_width: 4,
                index_count,
                instances: copies,
                bindings: vec![
                    Binding { set: 0, binding: 0, resource: Resource::Uniform(SUN) },
                    Binding { set: 0, binding: 1, resource: Resource::Uniform(first + 3) },
                    Binding { set: 0, binding: 2, resource: Resource::Image { image: leaf, format: vk::Format::R8G8B8A8_SRGB, opaque: false } },
                    Binding { set: 0, binding: 3, resource: Resource::Sampler(0) },
                ],
                state: State { viewport: [0.0, 0.0, 1.0, 1.0], cull_back: false, depth_test: true, depth_write: true, depth_bias: [0.0; 2], blend: None },
                glow: false,
            });
            Some(sun.draws.len() - 1)
        } else {
            None
        });
        let first = scene.buffers.len();
        scene.buffers.push(part.corners);
        scene.buffers.push(part.indices.iter().flat_map(|i| i.to_le_bytes()).collect());
        scene.buffers.push(part.copies);
        let c = material.color;
        let image = |binding, image, format| Binding { set: 0, binding, resource: Resource::Image { image, format, opaque: false } };
        let srgb = vk::Format::R8G8B8A8_SRGB;
        let unorm = vk::Format::R8G8B8A8_UNORM;
        let (shaders, extra, look) = if let Some(w) = &material.water {
            let normal = w.normal.and_then(|t| texture(&mut glb, &mut scene, &mut pictures, t, false)).unwrap_or(flat);
            let noise = w.noise.and_then(|t| texture(&mut glb, &mut scene, &mut pictures, t, false)).unwrap_or(calm);
            let mut block = w.block.clone();
            block[HAS_FLOW..HAS_FLOW + 4].copy_from_slice(&(if flow.is_some() { 1.0f32 } else { 0.0 }).to_le_bytes());
            (
                (0, 4),
                (
                    vec![],
                    vec![
                        image(2, normal, unorm),
                        Binding { set: 0, binding: 3, resource: Resource::Sampler(0) },
                        image(4, cloud_image, unorm),
                        shadows(5),
                        image(6, heights_image, unorm),
                        image(7, noise, unorm),
                        image(8, flow.unwrap_or(plain_mask), unorm),
                    ],
                ),
                block,
            )
        } else {
            match &material.ground {
            Some(g) => {
                let mut layers = Vec::new();
                for (k, &t) in g.layers.iter().enumerate() {
                    layers.push(image(2 + k as u32, texture(&mut glb, &mut scene, &mut pictures, t, true).unwrap_or(plain), srgb));
                }
                let mask = g.mask.and_then(|t| texture(&mut glb, &mut scene, &mut pictures, t, false)).unwrap_or(plain_mask);
                layers.push(image(6, mask, vk::Format::R8G8B8A8_UNORM));
                layers.push(Binding { set: 0, binding: 7, resource: Resource::Sampler(0) });
                layers.push(image(8, cloud_image, vk::Format::R8G8B8A8_UNORM));
                layers.push(shadows(9));
                layers.push(image(10, heights_image, unorm));
                let at = CORNER as u32;
                ((2, 3), (vec![attribute(8, 0, unorm, at), attribute(9, 0, unorm, at + 4), attribute(10, 0, unorm, at + 8)], layers), g.block())
            }
            None => {
                let glow = material.glow.as_ref();
                let masked = material.tint_mask.as_ref();
                // the second picture: a glow's colour, or a prop's tint mask
                let second = match (glow, masked) {
                    (Some(g), _) => texture(&mut glb, &mut scene, &mut pictures, g.colour, true),
                    (None, Some(t)) => texture(&mut glb, &mut scene, &mut pictures, t.mask, false),
                    _ => None,
                };
                let colour = second.unwrap_or(plain);
                let (kind, power, block, tint2) = match (glow, masked) {
                    (Some(g), _) => (1.0, g.angle_power, g.block, [if g.flows { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]),
                    _ if material.grass => (3.0, 0.0, [0.0; 4], [0.0; 4]),
                    (None, Some(t)) => (2.0, 0.0, [t.tint[0], t.tint[1], t.tint[2], 0.0], [t.tint2[0], t.tint2[1], t.tint2[2], 0.0]),
                    _ => (0.0, 0.0, [0.0; 4], [0.0; 4]),
                };
                let mut look = bytes_of(&[c[0], c[1], c[2], c[3], cutoff, add, kind, power]);
                look.extend(bytes_of(&block));
                look.extend(bytes_of(&tint2));
                (
                    (0, 1),
                    (
                        vec![],
                        vec![
                            image(2, picture, srgb),
                            Binding { set: 0, binding: 3, resource: Resource::Sampler(0) },
                            image(4, cloud_image, unorm),
                            shadows(5),
                            image(6, heights_image, unorm),
                            image(7, colour, if glow.is_some() { srgb } else { unorm }),
                        ],
                    ),
                    look,
                )
            }
            }
        };
        scene.buffers.push(look);
        let (more_attributes, more_bindings) = extra;
        let mut attributes = vec![
            attribute(0, 0, vk::Format::R32G32B32_SFLOAT, 0),
            attribute(1, 0, vk::Format::R8G8B8A8_SNORM, 12),
            attribute(2, 0, vk::Format::R32G32_SFLOAT, 16),
            attribute(3, 0, vk::Format::R8G8B8A8_UNORM, 24),
            attribute(7, 1, vk::Format::R32G32B32A32_SFLOAT, 48),
        ];
        attributes.extend(rows(4));
        attributes.extend(more_attributes);
        let mut bindings = vec![
            Binding { set: 0, binding: 0, resource: Resource::Uniform(VIEW) },
            Binding { set: 0, binding: 1, resource: Resource::Uniform(first + 3) },
        ];
        bindings.extend(more_bindings);
        scene.draws.push(Draw {
            vertex_shader: shaders.0,
            pixel_shader: shaders.1,
            streams: streams(first),
            attributes,
            index_buffer: first + 1,
            index_width: 4,
            index_count,
            instances: copies,
            bindings,
            state: State {
                viewport: [0.0, 0.0, 16.0, 16.0],
                cull_back: false,
                depth_test: true,
                depth_write: blend.is_none(),
                depth_bias: if material.overlay { OVERLAY_BIAS } else { [0.0; 2] },
                blend,
            },
            glow: false,
        });
        kept.push((material.path.clone(), copies));
    }
    Ok(Built { scene, parts: kept, clouds: clouds.is_some(), sun, casts, shadow_image, water, ground })
}

/// The map kept on the GPU and drawn again for each camera.
pub struct MapViewer {
    renderer: Renderer,
    /// Each draw's material path and how many copies it draws when shown.
    parts: Vec<(String, u32)>,
    size: (u32, u32),
    hidden: BTreeSet<String>,
    /// The look's light (weather_lights' "plain" or a weather's), null for the Radiant's.
    look: serde_json::Value,
    /// The map's small lights, from the plain look (light).
    locals: Vec<Local>,
    clouds: bool,
    shadows: Shadows,
    water: Option<WaterLook>,
    /// The materials asked to be hidden, before the live mode's own.
    asked: BTreeSet<String>,
    live: Option<Live>,
    /// The map's standing effects, when it was opened with the game's files.
    fx: Option<crate::map_fx::MapFx>,
    ground: Option<Heights>,
}

/// The live mode (MM_MAP_LIVE=<folder>): the shaders are read from MM_MAP_SHADERS and the map is
/// built again when they change; <folder>/tune.json lays its numbers over the light a frame takes
/// (any of Lit's fields) and hides the materials whose paths hold one of its "hide" words; what is
/// picked (MapViewer::pick) is written there.
struct Live {
    gpu: Arc<Gpu>,
    glb: Vec<u8>,
    folder: std::path::PathBuf,
    /// The newest shader's and tune.json's times, as last seen.
    shaders: Option<std::time::SystemTime>,
    tune_seen: Option<std::time::SystemTime>,
    tune: Value,
    checked: std::time::Instant,
}

fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn newest_shader() -> Option<std::time::SystemTime> {
    let dir = std::env::var_os("MM_MAP_SHADERS")?;
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "spv")).filter_map(|e| modified(&e.path())).max()
}

/// What lies under a pixel of the map: its draw's material, the copy, and where, in the scene's
/// metres.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Picked {
    pub material: String,
    pub draw: usize,
    pub copy: u32,
    pub world: [f32; 3],
    /// The same in the game's units (x east, y north, z up).
    pub game: [f32; 3],
}

/// The map seen from the sun, drawn again into the map's shadow map when the sun turns (another
/// look) or something is taken away; its picture is kept 1 by 1 in between.
struct Shadows {
    renderer: Renderer,
    /// Which of its draws each of the map's is; none for what lets light through.
    casts: Vec<Option<usize>>,
    /// The map's picture it draws into.
    image: usize,
    /// The way to the sun it was drawn for, its matrix and depth; none until it is drawn.
    made: Option<([f32; 3], SunBox)>,
    /// How long it took to draw last.
    took: std::time::Duration,
}

impl Shadows {
    /// Drawn again for the sun this way, into the map's renderer.
    fn make(&mut self, map: &mut Renderer, to_sun: [f32; 3]) -> Result<()> {
        let started = std::time::Instant::now();
        let (onto, depth) = sun_box(to_sun);
        self.renderer.set_buffer(SUN, &sun_block(&onto, 0.0))?;
        self.renderer.resize(SHADOW, SHADOW)?;
        let drawn = self.renderer.render();
        self.renderer.resize(1, 1)?;
        map.set_image(self.image, [SHADOW, SHADOW], &drawn?)?;
        self.made = Some((to_sun, (onto, depth)));
        self.took = started.elapsed();
        Ok(())
    }
}

impl MapViewer {
    /// The light copy of the map (decor:map's bytes) on the GPU.
    pub fn open(gpu: Arc<Gpu>, glb: &[u8]) -> Result<MapViewer> {
        MapViewer::open_with_effects(gpu, glb, None)
    }

    /// The same with the map's standing effects: the game's files to read them and the shaders
    /// they are drawn by, and the plain look's `world_effects`.
    pub fn open_with_effects(gpu: Arc<Gpu>, glb: &[u8], effects: Option<(&crate::assembly::Files, &Value)>) -> Result<MapViewer> {
        let mut built = build(glb)?;
        let mut fx = None;
        if let Some((files, list)) = effects {
            let (scene, made) = crate::map_fx::add(files, std::mem::take(&mut built.scene), list)?;
            built.scene = scene;
            fx = Some(made);
        }
        let renderer = Renderer::new(gpu.clone(), &built.scene, 4)?;
        drop(built.scene);
        let live = std::env::var_os("MM_MAP_LIVE").map(|folder| Live {
            gpu: gpu.clone(),
            glb: glb.to_vec(),
            folder: folder.into(),
            shaders: newest_shader(),
            tune_seen: None,
            tune: Value::Null,
            checked: std::time::Instant::now(),
        });
        let shadows = Shadows { renderer: Renderer::new(gpu, &built.sun, 1)?, casts: built.casts, image: built.shadow_image, made: None, took: Default::default() };
        Ok(MapViewer {
            renderer,
            parts: built.parts,
            size: (16, 16),
            hidden: BTreeSet::new(),
            look: Value::Null,
            locals: Vec::new(),
            clouds: built.clouds,
            shadows,
            water: built.water,
            asked: BTreeSet::new(),
            live,
            fx,
            ground: built.ground,
        })
    }

    /// The live mode's look at its files, a few times a second: the map built again with the
    /// shaders changed, tune.json read again.
    fn follow(&mut self) -> Result<()> {
        let Some(live) = self.live.as_mut() else { return Ok(()) };
        if live.checked.elapsed().as_millis() < 250 {
            return Ok(());
        }
        live.checked = std::time::Instant::now();
        let tune = live.folder.join("tune.json");
        let seen = modified(&tune);
        if seen != live.tune_seen {
            live.tune_seen = seen;
            live.tune = std::fs::read(&tune).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
            let asked = std::mem::take(&mut self.asked);
            self.hidden.insert("\u{0}".into());
            self.hide(&asked);
        }
        let Some(live) = self.live.as_mut() else { return Ok(()) };
        let newest = newest_shader();
        if newest != live.shaders {
            live.shaders = newest;
            let built = build(&live.glb)?;
            self.renderer = Renderer::new(live.gpu.clone(), &built.scene, 4)?;
            // its effects were in the scene it took the place of
            self.fx = None;
            self.shadows.renderer = Renderer::new(live.gpu.clone(), &built.sun, 1)?;
            self.shadows.made = None;
            self.size = (16, 16);
            let asked = std::mem::take(&mut self.asked);
            self.hidden.clear();
            self.hidden.insert("\u{0}".into());
            self.hide(&asked);
        }
        Ok(())
    }

    /// The live mode's folder, if it is on.
    pub fn live_folder(&self) -> Option<&std::path::Path> {
        self.live.as_ref().map(|l| l.folder.as_path())
    }

    /// What lies under the pixel `x`, `y` (from the top left) of a frame `shot` takes, if anything
    /// that stops light does: drawn through that one pixel, once with each draw's number and copy,
    /// once with its distance.
    pub fn pick(&mut self, shot: &MapShot, x: f32, y: f32) -> Result<Option<Picked>> {
        let (w, h) = (shot.width.max(1) as f32, shot.height.max(1) as f32);
        let onto = shot.onto();
        // the pixel's place before the shaders turn y over
        let (nx, ny) = ((x + 0.5) / w * 2.0 - 1.0, 1.0 - (y + 0.5) / h * 2.0);
        let row = |k: usize| [onto[k], onto[4 + k], onto[8 + k], onto[12 + k]];
        let rows = [
            row(0).map(|v| v * w),
            row(1).map(|v| v * h),
            row(2),
            row(3),
        ];
        let mut through = [0.0; 16];
        for c in 0..4 {
            through[c * 4] = rows[0][c] - nx * w * row(3)[c];
            through[c * 4 + 1] = rows[1][c] - ny * h * row(3)[c];
            through[c * 4 + 2] = rows[2][c];
            through[c * 4 + 3] = rows[3][c];
        }
        let mut read = |mode: f32| -> Result<u32> {
            self.shadows.renderer.set_buffer(SUN, &sun_block(&through, mode))?;
            self.shadows.renderer.resize(1, 1)?;
            let b = self.shadows.renderer.render()?;
            let byte = |i: usize| u32::from(b.get(i).copied().unwrap_or(0));
            Ok(byte(0) << 24 | byte(1) << 16 | byte(2) << 8 | byte(3))
        };
        let id = read(1.0)?;
        if id == 0 {
            return Ok(None);
        }
        let far = read(2.0)? as f32 / 1000.0;
        let (draw, copy) = ((id >> 16) as usize, id & 0xffff);
        let Some(draw) = draw.checked_sub(1) else { return Ok(None) };
        // the point whose clip x, y and w are the pixel's at that distance
        let (r0, r1, r3) = (row(0), row(1), row(3));
        let a = [[r0[0], r0[1], r0[2]], [r1[0], r1[1], r1[2]], [r3[0], r3[1], r3[2]]];
        let b = [nx * far - r0[3], ny * far - r1[3], far - r3[3]];
        let det = |m: [[f32; 3]; 3]| {
            m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
        };
        let whole = det(a);
        let world: [f32; 3] = std::array::from_fn(|k| {
            let mut m = a;
            for r in 0..3 {
                m[r][k] = b[r];
            }
            det(m) / whole
        });
        let material = self.parts.get(draw).map(|p| p.0.clone()).unwrap_or_default();
        let game = [world[2] / INCH, world[0] / INCH, world[1] / INCH];
        Ok(Some(Picked { material, draw, copy: copy.saturating_sub(1), world, game }))
    }

    /// The map lit by a look of its zones: mm_core's weather_lights "plain", or a weather's.
    pub fn light(&mut self, look: &Value) {
        // only the plain look carries the small lights, which no weather changes: kept across them
        if look.get("local_lights").is_some() {
            self.locals = locals_of(look);
        }
        self.look = crate::map_light::cut(look);
    }

    /// The paths of the materials the map wears, lowercased.
    pub fn materials(&self) -> BTreeSet<String> {
        self.parts.iter().map(|(p, _)| p.clone()).collect()
    }

    /// How long the sun's shadow map took to draw last.
    pub fn shadows_took(&self) -> std::time::Duration {
        self.shadows.took
    }

    /// How many draw calls a frame takes when nothing is hidden.
    pub fn draws(&self) -> usize {
        self.parts.len()
    }

    /// What wears one of these materials (lowercased paths) is not drawn; the rest is.
    pub fn hide(&mut self, asked: &BTreeSet<String>) {
        if *asked == self.asked && !self.hidden.contains("\u{0}") {
            return;
        }
        self.asked = asked.clone();
        let mut hidden = asked.clone();
        if let Some(words) = self.live.as_ref().and_then(|l| l.tune.get("hide")).and_then(Value::as_array) {
            let words: Vec<String> = words.iter().filter_map(Value::as_str).map(str::to_lowercase).collect();
            hidden.extend(self.parts.iter().map(|p| &p.0).filter(|p| words.iter().any(|w| p.contains(w.as_str()))).cloned());
        }
        let hidden = &hidden;
        for (i, (path, copies)) in self.parts.iter().enumerate() {
            let n = if hidden.contains(path) { 0 } else { *copies };
            self.renderer.set_instances(i, n);
            if let Some(&Some(j)) = self.shadows.casts.get(i) {
                self.shadows.renderer.set_instances(j, n);
            }
        }
        if let Some(fx) = self.fx.as_mut() {
            fx.hide(hidden);
        }
        self.hidden = hidden.clone();
        // what is taken away casts no shadow
        self.shadows.made = None;
    }

    /// RGBA rows from the top, sRGB, the colour already multiplied by alpha.
    pub fn frame(&mut self, shot: &MapShot) -> Result<Vec<u8>> {
        self.follow()?;
        // the game looks at the ground under the target, as high as it is there
        let mut shot = *shot;
        if let Some(h) = self.ground_at(shot.target[0], shot.target[2]) {
            shot.target[1] = h;
        }
        let shot = &shot;
        let size = (shot.width.max(1), shot.height.max(1));
        if size != self.size {
            self.renderer.resize(size.0, size.1)?;
            self.size = size;
        }
        let mut lit = crate::map_light::lit(&self.look, shot.target, shot.zoom, shot.light);
        if let Some(over) = self.live.as_ref().and_then(|l| l.tune.get("lit")).and_then(Value::as_object) {
            if let Ok(Value::Object(mut v)) = serde_json::to_value(lit) {
                v.extend(over.clone());
                lit = serde_json::from_value(Value::Object(v)).unwrap_or(lit);
            }
        }
        if self.shadows.made.is_none_or(|(sun, _)| dot(sun, lit.sun_dir) < 0.99999) {
            self.shadows.make(&mut self.renderer, lit.sun_dir)?;
        }
        let shadow = self.shadows.made.as_ref().map(|(_, m)| m);
        self.renderer.set_buffer(VIEW, &shot.view(&lit, self.clouds, shadow, self.water.as_ref(), &self.locals))?;
        if let Some(fx) = self.fx.as_mut() {
            fx.step(&mut self.renderer, shot, &lit)?;
        }
        self.renderer.render()
    }

    /// The ground's height (metres) under a point `north` and `east` metres from the middle, as the
    /// camera's target takes it: the mean round it (GROUND_REACH). None off the ground.
    pub fn ground_at(&self, north: f32, east: f32) -> Option<f32> {
        self.ground.as_ref()?.near(north, east, GROUND_REACH)
    }

    /// Why some of the map's effects draw nothing, and how many of each.
    pub fn effects_undrawn(&self) -> Option<&BTreeMap<String, usize>> {
        self.fx.as_ref().map(crate::map_fx::MapFx::undrawn)
    }

    /// How many standing effects the map has, and how many ran in the last frame.
    pub fn effect_counts(&self) -> (usize, usize) {
        self.fx.as_ref().map_or((0, 0), crate::map_fx::MapFx::counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_light_stands_in_the_scenes_axes_in_its_packed_colour() {
        // a lamp at x 100, y 200, z 300 inches, orange at intensity 2, reaching 128 inches
        let look = serde_json::json!({ "local_lights": [[100, 200, 300, 255, 128, 0, 2, 128], [0, 0, 0, 1, 1, 1, 1, 0]] });
        let l = locals_of(&look);
        assert_eq!(l.len(), 1, "a light that reaches nowhere is left out");
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(near(l[0].at[0], 200.0 * INCH) && near(l[0].at[1], 300.0 * INCH) && near(l[0].at[2], 100.0 * INCH));
        assert!(near(l[0].at[3], 128.0 * INCH));
        assert!(near(l[0].colour[0], 2.0) && near(l[0].colour[1], 128.0 / 255.0 * 2.0) && near(l[0].colour[2], 0.0));
        let shot = MapShot::start(4, 4);
        let view = shot.view(&crate::map_light::lit(&Value::Null, shot.target, shot.zoom, 1.0), false, None, None, &l);
        assert_eq!(view.len(), VIEW_SIZE, "the view's buffer is light.glsl's View");
    }

    #[test]
    fn an_overlay_is_drawn_over_the_ground_it_lies_on() {
        let of = |overlay: i64| {
            let vmat = serde_json::json!({ "Name": "materials/overlays/a.vmat", "IntParams": { "F_OVERLAY": overlay } });
            Material::of(&serde_json::json!({ "alphaMode": "BLEND", "extras": { "vmat": vmat } })).overlay
        };
        assert!(of(1));
        assert!(!of(0));
    }

    #[test]
    fn a_mark_put_out_by_its_opacity_is_not_seen() {
        let of = |floats: Value| {
            let vmat = serde_json::json!({ "Name": "materials/overlays/a.vmat", "FloatParams": floats });
            Material::of(&serde_json::json!({ "alphaMode": "BLEND", "extras": { "vmat": vmat } })).color[3]
        };
        assert_eq!(of(serde_json::json!({ "g_flOpacityScale": 0.0 })), 0.0);
        assert_eq!(of(serde_json::json!({})), 1.0);
        let fow = serde_json::json!({ "extras": { "vmat": { "Name": "a.vmat", "ShaderName": "dota_fow.vfx" } } });
        assert_eq!(Material::of(&fow).color[3], 0.0);
    }

    #[test]
    fn the_waters_heights_lie_under_its_triangles() {
        // a flat square of water 2 m up, and a higher one beside it
        let square = |x: f32, h: f32| {
            [[[x, h, 0.0], [x + 10.0, h, 0.0], [x + 10.0, h, 10.0]], [[x, h, 0.0], [x + 10.0, h, 10.0], [x, h, 10.0]]]
        };
        let triangles: Vec<_> = square(0.0, 2.0).into_iter().chain(square(10.0, 5.0)).collect();
        let (area, rgba) = water_heights(&triangles).expect("heights");
        let side = WATER_SIDE as usize;
        let at = |x: f32, z: f32| {
            let (u, v) = (((x - area[0]) * area[2] * side as f32) as usize, ((z - area[1]) * area[3] * side as f32) as usize);
            let t = &rgba[(v * side + u) * 4..];
            let e = u16::from(t[0]) << 8 | u16::from(t[1]);
            (e > 0).then(|| LOWEST + f32::from(e) / 65535.0 * (HIGHEST - LOWEST))
        };
        assert!((at(5.0, 5.0).expect("water") - 2.0).abs() < 0.01);
        assert!((at(15.0, 5.0).expect("water") - 5.0).abs() < 0.01);
        assert_eq!(at(5.0, -1.5), None);
    }

    #[test]
    fn the_camera_stands_on_the_ground_under_its_target() {
        // a floor 2 m up and a step 6 m up beside it
        let square = |x: f32, h: f32| {
            [[[x, h, 0.0], [x + 20.0, h, 0.0], [x + 20.0, h, 20.0]], [[x, h, 0.0], [x + 20.0, h, 20.0], [x, h, 20.0]]]
        };
        let triangles: Vec<_> = square(0.0, 2.0).into_iter().chain(square(20.0, 6.0)).collect();
        let ground = Heights::of(&triangles, 64, 0.0).expect("heights");
        assert!((ground.near(5.0, 10.0, 1.0).expect("floor") - 2.0).abs() < 0.01);
        assert!((ground.near(35.0, 10.0, 1.0).expect("step") - 6.0).abs() < 0.01);
        // on the edge, the mean of both
        let edge = ground.near(20.0, 10.0, 2.0).expect("edge");
        assert!(edge > 2.5 && edge < 5.5, "{edge}");
        assert_eq!(ground.near(-5.0, 10.0, 1.0), None);
    }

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
    fn the_suns_box_takes_in_the_whole_map() {
        let (m, depth) = sun_box(unit([-0.4, 0.9, 0.1]));
        assert!(depth > HIGHEST - LOWEST);
        for &x in &[WORLD_MIN[1] * INCH, WORLD_MAX[1] * INCH] {
            for &z in &[WORLD_MIN[0] * INCH, WORLD_MAX[0] * INCH] {
                for y in [LOWEST, HIGHEST] {
                    let c: [f32; 3] = std::array::from_fn(|r| m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r]);
                    assert!(c[0].abs() <= 1.0001 && c[1].abs() <= 1.0001 && (-1e-4..=1.0001).contains(&c[2]), "{c:?}");
                }
            }
        }
        // the higher of two points on one sunbeam is nearer the sun
        let at = |p: [f32; 3]| m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
        let to_sun = unit([-0.4, 0.9, 0.1]);
        assert!(at(to_sun.map(|v| v * 10.0)) < at([0.0; 3]));
    }

    #[test]
    fn a_mip_chain_ends_in_one_pixel() {
        let chain = mips(4, 2, vec![255; 4 * 2 * 4]);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[2], vec![255; 4]);
    }
}
