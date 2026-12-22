//! The map's skinned props (the shopkeepers) stood in their idle's first frame. The toolchain's
//! export of the world draws a skinned model in its bind pose, arms out, and the light copy keeps
//! no bones; the game plays the entity's `DefaultAnim` (`idle`). So each such model is exported
//! once more on its own with its animations, the idle's first frame turned into one matrix a joint
//! (the joint's place in the frame after its inverse bind, in the mesh's own space), and the map's
//! copies of the model have their corners moved by their joints' weights before the bones go.

use std::collections::BTreeMap;

use serde_json::{json, Value};

/// A model's frame: each joint of its skin, in the skin's order, by name with the matrix
/// (column-major) that moves a bind-pose corner of the mesh to where the frame puts it, in the
/// mesh's own space.
pub type Pose = Vec<(String, [f64; 16])>;

type M4 = [f64; 16];

/// A node's translation, rotation, scale, and its matrix when it has one and no key moved it.
type Part = ([f64; 3], [f64; 4], [f64; 3], Option<M4>);

const IDENTITY: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

/// The inverse of an affine matrix, identity when it has none.
fn inverse(m: &M4) -> M4 {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    if det.abs() < 1e-12 {
        return IDENTITY;
    }
    let mut i = [0.0; 16];
    let cof = [
        [a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1), a(0, 2) * a(2, 1) - a(0, 1) * a(2, 2), a(0, 1) * a(1, 2) - a(0, 2) * a(1, 1)],
        [a(1, 2) * a(2, 0) - a(1, 0) * a(2, 2), a(0, 0) * a(2, 2) - a(0, 2) * a(2, 0), a(0, 2) * a(1, 0) - a(0, 0) * a(1, 2)],
        [a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0), a(0, 1) * a(2, 0) - a(0, 0) * a(2, 1), a(0, 0) * a(1, 1) - a(0, 1) * a(1, 0)],
    ];
    for (r, row) in cof.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            i[c * 4 + r] = v / det;
        }
    }
    for r in 0..3 {
        i[12 + r] = -(0..3).map(|k| i[k * 4 + r] * m[12 + k]).sum::<f64>();
    }
    i[15] = 1.0;
    i
}

/// Translation, rotation (x, y, z, w) and scale as one matrix.
fn trs(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> M4 {
    let [x, y, z, w] = q;
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = IDENTITY;
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] = r[row][c] * s[c];
        }
    }
    m[12..15].copy_from_slice(&t);
    m
}

fn numbers(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

/// The floats of an accessor (5126 only), `width` a element; None for any other kind.
fn floats(json: &Value, bin: &[u8], accessor: usize, width: usize) -> Option<Vec<f64>> {
    let acc = json.pointer(&format!("/accessors/{accessor}"))?;
    if acc.get("componentType").and_then(Value::as_u64) != Some(5126) {
        return None;
    }
    let view = json.pointer(&format!("/bufferViews/{}", acc.get("bufferView")?.as_u64()?))?;
    let count = acc.get("count")?.as_u64()? as usize;
    let start = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = view.get("byteStride").and_then(Value::as_u64).map_or(width * 4, |s| s as usize);
    let mut out = Vec::with_capacity(count * width);
    for i in 0..count {
        for k in 0..width {
            let at = start + i * stride + k * 4;
            out.push(f32::from_le_bytes(bin.get(at..at + 4)?.try_into().ok()?) as f64);
        }
    }
    Some(out)
}

/// The whole numbers of an accessor (bytes or shorts, or floats taken as they are), `width` an
/// element, normalised to 0-1 when the accessor says so.
fn values(json: &Value, bin: &[u8], accessor: usize, width: usize) -> Option<Vec<f64>> {
    let acc = json.pointer(&format!("/accessors/{accessor}"))?;
    let kind = acc.get("componentType").and_then(Value::as_u64)?;
    if kind == 5126 {
        return floats(json, bin, accessor, width);
    }
    let size = match kind {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        _ => return None,
    };
    let norm = acc.get("normalized").and_then(Value::as_bool).unwrap_or(false);
    let view = json.pointer(&format!("/bufferViews/{}", acc.get("bufferView")?.as_u64()?))?;
    let count = acc.get("count")?.as_u64()? as usize;
    let start = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = view.get("byteStride").and_then(Value::as_u64).map_or(width * size, |s| s as usize);
    let mut out = Vec::with_capacity(count * width);
    for i in 0..count {
        for k in 0..width {
            let at = start + i * stride + k * size;
            let b = bin.get(at..at + size)?;
            let (v, top) = match size {
                1 => (b[0] as f64, 255.0),
                2 => (u16::from_le_bytes([b[0], b[1]]) as f64, 65535.0),
                _ => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, u32::MAX as f64),
            };
            out.push(if norm { v / top } else { v });
        }
    }
    Some(out)
}

/// The animation a model stands in for its entity's `DefaultAnim`: the one of that name, else the
/// first whose name holds it (the fountain's shopkeeper's `idle` is `shopkeeper_ftn_idle_loop`),
/// else the first.
fn chosen(json: &Value, want: &str) -> Option<usize> {
    let names: Vec<String> = json
        .get("animations")
        .and_then(Value::as_array)?
        .iter()
        .map(|a| a.get("name").and_then(Value::as_str).unwrap_or("").to_lowercase())
        .collect();
    let want = want.to_lowercase();
    names
        .iter()
        .position(|n| *n == want)
        .or_else(|| names.iter().position(|n| !want.is_empty() && n.contains(&want)))
        .or((!names.is_empty()).then_some(0))
}

/// A model's frame (Pose) from its own export with animations (`glb`): the first frame of the
/// animation `want` picks (chosen), its joints by name, in the space of the mesh its skin dresses.
/// None for a model with no skin or animation.
pub fn idle_pose(glb: &[u8], want: &str) -> Option<Pose> {
    let (json, bin) = crate::glb_embed::read_glb(glb).ok()?;
    let nodes = json.get("nodes").and_then(Value::as_array)?;
    // each node's own matrix, then the animation's first keys over it
    let mut parts: Vec<Part> = nodes
        .iter()
        .map(|n| {
            let m = numbers(n.get("matrix"));
            let t = numbers(n.get("translation"));
            let r = numbers(n.get("rotation"));
            let s = numbers(n.get("scale"));
            (
                if t.len() == 3 { [t[0], t[1], t[2]] } else { [0.0; 3] },
                if r.len() == 4 { [r[0], r[1], r[2], r[3]] } else { [0.0, 0.0, 0.0, 1.0] },
                if s.len() == 3 { [s[0], s[1], s[2]] } else { [1.0; 3] },
                (m.len() == 16).then(|| std::array::from_fn(|i| m[i])),
            )
        })
        .collect();
    let anim = json.pointer(&format!("/animations/{}", chosen(&json, want)?))?;
    let samplers = anim.get("samplers").and_then(Value::as_array)?;
    for ch in anim.get("channels").and_then(Value::as_array)? {
        let (Some(node), Some(path)) =
            (ch.pointer("/target/node").and_then(Value::as_u64), ch.pointer("/target/path").and_then(Value::as_str))
        else {
            continue;
        };
        let Some(out) = ch.get("sampler").and_then(Value::as_u64).and_then(|s| samplers.get(s as usize)) else { continue };
        let Some(out) = out.get("output").and_then(Value::as_u64) else { continue };
        let Some(part) = parts.get_mut(node as usize) else { continue };
        match path {
            "translation" => {
                if let Some(v) = floats(&json, &bin, out as usize, 3).filter(|v| v.len() >= 3) {
                    part.0 = [v[0], v[1], v[2]];
                    part.3 = None;
                }
            }
            "rotation" => {
                if let Some(v) = floats(&json, &bin, out as usize, 4).filter(|v| v.len() >= 4) {
                    part.1 = [v[0], v[1], v[2], v[3]];
                    part.3 = None;
                }
            }
            "scale" => {
                if let Some(v) = floats(&json, &bin, out as usize, 3).filter(|v| v.len() >= 3) {
                    part.2 = [v[0], v[1], v[2]];
                    part.3 = None;
                }
            }
            _ => {}
        }
    }
    let local: Vec<M4> = parts.iter().map(|(t, r, s, m)| m.unwrap_or_else(|| trs(*t, *r, *s))).collect();
    // each node's place in the scene, down from the scenes' roots
    let mut world: Vec<Option<M4>> = vec![None; nodes.len()];
    let mut stack: Vec<(usize, M4)> = json
        .get("scenes")
        .and_then(Value::as_array)
        .map(|s| s.iter().flat_map(|s| numbers(s.get("nodes"))).map(|n| (n as usize, IDENTITY)).collect())
        .unwrap_or_default();
    while let Some((n, parent)) = stack.pop() {
        if n >= nodes.len() || world[n].is_some() {
            continue;
        }
        let w = mul(&parent, &local[n]);
        world[n] = Some(w);
        for c in numbers(nodes[n].get("children")) {
            stack.push((c as usize, w));
        }
    }
    let (dressed, skin) = nodes.iter().enumerate().find_map(|(i, n)| Some((i, n.get("skin")?.as_u64()? as usize)))?;
    let skin = json.pointer(&format!("/skins/{skin}"))?;
    let joints = numbers(skin.get("joints"));
    let binds = skin
        .get("inverseBindMatrices")
        .and_then(Value::as_u64)
        .and_then(|a| floats(&json, &bin, a as usize, 16))
        .unwrap_or_default();
    let into_mesh = inverse(&world[dressed].unwrap_or(IDENTITY));
    let mut pose = Pose::new();
    for (k, j) in joints.iter().enumerate() {
        let j = *j as usize;
        let name = nodes.get(j).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or("").to_string();
        let bind: M4 = binds.get(k * 16..k * 16 + 16).map_or(IDENTITY, |b| std::array::from_fn(|i| b[i]));
        pose.push((name, mul(&into_mesh, &mul(&world[j].unwrap_or(IDENTITY), &bind))));
    }
    Some(pose)
}

/// The models whose copies the map draws skinned, by file name without `.vmdl` (the part of a
/// node's name before its first dot).
pub fn skinned_models(json: &Value) -> Vec<String> {
    let mut out: Vec<String> = json
        .get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter(|n| n.get("skin").is_some() && n.get("mesh").is_some())
                .filter_map(|n| n.get("name").and_then(Value::as_str))
                .map(|n| n.split('.').next().unwrap_or(n).to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out.dedup();
    out
}

/// A node's own matrix: its `matrix`, else its translation, rotation and scale.
fn own(n: &Value) -> M4 {
    let m = numbers(n.get("matrix"));
    if m.len() == 16 {
        return std::array::from_fn(|i| m[i]);
    }
    let t = numbers(n.get("translation"));
    let r = numbers(n.get("rotation"));
    let s = numbers(n.get("scale"));
    trs(
        if t.len() == 3 { [t[0], t[1], t[2]] } else { [0.0; 3] },
        if r.len() == 4 { [r[0], r[1], r[2], r[3]] } else { [0.0, 0.0, 0.0, 1.0] },
        if s.len() == 3 { [s[0], s[1], s[2]] } else { [1.0; 3] },
    )
}

/// Each skinned copy of the map stood where its skeleton stands, and in its frame when `poses`
/// has one for its model. The toolchain places a skinned copy by its bones (the node over its
/// root joint holds the copy's place) and gives the mesh's node none, as glTF's skinning wants;
/// the light copy keeps no bones, so the mesh's node takes the skeleton's place. A model with a
/// frame has its mesh's corners and normals moved by their joints' weights (matched to the frame's
/// joints by name), written as new accessors at the end of `bin`; a mesh shared by copies of one
/// model is moved once. Returns how many meshes moved.
pub fn pose_nodes(json: &mut Value, bin: &mut Vec<u8>, poses: &BTreeMap<String, Pose>) -> usize {
    let nodes = json.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in numbers(n.get("children")) {
            if let Some(p) = parent.get_mut(c as usize) {
                *p = Some(i);
            }
        }
    }
    let world = |mut i: usize| -> M4 {
        let mut m = own(&nodes[i]);
        let mut hops = 0;
        while let Some(p) = parent[i] {
            m = mul(&own(&nodes[p]), &m);
            i = p;
            hops += 1;
            if hops > nodes.len() {
                break;
            }
        }
        m
    };
    let mut moved: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        let (Some(mesh), Some(skin), Some(name)) = (
            n.get("mesh").and_then(Value::as_u64).map(|m| m as usize),
            n.get("skin").and_then(Value::as_u64),
            n.get("name").and_then(Value::as_str),
        ) else {
            continue;
        };
        // the copy's place: the node over its skeleton's top joint, put under the mesh node's parent
        let joint_list = numbers(json.pointer(&format!("/skins/{skin}/joints")));
        if let Some(&first) = joint_list.first() {
            let mut top = first as usize;
            while let Some(p) = parent.get(top).copied().flatten() {
                if !joint_list.contains(&(p as f64)) {
                    break;
                }
                top = p;
            }
            let place = parent.get(top).copied().flatten().map_or(IDENTITY, &world);
            let over = parent[i].map_or(IDENTITY, &world);
            if let Some(o) = json["nodes"][i].as_object_mut() {
                for k in ["translation", "rotation", "scale"] {
                    o.remove(k);
                }
                o.insert("matrix".into(), json!(mul(&inverse(&over), &place)));
            }
        }
        let Some(pose) = poses.get(&name.split('.').next().unwrap_or(name).to_lowercase()) else { continue };
        if let Some(&done) = moved.get(&mesh) {
            json["nodes"][i]["mesh"] = json!(done);
            continue;
        }
        // the skin's joints as the frame's matrices by name, a joint the frame lacks left where it
        // binds; by order when no name meets
        let names: Vec<&str> = numbers(json.pointer(&format!("/skins/{skin}/joints")))
            .iter()
            .map(|j| nodes.get(*j as usize).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or(""))
            .collect();
        let by_name: BTreeMap<&str, &M4> = pose.iter().map(|(n, m)| (n.as_str(), m)).collect();
        let joints: Vec<M4> = if names.iter().any(|n| by_name.contains_key(n)) {
            names.iter().map(|n| by_name.get(n).map_or(IDENTITY, |m| **m)).collect()
        } else if names.len() == pose.len() {
            pose.iter().map(|(_, m)| *m).collect()
        } else {
            continue;
        };
        let mut copy = json["meshes"][mesh].clone();
        let count = copy.get("primitives").and_then(Value::as_array).map_or(0, Vec::len);
        for p in 0..count {
            let attr = |k: &str| copy.pointer(&format!("/primitives/{p}/attributes/{k}")).and_then(Value::as_u64).map(|a| a as usize);
            let (Some(pos), Some(js), Some(ws)) = (attr("POSITION"), attr("JOINTS_0"), attr("WEIGHTS_0")) else { continue };
            let (Some(points), Some(which), Some(weights)) =
                (floats(json, bin, pos, 3), values(json, bin, js, 4), values(json, bin, ws, 4))
            else {
                continue;
            };
            let normals = attr("NORMAL").and_then(|a| floats(json, bin, a, 3));
            let corners = points.len() / 3;
            let mut out_p = Vec::with_capacity(points.len());
            let mut out_n = Vec::with_capacity(points.len());
            for c in 0..corners {
                let mut m = [0.0; 16];
                let mut total = 0.0;
                for k in 0..4 {
                    let w = weights.get(c * 4 + k).copied().unwrap_or(0.0);
                    let Some(j) = which.get(c * 4 + k).and_then(|j| joints.get(*j as usize)) else { continue };
                    if w > 0.0 {
                        for (a, b) in m.iter_mut().zip(j) {
                            *a += w * b;
                        }
                        total += w;
                    }
                }
                if total <= 0.0 {
                    m = IDENTITY;
                } else {
                    m.iter_mut().for_each(|v| *v /= total);
                }
                let v = [points[c * 3], points[c * 3 + 1], points[c * 3 + 2]];
                out_p.extend((0..3).map(|r| m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r]));
                if let Some(ns) = &normals {
                    let n = [ns[c * 3], ns[c * 3 + 1], ns[c * 3 + 2]];
                    let t: Vec<f64> = (0..3).map(|r| m[r] * n[0] + m[4 + r] * n[1] + m[8 + r] * n[2]).collect();
                    let l = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt().max(1e-9);
                    out_n.extend(t.iter().map(|v| v / l));
                }
            }
            let mut put = |json: &mut Value, values: &[f64], bounds: bool| -> usize {
                while !bin.len().is_multiple_of(4) {
                    bin.push(0);
                }
                let offset = bin.len();
                bin.extend(values.iter().flat_map(|v| (*v as f32).to_le_bytes()));
                let views = json.as_object_mut().and_then(|o| o.entry("bufferViews").or_insert_with(|| json!([])).as_array_mut());
                let Some(views) = views else { return 0 };
                views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": values.len() * 4 }));
                let view = views.len() - 1;
                let mut acc = json!({ "bufferView": view, "componentType": 5126, "count": values.len() / 3, "type": "VEC3" });
                if bounds {
                    let lo: Vec<f64> = (0..3).map(|k| values.iter().skip(k).step_by(3).copied().fold(f64::MAX, f64::min)).collect();
                    let hi: Vec<f64> = (0..3).map(|k| values.iter().skip(k).step_by(3).copied().fold(f64::MIN, f64::max)).collect();
                    acc["min"] = json!(lo);
                    acc["max"] = json!(hi);
                }
                let list = json.as_object_mut().and_then(|o| o.entry("accessors").or_insert_with(|| json!([])).as_array_mut());
                match list {
                    Some(l) => {
                        l.push(acc);
                        l.len() - 1
                    }
                    None => 0,
                }
            };
            let p_at = put(json, &out_p, true);
            copy["primitives"][p]["attributes"]["POSITION"] = json!(p_at);
            if normals.is_some() {
                let n_at = put(json, &out_n, false);
                copy["primitives"][p]["attributes"]["NORMAL"] = json!(n_at);
            }
        }
        let list = json.as_object_mut().and_then(|o| o.get_mut("meshes")).and_then(Value::as_array_mut);
        let Some(list) = list else { continue };
        list.push(copy);
        let at = list.len() - 1;
        moved.insert(mesh, at);
        json["nodes"][i]["mesh"] = json!(at);
    }
    if let Some(b) = json.pointer_mut("/buffers/0") {
        b["byteLength"] = json!(bin.len());
    }
    moved.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats_bin(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    /// One corner bound to a joint the idle turns a quarter about z stands where the turn puts it.
    #[test]
    fn a_skinned_corner_stands_where_its_joints_frame_puts_it() {
        let mut bin = floats_bin(&[1.0, 0.0, 0.0]);
        bin.extend([0u8, 0, 0, 0]);
        bin.extend(floats_bin(&[1.0, 0.0, 0.0, 0.0]));
        let mut json = json!({
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 12 },
                { "buffer": 0, "byteOffset": 12, "byteLength": 4 },
                { "buffer": 0, "byteOffset": 16, "byteLength": 16 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 1, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5121, "count": 1, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5126, "count": 1, "type": "VEC4" }
            ],
            "meshes": [{ "name": "keeper", "primitives": [{ "attributes": { "POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2 } }] }],
            "skins": [{ "joints": [1] }],
            "nodes": [
                { "name": "keeper.keeper_model", "mesh": 0, "skin": 0 },
                { "name": "Root0_JNT" }
            ]
        });
        let quarter = trs([0.0, 0.0, 0.0], [0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2], [1.0; 3]);
        let poses = BTreeMap::from([("keeper".to_string(), vec![("Root0_JNT".to_string(), quarter)])]);
        assert_eq!(pose_nodes(&mut json, &mut bin, &poses), 1);
        let mesh = json["nodes"][0]["mesh"].as_u64().unwrap() as usize;
        let at = json["meshes"][mesh]["primitives"][0]["attributes"]["POSITION"].as_u64().unwrap() as usize;
        let p = floats(&json, &bin, at, 3).unwrap();
        assert!((p[0]).abs() < 1e-6 && (p[1] - 1.0).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn the_idle_is_the_clip_that_names_it() {
        let json = json!({ "animations": [{ "name": "look_around" }, { "name": "shopkeeper_ftn_idle_loop" }] });
        assert_eq!(chosen(&json, "idle"), Some(1));
        assert_eq!(chosen(&json, "run"), Some(0));
    }
}
