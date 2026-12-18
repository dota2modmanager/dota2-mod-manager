//! The materials the map's world node swaps in for one draw of one copy (`m_materialOverrides`),
//! which the toolchain's export leaves out: read from the world node and laid on the export
//! before map_scene.rs makes its light copy.

use std::collections::BTreeMap;

use indexmap::IndexMap;

use serde_json::{json, Map, Value};

/// One draw of one copy that the world node paints with a material of its own instead of its
/// model's (`m_materialOverrides`): the export draws the model's. The Dire's pit haze is one, its
/// model's fountain_dire_00 (an orange picture) swapped for fountain_dire_01 (a grey one with
/// bright streaks, scrolling at 0.66 not 1.25) under the copy's orange tint, so the game's haze is
/// bright orange where the model's own stood dim red. `copy` counts the copies of `model` before
/// this one, as [`crate::map_scene::instance_tints`] does.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialSwap {
    pub model: String,
    pub copy: usize,
    pub draw: usize,
    pub material: String,
}

/// The world node's material swaps (`m_materialOverrides[]`: the scene object's index, the draw
/// call and the material); a swap on a sub-object (an aggregate's fragment) is left out.
pub fn material_swaps(vwnod: &[u8]) -> Vec<MaterialSwap> {
    let Ok(data) = crate::resource::data(vwnod, "DATA", 0) else { return Vec::new() };
    let Ok(kv) = crate::kv3::read(data) else { return Vec::new() };
    let objects = kv.root.get("m_sceneObjects").map(|n| n.items()).unwrap_or(&[]);
    let stem = |o: &crate::kv3::Node| -> Option<String> {
        let path = o.get("m_renderableModel")?.as_str()?;
        let file = path.rsplit('/').next()?;
        Some(file.strip_suffix(".vmdl").unwrap_or(file).to_string())
    };
    let mut out = Vec::new();
    for s in kv.root.get("m_materialOverrides").map(|n| n.items()).unwrap_or(&[]) {
        let num = |k: &str| s.get(k).and_then(|n| kv.number_of(n));
        let (Some(at), Some(draw)) = (num("m_nSceneObjectIndex"), num("m_nDrawCallIndex")) else { continue };
        if num("m_nSubSceneObject").unwrap_or(0.0) != 0.0 || at < 0.0 || draw < 0.0 {
            continue;
        }
        let Some(material) = s.get("m_pMaterial").and_then(|n| n.as_str()) else { continue };
        let Some(model) = objects.get(at as usize).and_then(stem) else { continue };
        let copy = objects[..at as usize].iter().filter(|o| stem(o).as_deref() == Some(model.as_str())).count();
        out.push(MaterialSwap { model, copy, draw: draw as usize, material: material.to_string() });
    }
    out
}

/// The material at `path` as the toolchain's export carries it (`extras.vmat`): its name (the window
/// draws a part whose material has none as plain grey), its shader and its params by kind, the
/// switches as whole numbers and the textures by file name.
pub fn vmat_json(path: &str, m: &crate::loadout_material::NativeMaterial) -> Value {
    let file = |p: &String| p.rsplit('/').next().unwrap_or(p).to_string();
    json!({
        "Name": path,
        "ShaderName": m.shader,
        "IntParams": m.ints.iter().map(|(k, v)| (k.clone(), json!(*v as i64))).collect::<Map<_, _>>(),
        "FloatParams": m.floats,
        "VectorParams": m.vectors,
        "TextureParams": m.textures.iter().map(|(k, v)| (k.clone(), json!(file(v)))).collect::<Map<_, _>>(),
    })
}

/// A material the export does not carry, as the swaps lay it: its vmat as the export carries it,
/// the uri of its colour picture and, for a glow (global_lit_simple under F_ADDITIVE_BLEND with a
/// scroll picture), the uri of its scroll picture, both written beside the GLB.
#[derive(Debug, Clone, PartialEq)]
pub struct Swapped {
    pub vmat: Value,
    pub colour: String,
    pub scroll: Option<String>,
}

/// Whether a vmat (as the export carries it) is a glow: the export gives such a material its scroll
/// picture as its colour, map_scene.rs glow_colour.
fn glows(vmat: &Value) -> bool {
    let on = |k: &str| vmat.pointer(&format!("/IntParams/{k}")).and_then(Value::as_i64) == Some(1);
    on("F_TRANSLUCENT") && on("F_ADDITIVE_BLEND") && !on("F_OVERLAY") && vmat.pointer("/TextureParams/g_tScrollSpeed").is_some()
}

/// The swaps laid on the export: the copy's draw takes a material of its own, the model's with
/// `extras.vmat` the swap's (`materials`: by the swap's vmat path). A solid material draws its own
/// colour picture; a glow keeps its colour beside the picture it draws, which is its own scroll
/// picture where one is given and the model's otherwise. The copy's mesh is copied first, so the
/// model's other copies keep theirs. A swap whose material, node or draw is not there is left out.
pub fn swap_materials(json: &mut Value, swaps: &[MaterialSwap], materials: &BTreeMap<String, Swapped>) {
    for s in swaps {
        let Some(Swapped { vmat, colour: uri, scroll }) = materials.get(&s.material) else { continue };
        // the copy's node: the k-th of its name, as map_scene.rs tint_nodes counts
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut found = Vec::new();
        for (i, n) in json.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate() {
            let Some(name) = n.get("name").and_then(Value::as_str) else { continue };
            let k = seen.entry(name.to_string()).or_default();
            if name.split('.').next() == Some(s.model.as_str()) && *k == s.copy {
                found.push(i);
            }
            *k += 1;
        }
        for node in found {
            let Some(mesh) = json["nodes"][node].get("mesh").and_then(Value::as_u64).map(|i| i as usize) else {
                continue;
            };
            let mut copy = json["meshes"][mesh].clone();
            let Some(old) =
                copy.pointer(&format!("/primitives/{}/material", s.draw)).and_then(Value::as_u64).map(|i| i as usize)
            else {
                continue;
            };
            let Some(mut material) = json.pointer(&format!("/materials/{old}")).cloned() else { continue };
            let colour = vmat.pointer("/TextureParams/g_tColor").and_then(Value::as_str).unwrap_or("");
            let name = colour.rsplit('/').next().unwrap_or(colour);
            let push = |json: &mut Value, key: &str, v: Value| -> usize {
                let list = json.as_object_mut().map(|o| o.entry(key).or_insert_with(|| json!([])));
                match list.and_then(Value::as_array_mut) {
                    Some(l) => {
                        l.push(v);
                        l.len() - 1
                    }
                    None => 0,
                }
            };
            let image = push(json, "images", json!({ "uri": uri, "name": name }));
            let drawn = push(json, "textures", json!({ "source": image }));
            if !glows(vmat) {
                material["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": drawn });
            } else if let Some(scroll) = scroll {
                let file = vmat.pointer("/TextureParams/g_tScrollSpeed").and_then(Value::as_str).unwrap_or("");
                let image = push(json, "images", json!({ "uri": scroll, "name": file.rsplit('/').next().unwrap_or(file) }));
                let drawn = push(json, "textures", json!({ "source": image }));
                material["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": drawn });
            }
            let label = s.material.rsplit('/').next().unwrap_or(&s.material);
            material["name"] = json!(label.strip_suffix(".vmat").unwrap_or(label));
            material["extras"]["vmat"] = vmat.clone();
            let swapped = push(json, "materials", material);
            copy["primitives"][s.draw]["material"] = json!(swapped);
            let at = push(json, "meshes", copy);
            json["nodes"][node]["mesh"] = json!(at);
        }
    }
}

/// An entity's model worn in another material set than the export gives it, which the game picks
/// as the match goes: set 0's material paths (lower case) to the set's (model_skin.rs), for the
/// copy of `model` (its file name without `.vmdl`) placed at `at` (game inches).
#[derive(Debug, Clone, PartialEq)]
pub struct SetSwap {
    pub model: String,
    pub at: [f64; 3],
    pub swap: IndexMap<String, String>,
}

/// The outposts (`npc_dota_watch_tower`) among the entity lumps: their model's path, place (game
/// inches) and whether they stand on the Radiant's side. The map gives them set 0, a grey stone
/// ring, but the game starts each one held by its side and wears the side's set: in the game
/// (2026-12-18) the southern one, at -4096,-448, wore outpost_radiant (a cyan ring) and the
/// northern one, at 3392,-448, outpost_dire (a red ring and lava). The side is the map's diagonal,
/// the Radiant's corner below it.
pub fn outposts(lumps: &[Vec<u8>]) -> Vec<(String, [f64; 3], bool)> {
    let mut out = Vec::new();
    for file in lumps {
        let Ok(data) = crate::resource::data(file, "DATA", 0) else { continue };
        let Ok(kv) = crate::kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(|n| n.items()).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if v.get("classname").and_then(crate::kv3::Node::as_str) != Some("npc_dota_watch_tower") {
                continue;
            }
            let Some(model) = v.get("model").and_then(crate::kv3::Node::as_str) else { continue };
            let at: Vec<f64> = match v.get("origin").map(|n| &n.value) {
                Some(crate::kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
                Some(crate::kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
                _ => Vec::new(),
            };
            if at.len() < 3 {
                continue;
            }
            let model = model.trim_start_matches("resource_name:").trim().to_lowercase();
            out.push((model, [at[0], at[1], at[2]], at[0] + at[1] < 0.0));
        }
    }
    out
}

/// The draws of the copies `sets` names as swaps: the copy is the node of the model's name whose
/// place is the set's (within an inch), a draw is swapped where its material is one of set 0's
/// (by name) the set changes.
pub fn set_swaps(json: &Value, sets: &[SetSwap]) -> Vec<MaterialSwap> {
    const INCH: f64 = 0.0254;
    let stem = |p: &str| {
        let file = p.rsplit('/').next().unwrap_or(p).to_lowercase();
        file.strip_suffix(".vmat").map(String::from).unwrap_or(file)
    };
    let nodes = json.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for n in &nodes {
        let Some(name) = n.get("name").and_then(Value::as_str) else { continue };
        let k = *seen.entry(name.to_string()).and_modify(|k| *k += 1).or_insert(0);
        let model = name.split('.').next().unwrap_or(name);
        let t: Vec<f64> = match (n.get("matrix").and_then(Value::as_array), n.get("translation").and_then(Value::as_array)) {
            (Some(m), _) if m.len() == 16 => m[12..15].iter().filter_map(Value::as_f64).collect(),
            (_, Some(t)) => t.iter().filter_map(Value::as_f64).collect(),
            _ => continue,
        };
        if t.len() < 3 {
            continue;
        }
        // the window's x is the game's y, its y the game's z, its z the game's x
        let at = [t[2] / INCH, t[0] / INCH, t[1] / INCH];
        let Some(set) = sets.iter().find(|s| s.model == model && (0..3).all(|i| (s.at[i] - at[i]).abs() < 1.0)) else {
            continue;
        };
        let Some(mesh) = n.get("mesh").and_then(Value::as_u64) else { continue };
        let primitives = json.pointer(&format!("/meshes/{mesh}/primitives")).and_then(Value::as_array).cloned().unwrap_or_default();
        for (draw, p) in primitives.iter().enumerate() {
            let Some(m) = p.get("material").and_then(Value::as_u64) else { continue };
            let Some(name) = json.pointer(&format!("/materials/{m}/name")).and_then(Value::as_str) else { continue };
            let name = name.to_lowercase();
            if let Some((_, to)) = set.swap.iter().find(|(from, _)| stem(from) == name) {
                out.push(MaterialSwap { model: model.to_string(), copy: k, draw, material: to.clone() });
            }
        }
    }
    out
}
