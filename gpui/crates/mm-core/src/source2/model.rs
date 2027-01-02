//! A compiled model (`.vmdl_c`) as the GPU wants it: vertex and index buffers, the draw calls that
//! name them, and the skeleton.
//!
//! The vertex bytes go to the shader as they lie in the file, the way the game sends them. One field
//! is the exception: older models pack the normal and tangent differently, see `pack_frame`. The
//! bone numbers in the vertices count within the mesh; `Mesh::bones` gives the model's.

use crate::kv3::{self, Block, Node, Value};
use crate::{meshopt, ntro, resource};

use super::face::Face;

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    pub bones: Vec<Bone>,
    /// The materials by look: the first list is the default, the others replace it place by place.
    pub material_groups: Vec<Vec<String>>,
    /// The looks' names, in the same order.
    pub look_names: Vec<String>,
    /// Which mesh groups show by default, a bit each.
    pub mesh_groups: u64,
    /// Body groups parsed from `m_meshGroups`, in model order.
    pub body_groups: Vec<BodyGroup>,
    /// Raw `m_meshGroups` entry names in bit order, for named mesh-group selection.
    pub mesh_group_names: Vec<String>,
    /// Meshes kept outside this file (`.vmesh`), which `read` leaves to the caller and `read_with` loads.
    pub outside: Vec<String>,
    /// External animation groups named by older models (`.vagrp`).
    pub anim_groups: Vec<String>,
    /// External sequence groups named by older models (`.vseq`).
    pub sequence_groups: Vec<String>,
    /// External physics files named by older models (`.vphys`).
    pub physics: Vec<String>,
}

/// One body group of a model: all of its mesh-group bits, and the bit of each choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyGroup {
    pub mask: u64,
    pub choices: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub position: [f32; 3],
    /// x, y, z, w.
    pub rotation: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub name: String,
    /// Which levels of detail show it, a bit each; the first is the closest.
    pub lod_mask: u64,
    pub group_mask: u64,
    pub vertex_buffers: Vec<VertexBuffer>,
    pub index_buffers: Vec<IndexBuffer>,
    pub draws: Vec<MeshDraw>,
    /// The model's bone for each bone number of the vertices; None where the model says none.
    pub bones: Vec<Option<usize>>,
    /// From the model's space into each of the model's bones, rows of a 3x4 matrix.
    pub inverse_bind: Vec<Option<[f32; 12]>>,
    /// How many bones pull at one vertex, 0 for a mesh without any.
    pub weights: usize,
    pub face: Option<Face>,
}

#[derive(Debug, Clone, Default)]
pub struct VertexBuffer {
    pub stride: u32,
    pub count: usize,
    pub data: Vec<u8>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub semantic: String,
    pub index: u32,
    /// The number of a DXGI format, whichever API the game runs on.
    pub dxgi: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Default)]
pub struct IndexBuffer {
    /// 2 or 4 bytes an index.
    pub width: usize,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeshDraw {
    pub material: String,
    /// The vertex buffers by slot, with where in the buffer the first vertex is.
    pub vertex_buffers: Vec<(usize, u64)>,
    pub index_buffer: usize,
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub tint: [f32; 3],
    pub alpha: f32,
}

type Read<T> = std::result::Result<T, String>;
type Lookup<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

pub fn items(node: Option<&Node>) -> &[Node] {
    node.map(Node::items).unwrap_or(&[])
}

pub fn text(node: Option<&Node>) -> String {
    node.and_then(Node::as_str).unwrap_or("").to_string()
}

pub fn truth(node: Option<&Node>) -> bool {
    matches!(node, Some(Node { value: Value::Other { ty: 13, .. }, .. }))
}

pub fn number(kv: &Block, node: Option<&Node>) -> Option<f64> {
    node.and_then(|n| kv.number_of(n))
}

/// A number that counts or places something; -1 and nothing at all are None.
pub fn whole(kv: &Block, node: Option<&Node>) -> Option<usize> {
    number(kv, node).filter(|n| *n >= 0.0 && n.fract() == 0.0).map(|n| n as usize)
}

/// All 64 bits: the masks are too long for `number_of`'s f64.
fn mask(kv: &Block, node: Option<&Node>) -> u64 {
    let Some(node) = node else { return u64::MAX };
    if let Value::Number { cell: Some(cell), .. } = &node.value {
        let at = kv.buffers.get(usize::from(cell.buffer)).and_then(|b| b.get(cell.offset as usize..cell.offset as usize + 8));
        if let (8, Some(bytes)) = (cell.width, at) {
            return u64::from_le_bytes(bytes.try_into().unwrap_or_default());
        }
    }
    kv.number_of(node).map_or(u64::MAX, |n| n as u64)
}

pub fn floats<const N: usize>(kv: &Block, node: Option<&Node>) -> Option<[f32; N]> {
    let all: Vec<f32> = items(node).iter().filter_map(|n| kv.number_of(n)).map(|n| n as f32).collect();
    all.try_into().ok()
}

/// Group `m_meshGroups` entries ("name_@choice_...") into ordered body groups with choice masks.
fn body_groups(names: &[Node]) -> Vec<BodyGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: Vec<BodyGroup> = Vec::new();
    for (bit, node) in names.iter().enumerate() {
        if bit >= 64 {
            break;
        }
        let Some(name) = node.as_str() else { continue };
        let Some((group, rest)) = name.split_once("_@") else { continue };
        let Some((choice, _)) = rest.split_once('_') else { continue };
        let Ok(choice) = choice.parse::<usize>() else { continue };
        if group.is_empty() || choice >= 64 {
            continue;
        }
        let key = group.to_lowercase();
        let idx = match order.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                order.push(key);
                groups.push(BodyGroup { mask: 0, choices: Vec::new() });
                groups.len() - 1
            }
        };
        let bit_mask = 1u64 << bit;
        groups[idx].mask |= bit_mask;
        if groups[idx].choices.len() <= choice {
            groups[idx].choices.resize(choice + 1, 0);
        }
        groups[idx].choices[choice] |= bit_mask;
    }
    groups
}

impl Model {
    pub fn read(file: &[u8]) -> Read<Model> {
        Self::read_core(file, None)
    }

    /// Read a model and load any external `.vmesh_c` files it names in `m_refMeshes`.
    pub fn read_with(file: &[u8], read: impl Fn(&str) -> Option<Vec<u8>>) -> Read<Model> {
        Self::read_core(file, Some(&read))
    }

    fn read_core(file: &[u8], external: Option<Lookup<'_>>) -> Read<Model> {
        let blocks = resource::blocks(file).map_err(|e| e.to_string())?;
        let bytes = |index: usize| -> Read<&[u8]> {
            let b = blocks.get(index).ok_or("model: no such block")?;
            file.get(b.at..b.at + b.size).ok_or_else(|| "model: a block past the end".into())
        };
        let named = |name: &str| blocks.iter().position(|b| b.name == name);
        let tree = |index: usize| kv3::read(bytes(index)?).map_err(|e| e.to_string());

        let data = ntro::read_data(file)?;
        let non_empty = |key: &str| -> Vec<String> {
            items(data.root.get(key)).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()).collect()
        };
        let mut model = Model {
            bones: bones(&data),
            material_groups: items(data.root.get("m_materialGroups"))
                .iter()
                .map(|g| items(g.get("m_materials")).iter().map(|m| text(Some(m))).collect())
                .collect(),
            look_names: items(data.root.get("m_materialGroups")).iter().map(|g| text(g.get("m_name"))).collect(),
            mesh_groups: mask(&data, data.root.get("m_nDefaultMeshGroupMask")),
            body_groups: body_groups(items(data.root.get("m_meshGroups"))),
            mesh_group_names: items(data.root.get("m_meshGroups")).iter().map(|n| text(Some(n))).collect(),
            outside: items(data.root.get("m_refMeshes")).iter().map(|m| text(Some(m))).collect(),
            anim_groups: non_empty("m_refAnimGroups"),
            sequence_groups: non_empty("m_refSequenceGroups"),
            physics: non_empty("m_refPhysicsData"),
            ..Model::default()
        };
        let table: Vec<Option<usize>> = items(data.root.get("m_remappingTable"))
            .iter()
            .map(|n| whole(&data, Some(n)).filter(|b| *b < model.bones.len()))
            .collect();
        let starts: Vec<usize> =
            items(data.root.get("m_remappingTableStarts")).iter().filter_map(|n| whole(&data, Some(n))).collect();
        let remap = |place: usize| {
            let start = starts.get(place).copied().unwrap_or(0);
            let end = starts.get(place + 1).copied().unwrap_or(table.len());
            table.get(start..end).unwrap_or(&[]).to_vec()
        };
        if let Some(ctrl) = named("CTRL") {
            let ctrl = tree(ctrl)?;
            for entry in items(ctrl.root.get("embedded_meshes")) {
                // the same members under their older names in most of the game's models
                let part = |new: &str, old: &str| whole(&ctrl, entry.get(new).or_else(|| entry.get(old)));
                let place = part("m_nMeshIndex", "mesh_index").ok_or("model: a mesh with no number")?;
                let mesh_data = tree(part("m_nDataBlock", "data_block").ok_or("model: a mesh with no data")?)?;
                let mut mesh = Mesh {
                    name: text(entry.get("m_Name").or_else(|| entry.get("name"))),
                    lod_mask: mask(&data, items(data.root.get("m_refLODGroupMasks")).get(place)),
                    group_mask: mask(&data, items(data.root.get("m_refMeshGroupMasks")).get(place)),
                    draws: draws(&mesh_data),
                    bones: remap(place),
                    inverse_bind: inverse_bind(&mesh_data, &model.bones),
                    weights: whole(&mesh_data, mesh_data.root.get("m_skeleton").and_then(|s| s.get("m_nBoneWeightCount")))
                        .unwrap_or(0),
                    face: match part("m_nMorphBlock", "morph_block") {
                        Some(block) => Some(Face::read(bytes(block)?)?),
                        None => None,
                    },
                    ..Mesh::default()
                };
                for b in items(entry.get("m_vertexBuffers")) {
                    mesh.vertex_buffers.push(vertex_buffer(&ctrl, b, &bytes)?);
                }
                for b in items(entry.get("m_indexBuffers")) {
                    mesh.index_buffers.push(index_buffer(&ctrl, b, &bytes)?);
                }
                if let Some(block) = part("m_nVBIBBlock", "vbib_block") {
                    (mesh.vertex_buffers, mesh.index_buffers) = vbib(bytes(block)?)?;
                }
                mesh.finish_buffers();
                model.meshes.push(mesh);
            }
        }
        if model.meshes.is_empty() {
            if let Some(read) = external {
                for (place, path) in model.outside.iter().enumerate() {
                    if path.is_empty() {
                        continue;
                    }
                    let Some(vmesh) = read(&format!("{path}_c")) else { continue };
                    let mut mesh = Mesh::read_vmesh(&vmesh, &model.bones, remap(place), Some(read))?;
                    mesh.name = path.clone();
                    mesh.lod_mask = mask(&data, items(data.root.get("m_refLODGroupMasks")).get(place));
                    mesh.group_mask = mask(&data, items(data.root.get("m_refMeshGroupMasks")).get(place));
                    model.meshes.push(mesh);
                }
            }
        }
        model.hang_on_the_only_bone();
        Ok(model)
    }

    /// A mesh whose vertices name no bones is still carried by the bone of a model that has one alone:
    /// the near mesh of the Griffin Knight shield has none of its own, the far one is all on `shield_2`.
    fn hang_on_the_only_bone(&mut self) {
        let [bone] = &self.bones[..] else { return };
        let back = undone(bone);
        for mesh in self.meshes.iter_mut().filter(|m| m.bones == [None]) {
            mesh.bones = vec![Some(0)];
            if mesh.inverse_bind.iter().all(Option::is_none) {
                mesh.inverse_bind = vec![Some(back)];
            }
        }
    }
}

/// From the model's space into that of a bone without a parent, rows of a 3x4 matrix.
fn undone(bone: &Bone) -> [f32; 12] {
    let ([x, y, z, w], at) = (bone.rotation, bone.position);
    let turn = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    std::array::from_fn(|i| {
        let row = turn[i / 4];
        if i % 4 < 3 { row[i % 4] } else { -(row[0] * at[0] + row[1] * at[1] + row[2] * at[2]) }
    })
}

impl Mesh {
    /// Read a standalone `.vmesh_c` file (KV3 or NTRO DATA + VBIB).
    pub fn read(file: &[u8]) -> Read<Mesh> {
        Self::read_vmesh(file, &[], Vec::new(), None)
    }

    fn read_vmesh(file: &[u8], bones: &[Bone], remap: Vec<Option<usize>>, external: Option<Lookup<'_>>) -> Read<Mesh> {
        let mesh_data = ntro::read_data(file)?;
        let (vertex_buffers, index_buffers) = vbib(resource::data(file, "VBIB", 0).map_err(|e| e.to_string())?)?;
        let morph = text(mesh_data.root.get("m_morphSet"));
        let face = if !morph.is_empty() {
            match external.and_then(|read| read(&format!("{morph}_c"))) {
                Some(bytes) => Some(Face::read_file(&bytes)?),
                None => None,
            }
        } else {
            None
        };
        let mut mesh = Mesh {
            lod_mask: u64::MAX,
            group_mask: u64::MAX,
            vertex_buffers,
            index_buffers,
            draws: draws(&mesh_data),
            bones: remap,
            inverse_bind: inverse_bind(&mesh_data, bones),
            weights: whole(&mesh_data, mesh_data.root.get("m_skeleton").and_then(|s| s.get("m_nBoneWeightCount")))
                .unwrap_or(0),
            face,
            ..Mesh::default()
        };
        mesh.finish_buffers();
        Ok(mesh)
    }

    fn finish_buffers(&mut self) {
        self.vertex_buffers = std::mem::take(&mut self.vertex_buffers).into_iter().map(VertexBuffer::for_shaders).collect();
        // a model that never bends may count weights its vertices do not have
        let mut fields = self.vertex_buffers.iter().flat_map(|b| &b.fields);
        if !fields.any(|f| f.semantic.eq_ignore_ascii_case("BLENDINDICES")) {
            (self.weights, self.bones) = (0, vec![None]);
        }
    }
}

impl Model {
    /// The look a map's entity asks for by its `skin`: the one of that name, or else in that place.
    /// The Dire's lotus pool wears "1" of "default", "0", "1", "2", "3".
    pub fn look_of(&self, skin: usize) -> usize {
        let name = skin.to_string();
        self.look_names.iter().position(|n| *n == name).unwrap_or(skin)
    }

    /// What stands for a material of the default look in another one.
    pub fn material<'a>(&'a self, name: &'a str, look: usize) -> &'a str {
        let place = self.material_groups.first().and_then(|g| g.iter().position(|m| m == name));
        place.and_then(|p| self.material_groups.get(look)?.get(p)).map_or(name, String::as_str)
    }
}

impl Mesh {
    /// In the closest level of detail.
    pub fn near(&self) -> bool {
        self.lod_mask & 1 != 0
    }

    /// Drawn with these mesh groups on. A model with no groups has 0 for them and draws everything.
    pub fn shown(&self, groups: u64) -> bool {
        self.near() && (groups == 0 || self.group_mask & groups != 0)
    }
}

/// Where each bone of a compiled model stands in its bind pose, in the model's own space.
pub fn bind_places(file: &[u8]) -> Vec<(String, [f32; 3])> {
    bind_bones(file).into_iter().map(|b| (b.bone.name, b.place)).collect()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// `v` turned by the quaternion `q` (x, y, z, w).
pub fn turned(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let axis = [q[0], q[1], q[2]];
    let t = cross(axis, v).map(|c| c * 2.0);
    let u = cross(axis, t);
    [0, 1, 2].map(|k| v[k] + q[3] * t[k] + u[k])
}

/// The turn `b` made within the turn `a`.
pub fn after(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let v = cross([a[0], a[1], a[2]], [b[0], b[1], b[2]]);
    let w = a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2];
    [a[3] * b[0] + b[3] * a[0] + v[0], a[3] * b[1] + b[3] * a[1] + v[1], a[3] * b[2] + b[3] * a[2] + v[2], w]
}

/// A bone as its model lists it, and where it stands and how it is turned in the model's own space.
#[derive(Debug, Clone, PartialEq)]
pub struct Bound {
    pub bone: Bone,
    pub place: [f32; 3],
    pub turn: [f32; 4],
}

/// The bones of a compiled model in its bind pose, in their own order.
pub fn bind_bones(file: &[u8]) -> Vec<Bound> {
    let Some(data) = crate::resource::data(file, "DATA", 0).ok().and_then(|d| crate::kv3::read(d).ok()) else {
        return Vec::new();
    };
    let mut out: Vec<Bound> = Vec::new();
    for bone in bones(&data) {
        let (mut place, mut turn) = (bone.position, bone.rotation);
        if let Some(p) = bone.parent.filter(|p| *p < out.len()) {
            let (a, b) = (out[p].turn, turn);
            let at = turned(a, place);
            place = [0, 1, 2].map(|k| out[p].place[k] + at[k]);
            turn = after(a, b);
        }
        out.push(Bound { bone, place, turn });
    }
    out
}

fn bones(data: &Block) -> Vec<Bone> {
    let skeleton = data.root.get("m_modelSkeleton");
    let list = |name: &str| items(skeleton.and_then(|s| s.get(name)));
    let (parents, places, turns) = (list("m_nParent"), list("m_bonePosParent"), list("m_boneRotParent"));
    list("m_boneName")
        .iter()
        .enumerate()
        .map(|(i, name)| Bone {
            name: text(Some(name)),
            parent: whole(data, parents.get(i)),
            position: floats(data, places.get(i)).unwrap_or_default(),
            rotation: floats(data, turns.get(i)).unwrap_or([0.0, 0.0, 0.0, 1.0]),
        })
        .collect()
}

fn inverse_bind(mesh: &Block, bones: &[Bone]) -> Vec<Option<[f32; 12]>> {
    let mut out = vec![None; bones.len()];
    for b in items(mesh.root.get("m_skeleton").and_then(|s| s.get("m_bones"))) {
        let name = text(b.get("m_boneName"));
        if let Some(i) = bones.iter().position(|b| b.name == name) {
            out[i] = floats(mesh, b.get("m_invBindPose"));
        }
    }
    out
}

fn draws(mesh: &Block) -> Vec<MeshDraw> {
    items(mesh.root.get("m_sceneObjects"))
        .iter()
        .flat_map(|o| items(o.get("m_drawCalls")))
        .map(|d| {
            let count = |name: &str| whole(mesh, d.get(name)).unwrap_or(0) as u32;
            let buffer = |b: &Node| {
                (
                    whole(mesh, b.get("m_hBuffer")).unwrap_or(0),
                    whole(mesh, b.get("m_nBindOffsetBytes")).unwrap_or(0) as u64,
                )
            };
            MeshDraw {
                material: text(d.get("m_material")),
                vertex_buffers: items(d.get("m_vertexBuffers")).iter().map(buffer).collect(),
                index_buffer: d.get("m_indexBuffer").map_or(0, |b| buffer(b).0),
                first_index: count("m_nStartIndex"),
                index_count: count("m_nIndexCount"),
                base_vertex: number(mesh, d.get("m_nBaseVertex")).unwrap_or(0.0) as i32,
                tint: floats(mesh, d.get("m_vTintColor")).unwrap_or([1.0; 3]),
                alpha: number(mesh, d.get("m_flAlpha")).unwrap_or(1.0) as f32,
            }
        })
        .collect()
}

/// A buffer's element count, element size and stored bytes.
fn stored<'a>(ctrl: &Block, b: &Node, bytes: &impl Fn(usize) -> Read<&'a [u8]>) -> Read<(usize, usize, &'a [u8])> {
    for packed in ["m_bCompressedZSTD", "m_bCompressedZ3"] {
        if truth(b.get(packed)) {
            return Err(format!("model: a buffer packed with {packed}, which nothing here unpacks"));
        }
    }
    let part = |name: &str| whole(ctrl, b.get(name)).ok_or_else(|| format!("model: a buffer with no {name}"));
    Ok((part("m_nElementCount")?, part("m_nElementSizeInBytes")?, bytes(part("m_nBlockIndex")?)?))
}

fn vertex_buffer<'a>(ctrl: &Block, b: &Node, bytes: &impl Fn(usize) -> Read<&'a [u8]>) -> Read<VertexBuffer> {
    let (count, size, raw) = stored(ctrl, b, bytes)?;
    let data = if truth(b.get("m_bMeshoptCompressed")) {
        meshopt::decode_vertex_buffer(count, size, raw)?
    } else {
        raw.to_vec()
    };
    if data.len() < count * size {
        return Err("model: a vertex buffer shorter than it says".into());
    }
    let fields = items(b.get("m_inputLayoutFields"))
        .iter()
        .map(|f| {
            let n = |name: &str| whole(ctrl, f.get(name)).unwrap_or(0) as u32;
            Field {
                semantic: text(f.get("m_pSemanticName")),
                index: n("m_nSemanticIndex"),
                dxgi: n("m_Format"),
                offset: n("m_nOffset"),
            }
        })
        .collect();
    Ok(VertexBuffer { stride: size as u32, count, data, fields })
}

fn index_buffer<'a>(ctrl: &Block, b: &Node, bytes: &impl Fn(usize) -> Read<&'a [u8]>) -> Read<IndexBuffer> {
    let (count, width, raw) = stored(ctrl, b, bytes)?;
    if width != 2 && width != 4 {
        return Err(format!("model: indices of {width} bytes"));
    }
    let data = if truth(b.get("m_bMeshoptCompressed")) {
        let indices = if truth(b.get("m_bMeshoptIndexSequence")) {
            meshopt::decode_index_sequence(count, raw)?
        } else {
            meshopt::decode_index_buffer(count, raw)?
        };
        indices.iter().flat_map(|i| i.to_le_bytes().into_iter().take(width)).collect()
    } else {
        raw.to_vec()
    };
    if data.len() < count * width {
        return Err("model: an index buffer shorter than it says".into());
    }
    Ok(IndexBuffer { width, data })
}

/// A normal and a tangent of four bytes, in the 32 bits the shaders take. Older models keep the
/// bytes, and the game repacks them as it loads: a sign and 11 bits of angle for the tangent,
/// then two times 10 bits of the normal folded into a square.
pub fn pack_frame(bytes: [u8; 4]) -> u32 {
    // a direction from two bytes, and whether the second byte's spare sign is set
    let direction = |a: u8, b: u8| {
        let half = |v: u8| {
            let v = f32::from(v);
            let low = v < 128.0;
            let rest = (v - 128.0).abs() - f32::from(u8::from(low));
            let minus = rest < 64.0;
            (((rest - 64.0).abs() - f32::from(u8::from(minus))) / 63.0, minus, low)
        };
        let ((x, x_minus, z_minus), (y, y_minus, spare)) = (half(a), half(b));
        let z = 1.0 - x - y;
        let length = (x * x + y * y + z * z).sqrt();
        let signed = |v: f32, minus: bool| if minus { -v / length } else { v / length };
        ([signed(x, x_minus), signed(y, y_minus), signed(z, z_minus)], spare)
    };
    let (n, _) = direction(bytes[0], bytes[1]);
    let (tangent, left) = direction(bytes[2], bytes[3]);
    pack_normal(n, tangent, !left)
}

/// A normal, a tangent and its sign in the 32 bits the shaders take (`pack_frame`).
pub fn pack_normal(n: [f32; 3], tangent: [f32; 3], sign: bool) -> u32 {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let (mut x, mut y) = (n[0] / sum, n[1] / sum);
    if n[2] < 0.0 {
        (x, y) = ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y));
    }
    let step = |v: f32| ((v + 1.0) / 2.0 * 1023.0 + 0.5) as u32;
    let (x, y) = (step(x), step(y));

    // the angle counts from an axis the shader makes out of the normal it unpacks
    let back = |v: u32| v as f32 / 1023.0 * 2.0 - 1.0;
    let (nx, ny) = (back(x), back(y));
    let nz = 1.0 - nx.abs() - ny.abs();
    let fold = (-nz).clamp(0.0, 1.0);
    let unfold = |v: f32| if v >= 0.0 { v - fold } else { v + fold };
    let (nx, ny) = (unfold(nx), unfold(ny));
    let length = (nx * nx + ny * ny + nz * nz).sqrt();
    let n = [nx / length, ny / length, nz / length];
    let side = if n[2] >= 0.0 { 1.0 } else { -1.0 };
    let r = 1.0 / (side + n[2]);
    let axis = [1.0 - side * n[0] * n[0] * r, -side * n[0] * n[1] * r, -side * n[0]];
    let across = [n[1] * axis[2] - n[2] * axis[1], n[2] * axis[0] - n[0] * axis[2], n[0] * axis[1] - n[1] * axis[0]];
    let mut angle = dot(tangent, axis).clamp(-1.0, 1.0).acos();
    if dot(tangent, across) < 0.0 {
        angle = std::f32::consts::TAU - angle;
    }
    let turn = ((angle / std::f32::consts::TAU * 2047.0 + 0.5) as u32).min(2047);
    u32::from(sign) | turn << 1 | x << 12 | y << 22
}

impl VertexBuffer {
    /// The buffer the way the shaders take it, whatever the age of the model.
    fn for_shaders(mut self) -> Self {
        let Some(f) = self.fields.iter_mut().find(|f| f.semantic.eq_ignore_ascii_case("NORMAL") && f.dxgi == 28) else {
            return self;
        };
        f.dxgi = 42;
        for v in self.data.chunks_exact_mut(self.stride as usize) {
            if let Some(b) = v.get_mut(f.offset as usize..f.offset as usize + 4) {
                b.copy_from_slice(&pack_frame([b[0], b[1], b[2], b[3]]).to_le_bytes());
            }
        }
        self
    }
}

/// The older block with all of a mesh's buffers: a table of vertex buffers, then one of index
/// buffers, 24 bytes an entry, every offset counted from the place that holds it.
fn vbib(b: &[u8]) -> Read<(Vec<VertexBuffer>, Vec<IndexBuffer>)> {
    let u32_at = |at: usize| -> Read<usize> {
        let word = b.get(at..at + 4).ok_or("model: a read past the buffers")?;
        Ok(u32::from_le_bytes(word.try_into().unwrap_or_default()) as usize)
    };
    let entry = |at: usize| -> Read<(usize, usize, &[u8])> {
        let (count, size) = (u32_at(at)?, u32_at(at + 4)?);
        // the lowest flag above the size changes nothing here; the next one is a zstd frame
        if size >> 27 != 0 {
            return Err(format!("model: buffer flags {:#x}, which nothing here reads", size >> 26));
        }
        let size = size & 0x3ff_ffff;
        let from = at + 16 + u32_at(at + 16)?;
        Ok((count, size, b.get(from..from + u32_at(at + 20)?).ok_or("model: a buffer past the end")?))
    };
    let mut vertices = Vec::new();
    for i in 0..u32_at(4)? {
        let at = u32_at(0)? + i * 24;
        let (count, size, raw) = entry(at)?;
        let data =
            if raw.len() == count * size { raw.to_vec() } else { meshopt::decode_vertex_buffer(count, size, raw)? };
        let mut fields = Vec::new();
        for f in 0..u32_at(at + 12)? {
            let f = at + 8 + u32_at(at + 8)? + f * 56;
            let name = b.get(f..f + 32).ok_or("model: a read past the buffers")?;
            fields.push(Field {
                semantic: name.iter().take_while(|c| **c != 0).map(|c| *c as char).collect(),
                index: u32_at(f + 32)? as u32,
                dxgi: u32_at(f + 36)? as u32,
                offset: u32_at(f + 40)? as u32,
            });
        }
        vertices.push(VertexBuffer { stride: size as u32, count, data, fields });
    }
    let mut indices = Vec::new();
    for i in 0..u32_at(12)? {
        let (count, width, raw) = entry(8 + u32_at(8)? + i * 24)?;
        if width != 2 && width != 4 {
            return Err(format!("model: indices of {width} bytes"));
        }
        let data = if raw.len() == count * width {
            raw.to_vec()
        } else {
            let all = meshopt::decode_index_buffer(count, raw)?;
            all.iter().flat_map(|i| i.to_le_bytes().into_iter().take(width)).collect()
        };
        indices.push(IndexBuffer { width, data });
    }
    Ok((vertices, indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a vertex asks for and the mesh does not have: a bone with some weight in it.
    fn lost_bone(mesh: &Mesh, bones: usize) -> bool {
        mesh.vertex_buffers.iter().any(|vb| {
            let field = |name: &str| vb.fields.iter().find(|f| f.semantic.eq_ignore_ascii_case(name));
            let Some(index) = field("BLENDINDICES").filter(|f| f.dxgi == 30) else { return false };
            let weight = field("BLENDWEIGHT").or_else(|| field("BLENDWEIGHTS"));
            vb.data.chunks(vb.stride as usize).take(vb.count).any(|v| {
                (0..4).any(|k| {
                    let used = weight.map_or(k == 0, |w| v[w.offset as usize + k] > 0);
                    let bone = mesh.bones.get(usize::from(v[index.offset as usize + k]));
                    used && bones > 0 && bone.is_none()
                })
            })
        })
    }

    /// The shaders' side of `pack_frame`: the normal, the tangent and the sign out of 32 bits.
    fn unpack_frame(v: u32) -> ([f32; 3], [f32; 3], bool) {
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
        (n, std::array::from_fn(|k| cos * a[k] + sin * b[k]), v & 1 == 1)
    }

    /// Bytes 64 away from the middle are a zero, the middle and the ends are a one.
    #[test]
    fn an_old_normal_and_tangent_survive_the_repacking() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
        let (zero, one, minus_one) = (192, 255, 128);
        // up and down with the tangent along x, then a normal along y with the tangent along -x
        for (bytes, normal, tangent, sign) in [
            ([zero, zero, one, zero], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], true),
            ([64, zero, one, 64], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], false),
            ([zero, one, minus_one, zero], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], true),
        ] {
            let (n, t, s) = unpack_frame(pack_frame(bytes));
            assert!(near(n, normal) && near(t, tangent) && s == sign, "{bytes:?}: {n:?} {t:?} {s}");
        }
    }

    /// Every model of the installed game: `MM_TEST_GAME` names its `game` folder.
    #[test]
    fn models_of_the_game_are_read() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let pak = crate::vpk::Index::open(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let (mut read, mut failed) = (0, std::collections::BTreeMap::<String, (usize, String)>::new());
        for path in pak.paths().filter(|p| p.ends_with(".vmdl_c")) {
            let mut note = |what: String| failed.entry(what).or_insert((0, path.to_string())).0 += 1;
            let model = match Model::read(&pak.read(path).unwrap().unwrap()) {
                Ok(m) => m,
                Err(e) => {
                    note(e);
                    continue;
                }
            };
            read += 1;
            for mesh in &model.meshes {
                let short = mesh.draws.iter().any(|d| {
                    let end = (d.first_index + d.index_count) as usize;
                    mesh.index_buffers.get(d.index_buffer).is_none_or(|ib| end * ib.width > ib.data.len())
                });
                if short {
                    note("a draw past its indices".into());
                }
                if lost_bone(mesh, model.bones.len()) {
                    note("a bone nobody has".into());
                }
            }
        }
        println!("{read} models read, not read: {failed:#?}");
        assert!(read > 10_000 && failed.is_empty());
    }

    #[test]
    fn a_mesh_without_weights_hangs_on_the_only_bone() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let bone = Bone { name: "shield_2".into(), parent: None, position: [13.0, 91.0, 102.0], rotation: [0.0, 0.0, half, half] };
        let still = || Mesh { bones: vec![None], ..Mesh::default() };
        let mut model = Model { bones: vec![bone.clone()], meshes: vec![still()], ..Model::default() };
        model.hang_on_the_only_bone();
        assert_eq!(model.meshes[0].bones, [Some(0)]);
        // a point 5 along the bone's x, which looks along the model's y
        let m = model.meshes[0].inverse_bind[0].unwrap();
        let at: [f32; 3] = std::array::from_fn(|r| m[r * 4] * 13.0 + m[r * 4 + 1] * 96.0 + m[r * 4 + 2] * 102.0 + m[r * 4 + 3]);
        assert!(at.iter().zip([5.0, 0.0, 0.0]).all(|(a, b)| (a - b).abs() < 1e-4), "{at:?}");
        // which of two it would be nobody says
        let mut model = Model { bones: vec![bone.clone(), bone], meshes: vec![still()], ..Model::default() };
        model.hang_on_the_only_bone();
        assert_eq!(model.meshes[0].bones, [None]);
    }

    #[test]
    fn body_groups_parse_choices_and_skip_invalid_entries() {
        let names: Vec<Node> = [
            "rock04_@0_#&empty",
            "rock04_@1_#&rock_04",
            "rock05_@0_#&empty",
            "rock05_@1_#&rock_05",
            "coin_@0_@0_#&c1",
            "coin_@1_@0_#&c2",
            "malformed",
            "huge_@99_#&ignored",
        ]
        .into_iter()
        .map(|s| Node::new(Value::Str(s.into())))
        .collect();
        let got = super::body_groups(&names);
        assert_eq!(
            got,
            vec![
                BodyGroup { mask: 0x3, choices: vec![0x1, 0x2] },
                BodyGroup { mask: 0xc, choices: vec![0x4, 0x8] },
                BodyGroup { mask: 0x30, choices: vec![0x10, 0x20] },
            ]
        );
    }
}
