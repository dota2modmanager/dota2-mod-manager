//! The trees and props of the map's world layers, put into the 3D view's copy of the map. The
//! toolchain's export of the world takes the entities of `default_ents` only, and the map keeps
//! some of its trees in the layers of the two bases (`world_layer_radiant_base`: 103 trees round
//! the Radiant's base, `world_layer_dire_base`: 77 round the Dire's), which the game shows from the
//! start: without them the bases stood in clearings, their fireflies flying over bare ground.
//!
//! Each copy is made of a copy of the same model the export already has (the same model, skin and
//! tint, so the same meshes and materials), placed by its entity. The export places every entity's
//! model by the entity's own transform in the window's axes: x the game's y, y its z, z its x, in
//! metres (checked on all 2206 trees of the default map, 2026-12-02).

use crate::kv3;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const INCH: f64 = 0.0254;
/// The entities placed with a model whose copies the layers bring.
const CLASSES: [&str; 2] = ["ent_dota_tree", "prop_dynamic_clientside"];

/// One entity with a model: its model's path and its file name without `.vmdl`, whether it is a tree or prop a
/// layer brings (CLASSES), its skin and tint (0-255 sRGB), its place (inches), turn (pitch, yaw,
/// roll in degrees) and size.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub model: String,
    pub stem: String,
    pub copied: bool,
    pub skin: i64,
    pub tint: [i64; 3],
    pub at: [f64; 3],
    pub turn: [f64; 3],
    pub size: [f64; 3],
}

fn number(kv: &kv3::Block, n: &kv3::Node) -> Option<f64> {
    match &n.value {
        kv3::Value::Str(s) => s.trim().parse().ok(),
        _ => kv.number_of(n),
    }
}

fn numbers(kv: &kv3::Block, n: Option<&kv3::Node>) -> Vec<f64> {
    match n.map(|n| &n.value) {
        Some(kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
        Some(kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
        _ => Vec::new(),
    }
}

/// The entities with a model in each lump, by the lump's name (`default_ents`, `world_layer_...`).
pub fn placed(lumps: &[Vec<u8>]) -> BTreeMap<String, Vec<Placed>> {
    let mut out: BTreeMap<String, Vec<Placed>> = BTreeMap::new();
    for file in lumps {
        let Ok(data) = crate::resource::data(file, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        let name = kv.root.get("m_name").and_then(kv3::Node::as_str).unwrap_or_default().to_string();
        let list = out.entry(name).or_default();
        for e in kv.root.get("m_entityKeyValues").map(|n| n.items()).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            let copied = v.get("classname").and_then(kv3::Node::as_str).is_some_and(|c| CLASSES.contains(&c));
            let Some(model) = v.get("model").and_then(kv3::Node::as_str) else { continue };
            let model = model.trim_start_matches("resource_name:").trim();
            let file = model.rsplit('/').next().unwrap_or(model);
            let Some(stem) = file.strip_suffix(".vmdl").filter(|s| !s.is_empty()) else { continue };
            let at = numbers(&kv, v.get("origin"));
            if at.len() < 3 {
                continue;
            }
            let turn = numbers(&kv, v.get("angles"));
            let size = numbers(&kv, v.get("scales"));
            let tint = numbers(&kv, v.get("rendercolor"));
            list.push(Placed {
                model: model.to_lowercase(),
                stem: stem.to_lowercase(),
                copied,
                skin: v.get("skin").and_then(|n| number(&kv, n)).unwrap_or(0.0) as i64,
                tint: if tint.len() >= 3 { [tint[0] as i64, tint[1] as i64, tint[2] as i64] } else { [255; 3] },
                at: [at[0], at[1], at[2]],
                turn: if turn.len() >= 3 { [turn[0], turn[1], turn[2]] } else { [0.0; 3] },
                size: if size.len() >= 3 { [size[0], size[1], size[2]] } else { [1.0; 3] },
            });
        }
    }
    out
}

type M4 = [f64; 16];

/// Column-major a × b.
fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

/// The inverse of an affine matrix (column-major), or None when it has none.
fn inverse(m: &M4) -> Option<M4> {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    if det.abs() < 1e-12 {
        return None;
    }
    let mut i = [0.0; 16];
    let set = |i: &mut M4, r: usize, c: usize, v: f64| i[c * 4 + r] = v / det;
    set(&mut i, 0, 0, a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1));
    set(&mut i, 0, 1, a(0, 2) * a(2, 1) - a(0, 1) * a(2, 2));
    set(&mut i, 0, 2, a(0, 1) * a(1, 2) - a(0, 2) * a(1, 1));
    set(&mut i, 1, 0, a(1, 2) * a(2, 0) - a(1, 0) * a(2, 2));
    set(&mut i, 1, 1, a(0, 0) * a(2, 2) - a(0, 2) * a(2, 0));
    set(&mut i, 1, 2, a(0, 2) * a(1, 0) - a(0, 0) * a(1, 2));
    set(&mut i, 2, 0, a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    set(&mut i, 2, 1, a(0, 1) * a(2, 0) - a(0, 0) * a(2, 1));
    set(&mut i, 2, 2, a(0, 0) * a(1, 1) - a(0, 1) * a(1, 0));
    for r in 0..3 {
        i[12 + r] = -(0..3).map(|k| i[k * 4 + r] * m[12 + k]).sum::<f64>();
    }
    i[15] = 1.0;
    Some(i)
}

/// Where the export puts an entity's model: the game's axes to the window's (x its y, y its z, z
/// its x, inches to metres) after the entity's own place, turn (yaw about z, then pitch, then
/// roll, as Source turns) and size, in the model's space turned the same way.
pub fn placement(p: &Placed) -> M4 {
    let [pitch, yaw, roll] = p.turn.map(f64::to_radians);
    let (sp, cp, sy, cy, sr, cr) = (pitch.sin(), pitch.cos(), yaw.sin(), yaw.cos(), roll.sin(), roll.cos());
    // Rz(yaw) · Ry(pitch) · Rx(roll), rows
    let r = [
        [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
        [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
        [-sp, cp * sr, cp * cr],
    ];
    // the game's own matrix (column-major), size then turn then place
    let mut g = [0.0; 16];
    for c in 0..3 {
        for row in 0..3 {
            g[c * 4 + row] = r[row][c] * p.size[c];
        }
    }
    g[12..15].copy_from_slice(&p.at);
    g[15] = 1.0;
    // A: game to window; A⁻¹ back
    let a: M4 = [0.0, 0.0, INCH, 0.0, INCH, 0.0, 0.0, 0.0, 0.0, INCH, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let back: M4 =
        [0.0, 1.0 / INCH, 0.0, 0.0, 0.0, 0.0, 1.0 / INCH, 0.0, 1.0 / INCH, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    mul(&mul(&a, &g), &back)
}

/// A node's matrix (column-major), when the export gave it one.
fn matrix_of(n: &Value) -> Option<M4> {
    let m = n.get("matrix")?.as_array()?;
    let v: Vec<f64> = m.iter().filter_map(Value::as_f64).collect();
    v.try_into().ok()
}

/// The copies of the world layers in `layers`' entities added to the export's `json`: each made of
/// the nodes the export made for an entity of the same model in `defaults` (same skin and tint when
/// one is there, else same skin, else the model in its own materials, which undressed() then
/// names, else the model), placed where the layer's entity stands. How many
/// entities got a copy.
pub fn add_layer_copies(json: &mut Value, defaults: &[Placed], layers: &[Placed]) -> usize {
    let Some(nodes) = json.get("nodes").and_then(Value::as_array) else { return 0 };
    let by_place = places(nodes);
    // per model: its nodes, each as its node and its matrix in the entity's space
    type Template = Vec<(Value, M4)>;
    let mut templates: HashMap<String, Template> = HashMap::new();
    for p in defaults {
        let keys = [format!("{}|{}|{:?}", p.stem, p.skin, p.tint), format!("{}|{}", p.stem, p.skin), p.stem.clone()];
        if keys.iter().all(|k| templates.contains_key(k)) {
            continue;
        }
        let Some(back) = inverse(&placement(p)) else { continue };
        let prefix = format!("{}.", p.stem);
        let parts: Template = by_place
            .get(&(p.at[0].round() as i64, p.at[1].round() as i64))
            .into_iter()
            .flatten()
            .filter_map(|&i| {
                let n = &nodes[i];
                let name = n.get("name").and_then(Value::as_str)?.to_lowercase();
                if !name.starts_with(&prefix) {
                    return None;
                }
                let local = mul(&back, &matrix_of(n)?);
                let mut copy = n.clone();
                copy.as_object_mut()?.remove("matrix");
                Some((copy, local))
            })
            .collect();
        if parts.is_empty() {
            continue;
        }
        for k in keys {
            templates.entry(k).or_insert_with(|| parts.clone());
        }
    }
    let mut added: Vec<Value> = Vec::new();
    let mut n = 0;
    for p in layers {
        let keys = [
            format!("{}|{}|{:?}", p.stem, p.skin, p.tint),
            format!("{}|{}", p.stem, p.skin),
            format!("{}|0", p.stem),
            p.stem.clone(),
        ];
        let Some(parts) = keys.iter().find_map(|k| templates.get(k)) else { continue };
        // a copy is not made twice: an export that took the layers in already has the entity
        let had = by_place.get(&(p.at[0].round() as i64, p.at[1].round() as i64)).is_some_and(|l| {
            l.iter().any(|&i| {
                nodes[i]
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.to_lowercase().starts_with(&format!("{}.", p.stem)))
            })
        });
        if had {
            continue;
        }
        let place = placement(p);
        for (node, local) in parts {
            let mut copy = node.clone();
            if let Some(o) = copy.as_object_mut() {
                o.insert("matrix".into(), json!(mul(&place, local).map(|x| (x * 1e6).round() / 1e6)));
                // the copy wears its own entity's tint, not the one of the entity it was made from
                let tinted = p.tint != [255; 3] || o.get("extras").is_some_and(|e| e.get("tint").is_some());
                if tinted {
                    if let Some(e) = o.entry("extras").or_insert_with(|| json!({})).as_object_mut() {
                        e.insert("tint".into(), json!(once(p.tint).map(|c| (c * 10000.0).round() / 10000.0)));
                    }
                }
            }
            added.push(copy);
        }
        n += 1;
    }
    if added.is_empty() {
        return n;
    }
    let first = nodes.len();
    let count = added.len();
    if let Some(list) = json.get_mut("nodes").and_then(Value::as_array_mut) {
        list.extend(added);
    }
    let scene = json.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
    if let Some(roots) = json
        .get_mut("scenes")
        .and_then(|s| s.get_mut(scene))
        .and_then(|s| s.get_mut("nodes"))
        .and_then(Value::as_array_mut)
    {
        roots.extend((first..first + count).map(|i| json!(i)));
    }
    n
}

/// The map's entities whose models the layers may copy, and those of the layers it starts with on.
fn parted(all: &BTreeMap<String, Vec<Placed>>, hidden: &BTreeSet<String>) -> (Vec<Placed>, Vec<Placed>) {
    let copied = |v: &Vec<Placed>| v.iter().filter(|p| p.copied).cloned().collect::<Vec<_>>();
    let defaults = all.iter().filter(|(k, _)| !k.starts_with("world_layer_")).flat_map(|(_, v)| copied(v)).collect();
    let layers = all
        .iter()
        .filter(|(k, _)| k.starts_with("world_layer_") && !hidden.contains(*k))
        .flat_map(|(_, v)| copied(v))
        .collect();
    (defaults, layers)
}

/// The shown layers' entities in a material set no default entity of their model wears, so there
/// is no copy to take it from: add_layer_copies gives them the model in its own materials, and the
/// caller dresses them (map_swaps.rs). The plum blossoms by the Radiant's barracks stood green.
pub fn undressed(lumps: &[Vec<u8>], hidden: &BTreeSet<String>) -> Vec<Placed> {
    let (defaults, mut layers) = parted(&placed(lumps), hidden);
    let worn: BTreeSet<(&str, i64)> = defaults.iter().map(|p| (p.stem.as_str(), p.skin)).collect();
    layers.retain(|p| p.skin > 0 && !worn.contains(&(p.stem.as_str(), p.skin)));
    layers
}

/// The copies of the world layers the map starts with on (every `world_layer_...` lump not in
/// `hidden`) added to the export's `json`, from the map's entity `lumps`. How many entities.
pub fn add_layers(json: &mut Value, lumps: &[Vec<u8>], hidden: &BTreeSet<String>) -> usize {
    let all = placed(lumps);
    let defaults: Vec<Placed> =
        all.iter().filter(|(k, _)| !k.starts_with("world_layer_")).flat_map(|(_, v)| v.clone()).collect();
    // the entities' tints first, so the layers' copies take the mended materials
    entity_tints(json, &defaults);
    let (defaults, layers) = parted(&all, hidden);
    add_layer_copies(json, &defaults, &layers)
}

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The tint an entity's copy wears, linear: its `rendercolor` (0-255 sRGB) taken once.
fn once(tint: [i64; 3]) -> [f64; 3] {
    tint.map(|c| to_linear(c as f64 / 255.0))
}

/// Each tinted entity's copy given its own tint (`tint` in its nodes' extras, which the window
/// lays per copy), and the export's colours of the materials an entity's model wears made the
/// entity's tint once linear. The export takes an entity's `rendercolor` (0-255 sRGB) to linear
/// light twice: the Dire's towers, barracks and throne (65 78 63 to 79 96 78, which the game's
/// shader takes to 0.05 to 0.11 of light) came out at 0.004 to 0.013, black, and every tinted tree
/// darker than the game's. It also gives every copy of a model one material in one entity's tint:
/// TI10 Sanctum's 1300 cypresses in three greens and its birches from green to gold all wore one
/// dark green. A copy of a model whose material carries a colour gets its entity's tint even when
/// that is white. A scene object's tint (map_scene.rs) is taken once, as the game does. How many
/// materials were mended.
pub fn entity_tints(json: &mut Value, entities: &[Placed]) -> usize {
    let Some(nodes) = json.get("nodes").and_then(Value::as_array) else { return 0 };
    let by_place = places(nodes);
    let factor = |json: &Value, m: u64| -> Option<[f64; 3]> {
        let f = json.pointer(&format!("/materials/{m}/pbrMetallicRoughness/baseColorFactor"))?.as_array()?;
        let c: Vec<f64> = f.iter().take(3).filter_map(Value::as_f64).collect();
        c.try_into().ok()
    };
    // each entity's nodes with the materials they wear, and its tint
    let mut copies: Vec<(usize, [f64; 3])> = Vec::new();
    let mut want: HashMap<usize, Vec<[f64; 3]>> = HashMap::new();
    for p in entities {
        let once = once(p.tint);
        let prefix = format!("{}.", p.stem);
        for &i in by_place.get(&(p.at[0].round() as i64, p.at[1].round() as i64)).into_iter().flatten() {
            let n = &nodes[i];
            if !n.get("name").and_then(Value::as_str).is_some_and(|s| s.to_lowercase().starts_with(&prefix)) {
                continue;
            }
            let Some(mesh) = n.get("mesh").and_then(Value::as_u64) else { continue };
            let mats: Vec<u64> = json
                .pointer(&format!("/meshes/{mesh}/primitives"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|prim| prim.get("material").and_then(Value::as_u64))
                .collect();
            let coloured =
                mats.iter().any(|&m| factor(json, m).is_some_and(|f| f.iter().any(|c| (c - 1.0).abs() > 1e-3)));
            if p.tint != [255; 3] || coloured {
                copies.push((i, once));
            }
            if p.tint != [255; 3] {
                for m in mats {
                    want.entry(m as usize).or_default().push(once);
                }
            }
        }
    }
    let mut n = 0;
    for (m, tints) in want {
        let Some(got) = factor(json, m as u64) else { continue };
        // only a colour that is one of its entities' tints taken twice: a material's own colour stays
        let Some(once) = tints.iter().find(|t| (0..3).all(|k| (got[k] - to_linear(t[k])).abs() < 2e-3)) else {
            continue;
        };
        if let Some(f) = json
            .pointer_mut(&format!("/materials/{m}/pbrMetallicRoughness/baseColorFactor"))
            .and_then(Value::as_array_mut)
        {
            for (k, c) in once.iter().enumerate() {
                f[k] = json!((c * 1e6).round() / 1e6);
            }
            n += 1;
        }
    }
    if let Some(list) = json.get_mut("nodes").and_then(Value::as_array_mut) {
        for (i, t) in copies {
            let Some(o) = list.get_mut(i).and_then(Value::as_object_mut) else { continue };
            if let Some(e) = o.entry("extras").or_insert_with(|| json!({})).as_object_mut() {
                e.insert("tint".into(), json!(t.map(|c| (c * 10000.0).round() / 10000.0)));
            }
        }
    }
    n
}

/// The export's nodes with a mesh by where they stand (whole inches of the game's x and y).
fn places(nodes: &[Value]) -> HashMap<(i64, i64), Vec<usize>> {
    let mut by_place: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.get("mesh").is_none() {
            continue;
        }
        let Some(m) = matrix_of(n) else { continue };
        by_place.entry(((m[14] / INCH).round() as i64, (m[12] / INCH).round() as i64)).or_default().push(i);
    }
    by_place
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(stem: &str, skin: i64, at: [f64; 3], yaw: f64, size: f64) -> Placed {
        let model = format!("models/props_tree/{stem}.vmdl");
        Placed { model, stem: stem.into(), copied: true, skin, tint: [255; 3], at, turn: [0.0, yaw, 0.0], size: [size; 3] }
    }

    #[test]
    fn a_layer_tree_is_a_copy_of_the_same_model_placed_by_its_entity() {
        let def = tree("tree_oak_01", 5, [-6080.0, -7168.0, 256.0], 150.0, 0.8);
        let place = placement(&def);
        let mut json = json!({
            "scene": 0,
            "scenes": [{ "nodes": [0, 1, 2] }],
            "nodes": [
                { "name": "tree_oak_01.tree_oak_01_model.5", "mesh": 7, "matrix": place },
                { "name": "tree_oak_01.tree_oak_01_stump_model.5", "mesh": 8, "matrix": place },
                { "name": "tree_pine_01.tree_pine_01_model", "mesh": 9, "matrix": placement(&tree("tree_pine_01", 0, [0.0, 0.0, 0.0], 0.0, 1.0)) },
            ]
        });
        let layer = tree("tree_oak_01", 5, [100.0, 200.0, 128.0], 30.0, 1.0);
        assert_eq!(add_layer_copies(&mut json, &[def], std::slice::from_ref(&layer)), 1);
        let nodes = json["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 5);
        assert_eq!(json["scenes"][0]["nodes"].as_array().unwrap().len(), 5);
        assert_eq!(nodes[3]["mesh"], 7);
        assert_eq!(nodes[4]["mesh"], 8);
        let m = matrix_of(&nodes[3]).unwrap();
        let want = placement(&layer);
        for k in 0..16 {
            assert!((m[k] - want[k]).abs() < 1e-5, "{k}: {} {}", m[k], want[k]);
        }
        // the window's x is the game's y, its z the game's x, in metres
        assert!(
            (m[12] - 200.0 * INCH).abs() < 1e-6
                && (m[14] - 100.0 * INCH).abs() < 1e-6
                && (m[13] - 128.0 * INCH).abs() < 1e-6
        );
        // a second time adds nothing: the entity is there
        assert_eq!(
            add_layer_copies(&mut json, &[tree("tree_oak_01", 5, [-6080.0, -7168.0, 256.0], 150.0, 0.8)], &[layer]),
            0
        );
    }

    #[test]
    fn a_set_no_default_entity_wears_starts_from_the_models_own_materials() {
        let (green, plain) =
            (tree("tree_oak_01", 5, [0.0; 3], 0.0, 1.0), tree("tree_oak_01", 0, [500.0, 0.0, 0.0], 0.0, 1.0));
        let mut json = json!({
            "scene": 0,
            "scenes": [{ "nodes": [0, 1] }],
            "nodes": [
                { "name": "tree_oak_01.tree_oak_01_model.5", "mesh": 1, "matrix": placement(&green) },
                { "name": "tree_oak_01.tree_oak_01_model", "mesh": 2, "matrix": placement(&plain) },
            ]
        });
        let plum = tree("tree_oak_01", 11, [100.0, 200.0, 0.0], 0.0, 1.0);
        assert_eq!(add_layer_copies(&mut json, &[green, plain], &[plum]), 1);
        assert_eq!(json["nodes"][2]["mesh"], 2);
    }

    #[test]
    fn a_model_the_export_has_no_copy_of_is_left_out() {
        let mut json = json!({ "scenes": [{ "nodes": [] }], "nodes": [] });
        assert_eq!(add_layer_copies(&mut json, &[], &[tree("logo_radiant_default", 0, [0.0; 3], 0.0, 1.0)]), 0);
        assert!(json["nodes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn an_entitys_tint_is_taken_to_linear_light_once() {
        let mut tower = tree("dire_tower002", 0, [4000.0, 4000.0, 128.0], 0.0, 1.0);
        tower.tint = [65, 78, 63];
        let lin = |c: f64| to_linear(c / 255.0);
        let twice = [65.0, 78.0, 63.0].map(|c| to_linear(lin(c)));
        let mut json = json!({
            "nodes": [
                { "name": "dire_tower002.dire_tower002_model", "mesh": 0, "matrix": placement(&tower) },
                { "name": "rock.meshset_0", "mesh": 1, "matrix": placement(&tree("rock", 0, [0.0; 3], 0.0, 1.0)) },
            ],
            "meshes": [{ "primitives": [{ "material": 0 }] }, { "primitives": [{ "material": 1 }] }],
            "materials": [
                { "pbrMetallicRoughness": { "baseColorFactor": [twice[0], twice[1], twice[2], 1.0] } },
                { "pbrMetallicRoughness": { "baseColorFactor": [0.5, 0.5, 0.5, 1.0] } },
            ]
        });
        assert_eq!(entity_tints(&mut json, &[tower]), 1);
        let f = json["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"].as_array().unwrap();
        assert!((f[0].as_f64().unwrap() - lin(65.0)).abs() < 1e-5 && (f[1].as_f64().unwrap() - lin(78.0)).abs() < 1e-5);
        assert_eq!(f[3], 1.0);
        assert_eq!(json["materials"][1]["pbrMetallicRoughness"]["baseColorFactor"][0], 0.5);
    }

    #[test]
    fn copies_sharing_a_material_each_wear_their_own_tint() {
        // TI10 Sanctum: one material for every birch, its colour one birch's green taken twice
        let lin = |c: i64| to_linear(c as f64 / 255.0);
        let mut green = tree("ti10_goldenbirch001", 0, [100.0, 0.0, 128.0], 0.0, 1.0);
        green.tint = [88, 120, 67];
        let mut gold = tree("ti10_goldenbirch001", 0, [900.0, 0.0, 128.0], 0.0, 1.0);
        gold.tint = [239, 209, 89];
        let plain = tree("ti10_goldenbirch001", 0, [1700.0, 0.0, 128.0], 0.0, 1.0);
        let twice = green.tint.map(|c| to_linear(lin(c)));
        let node = |p: &Placed| json!({ "name": "ti10_goldenbirch001.leaves", "mesh": 0, "matrix": placement(p) });
        let mut json = json!({
            "nodes": [node(&green), node(&gold), node(&plain)],
            "meshes": [{ "primitives": [{ "material": 0 }] }],
            "materials": [{ "pbrMetallicRoughness": { "baseColorFactor": [twice[0], twice[1], twice[2], 1.0] } }]
        });
        assert_eq!(entity_tints(&mut json, &[green.clone(), gold.clone(), plain]), 1);
        let tint_of = |json: &Value, i: usize| -> Vec<f64> {
            json["nodes"][i]["extras"]["tint"].as_array().unwrap().iter().map(|c| c.as_f64().unwrap()).collect()
        };
        let tint = |i: usize| tint_of(&json, i);
        assert!((tint(0)[1] - lin(120)).abs() < 1e-4);
        assert!((tint(1)[0] - lin(239)).abs() < 1e-4 && (tint(1)[1] - lin(209)).abs() < 1e-4);
        // a white birch is white, not the material's green
        assert_eq!(tint(2), vec![1.0, 1.0, 1.0]);
        // a world layer's birch made from the green one wears its own gold
        let mut layer = gold;
        layer.at = [3000.0, 0.0, 128.0];
        json["scenes"] = json!([{ "nodes": [0, 1, 2] }]);
        assert_eq!(add_layer_copies(&mut json, &[green], &[layer]), 1);
        assert!((tint_of(&json, 3)[0] - lin(239)).abs() < 1e-4);
    }

    #[test]
    fn placement_turns_as_the_game_does() {
        // yaw 90: the model's forward (the game's +x) points to the game's +y, the window's +x
        let m = placement(&tree("t", 0, [0.0; 3], 90.0, 1.0));
        // the window's +z (the game's +x) goes to the window's +x
        assert!((m[8] - 1.0).abs() < 1e-9 && m[10].abs() < 1e-9);
    }
}

#[cfg(test)]
mod real {
    /// The layers added to a light copy of the real map at MM_TEST_LIGHT, the map's pak at MM_TEST_MAP.
    #[test]
    fn the_real_bases_get_their_trees() {
        let (Ok(glb), Ok(map)) = (std::env::var("MM_TEST_LIGHT"), std::env::var("MM_TEST_MAP")) else { return };
        let ix = crate::vpk::Index::open(std::path::Path::new(&map)).unwrap();
        let lumps: Vec<Vec<u8>> =
            ix.paths().filter(|p| p.ends_with(".vents_c")).filter_map(|p| ix.read(p).ok().flatten()).collect();
        let (mut json, _) = crate::glb_embed::read_glb(&std::fs::read(glb).unwrap()).unwrap();
        let hidden = crate::map_build::hidden_layers(&lumps);
        let all = super::placed(&lumps);
        for (k, v) in &all {
            eprintln!("{k}: {} ({})", v.len(), if hidden.contains(k) { "hidden" } else { "shown" });
        }
        let ents: Vec<super::Placed> =
            all.iter().filter(|(k, _)| !k.starts_with("world_layer_")).flat_map(|(_, v)| v.clone()).collect();
        eprintln!("tints mended {}", super::entity_tints(&mut json, &ents));
        let n = super::add_layers(&mut json, &lumps, &hidden);
        eprintln!("added {n}");
    }
}
