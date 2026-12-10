use super::*;
use crate::kv3::{self, Block, Node, Value};
use crate::looks::highground_vmdl::{inject_into_worldnode, LINE_MATERIAL, LINE_SRGB, MODEL_COMPILED, MODEL_PATH};
use crate::resource;
use crate::vpk::{entry_at, Index};

/// Build a synthetic GridNav + HeightGrid with one walkable ramp from z=0 to z=128 and a steep
/// cliff on the opposite side, verifying only the walkable ramp yields an edge at z=96.
#[test]
fn synthetic_ramp_derives_edge_at_96_and_skips_cliff() {
    let (gw, gh) = (16usize, 16usize);
    let mut gnv_raw = vec![0u8; 32 + gw * gh];
    gnv_raw[0..4].copy_from_slice(&0xfade_beadu32.to_le_bytes());
    gnv_raw[4..8].copy_from_slice(&64.0f32.to_le_bytes());
    gnv_raw[8..12].copy_from_slice(&32.0f32.to_le_bytes());
    gnv_raw[12..16].copy_from_slice(&32.0f32.to_le_bytes());
    gnv_raw[16..20].copy_from_slice(&(gw as i32).to_le_bytes());
    gnv_raw[20..24].copy_from_slice(&(gh as i32).to_le_bytes());
    gnv_raw[24..28].copy_from_slice(&0i32.to_le_bytes());
    gnv_raw[28..32].copy_from_slice(&0i32.to_le_bytes());
    for gy in 0..gh {
        for gx in 0..gw {
            let walkable = !(gy >= 8 && (5..=7).contains(&gx));
            gnv_raw[32 + gy * gw + gx] = u8::from(walkable);
        }
    }
    let gnv = GridNav::parse(&gnv_raw).unwrap();

    let (nx, ny, sub) = (8usize, 8usize, 5usize);
    let mut vhcg_raw = vec![0u8; 128 + nx * ny * 9 + nx * ny * sub * sub * 4];
    vhcg_raw[0..4].copy_from_slice(b"vhcg");
    vhcg_raw[4..8].copy_from_slice(&1u32.to_le_bytes());
    vhcg_raw[8..12].copy_from_slice(&128u32.to_le_bytes());
    vhcg_raw[12..16].copy_from_slice(&(nx as u32).to_le_bytes());
    vhcg_raw[16..20].copy_from_slice(&(ny as u32).to_le_bytes());
    vhcg_raw[20..24].copy_from_slice(&(sub as u32).to_le_bytes());
    vhcg_raw[24..28].copy_from_slice(&128.0f32.to_le_bytes());
    vhcg_raw[28..32].copy_from_slice(&0.0f32.to_le_bytes());
    vhcg_raw[32..36].copy_from_slice(&0.0f32.to_le_bytes());
    let fine_start = 128 + nx * ny * 9;
    for cy in 0..ny {
        for cx in 0..nx {
            let idx = cy * nx + cx;
            let off = 128 + idx * 9;
            vhcg_raw[off..off + 4].copy_from_slice(&(-16384.0f32).to_le_bytes());
            vhcg_raw[off + 4..off + 8].copy_from_slice(&(-16384.0f32).to_le_bytes());
            vhcg_raw[off + 8] = 1;
            let fo = fine_start + idx * sub * sub * 4;
            for fy in 0..sub {
                for fx in 0..sub {
                    let wx = cx as f32 * 128.0 + fx as f32 * 32.0;
                    let z = ((wx - 256.0) / 256.0).clamp(0.0, 1.0) * 128.0;
                    let p = fo + (fy * sub + fx) * 4;
                    vhcg_raw[p..p + 4].copy_from_slice(&z.to_le_bytes());
                }
            }
        }
    }
    let vhcg = HeightGrid::parse(&vhcg_raw).unwrap();
    assert!((vhcg.height_at(448.0, 200.0).unwrap() - 96.0).abs() < 1e-4);

    let lines = derive_edges(&vhcg, &gnv);
    assert_eq!(lines.len(), 1, "expected only the walkable ramp, got {lines:?}");
    assert!((lines[0].z_threshold - 96.0).abs() < 1e-4);
    assert!(lines[0].points.iter().all(|p| (p[0] - 448.0).abs() < 1e-3 && p[1] <= 512.0));
    let mesh = build_ribbon_mesh(&lines, &vhcg);
    assert!(!mesh.positions.is_empty() && mesh.indices.len().is_multiple_of(3));
    assert!((RIBBON_HALF_WIDTH - 3.0).abs() < 1e-4, "unexpected highground half width {RIBBON_HALF_WIDTH}");
    assert!((mesh.min[0] - (448.0 - RIBBON_HALF_WIDTH)).abs() < 1e-3);
    assert!((mesh.max[0] - (448.0 + RIBBON_HALF_WIDTH)).abs() < 1e-3);
}

/// Real-map verification (MM_TEST_MAP = maps/dota.vpk): proves the derived edges sit where the
/// player's mid screenshots put them (Radiant & Dire mid stairs at z=96, plus bases and
/// fountains), and that `build_map` injects a valid ribbon `.vmdl_c` into `n0.vwnod_c`.
#[test]
fn real_map_mid_edges_and_worldnode_injection() {
    let Ok(map_path) = std::env::var("MM_TEST_MAP") else { return };
    let ix = Index::open(std::path::Path::new(&map_path)).unwrap();
    let vhcg = HeightGrid::parse(&ix.read("maps/dota.vhcg").unwrap().unwrap()).unwrap();
    let gnv = GridNav::parse(&ix.read("maps/dota.gnv").unwrap().unwrap()).unwrap();
    let lines = derive_edges(&vhcg, &gnv);
    assert!(lines.len() >= 80, "expected all map ramps, got {}", lines.len());

    // Mid river stairs: both Radiant (around (-544,-400)) and Dire (around (32,144)) must have
    // a z=96 edge line >= 450 units long right through the z=96.71 diagonal cells.
    let near = |cx: f32, cy: f32| {
        lines.iter().find(|l| {
            (l.z_threshold - 96.0).abs() < 1.0
                && l.length() > 450.0
                && l.points.iter().any(|p| (p[0] - cx).hypot(p[1] - cy) < 40.0)
        })
    };
    let radiant_mid = near(-544.0, -400.0).expect("Radiant mid high-ground line missing");
    let dire_mid = near(32.0, 144.0).expect("Dire mid high-ground line missing");
    assert!(radiant_mid.length() > 500.0, "Radiant mid len {}", radiant_mid.length());
    assert!(dire_mid.length() > 500.0, "Dire mid len {}", dire_mid.length());

    // Base high-ground (z=224) and both fountains (z=352) must also be present.
    assert!(lines.iter().filter(|l| (l.z_threshold - 224.0).abs() < 1.0).count() >= 30);
    assert_eq!(lines.iter().filter(|l| (l.z_threshold - 352.0).abs() < 1.0).count(), 2);

    // End-to-end build_map injection into maps/dota.vpk.
    let look = crate::map_build::MapLook { highground_line: true, ..Default::default() };
    let (bytes, said) = crate::map_build::build_map(&ix, &ix, &look).unwrap();
    assert!(said.contains("high-ground"), "{said}");
    let tmp = std::env::temp_dir().join(format!("mm-hg-test-{}.vpk", std::process::id()));
    std::fs::write(&tmp, &bytes).unwrap();
    let built = Index::open(&tmp).unwrap();
    assert!(built.has(MODEL_COMPILED), "ribbon model missing from built map");
    let vwnod = built.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    assert!(resource::references(&vwnod).unwrap().iter().any(|r| r == MODEL_PATH));
    let vmap = built.read("maps/dota.vmap_c").unwrap().unwrap();
    assert!(resource::references(&vmap).unwrap().iter().any(|r| r == MODEL_PATH));
    let kv = kv3::read(resource::data(&vwnod, "DATA", 0).unwrap()).unwrap();
    let so_len = kv.root.get("m_sceneObjects").unwrap().items().len();
    let li_len = kv.root.get("m_sceneObjectLayerIndices").unwrap().items().len();
    assert_eq!(so_len, li_len, "m_sceneObjects and m_sceneObjectLayerIndices out of sync");

    // Non-overlay (opaque static world mesh) injection must reset transform to identity.
    let orig_vwnod = ix.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    let opaque_vwnod = inject_into_worldnode(&orig_vwnod, MODEL_PATH, false).unwrap();
    let okv = kv3::read(resource::data(&opaque_vwnod, "DATA", 0).unwrap()).unwrap();
    let oso = okv.root.get("m_sceneObjects").unwrap().items();
    let oli = okv.root.get("m_sceneObjectLayerIndices").unwrap().items();
    assert_eq!(oso.len(), oli.len());
    let added = oso.last().unwrap();
    assert_eq!(added.get("m_renderableModel").and_then(Node::as_str), Some(MODEL_PATH));
    let tf = added.get("m_vTransform").unwrap().items();
    let flat: Vec<f64> = if tf.len() == 3 && !tf[0].items().is_empty() {
        tf.iter().flat_map(|r| r.items().iter().filter_map(|x| okv.number_of(x))).collect()
    } else {
        tf.iter().filter_map(|x| okv.number_of(x)).collect()
    };
    assert_eq!(flat, vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let tint: Vec<f64> = added.get("m_vTintColor").unwrap().items().iter().filter_map(|x| okv.number_of(x)).collect();
    assert_eq!(tint, vec![1.0, 1.0, 1.0, 1.0]);
    assert_eq!(okv.number_of(added.get("m_flFadeStartDistance").unwrap()), Some(0.0));
    assert_eq!(okv.number_of(oli.last().unwrap()), Some(0.0));
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn pick_line_material_clones_and_tints_stock_white() {
    let mut mat_map = indexmap::IndexMap::new();
    mat_map.insert("m_materialName".into(), Node::new(Value::Str("materials/dev/white.vmat".into())));
    mat_map.insert("m_shaderName".into(), Node::new(Value::Str("global_lit_simple.vfx".into())));
    let mut vp = indexmap::IndexMap::new();
    vp.insert("m_name".into(), Node::new(Value::Str("g_vColorTint".into())));
    let white = [1.0f32, 1.0, 1.0, 1.0]
        .into_iter()
        .map(|v| Node::new(Value::Number { ty: 19, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec()) }))
        .collect();
    vp.insert("m_value".into(), Node::new(Value::Array { items: white, element: None, ty: 8 }));
    mat_map.insert(
        "m_vectorParams".into(),
        Node::new(Value::Array { items: vec![Node::new(Value::Object(vp))], element: None, ty: 8 }),
    );
    let data = kv3::write(&Block::made(Node::new(Value::Object(mat_map)))).unwrap();
    let vmat = resource::made(&[("DATA", data)]);
    let pak_bytes = crate::vpk::build(&[entry_at("materials/dev/white.vmat_c", vmat.into())]);
    let tmp = std::env::temp_dir().join(format!("mm-hg-mat-{}.vpk", std::process::id()));
    std::fs::write(&tmp, &pak_bytes).unwrap();
    let pak = Index::open(&tmp).unwrap();
    let picked = pick_line_material(&pak).expect("should pick materials/dev/white.vmat_c");
    assert_eq!(picked.path, LINE_MATERIAL);
    assert!(!picked.overlay);
    assert_eq!(picked.tint_linear, [1.0, 1.0, 1.0]);
    let m = crate::loadout_material::read_loadout_material(picked.bytes.as_deref()).unwrap();
    let tint = m.vectors.get("g_vColorTint").unwrap();
    let want = dim_srgb(LINE_SRGB);
    for c in 0..3 {
        assert!((tint[c] - want[c]).abs() < 1e-4, "channel {c}: {} vs {}", tint[c], want[c]);
    }
    assert!(tint[0] < LINE_SRGB[0] * 0.8 && tint[0] > LINE_SRGB[0] * 0.6);
    let _ = std::fs::remove_file(&tmp);
}
