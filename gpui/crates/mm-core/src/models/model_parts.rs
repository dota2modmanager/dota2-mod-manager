//! What a compiled model draws, by material, and the same model with some of it cut out.
//!
//! A mesh draws in draw calls, each with one material (`m_sceneObjects[].m_drawCalls[]` of the
//! mesh's MDAT block, or of the DATA of a `.vmesh_c` a newer model names in `m_refMeshes`). An item
//! sewn into a hero's body (model_merge.rs, Effect Studio's ModelMerge) comes along as meshes of its
//! own whose draw calls name the item's materials, and a body compiled by hand keeps the item as a
//! draw call of a shared mesh, so the material is what says whose a draw call is, and taking a draw
//! call out of its list is what takes that piece off the model. Its vertices and indices stay in the
//! buffers, unread: nothing else in the file points at a draw call by its number.

use std::collections::HashSet;

use crate::kv3::{self, Block, Node, Value};
use crate::resource;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn number(kv: &Block, n: Option<&Node>) -> Option<usize> {
    let v = kv.number_of(n?)?;
    (v >= 0.0 && v.fract() == 0.0).then_some(v as usize)
}

/// The blocks that hold draw calls, as (name, nth of that name): a model's mesh blocks, or the DATA
/// of a mesh file.
fn mesh_blocks(file: &[u8]) -> Result<Vec<(String, usize)>, String> {
    let blocks = resource::blocks(file).map_err(err)?;
    let nth_of = |at: usize| blocks[..at].iter().filter(|b| b.name == blocks[at].name).count();
    let Ok(ctrl) = resource::data(file, "CTRL", 0) else {
        // a .vmesh_c: its DATA is the mesh
        return Ok(vec![("DATA".into(), 0)]);
    };
    let ctrl = kv3::read(ctrl).map_err(err)?;
    let mut out = Vec::new();
    for m in ctrl.root.get("embedded_meshes").map(Node::items).unwrap_or_default() {
        let at = number(&ctrl, m.get("m_nDataBlock").or_else(|| m.get("data_block")));
        let Some(at) = at.filter(|&a| a < blocks.len()) else { continue };
        let pair = (blocks[at].name.clone(), nth_of(at));
        if !out.contains(&pair) {
            out.push(pair);
        }
    }
    Ok(out)
}

fn draw_calls(kv: &Block) -> impl Iterator<Item = &Node> {
    kv.root
        .get("m_sceneObjects")
        .map(Node::items)
        .unwrap_or_default()
        .iter()
        .flat_map(|o| o.get("m_drawCalls").map(Node::items).unwrap_or_default())
}

fn material_of(call: &Node) -> String {
    call.get("m_material").and_then(Node::as_str).unwrap_or_default().replace('\\', "/").to_lowercase()
}

/// Every material the model draws with, lowercased, each once, in the order they are drawn. A
/// model with no draw call at all (the invisible box a slot is emptied with) has none.
pub fn materials_drawn(file: &[u8]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for (name, nth) in mesh_blocks(file)? {
        let Ok(kv) = (if name == "DATA" && nth == 0 {
            crate::ntro::read_data(file)
        } else {
            resource::data(file, &name, nth).map_err(err).and_then(|b| kv3::read(b).map_err(err))
        }) else {
            continue;
        };
        for call in draw_calls(&kv) {
            let m = material_of(call);
            if !m.is_empty() && !out.contains(&m) {
                out.push(m);
            }
        }
    }
    Ok(out)
}

/// A draw call list without the calls that draw with `cut`; a per-call list beside it
/// (`m_drawCullData`, one entry per call) loses the same entries. Whether any went.
fn cut_object(object: &mut Node, cut: &HashSet<String>) -> bool {
    let Value::Object(fields) = &mut object.value else { return false };
    let Some(Node { value: Value::Array { items: calls, .. }, .. }) = fields.get_mut("m_drawCalls") else {
        return false;
    };
    let keep: Vec<bool> = calls.iter().map(|c| !cut.contains(&material_of(c))).collect();
    if keep.iter().all(|k| *k) {
        return false;
    }
    let before = calls.len();
    let mut i = 0;
    calls.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    if let Some(Node { value: Value::Array { items: cull, .. }, .. }) = fields.get_mut("m_drawCullData") {
        if cull.len() == before {
            let mut i = 0;
            cull.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
    }
    true
}

/// The model without the draw calls whose material is in `cut` (lowercased, `/`), or None when it
/// draws with none of them.
pub fn without_materials(file: &[u8], cut: &HashSet<String>) -> Result<Option<Vec<u8>>, String> {
    let mut out = file.to_vec();
    let mut did = false;
    for (name, nth) in mesh_blocks(file)? {
        let Ok(bytes) = resource::data(&out, &name, nth) else { continue };
        let Ok(mut kv) = kv3::read(bytes) else { continue };
        let mut changed = false;
        if let Some(Node { value: Value::Array { items, .. }, .. }) = kv.root.get_mut("m_sceneObjects") {
            for o in items.iter_mut() {
                changed |= cut_object(o, cut);
            }
        }
        if changed {
            let next = kv3::write(&kv).map_err(err)?;
            out = resource::replace(&out, &name, nth, &next).map_err(err)?;
            did = true;
        }
    }
    Ok(did.then_some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hero's body from a mod pack, when MM_TEST_PARTS_VPK names one and MM_TEST_PARTS_MODEL the
    /// model in it.
    fn sample() -> Option<Vec<u8>> {
        let pak = std::env::var("MM_TEST_PARTS_VPK").ok()?;
        let model = std::env::var("MM_TEST_PARTS_MODEL").ok()?;
        crate::vpk::Index::open(std::path::Path::new(&pak)).ok()?.read(&model).ok()?
    }

    #[test]
    fn a_cut_material_is_no_longer_drawn_and_the_rest_are() {
        let Some(model) = sample() else { return };
        let all = materials_drawn(&model).unwrap();
        assert!(all.len() > 1, "{all:?}");
        let cut: HashSet<String> = [all[1].clone()].into();
        let next = without_materials(&model, &cut).unwrap().expect("it draws that material");
        let left = materials_drawn(&next).unwrap();
        assert_eq!(left, all.iter().filter(|m| !cut.contains(*m)).cloned().collect::<Vec<_>>());
        assert!(without_materials(&next, &cut).unwrap().is_none());
    }
}
