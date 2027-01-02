//! A model of one's own in a slot: what goes in comes out of the compiled file the game reads.

use mm_core::source2::model::Model;
use mm_core::{kv3_text, resource};
use serde_json::json;

use crate::mesh::{half, tangents, with_parts, Glb, Part, Stand};

const SLOT_BONE: &str = "Weapon_0";

fn sheet(text: &str) -> Vec<u8> {
    kv3_text::compile(text).unwrap()
}

/// A slot's model as the game keeps one: a mesh, and animations named by their block's number.
pub fn slot() -> Vec<u8> {
    let none = "m_invBindPose = [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0]";
    let mdat = format!(
        "{{ m_sceneObjects = [] m_skeleton = {{ m_bones = [ {{ m_boneName = \"{SLOT_BONE}\" m_parentName = \"\" {none} }} ] m_nBoneWeightCount = 1 }} \
         m_hitboxsets = [ {{ key = \"default\" value = {{ m_HitBoxes = [ {{ m_sBoneName = \"{SLOT_BONE}\" }} ] }} }} ] }}"
    );
    let data = format!(
        "{{ m_refMeshes = [\"\"] m_refMeshGroupMasks = [1] m_refLODGroupMasks = [3] m_lodGroupSwitchDistances = [0.0, 1.0] \
         m_modelSkeleton = {{ m_boneName = [\"{SLOT_BONE}\"] m_nParent = [-1] m_nFlag = [32] m_boneSphere = [1.0] \
         m_bonePosParent = [[0.0, 0.0, 10.0]] m_boneRotParent = [[0.0, 0.0, 0.0, 1.0]] m_boneScaleParent = [1.0] }} \
         m_remappingTable = [0, 0] m_remappingTableStarts = [0] }}"
    );
    let ctrl =
        "{ embedded_meshes = [ { name = \"old\" mesh_index = 0 data_block = 0 vbib_block = 1 morph_block = -1 } ] \
                embedded_animation = { group_data_block = -1 anim_data_block = 2 } }";
    // no vertices and no indices
    let empty: Vec<u8> = [16u32, 0, 8, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
    resource::made(&[
        ("MDAT", sheet(&mdat)),
        ("MBUF", empty),
        ("ANIM", sheet("{ m_animArray = [] }")),
        ("CTRL", sheet(ctrl)),
        ("RERL", [8u32, 0].iter().flat_map(|n| n.to_le_bytes()).collect()),
        ("DATA", sheet(&data)),
    ])
}

/// One triangle a metre wide, half of it on a second bone.
fn triangle(bones: [&str; 2]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    for v in [[0.0f32, 0.0, 0.0], [0.0, 0.0, 0.0254], [0.0508, 0.0, 0.0]] {
        bin.extend(v.iter().flat_map(|n| n.to_le_bytes()));
    }
    for v in [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
        bin.extend(v.iter().flat_map(|n| n.to_le_bytes()));
    }
    bin.extend([0u8, 1, 0, 0].repeat(3));
    for v in [[1.0f32, 0.0, 0.0, 0.0], [0.5, 0.5, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]] {
        bin.extend(v.iter().flat_map(|n| n.to_le_bytes()));
    }
    bin.extend([0u8, 1, 2, 0]);
    let view = |at: usize, n: usize| json!({ "buffer": 0, "byteOffset": at, "byteLength": n });
    let json = json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "mesh": 0, "skin": 0 }, { "name": bones[0] }, { "name": bones[1] }],
        "skins": [{ "joints": [1, 2] }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TEXCOORD_0": 1, "JOINTS_0": 2, "WEIGHTS_0": 3 }, "indices": 4 }] }],
        "bufferViews": [view(0, 36), view(36, 24), view(60, 12), view(72, 48), view(120, 3)],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" },
            { "bufferView": 2, "componentType": 5121, "count": 3, "type": "VEC4" },
            { "bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4" },
            { "bufferView": 4, "componentType": 5121, "count": 3, "type": "SCALAR" }
        ],
    });
    let mut text = serde_json::to_vec(&json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for n in [2, (28 + text.len() + bin.len()) as u32, text.len() as u32, 0x4e4f_534a] {
        out.extend(n.to_le_bytes());
    }
    out.extend(&text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004e_4942u32.to_le_bytes());
    out.extend(bin);
    out
}

pub fn put(bones: [&str; 2], keep: bool) -> Result<(Vec<u8>, Vec<String>), String> {
    let glb = Glb::read(&triangle(bones), std::path::Path::new(".")).unwrap();
    let parts: Vec<_> = glb.parts().unwrap().into_iter().map(|p| (p, "materials/mine/a.vmat".to_string())).collect();
    with_parts(&slot(), &parts, None, &[], &glb.stands(), &glb.points(), keep)
}

#[test]
fn a_made_mesh_reads_back_from_the_slots_model() {
    let (file, notes) = put([SLOT_BONE, "ground"], false).unwrap();
    let model = Model::read(&file).unwrap();
    assert_eq!(model.meshes.len(), 1);
    let mesh = &model.meshes[0];
    assert_eq!(mesh.lod_mask & 3, 3, "drawn from near and from far");
    assert_eq!(mesh.draws[0].material, "materials/mine/a.vmat");
    assert!(resource::references(&file).unwrap().contains(&"materials/mine/a.vmat".to_string()));
    let b = &mesh.vertex_buffers[0];
    let place = |i: usize| -> Vec<f32> {
        let at = i * b.stride as usize;
        b.data[at..at + 12].as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c).round()).collect()
    };
    // a glb's x y z are the game's y z x, and an inch is 0.0254
    assert_eq!([place(0), place(1), place(2)], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]]);
    // a bone of nobody's stands where the glb has it, and the note says so
    assert_eq!(model.bones[1].name, "ground");
    assert!(notes.iter().any(|n| n.contains("ground")));
    // the table ends with the bones of the slot's hitboxes
    assert_eq!(mesh.bones, [Some(0), Some(1), Some(0)]);
}

#[test]
fn the_slots_animations_are_still_found_after_its_mesh_is_gone() {
    for keep in [false, true] {
        let (file, _) = put([SLOT_BONE, SLOT_BONE], keep).unwrap();
        let ctrl = mm_core::kv3::read(resource::data(&file, "CTRL", 0).unwrap()).unwrap();
        let at = ctrl
            .root
            .get("embedded_animation")
            .and_then(|a| a.get("anim_data_block"))
            .and_then(|n| ctrl.number_of(n))
            .unwrap();
        assert_eq!(resource::blocks(&file).unwrap()[at as usize].name, "ANIM");
        assert_eq!(Model::read(&file).unwrap().meshes.len(), if keep { 2 } else { 1 });
    }
}

#[test]
fn a_bone_nobody_has_is_named() {
    let glb = Glb::read(&triangle([SLOT_BONE, "hedd"]), std::path::Path::new(".")).unwrap();
    let parts: Vec<_> = glb.parts().unwrap().into_iter().map(|p| (p, String::new())).collect();
    let none: [Stand; 0] = [];
    assert!(with_parts(&slot(), &parts, None, &[], &none, &[], false).unwrap_err().contains("hedd"));
}

#[test]
fn a_sliver_of_the_picture_does_not_turn_the_light_of_its_neighbours() {
    // two triangles of a flat square share an edge; the second has next to no room in the picture and
    // runs across it, which by raw length would win over the first
    let part = Part {
        place: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
        normal: vec![[0.0, 0.0, 1.0]; 4],
        uv: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.0, 0.999]],
        faces: vec![[0, 1, 2], [1, 3, 2]],
        ..Default::default()
    };
    let frames = tangents(&part);
    assert!(frames[0].0[0] > 0.999 && frames[0].1, "{:?}", frames[0]);
    for (t, _) in &frames {
        assert!((t.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-9 && t[2].abs() < 1e-9, "{t:?}");
    }
    // neither triangle outweighs the other by more than its corner is wider
    assert!(frames[1].0[0] > 0.0, "{:?}", frames[1]);
}

#[test]
fn a_half_is_the_nearest_one() {
    for (v, bits) in
        [(0.0, 0), (1.0, 0x3c00), (-2.0, 0xc000), (0.5, 0x3800), (0.333_33, 0x3555), (1e-7, 2), (1e9, 0x7bff)]
    {
        assert_eq!(half(v), bits, "{v}");
    }
}
