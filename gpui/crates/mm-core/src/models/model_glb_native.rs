//! A compiled model (`.vmdl_c`) written as a GLB by this program, with no toolchain: the same
//! file the Source 2 toolchain wrote, so what reads it (the 3D preview's resources, the map, the
//! pedestals) did not change.
//!
//! The units are the toolchain's: metres (0.0254 of a Source unit) and its axes (x, y, z of the
//! game become y, z, x), baked into the vertices; a root bone carries that turn and its children
//! keep the model's own values.
//! Meshes are the closest level of detail, a primitive to a draw call, named
//! `<file>.<mesh name>` with backslashes as the toolchain did. Materials are named by their file,
//! carry the material's inputs in `extras.vmat`, and their pictures go beside the GLB as PNG files
//! the image links to. Clips and sequences are animations by their names. Attachments are not
//! nodes (the toolchain wrote none; the preview reads them from the model), and neither are the
//! face's shapes.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::model_glb::Clips;
use crate::source2::animation::Animations;
use crate::source2::model::{Bone, Mesh, MeshDraw, Model, VertexBuffer};

/// The version of what this writes: a cache of GLBs made by another is not read.
pub const VERSION: u32 = 1;

/// A model's GLB and the pictures its images link to, by file name.
pub struct Made {
    pub glb: Vec<u8>,
    pub pictures: Vec<(String, Vec<u8>)>,
}

type Q = [f32; 4];
type V3 = [f32; 3];

const SCALE: f32 = 0.0254;

/// The turn that takes the game's axes to the toolchain's: x, y, z become y, z, x, which is 120
/// degrees about the diagonal.
const TURN: Q = [-0.5, -0.5, -0.5, 0.5];

pub(crate) fn place(v: V3) -> V3 {
    [v[1] * SCALE, v[2] * SCALE, v[0] * SCALE]
}

pub(crate) fn direction(v: V3) -> V3 {
    [v[1], v[2], v[0]]
}

fn times(a: Q, b: Q) -> Q {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// A turn as the rows of its matrix.
fn matrix(q: Q) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// A bone's place and turn within its parent as the GLB has it.
pub(crate) fn local(bone: &Bone) -> (V3, Q) {
    if bone.parent.is_some() {
        (bone.position.map(|v| v * SCALE), bone.rotation)
    } else {
        (place(bone.position), times(TURN, bone.rotation))
    }
}

/// The bones' places in the model's space: rotation rows and a position each.
pub(crate) fn worlds(bones: &[Bone]) -> Vec<([[f32; 3]; 3], V3)> {
    let mut out: Vec<([[f32; 3]; 3], V3)> = Vec::with_capacity(bones.len());
    for b in bones {
        let (t, q) = local(b);
        let r = matrix(q);
        let (rows, at) = match b.parent.and_then(|p| out.get(p)) {
            Some((pr, pt)) => {
                let rows: [[f32; 3]; 3] =
                    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| pr[i][k] * r[k][j]).sum()));
                (rows, std::array::from_fn(|i| pt[i] + (0..3).map(|k| pr[i][k] * t[k]).sum::<f32>()))
            }
            None => (r, t),
        };
        out.push((rows, at));
    }
    out
}

/// The inverse of a place, as a column-major 4x4.
pub(crate) fn inverse((r, t): &([[f32; 3]; 3], V3)) -> [f32; 16] {
    let at: V3 = std::array::from_fn(|i| -(0..3).map(|k| r[k][i] * t[k]).sum::<f32>());
    let mut m = [0.0; 16];
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] = r[c][row];
        }
    }
    m[12..15].copy_from_slice(&at);
    m[15] = 1.0;
    m
}

/// The binary chunk, with the views and accessors that point into it.
#[derive(Default)]
pub(crate) struct Bin {
    pub(crate) data: Vec<u8>,
    pub(crate) views: Vec<Value>,
    pub(crate) accessors: Vec<Value>,
}

impl Bin {
    pub(crate) fn floats(&mut self, ty: &str, values: &[f32], width: usize, name: Option<&str>, bounds: bool) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let count = values.len() / width.max(1);
        let mut a = json!({ "componentType": 5126, "count": count, "type": ty });
        if bounds && count > 0 {
            let (mut lo, mut hi) = (vec![f32::MAX; width], vec![f32::MIN; width]);
            for v in values.chunks(width) {
                for k in 0..width {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
            a["max"] = json!(hi);
            a["min"] = json!(lo);
        }
        self.add(&bytes, a, name, Some(34962))
    }

    pub(crate) fn add(&mut self, bytes: &[u8], mut accessor: Value, name: Option<&str>, target: Option<u32>) -> usize {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let mut view = json!({ "buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len() });
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        self.data.extend_from_slice(bytes);
        self.views.push(view);
        accessor["bufferView"] = json!(self.views.len() - 1);
        if let Some(n) = name {
            accessor["name"] = json!(n);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }
}

fn half(bits: u16) -> f32 {
    let (sign, exp, frac) = (u32::from(bits >> 15), u32::from((bits >> 10) & 31), u32::from(bits & 1023));
    let v = match exp {
        0 => frac as f32 / 1024.0 * 2f32.powi(-14),
        31 => {
            if frac == 0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + frac as f32 / 1024.0) * 2f32.powi(exp as i32 - 15),
    };
    if sign == 1 {
        -v
    } else {
        v
    }
}

/// The shaders' packing of a normal, a tangent and the tangent's sign into 32 bits, undone.
pub(crate) fn unpack_frame(v: u32) -> (V3, V3, f32) {
    let part = |at: u32| ((v >> at) & 1023) as f32 / 1023.0 * 2.0 - 1.0;
    let (x, y) = (part(12), part(22));
    let z = 1.0 - x.abs() - y.abs();
    let fold = (-z).max(0.0);
    let (x, y) = (x - fold.copysign(x), y - fold.copysign(y));
    let l = (x * x + y * y + z * z).sqrt();
    let n = [x / l, y / l, z / l];
    let side = if n[2] >= 0.0 { 1.0 } else { -1.0 };
    let r = 1.0 / (side + n[2]);
    let a = [1.0 - side * n[0] * n[0] * r, -side * n[0] * n[1] * r, -side * n[0]];
    let b = [n[1] * a[2] - n[2] * a[1], n[2] * a[0] - n[0] * a[2], n[0] * a[1] - n[1] * a[0]];
    let (sin, cos) = (((v >> 1) & 2047) as f32 / 2047.0 * std::f32::consts::TAU).sin_cos();
    (n, std::array::from_fn(|k| cos * a[k] + sin * b[k]), if v & 1 == 1 { 1.0 } else { -1.0 })
}

/// One field of vertex `i` of a buffer as floats, by the field's DXGI format.
pub(crate) fn read_field(b: &VertexBuffer, offset: u32, dxgi: u32, i: usize) -> Vec<f32> {
    let at = i * b.stride as usize + offset as usize;
    let raw = |n: usize| b.data.get(at..at + n).unwrap_or(&[]);
    let f32s = |n: usize| -> Vec<f32> {
        raw(n * 4).as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    };
    let u16s = |n: usize| -> Vec<u16> { raw(n * 2).as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect() };
    match dxgi {
        2 => f32s(4),
        6 => f32s(3),
        16 => f32s(2),
        41 => f32s(1),
        10 => u16s(4).into_iter().map(half).collect(),
        34 => u16s(2).into_iter().map(half).collect(),
        11 => u16s(4).into_iter().map(|v| f32::from(v) / 65535.0).collect(),
        35 => u16s(2).into_iter().map(|v| f32::from(v) / 65535.0).collect(),
        13 => u16s(4).into_iter().map(|v| (f32::from(v as i16) / 32767.0).max(-1.0)).collect(),
        37 => u16s(2).into_iter().map(|v| (f32::from(v as i16) / 32767.0).max(-1.0)).collect(),
        28 => raw(4).iter().map(|v| f32::from(*v) / 255.0).collect(),
        31 => raw(4).iter().map(|v| (f32::from(*v as i8) / 127.0).max(-1.0)).collect(),
        30 => raw(4).iter().map(|v| f32::from(*v)).collect(),
        42 => raw(4).as_chunks::<4>().0.iter().map(|c| f32::from_bits(u32::from_le_bytes([c[0], c[1], c[2], c[3]]))).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn field<'a>(mesh: &'a Mesh, draw: &MeshDraw, semantic: &str, index: u32) -> Option<(&'a VertexBuffer, u32, u32, u64)> {
    for &(buffer, bind) in &draw.vertex_buffers {
        let b = mesh.vertex_buffers.get(buffer)?;
        let hit = b.fields.iter().find(|f| {
            let name = f.semantic.to_ascii_uppercase();
            f.index == index && (name == semantic || name.strip_suffix('S') == Some(semantic))
        });
        if let Some(f) = hit {
            return Some((b, f.offset, f.dxgi, bind));
        }
    }
    None
}

/// A mesh's draw as a primitive: the vertices the draw's indices reach, in the toolchain's units.
fn primitive(mesh: &Mesh, draw: &MeshDraw, bin: &mut Bin, joints: &dyn Fn(u8) -> u16, skinned: bool) -> Option<Value> {
    let ib = mesh.index_buffers.get(draw.index_buffer)?;
    let (first, count) = (draw.first_index as usize, draw.index_count as usize);
    let raw = ib.data.get(first * ib.width..(first + count) * ib.width)?;
    let indices: Vec<u32> = match ib.width {
        2 => raw.as_chunks::<2>().0.iter().map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect(),
        _ => raw.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
    };
    if indices.is_empty() {
        return None;
    }
    let (pos, pos_offset, pos_dxgi, bind) = field(mesh, draw, "POSITION", 0)?;
    let stride = u64::from(pos.stride.max(1));
    let start = (bind / stride) as i64 + i64::from(draw.base_vertex);
    let (lo, hi) = (*indices.iter().min()?, *indices.iter().max()?);
    let first_vertex = start + i64::from(lo);
    if first_vertex < 0 {
        return None;
    }
    let (first_vertex, n) = (first_vertex as usize, (hi - lo + 1) as usize);
    if first_vertex + n > pos.count {
        return None;
    }
    let each = |semantic: &str, index: u32, take: usize| -> Option<(Vec<Vec<f32>>, u32)> {
        let (b, offset, dxgi, bind) = field(mesh, draw, semantic, index)?;
        let from = ((bind / u64::from(b.stride.max(1))) as i64 + i64::from(draw.base_vertex) + i64::from(lo)).max(0) as usize;
        let rows: Vec<Vec<f32>> = (0..n)
            .map(|i| {
                let mut v = read_field(b, offset, dxgi, from + i);
                v.resize(take.max(v.len()), 0.0);
                v
            })
            .collect();
        Some((rows, dxgi))
    };
    let mut attributes = Map::new();
    let mut positions = Vec::with_capacity(n * 3);
    for i in 0..n {
        let v = read_field(pos, pos_offset, pos_dxgi, first_vertex + i);
        positions.extend(place([v.first().copied()?, *v.get(1)?, *v.get(2)?]));
    }
    attributes.insert("POSITION".into(), json!(bin.floats("VEC3", &positions, 3, None, true)));
    if let Some((uv, _)) = each("TEXCOORD", 0, 2) {
        attributes.insert("TEXCOORD_0".into(), json!(bin.floats("VEC2", &uv.iter().flat_map(|v| [v[0], v[1]]).collect::<Vec<_>>(), 2, None, true)));
    }
    if let Some((uv, _)) = each("TEXCOORD", 1, 2) {
        attributes.insert("TEXCOORD_1".into(), json!(bin.floats("VEC2", &uv.iter().flat_map(|v| [v[0], v[1]]).collect::<Vec<_>>(), 2, None, false)));
    }
    if let Some((c, _)) = each("COLOR", 0, 4) {
        attributes.insert("COLOR_0".into(), json!(bin.floats("VEC4", &c.iter().flat_map(|v| [v[0], v[1], v[2], v[3]]).collect::<Vec<_>>(), 4, None, false)));
    }
    let mut normals = Vec::with_capacity(n * 3);
    let mut tangents = Vec::with_capacity(n * 4);
    if let Some((rows, dxgi)) = each("NORMAL", 0, 4) {
        let separate = each("TANGENT", 0, 4);
        for (i, v) in rows.iter().enumerate() {
            let (nrm, tan, sign) = if dxgi == 42 {
                unpack_frame(v[0].to_bits())
            } else {
                let t = separate.as_ref().map_or([1.0, 0.0, 0.0, 1.0], |(t, _)| [t[i][0], t[i][1], t[i][2], t[i][3]]);
                ([v[0], v[1], v[2]], [t[0], t[1], t[2]], if t[3] < 0.0 { -1.0 } else { 1.0 })
            };
            normals.extend(direction(nrm));
            tangents.extend(direction(tan));
            tangents.push(sign);
        }
        attributes.insert("NORMAL".into(), json!(bin.floats("VEC3", &normals, 3, None, true)));
        attributes.insert("TANGENT".into(), json!(bin.floats("VEC4", &tangents, 4, None, false)));
    }
    if skinned {
        if let Some((idx, _)) = each("BLENDINDICES", 0, 4) {
            let weights = each("BLENDWEIGHT", 0, 4);
            let mut j = Vec::with_capacity(n * 8);
            let mut w = Vec::with_capacity(n * 4);
            for (i, v) in idx.iter().enumerate() {
                let mut ws: [f32; 4] = weights.as_ref().map_or([1.0, 0.0, 0.0, 0.0], |(w, _)| [w[i][0], w[i][1], w[i][2], w[i][3]]);
                let sum: f32 = ws.iter().sum();
                if sum > 0.0 {
                    ws = ws.map(|x| x / sum);
                }
                for k in 0..4 {
                    // a bone the mesh has no model bone for carries no weight
                    let bone = joints(v[k] as u8);
                    let lost = bone == u16::MAX;
                    if lost {
                        ws[k] = 0.0;
                    }
                    j.extend((if ws[k] == 0.0 { 0 } else { bone }).to_le_bytes());
                }
                w.extend(ws);
            }
            attributes.insert(
                "JOINTS_0".into(),
                json!(bin.add(&j, json!({ "componentType": 5123, "count": n, "type": "VEC4" }), None, Some(34962))),
            );
            attributes.insert("WEIGHTS_0".into(), json!(bin.floats("VEC4", &w, 4, None, false)));
        }
    }
    let rebased: Vec<u8> = indices.iter().flat_map(|i| (i - lo).to_le_bytes()).collect();
    let at = bin.add(&rebased, json!({ "componentType": 5125, "count": indices.len(), "type": "SCALAR" }), None, Some(34963));
    Some(json!({ "attributes": attributes, "indices": at, "mode": 4 }))
}

fn stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_string()
}

/// The materials the draws name, as GLB materials with the pictures they link to.
pub(crate) struct Materials<'a> {
    pub(crate) read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    pub(crate) pictures: bool,
    pub(crate) list: Vec<Value>,
    pub(crate) by_path: BTreeMap<String, usize>,
    pub(crate) images: Vec<Value>,
    pub(crate) textures: Vec<Value>,
    pub(crate) by_texture: BTreeMap<String, Option<usize>>,
    pub(crate) files: Vec<(String, Vec<u8>)>,
}

impl Materials<'_> {
    fn texture(&mut self, path: &str) -> Option<usize> {
        let file = path.rsplit('/').next().unwrap_or(path).to_string();
        if let Some(t) = self.by_texture.get(&file) {
            return *t;
        }
        let png = (self.read)(&format!("{path}_c")).and_then(|b| crate::vtex_decode::png_of(&b).ok());
        let at = png.map(|png| {
            let name = file.strip_suffix(".vtex").unwrap_or(&file).to_string();
            let uri = format!("{name}.png");
            self.images.push(json!({ "name": file, "uri": uri }));
            self.textures.push(json!({ "name": file, "sampler": 0, "source": self.images.len() - 1 }));
            self.files.push((uri, png));
            self.textures.len() - 1
        });
        self.by_texture.insert(file, at);
        at
    }

    pub(crate) fn of(&mut self, path: &str) -> usize {
        if let Some(i) = self.by_path.get(path) {
            return *i;
        }
        let native = (self.read)(&format!("{path}_c")).and_then(|b| crate::loadout_material::read_loadout_material(Some(&b)));
        let mut m = json!({ "name": stem(path) });
        if let Some(n) = &native {
            m["extras"] = json!({ "vmat": crate::map_swaps::vmat_json(path, n) });
            let on = |k: &str| n.ints.get(k).is_some_and(|v| *v != 0.0);
            if on("F_ALPHA_TEST") {
                m["alphaMode"] = json!("MASK");
                if let Some(c) = n.floats.get("g_flAlphaTestReference") {
                    m["alphaCutoff"] = json!(*c as f32);
                }
            } else if on("F_TRANSLUCENT") {
                m["alphaMode"] = json!("BLEND");
            }
            if on("F_RENDER_BACKFACES") {
                m["doubleSided"] = json!(true);
            }
            if self.pictures {
                let mut sorted: Vec<(&String, &String)> = n.textures.iter().collect();
                sorted.sort();
                let mut found: BTreeMap<&str, usize> = BTreeMap::new();
                for (k, t) in sorted {
                    if let Some(i) = self.texture(t) {
                        found.insert(k.as_str(), i);
                    }
                }
                // a glow draws its scroll picture: it is the toolchain's colour picture
                let scroll = if on("F_ADDITIVE_BLEND") { found.get("g_tScrollSpeed") } else { None };
                if let Some(i) = scroll.or_else(|| found.get("g_tColor")).or_else(|| found.get("g_tColor1")) {
                    m["pbrMetallicRoughness"] = json!({ "baseColorTexture": { "index": i }, "metallicFactor": 0 });
                }
                if let Some(i) = found.get("g_tNormal").or_else(|| found.get("g_tNormal1")) {
                    m["normalTexture"] = json!({ "index": i });
                }
            }
        }
        self.list.push(m);
        self.by_path.insert(path.to_string(), self.list.len() - 1);
        self.list.len() - 1
    }
}

/// An animation of a clip: each bone's turn, place and scale at each frame.
fn animation(name: &str, anims: &Animations, clip: usize, bones: &[Bone], bin: &mut Bin) -> Option<Value> {
    let c = anims.clips.get(clip)?;
    let count = c.stored();
    if c.delta || count == 0 || c.fps <= 0.0 {
        return None;
    }
    let mut frames: Vec<Vec<crate::source2::animation::Stand>> = (0..count).map(|f| anims.frame(c, f)).collect();
    // the toolchain leaves out the frames at the end that change nothing
    while frames.len() > 1 && frames[frames.len() - 1] == frames[frames.len() - 2] {
        frames.pop();
    }
    let stamps: Vec<f32> = (0..frames.len()).map(|f| f as f32 / c.fps).collect();
    let input = bin.floats("SCALAR", &stamps, 1, Some("Animation.Input"), true);
    let (mut channels, mut samplers) = (Vec::new(), Vec::new());
    for (i, bone) in bones.iter().enumerate() {
        let Some(k) = anims.bones.iter().position(|b| b.name.eq_ignore_ascii_case(&bone.name)) else { continue };
        let root = bone.parent.is_none();
        let (mut turns, mut places, mut scales) = (Vec::new(), Vec::new(), Vec::new());
        for f in &frames {
            let s = f.get(k)?;
            turns.extend(if root { times(TURN, s.rotation) } else { s.rotation });
            places.extend(if root { place(s.position) } else { s.position.map(|v| v * SCALE) });
            scales.extend([s.scale; 3]);
        }
        for (path, ty, data, width) in
            [("rotation", "VEC4", &turns, 4), ("translation", "VEC3", &places, 3), ("scale", "VEC3", &scales, 3)]
        {
            let output = bin.floats(ty, data, width, Some("Animation.Output"), false);
            samplers.push(json!({ "input": input, "output": output }));
            channels.push(json!({ "sampler": samplers.len() - 1, "target": { "node": i + 1, "path": path } }));
        }
    }
    Some(json!({ "name": name, "channels": channels, "samplers": samplers }))
}

/// The names of the sequences with the clip each plays, then those clips no sequence names: the
/// toolchain names an animation by its sequence.
fn motions(groups: &[Animations]) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    for (g, a) in groups.iter().enumerate() {
        for s in &a.sequences {
            if let Some(&clip) = s.clips.first() {
                out.push((s.name.clone(), g, clip));
            }
        }
    }
    for (g, a) in groups.iter().enumerate() {
        for (i, c) in a.clips.iter().enumerate() {
            out.push((c.name.clone(), g, i));
        }
    }
    out
}

/// The animation groups of a model and of the models it includes (`m_refAnimIncludeModels`: a
/// creep takes the motions of its base model), the model's own first. The renderer reads the
/// model's own groups alone, so the includes are followed here and not in `Animations`.
fn motions_of(
    file: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    seen: &mut std::collections::HashSet<String>,
    depth: usize,
) -> Vec<Animations> {
    let mut out = Animations::read_with(file, read).unwrap_or_default();
    let Ok(data) = crate::ntro::read_data(file) else { return out };
    if depth >= 4 {
        return out;
    }
    for path in crate::source2::model::items(data.root.get("m_refAnimIncludeModels")) {
        let path = crate::source2::model::text(Some(path));
        if path.is_empty() || !seen.insert(path.to_lowercase()) {
            continue;
        }
        if let Some(bytes) = read(&format!("{path}_c")) {
            out.extend(motions_of(&bytes, read, seen, depth + 1));
        }
    }
    out
}

/// The model `file` (its `.vmdl_c` bytes, named `name` as the game does) as a GLB. `read` gives a
/// file of the game by its path, `_c` and all.
pub fn export(
    file: &[u8],
    name: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    clips: &Clips,
    pictures: bool,
) -> Result<Made, String> {
    let model = Model::read_with(file, read)?;
    let mut bin = Bin::default();
    let bones = &model.bones;
    let world = worlds(bones);
    let file_name = name.replace('/', "\\");
    let mut nodes: Vec<Value> = vec![json!({ "name": file_name, "children": [] })];
    for b in bones {
        let (t, q) = local(b);
        nodes.push(json!({ "name": b.name, "translation": t, "rotation": q }));
    }
    for (i, b) in bones.iter().enumerate() {
        let parent = b.parent.filter(|p| *p < bones.len()).map_or(0, |p| p + 1);
        let children = nodes[parent].as_object_mut().and_then(|o| o.get_mut("children"));
        match children.and_then(Value::as_array_mut) {
            Some(c) => c.push(json!(i + 1)),
            None => nodes[parent]["children"] = json!([i + 1]),
        }
    }
    if nodes[0]["children"].as_array().is_some_and(Vec::is_empty) {
        nodes[0].as_object_mut().map(|o| o.shift_remove("children"));
    }
    let mut materials = Materials {
        read,
        pictures,
        list: vec![],
        by_path: BTreeMap::new(),
        images: vec![],
        textures: vec![],
        by_texture: BTreeMap::new(),
        files: vec![],
    };
    let shown: Vec<&Mesh> = {
        let near: Vec<&Mesh> = model.meshes.iter().filter(|m| m.near()).collect();
        if near.is_empty() { model.meshes.iter().collect() } else { near }
    };
    let mut meshes: Vec<Value> = Vec::new();
    let mut scene = vec![json!(0)];
    let mut skins: Vec<Value> = Vec::new();
    for mesh in shown {
        let skinned = mesh.weights > 0 && !bones.is_empty();
        let map = |i: u8| mesh.bones.get(usize::from(i)).copied().flatten().map_or(u16::MAX, |b| b as u16);
        let mut primitives = Vec::new();
        for draw in &mesh.draws {
            let Some(mut p) = primitive(mesh, draw, &mut bin, &map, skinned) else { continue };
            if !draw.material.is_empty() {
                p["material"] = json!(materials.of(&draw.material));
            }
            primitives.push(p);
        }
        if primitives.is_empty() {
            continue;
        }
        let full = format!("{file_name}.{}", mesh.name);
        meshes.push(json!({ "name": full, "extras": {}, "primitives": primitives }));
        let mut node = json!({ "name": full, "mesh": meshes.len() - 1 });
        if skinned {
            if skins.is_empty() {
                let ibm: Vec<f32> = world.iter().flat_map(inverse).collect();
                let at = bin.floats("MAT4", &ibm, 16, Some("Bind Matrices"), false);
                skins.push(json!({ "inverseBindMatrices": at, "joints": (1..=bones.len()).collect::<Vec<_>>() }));
            }
            node["skin"] = json!(0);
        }
        nodes.push(node);
        scene.push(json!(nodes.len() - 1));
    }
    let mut animations: Vec<Value> = Vec::new();
    let wanted = |n: &str| match clips {
        Clips::All => true,
        Clips::Some(list) => list.iter().any(|l| l.eq_ignore_ascii_case(n)),
    };
    let skip = matches!(clips, Clips::Some(l) if l.is_empty()) || bones.is_empty();
    if !skip {
        let groups = motions_of(file, read, &mut std::collections::HashSet::new(), 0);
        let mut seen = std::collections::HashSet::new();
        for (n, g, c) in motions(&groups) {
            if wanted(&n) && seen.insert(n.to_lowercase()) {
                if let Some(a) = animation(&n, &groups[g], c, bones, &mut bin) {
                    animations.push(a);
                }
            }
        }
    }
    let mut root = json!({
        "asset": { "generator": "Dota 2 Mod Manager", "version": "2.0" },
        "scene": 0,
        "scenes": [{ "name": stem(name), "nodes": scene }],
        "nodes": nodes,
        "meshes": meshes,
        "buffers": [{ "byteLength": bin.data.len() }],
        "bufferViews": bin.views,
        "accessors": bin.accessors,
    });
    if !skins.is_empty() {
        root["skins"] = json!(skins);
    }
    if !materials.list.is_empty() {
        root["materials"] = json!(materials.list);
    }
    if !materials.images.is_empty() {
        root["images"] = json!(materials.images);
        root["textures"] = json!(materials.textures);
        root["samplers"] = json!([{ "magFilter": 9729, "minFilter": 9987 }]);
    }
    if !animations.is_empty() {
        root["animations"] = json!(animations);
    }
    Ok(Made { glb: crate::glb_embed::write_glb(&root, &bin.data), pictures: materials.files })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The models in `MM_TEST_MODELS` (comma separated, `.vmdl_c` paths) out of the game in
    /// `MM_TEST_GAME` (its `game` folder), written under `MM_TEST_OUT` for comparing with the
    /// toolchain's export (tools: the node scripts kept with the notes).
    #[test]
    #[ignore]
    fn models_of_the_game_are_written() {
        let (Ok(game), Ok(out), Ok(list)) =
            (std::env::var("MM_TEST_GAME"), std::env::var("MM_TEST_OUT"), std::env::var("MM_TEST_MODELS"))
        else {
            return;
        };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let read = |p: &str| pak.read(p).ok().flatten();
        for m in list.split(',') {
            let started = std::time::Instant::now();
            let bytes = read(m).unwrap_or_else(|| panic!("{m}: not in the game"));
            let made = export(&bytes, m, &read, &Clips::All, true).unwrap_or_else(|e| panic!("{m}: {e}"));
            let to = crate::model_glb::glb_at(std::path::Path::new(&out), m);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(&to, &made.glb).unwrap();
            for (name, png) in &made.pictures {
                std::fs::write(to.parent().unwrap().join(name), png).unwrap();
            }
            println!("{m}: {} bytes, {} pictures, {} ms", made.glb.len(), made.pictures.len(), started.elapsed().as_millis());
        }
    }
}
