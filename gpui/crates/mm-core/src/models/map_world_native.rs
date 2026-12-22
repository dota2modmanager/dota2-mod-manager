//! The map's world (`world.vwrld_c`) written as a GLB by this program, in the shape the Source 2
//! toolchain's export of it had, so map_scene.rs (which makes the light copy of it) did not change.
//!
//! The world is one world node (`.vwnod_c`) beside the entity lump `default_ents`:
//! - the node's scene objects (overlays, terrain blends, props): one GLB node each, named
//!   `<model file>.<mesh name>`, laid by the object's 3x4 transform, its meshes in the model's own
//!   space;
//! - the node's aggregates (props merged by material): one GLB node named after the model and one
//!   mesh (`<model>_fragment<n>`, a single draw call) per fragment, laid by the fragment's
//!   transform when it has one, in the world otherwise;
//! - the entities of `default_ents` with a model (trees, props, the shopkeepers): one node per
//!   mesh of the model, laid by the entity's origin, angles and scales (map_layers.rs placement).
//!
//! Units and axes are the model exporter's (model_glb_native.rs): metres, x y z of the game become
//! y z x. A material is written once per colour a copy wears: the copy's tint (linear) is its
//! `baseColorFactor`, which map_scene.rs reads as the copy's tint.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Map, Value};

use crate::kv3;
use crate::model_glb_native::{direction, field, inverse, local, place, read_field, unpack_frame, worlds, Bin, Materials};
use crate::source2::model::{floats, items, text, whole, Mesh, MeshDraw, Model};

/// Who wrote the world, in its `asset`: map_overlays.rs leaves the overlays of this one where they are.
pub const GENERATOR: &str = "Dota 2 Mod Manager";

/// The world's GLB and the pictures its images link to, by file name.
pub struct Made {
    pub glb: Vec<u8>,
    pub pictures: Vec<(String, Vec<u8>)>,
}

type M4 = [f64; 16];

/// A 3x4 row-major transform of the game (inches) as the GLB's column-major 4x4 in the export's
/// axes and metres: new axis r is old axis perm[r], x y z becoming y z x.
fn matrix_of(rows: &[[f32; 4]; 3]) -> M4 {
    const PERM: [usize; 3] = [1, 2, 0];
    let mut m = [0.0; 16];
    for c in 0..3 {
        for r in 0..3 {
            m[c * 4 + r] = f64::from(rows[PERM[r]][PERM[c]]);
        }
        m[12 + c] = f64::from(rows[PERM[c]][3]) * 0.0254;
    }
    m[15] = 1.0;
    m
}

fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The attribute name of the toolchain for a TEXCOORD past the first.
fn extra_uv(index: u32) -> String {
    format!("_TEXCOORD_{index}")
}

/// A draw of a mesh as a primitive without its material: positions, normals, tangents, the first
/// UV and the other UVs (`_TEXCOORD_n`, as wide as the vertex has them: terrain blends' layer
/// weights, painted colours), a vertex the draw reaches once.
fn primitive(mesh: &Mesh, draw: &MeshDraw, bin: &mut Bin, skinned: bool) -> Option<Value> {
    let ib = mesh.index_buffers.get(draw.index_buffer)?;
    let (first, count) = (draw.first_index as usize, draw.index_count as usize);
    let raw = ib.data.get(first * ib.width..(first + count) * ib.width)?;
    let indices: Vec<u32> = match ib.width {
        2 => raw.as_chunks::<2>().0.iter().map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect(),
        _ => raw.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
    };
    let (lo, hi) = (*indices.iter().min()?, *indices.iter().max()?);
    let (pos, pos_offset, pos_dxgi, bind) = field(mesh, draw, "POSITION", 0)?;
    let start = (bind / u64::from(pos.stride.max(1))) as i64 + i64::from(draw.base_vertex) + i64::from(lo);
    let n = (hi - lo + 1) as usize;
    if start < 0 || start as usize + n > pos.count {
        return None;
    }
    let rows_of = |semantic: &str, index: u32| -> Option<(Vec<Vec<f32>>, u32)> {
        let (b, offset, dxgi, bind) = field(mesh, draw, semantic, index)?;
        let from = ((bind / u64::from(b.stride.max(1))) as i64 + i64::from(draw.base_vertex) + i64::from(lo)).max(0) as usize;
        Some(((0..n).map(|i| read_field(b, offset, dxgi, from + i)).collect(), dxgi))
    };
    let mut attributes = Map::new();
    let mut positions = Vec::with_capacity(n * 3);
    for i in 0..n {
        let v = read_field(pos, pos_offset, pos_dxgi, start as usize + i);
        positions.extend(place([*v.first()?, *v.get(1)?, *v.get(2)?]));
    }
    attributes.insert("POSITION".into(), json!(bin.floats("VEC3", &positions, 3, None, true)));
    if let Some((uv, _)) = rows_of("TEXCOORD", 0) {
        let flat: Vec<f32> = uv.iter().flat_map(|v| [v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)]).collect();
        attributes.insert("TEXCOORD_0".into(), json!(bin.floats("VEC2", &flat, 2, None, true)));
    }
    if let Some((rows, dxgi)) = rows_of("NORMAL", 0) {
        let separate = rows_of("TANGENT", 0);
        let (mut normals, mut tangents) = (Vec::with_capacity(n * 3), Vec::with_capacity(n * 4));
        for (i, v) in rows.iter().enumerate() {
            let (nrm, tan, sign) = if dxgi == 42 {
                unpack_frame(v.first().copied().unwrap_or(0.0).to_bits())
            } else {
                let t = separate.as_ref().and_then(|(t, _)| t.get(i)).filter(|t| t.len() >= 4);
                let t = t.map_or([1.0, 0.0, 0.0, 1.0], |t| [t[0], t[1], t[2], t[3]]);
                ([v[0], v[1], v[2]], [t[0], t[1], t[2]], if t[3] < 0.0 { -1.0 } else { 1.0 })
            };
            normals.extend(direction(nrm));
            tangents.extend(direction(tan));
            tangents.push(sign);
        }
        attributes.insert("NORMAL".into(), json!(bin.floats("VEC3", &normals, 3, None, true)));
        attributes.insert("TANGENT".into(), json!(bin.floats("VEC4", &tangents, 4, None, false)));
    }
    for index in 1..4 {
        let Some((rows, _)) = rows_of("TEXCOORD", index) else { continue };
        let width = rows.first().map_or(0, Vec::len);
        if width == 0 {
            continue;
        }
        let ty = if width >= 4 { "VEC4" } else { "VEC2" };
        let width = if width >= 4 { 4 } else { 2 };
        let flat: Vec<f32> = rows.iter().flat_map(|v| (0..width).map(|k| v.get(k).copied().unwrap_or(0.0))).collect();
        attributes.insert(extra_uv(index), json!(bin.floats(ty, &flat, width, None, false)));
    }
    if skinned {
        if let Some((idx, _)) = rows_of("BLENDINDICES", 0) {
            let weights = rows_of("BLENDWEIGHT", 0);
            let (mut j, mut w) = (Vec::with_capacity(n * 8), Vec::with_capacity(n * 4));
            for (i, v) in idx.iter().enumerate() {
                let mut ws: [f32; 4] = weights.as_ref().and_then(|(w, _)| w.get(i)).filter(|w| w.len() >= 4).map_or([1.0, 0.0, 0.0, 0.0], |w| [w[0], w[1], w[2], w[3]]);
                let sum: f32 = ws.iter().sum();
                if sum > 0.0 {
                    ws = ws.map(|x| x / sum);
                }
                // k is the weight's place in the vertex's list of bones as well as in ws
                #[allow(clippy::needless_range_loop)]
                for k in 0..4 {
                    let bone = v.get(k).and_then(|b| mesh.bones.get(*b as u8 as usize).copied().flatten()).map_or(u16::MAX, |b| b as u16);
                    if bone == u16::MAX {
                        ws[k] = 0.0;
                    }
                    j.extend((if ws[k] == 0.0 { 0 } else { bone }).to_le_bytes());
                }
                w.extend(ws);
            }
            attributes.insert("JOINTS_0".into(), json!(bin.add(&j, json!({ "componentType": 5123, "count": n, "type": "VEC4" }), None, Some(34962))));
            attributes.insert("WEIGHTS_0".into(), json!(bin.floats("VEC4", &w, 4, None, false)));
        }
    }
    let rebased: Vec<u8> = indices.iter().flat_map(|i| (i - lo).to_le_bytes()).collect();
    let at = bin.add(&rebased, json!({ "componentType": 5125, "count": indices.len(), "type": "SCALAR" }), None, Some(34963));
    Some(json!({ "attributes": attributes, "indices": at, "mode": 4 }))
}

/// A model read once, its draws written once as primitives (by mesh, by draw).
struct Prepared {
    model: Model,
    /// (mesh number, draw number) to the primitive written, shared by every copy.
    primitives: HashMap<(usize, usize), Option<Value>>,
}

struct Writer<'a> {
    read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    bin: Bin,
    materials: Materials<'a>,
    /// A material by its vmat path and the tint a copy lays on it.
    tinted: HashMap<(String, [u32; 4]), usize>,
    /// The opacity of the copy being placed (its draw call's).
    alpha: f64,
    models: HashMap<String, Option<Prepared>>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
    mesh_of: HashMap<String, usize>,
    skins: Vec<Value>,
    ibm: HashMap<String, usize>,
}

impl<'a> Writer<'a> {
    fn prepare(&mut self, path: &str) -> bool {
        if !self.models.contains_key(path) {
            let model = (self.read)(&format!("{path}_c")).and_then(|b| Model::read_with(&b, self.read).ok());
            self.models.insert(path.to_string(), model.map(|model| Prepared { model, primitives: HashMap::new() }));
        }
        self.models.get(path).is_some_and(Option::is_some)
    }

    /// The primitive of a draw (mesh `m`, draw `d`) of a model, written on the first ask.
    fn draw(&mut self, path: &str, m: usize, d: usize) -> Option<Value> {
        let prepared = self.models.get_mut(path)?.as_mut()?;
        if let Some(p) = prepared.primitives.get(&(m, d)) {
            return p.clone();
        }
        let mesh = prepared.model.meshes.get(m)?;
        let skinned = mesh.weights > 0 && !prepared.model.bones.is_empty();
        let made = mesh.draws.get(d).and_then(|draw| primitive(mesh, draw, &mut self.bin, skinned));
        prepared.primitives.insert((m, d), made.clone());
        made
    }

    /// The material `vmat` as a copy of tint `tint` (0-1 sRGB; white wears none) has it.
    fn material(&mut self, vmat: &str, tint: [f64; 3]) -> usize {
        let base = self.materials.of(vmat);
        // a solid colour material wears its own colour, not the copy's
        let own = {
            let v = &self.materials.list[base]["extras"]["vmat"];
            let solid = v.pointer("/IntParams/F_SOLID_COLOR").and_then(Value::as_i64) == Some(1);
            let c = v.pointer("/VectorParams/g_vColorTint").and_then(Value::as_array);
            c.filter(|_| solid).map(|c| [0, 1, 2].map(|k| c.get(k).and_then(Value::as_f64).unwrap_or(1.0)))
        };
        let tint = own.unwrap_or(tint);
        let alpha = self.alpha;
        if tint.iter().all(|c| *c >= 0.999) && alpha >= 0.999 && own.is_none() {
            return base;
        }
        let key = (vmat.to_string(), [tint[0], tint[1], tint[2], alpha].map(|c| (c as f32).to_bits()));
        if let Some(i) = self.tinted.get(&key) {
            return *i;
        }
        let mut m = self.materials.list[base].clone();
        let factor = json!([linear(tint[0]), linear(tint[1]), linear(tint[2]), alpha]);
        m["pbrMetallicRoughness"]["baseColorFactor"] = factor;
        self.materials.list.push(m);
        self.tinted.insert(key, self.materials.list.len() - 1);
        self.materials.list.len() - 1
    }

    fn mesh(&mut self, name: &str, primitives: Vec<Value>) -> usize {
        self.meshes.push(json!({ "name": name, "extras": {}, "primitives": primitives }));
        self.meshes.len() - 1
    }

    /// A scene object or entity: a node per near mesh of the model, laid by `at`, in the material
    /// look `skin` and the tint `tint`.
    fn place_model(&mut self, path: &str, stem: &str, at: &M4, tint: [f64; 3], skin: usize, shared: bool) {
        if !self.prepare(path) {
            return;
        }
        let count = self.models[path].as_ref().map_or(0, |p| p.model.meshes.len());
        let skin_of = self.skeleton(path, stem, at);
        for m in 0..count {
            let (name, near, draws, wanted) = {
                let model = &self.models[path].as_ref().expect("prepared").model;
                let mesh = &model.meshes[m];
                let look = model.look_of(skin);
                let wanted: Vec<(String, [f32; 3], f32)> =
                    mesh.draws.iter().map(|d| (model.material(&d.material, look).to_string(), d.tint, d.alpha)).collect();
                (mesh.name.clone(), mesh.near(), mesh.draws.len(), wanted)
            };
            if !near {
                continue;
            }
            let full = if skin > 0 { format!("{stem}.{name}.{skin}") } else { format!("{stem}.{name}") };
            // the toolchain wrote one mesh per model mesh and skin: the first copy's colours stay on it
            let key = format!("{path}|{m}|{skin}");
            let index = match self.mesh_of.get(&key).filter(|_| shared) {
                Some(i) => *i,
                None => {
                    let mut prims = Vec::new();
                    // d is the draw call's number in the model as well as its place in wanted
                    #[allow(clippy::needless_range_loop)]
                    for d in 0..draws {
                        let Some(mut p) = self.draw(path, m, d) else { continue };
                        if !wanted[d].0.is_empty() {
                            // the toolchain's colour is the copy's tint times the draw call's
                            let t = [0, 1, 2].map(|k| tint[k] * f64::from(wanted[d].1[k]));
                            self.alpha = f64::from(wanted[d].2);
                            p["material"] = json!(self.material(&wanted[d].0, t));
                        }
                        prims.push(p);
                    }
                    if prims.is_empty() {
                        continue;
                    }
                    let i = self.mesh(&full, prims);
                    self.mesh_of.insert(key, i);
                    i
                }
            };
            let weighted = self.models[path].as_ref().is_some_and(|p| p.model.meshes[m].weights > 0);
            match skin_of {
                Some(s) if weighted => self.nodes.push(json!({ "name": full, "mesh": index, "skin": s })),
                _ => self.nodes.push(json!({ "name": full, "matrix": at.map(|v| v as f32), "mesh": index })),
            }
        }
    }
}

const IDENTITY: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn file_stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".vmdl").unwrap_or(file).to_string()
}

/// A scene object's rows, its model path and tint (0-1), from the world node's tree.
fn object(kv: &kv3::Block, o: &kv3::Node) -> Option<(String, [[f32; 4]; 3], [f64; 4])> {
    let path = text(o.get("m_renderableModel"));
    if path.is_empty() {
        return None;
    }
    let rows = items(o.get("m_vTransform"));
    let mut m = [[0.0f32; 4]; 3];
    for (r, row) in rows.iter().take(3).enumerate() {
        m[r] = floats::<4>(kv, Some(row))?;
    }
    let t = floats::<4>(kv, o.get("m_vTintColor")).unwrap_or([1.0; 4]);
    Some((path, m, [f64::from(t[0]), f64::from(t[1]), f64::from(t[2]), f64::from(t[3])]))
}

/// The world node `vwnod` and the entity `lumps` (the world's own, `default_ents` among them) as a
/// GLB; `read` gives a file of the game or the map by its path, `_c` and all.
pub fn export(vwnod: &[u8], lumps: &[Vec<u8>], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Made, String> {
    let data = crate::resource::data(vwnod, "DATA", 0).map_err(|e| e.to_string())?;
    let kv = kv3::read(data).map_err(|e| e.to_string())?;
    let mut w = Writer {
        read,
        bin: Bin::default(),
        materials: Materials {
            read,
            pictures: true,
            list: vec![],
            by_path: BTreeMap::new(),
            images: vec![],
            textures: vec![],
            by_texture: BTreeMap::new(),
            files: vec![],
        },
        tinted: HashMap::new(),
        alpha: 1.0,
        models: HashMap::new(),
        meshes: vec![],
        nodes: vec![],
        mesh_of: HashMap::new(),
        skins: vec![],
        ibm: HashMap::new(),
    };
    for o in items(kv.root.get("m_sceneObjects")) {
        let Some((path, rows, tint4)) = object(&kv, o) else { continue };
        let tint = [tint4[0], tint4[1], tint4[2]];
        let path = path.trim_end_matches("_c").to_string();
        w.place_model(&path, &file_stem(&path), &matrix_of(&rows), tint, 0, true);
    }
    for o in items(kv.root.get("m_aggregateSceneObjects")) {
        let path = text(o.get("m_renderableModel"));
        if path.is_empty() || !w.prepare(&path) {
            continue;
        }
        let stem = file_stem(&path);
        let transforms: Vec<[[f32; 4]; 3]> = items(o.get("m_fragmentTransforms"))
            .iter()
            .filter_map(|t| {
                let v = floats::<12>(&kv, Some(t))?;
                Some([[v[0], v[1], v[2], v[3]], [v[4], v[5], v[6], v[7]], [v[8], v[9], v[10], v[11]]])
            })
            .collect();
        let mut next = 0;
        for f in items(o.get("m_aggregateMeshes")) {
            let draw = whole(&kv, f.get("m_nDrawCallIndex")).unwrap_or(0);
            // the fragment's tint is whole numbers 0-255
            let t = {
                let c = items(f.get("m_vTintColor"));
                [0, 1, 2].map(|k| c.get(k).and_then(|n| kv.number_of(n)).map_or(1.0, |v| (v / 255.0).clamp(0.0, 1.0)))
            };
            let at = if kv3_true(f.get("m_bHasTransform")) {
                next += 1;
                transforms.get(next - 1).map_or(IDENTITY, matrix_of)
            } else {
                IDENTITY
            };
            // draw calls count over the model's meshes in order
            let Some((m, d)) = w.locate(&path, draw) else { continue };
            let Some(mut p) = w.draw(&path, m, d) else { continue };
            let vmat = w.models[&path].as_ref().map(|p| {
                let draw = &p.model.meshes[m].draws[d];
                (p.model.material(&draw.material, 0).to_string(), draw.tint, draw.alpha)
            });
            if let Some((v, dt, da)) = vmat.filter(|v| !v.0.is_empty()) {
                w.alpha = f64::from(da);
                p["material"] = json!(w.material(&v, [0, 1, 2].map(|k| t[k] * f64::from(dt[k]))));
            }
            let mesh = w.mesh(&format!("{stem}_fragment{}", draw + 1), vec![p]);
            w.nodes.push(json!({ "name": stem, "matrix": at.map(|v| v as f32), "mesh": mesh }));
        }
    }
    for e in entities(lumps) {
        let tint = e.tint.map(|c| c / 255.0);
        let at = crate::map_layers::placement(&e.placed);
        w.place_model(&e.model, &e.placed.stem.clone(), &at, tint, e.placed.skin.max(0) as usize, true);
    }
    let Writer { bin, materials, meshes, nodes, skins, .. } = w;
    let scene: Vec<usize> = (0..nodes.len()).collect();
    let mut root = json!({
        "asset": { "generator": GENERATOR, "version": "2.0" },
        "scene": 0,
        "scenes": [{ "name": "world.vwrld_c", "nodes": scene }],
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
    Ok(Made { glb: crate::glb_embed::write_glb(&root, &bin.data), pictures: materials.files })
}

fn kv3_true(n: Option<&kv3::Node>) -> bool {
    crate::source2::model::truth(n)
}

impl Writer<'_> {
    /// The mesh and draw number of the model's `n`-th draw call, counting over its meshes in order.
    fn locate(&self, path: &str, n: usize) -> Option<(usize, usize)> {
        let model = &self.models.get(path)?.as_ref()?.model;
        let mut left = n;
        for (m, mesh) in model.meshes.iter().enumerate() {
            if left < mesh.draws.len() {
                return Some((m, left));
            }
            left -= mesh.draws.len();
        }
        None
    }
}

/// One entity with a model of the world's own lump.
pub struct Entity {
    pub model: String,
    pub tint: [f64; 3],
    pub placed: crate::map_layers::Placed,
}

fn nums(kv: &kv3::Block, n: Option<&kv3::Node>) -> Vec<f64> {
    match n.map(|n| &n.value) {
        Some(kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
        Some(kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
        _ => Vec::new(),
    }
}

/// The entities with a model in the lumps that are not a world layer's, in lump order.
pub fn entities(lumps: &[Vec<u8>]) -> Vec<Entity> {
    let mut out = Vec::new();
    for file in lumps {
        let Ok(data) = crate::resource::data(file, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        if kv.root.get("m_name").and_then(kv3::Node::as_str).is_some_and(|n| n.starts_with("world_layer_")) {
            continue;
        }
        for e in items(kv.root.get("m_entityKeyValues")) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            let Some(model) = v.get("model").and_then(kv3::Node::as_str) else { continue };
            let model = model.trim_start_matches("resource_name:").trim().to_lowercase();
            let Some(model) = crate::model_glb::model_file(&model) else { continue };
            let model = model.trim_end_matches("_c").to_string();
            let at = nums(&kv, v.get("origin"));
            if at.len() < 3 {
                continue;
            }
            let turn = nums(&kv, v.get("angles"));
            let size = nums(&kv, v.get("scales"));
            let tint = nums(&kv, v.get("rendercolor"));
            let skin = match v.get("skin").map(|n| &n.value) {
                Some(kv3::Value::Str(s)) => s.trim().parse().unwrap_or(0.0),
                Some(_) => v.get("skin").and_then(|n| kv.number_of(n)).unwrap_or(0.0),
                None => 0.0,
            };
            out.push(Entity {
                tint: if tint.len() >= 3 { [tint[0], tint[1], tint[2]] } else { [255.0; 3] },
                placed: crate::map_layers::Placed {
                    model: model.clone(),
                    stem: file_stem(&model).to_lowercase(),
                    copied: false,
                    skin: skin as i64,
                    tint: [255; 3],
                    at: [at[0], at[1], at[2]],
                    turn: if turn.len() >= 3 { [turn[0], turn[1], turn[2]] } else { [0.0; 3] },
                    size: if size.len() >= 3 { [size[0], size[1], size[2]] } else { [1.0; 3] },
                },
                model,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_turns_to_the_exports_axes() {
        // the game's row-major 3x4 of a model turned 30 degrees about z and moved to 8384, 384, 232
        let rows = [[-0.649519, 0.375, 0.0, 8384.0], [-0.375, -0.649519, 0.0, 384.0], [0.0, 0.0, 0.75, 232.0]];
        let m = matrix_of(&rows);
        assert!((m[0] + 0.649519).abs() < 1e-6, "y axis stays y's");
        assert!((m[2] - 0.375).abs() < 1e-6, "x over y goes to z over y");
        assert!((m[5] - 0.75).abs() < 1e-6, "z scale lands on y");
        assert!((m[12] - 384.0 * 0.0254).abs() < 1e-9 && (m[13] - 232.0 * 0.0254).abs() < 1e-9 && (m[14] - 8384.0 * 0.0254).abs() < 1e-9);
        assert_eq!(m[15], 1.0);
    }

    #[test]
    fn an_entitys_skin_is_a_look_by_its_name() {
        let named = |names: &[&str]| crate::source2::model::Model {
            look_names: names.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(named(&["default", "0", "1", "2"]).look_of(1), 2, "the Dire's lotus pool");
        assert_eq!(named(&["default", "1", "2"]).look_of(2), 2);
        assert_eq!(named(&["default", "autumn"]).look_of(1), 1, "no such name: by its place");
    }

    #[test]
    fn white_is_no_tint_and_the_rest_is_linear() {
        assert!(linear(1.0) > 0.999);
        assert!((linear(0.5) - 0.2140).abs() < 1e-3);
        assert_eq!(file_stem("maps/dota/worldnodes/n0_lr0_agg_x_0.vmdl"), "n0_lr0_agg_x_0");
    }
}

#[cfg(test)]
mod game_tests {
    use super::*;

    /// The world of the map in `MM_TEST_MAP` (its dota.vpk) out of the game's pak in `MM_TEST_PAK`
    /// (pak01_dir.vpk), written into `MM_TEST_OUT` as world.glb with its pictures, for comparing
    /// with the toolchain's export (node scripts kept with the notes).
    #[test]
    #[ignore]
    fn the_world_of_the_game_is_written() {
        let (Ok(map), Ok(pak), Ok(out)) = (std::env::var("MM_TEST_MAP"), std::env::var("MM_TEST_PAK"), std::env::var("MM_TEST_OUT")) else {
            return;
        };
        let map = crate::vpk::Index::open(std::path::Path::new(&map)).unwrap();
        let pak = crate::vpk::Index::open(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| map.read(p).ok().flatten().or_else(|| pak.read(p).ok().flatten());
        let started = std::time::Instant::now();
        let node = map.read(crate::map_scene::WORLD_NODE).unwrap().unwrap();
        let lumps: Vec<Vec<u8>> = map.paths().filter(|p| p.ends_with(".vents_c")).filter_map(|p| map.read(p).ok().flatten()).collect();
        let made = export(&node, &lumps, &read).unwrap();
        eprintln!("exported in {} ms, {} bytes, {} pictures", started.elapsed().as_millis(), made.glb.len(), made.pictures.len());
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("world.glb"), &made.glb).unwrap();
        for (name, png) in &made.pictures {
            std::fs::write(out.join(name), png).unwrap();
        }
    }
}

impl Writer<'_> {
    /// A skinned model's copy: a node (the stem) at `at` over its bones as the model exporter
    /// writes them, and the skin on them (the inverse bind matrices are written once per model).
    /// None for a model that bends nothing.
    fn skeleton(&mut self, path: &str, stem: &str, at: &M4) -> Option<usize> {
        let model = &self.models.get(path)?.as_ref()?.model;
        if model.bones.is_empty() || !model.meshes.iter().any(|m| m.near() && m.weights > 0) {
            return None;
        }
        let bones = model.bones.clone();
        let first = self.nodes.len();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); bones.len() + 1];
        for (i, b) in bones.iter().enumerate() {
            let parent = b.parent.filter(|p| *p < bones.len()).map_or(0, |p| p + 1);
            children[parent].push(first + 1 + i);
        }
        let mut top = json!({ "name": stem, "matrix": at.map(|v| v as f32) });
        if !children[0].is_empty() {
            top["children"] = json!(children[0]);
        }
        self.nodes.push(top);
        for (i, b) in bones.iter().enumerate() {
            let (t, q) = local(b);
            let mut n = json!({ "name": b.name, "translation": t, "rotation": q });
            if !children[i + 1].is_empty() {
                n["children"] = json!(children[i + 1]);
            }
            self.nodes.push(n);
        }
        let ibm = match self.ibm.get(path) {
            Some(i) => *i,
            None => {
                let flat: Vec<f32> = worlds(&bones).iter().flat_map(inverse).collect();
                let i = self.bin.floats("MAT4", &flat, 16, Some("Bind Matrices"), false);
                self.ibm.insert(path.to_string(), i);
                i
            }
        };
        self.skins.push(json!({ "inverseBindMatrices": ibm, "joints": (first + 1..=first + bones.len()).collect::<Vec<_>>() }));
        Some(self.skins.len() - 1)
    }
}
