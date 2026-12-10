use super::*;
use crate::highground::{build_ribbon_mesh, derive_edges, GridNav, HeightGrid, RibbonMesh};
use crate::kv3::{self, Block, Node, Value};
use crate::looks::highground_vmdl::{MODEL_COMPILED as HG_MODEL_COMPILED, MODEL_PATH as HG_MODEL_PATH};
use crate::png_paint::encode_rgba;
use crate::resource;
use crate::vpk::{entry_at, Index};

fn flat_height_grid(z: f32) -> HeightGrid {
    let (nx, ny, sub) = (16usize, 16usize, 5usize);
    let mut raw = vec![0u8; 128 + nx * ny * 9];
    raw[0..4].copy_from_slice(b"vhcg");
    raw[4..8].copy_from_slice(&1u32.to_le_bytes());
    raw[8..12].copy_from_slice(&128u32.to_le_bytes());
    raw[12..16].copy_from_slice(&(nx as u32).to_le_bytes());
    raw[16..20].copy_from_slice(&(ny as u32).to_le_bytes());
    raw[20..24].copy_from_slice(&(sub as u32).to_le_bytes());
    raw[24..28].copy_from_slice(&128.0f32.to_le_bytes());
    raw[28..32].copy_from_slice(&(-1024.0f32).to_le_bytes());
    raw[32..36].copy_from_slice(&(-1024.0f32).to_le_bytes());
    for i in 0..nx * ny {
        let off = 128 + i * 9;
        raw[off..off + 4].copy_from_slice(&z.to_le_bytes());
        raw[off + 4..off + 8].copy_from_slice(&z.to_le_bytes());
        raw[off + 8] = 0;
    }
    HeightGrid::parse(&raw).unwrap()
}

#[test]
fn closed_ribbon_rectangle_and_circle_geometry() {
    let vhcg = flat_height_grid(128.0);

    // Closed 400x200 rectangle: mitered corners must hit exact +-half_width without pinching.
    let rect = RibbonPolyline {
        points: vec![[0.0, 0.0], [400.0, 0.0], [400.0, 200.0], [0.0, 200.0]],
        fallback_z: 128.0,
        closed: true,
    };
    let mesh = build_polylines_ribbon(&[rect], &vhcg, CAMP_STYLE);
    assert!(!mesh.positions.is_empty());
    assert_eq!(mesh.indices.len() % 3, 0);
    assert!((mesh.min[0] - (-CAMP_STYLE.half_width)).abs() < 1e-3, "min x {}", mesh.min[0]);
    assert!((mesh.max[0] - (400.0 + CAMP_STYLE.half_width)).abs() < 1e-3, "max x {}", mesh.max[0]);
    assert!((mesh.min[1] - (-CAMP_STYLE.half_width)).abs() < 1e-3, "min y {}", mesh.min[1]);
    assert!((mesh.max[1] - (200.0 + CAMP_STYLE.half_width)).abs() < 1e-3, "max y {}", mesh.max[1]);
    for p in &mesh.positions {
        assert!((p[2] - (128.0 + CAMP_STYLE.z_lift)).abs() < 1e-3);
    }
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) =
            (mesh.positions[tri[0] as usize], mesh.positions[tri[1] as usize], mesh.positions[tri[2] as usize]);
        let cross_z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        assert!(cross_z >= -1e-4, "triangle must face +Z, got {cross_z}");
    }

    // 24-segment ward spot circle centered at (0, 0), radius 64.
    let circle = ward_spot_circle([0.0, 0.0, 400.0], WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS);
    assert_eq!(circle.points.len(), 24);
    let cmesh = build_polylines_ribbon(&[circle], &vhcg, WARD_STYLE);
    assert_eq!(cmesh.positions.len(), (24 + 1) * 2);
    assert_eq!(cmesh.indices.len(), 24 * 6);
    for p in &cmesh.positions {
        let r = p[0].hypot(p[1]);
        assert!(
            (r - (WARD_SPOT_RADIUS + WARD_STYLE.half_width)).abs() < 1.0
                || (r - (WARD_SPOT_RADIUS - WARD_STYLE.half_width)).abs() < 1.0,
            "unexpected circle vertex radius {r}"
        );
    }
}

#[test]
fn convex_hull_and_area_sanity() {
    let pts = vec![[0.0, 0.0], [100.0, 0.0], [50.0, 50.0], [100.0, 100.0], [0.0, 100.0], [50.0, 0.0], [0.0, 0.0]];
    let hull = convex_hull_2d(pts);
    assert_eq!(hull.len(), 4);
    assert!((polygon_area(&hull) - 10_000.0).abs() < 1e-3);
}

#[test]
fn pick_mark_materials_clones_distinct_paths_and_tints() {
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
    let tmp = std::env::temp_dir().join(format!("mm-marks-mat-{}.vpk", std::process::id()));
    std::fs::write(&tmp, &pak_bytes).unwrap();
    let pak = Index::open(&tmp).unwrap();

    let mats = pick_mark_materials(&pak, true, true, true);
    for (mat, path, srgb) in [
        (mats.camp_borders.as_ref().unwrap(), CAMP_MATERIAL, CAMP_SRGB),
        (mats.ward_spots.as_ref().unwrap(), WARD_MATERIAL, WARD_SRGB),
        (mats.no_ward_zones.as_ref().unwrap(), NO_WARD_MATERIAL, NO_WARD_SRGB),
    ] {
        assert_eq!(mat.path, path);
        assert_eq!(mat.tint_linear, [1.0, 1.0, 1.0]);
        let parsed = crate::loadout_material::read_loadout_material(mat.bytes.as_deref()).unwrap();
        let tint = parsed.vectors.get("g_vColorTint").unwrap();
        for c in 0..3 {
            assert!((tint[c] - srgb[c]).abs() < 1e-4, "{path} channel {c}: {} vs {}", tint[c], srgb[c]);
        }
    }
    let _ = std::fs::remove_file(&tmp);
}

fn point_in_poly(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if ((a[1] > p[1]) != (b[1] > p[1])) && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]) {
            inside = !inside;
        }
    }
    inside
}

fn rasterize_mesh(rgba: &mut [u8], pw: usize, ph: usize, gnv: &GridNav, scale: f32, mesh: &RibbonMesh, color: [u8; 3]) {
    let to_px = |wx: f32, wy: f32| -> (f32, f32) {
        let px = (wx / gnv.cell_size - gnv.min_x as f32) * scale;
        let py = (gnv.height as f32 - (wy / gnv.cell_size - gnv.min_y as f32)) * scale;
        (px, py)
    };
    let edge =
        |ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32| -> f32 { (px - ax) * (by - ay) - (py - ay) * (bx - ax) };
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (p0, p1, p2) =
            (mesh.positions[tri[0] as usize], mesh.positions[tri[1] as usize], mesh.positions[tri[2] as usize]);
        let (x0, y0) = to_px(p0[0], p0[1]);
        let (x1, y1) = to_px(p1[0], p1[1]);
        let (x2, y2) = to_px(p2[0], p2[1]);
        let area = edge(x0, y0, x1, y1, x2, y2);
        if area.abs() < 1e-4 {
            continue;
        }
        let min_x = x0.min(x1).min(x2).floor().max(0.0) as usize;
        let max_x = x0.max(x1).max(x2).ceil().min((pw - 1) as f32) as usize;
        let min_y = y0.min(y1).min(y2).floor().max(0.0) as usize;
        let max_y = y0.max(y1).max(y2).ceil().min((ph - 1) as f32) as usize;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                let w0 = edge(x1, y1, x2, y2, cx, cy);
                let w1 = edge(x2, y2, x0, y0, cx, cy);
                let w2 = edge(x0, y0, x1, y1, cx, cy);
                let inside = if area > 0.0 {
                    w0 >= -0.25 && w1 >= -0.25 && w2 >= -0.25
                } else {
                    w0 <= 0.25 && w1 <= 0.25 && w2 <= 0.25
                };
                if inside {
                    let o = (py * pw + px) * 4;
                    rgba[o] = color[0];
                    rgba[o + 1] = color[1];
                    rgba[o + 2] = color[2];
                    rgba[o + 3] = 255;
                }
            }
        }
    }
}

fn render_overview_png(
    path: &std::path::Path,
    vhcg: &HeightGrid,
    gnv: &GridNav,
    no_ward_polys: &[MarkPolygon],
    layers: &[(&RibbonMesh, [u8; 3])],
) {
    let scale = 4usize;
    let (pw, ph) = (gnv.width * scale, gnv.height * scale);
    let mut rgba = vec![0u8; pw * ph * 4];
    for py in 0..ph {
        let wy = ((gnv.height as f32 - (py as f32 + 0.5) / scale as f32) + gnv.min_y as f32) * gnv.cell_size;
        for px in 0..pw {
            let wx = ((px as f32 + 0.5) / scale as f32 + gnv.min_x as f32) * gnv.cell_size;
            let z = vhcg.height_at(wx, wy).unwrap_or(-100.0);
            let walk = gnv.walkable(wx, wy);
            let mut col = if !walk {
                if z < 0.0 {
                    [16, 18, 22]
                } else {
                    let v = (24.0 + (z / 540.0).clamp(0.0, 1.0) * 32.0) as u8;
                    [v, v + 2, v + 5]
                }
            } else if z >= 480.0 {
                [155, 165, 175]
            } else if z >= 350.0 {
                [128, 136, 148]
            } else if z >= 220.0 {
                [96, 110, 92]
            } else if z >= 90.0 {
                [64, 78, 60]
            } else {
                [38, 60, 86]
            };
            if no_ward_polys.iter().any(|p| point_in_poly([wx, wy], &p.points)) {
                col = [
                    ((col[0] as u16 * 3 + 220) / 4) as u8,
                    ((col[1] as u16 * 3 + 30) / 4) as u8,
                    ((col[2] as u16 * 3 + 45) / 4) as u8,
                ];
            }
            let o = (py * pw + px) * 4;
            rgba[o] = col[0];
            rgba[o + 1] = col[1];
            rgba[o + 2] = col[2];
            rgba[o + 3] = 255;
        }
    }
    let s = scale as f32;
    for &(mesh, color) in layers {
        rasterize_mesh(&mut rgba, pw, ph, gnv, s, mesh, color);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let png = encode_rgba(&rgba, pw as u32, ph as u32).unwrap();
    std::fs::write(path, png).unwrap();
}

/// Real-map verification (MM_TEST_MAP = maps/dota.vpk): checks exact counts and geometry sanity
/// for all 28 neutral camps, 5 no-ward trigger zones, and 4 cliff ward spots, verifies end-to-end
/// `build_map` worldnode injection alongside the byte-identical high-ground line, and optionally
/// writes a top-down review PNG when `MM_MARKS_PNG` is set.
#[test]
fn real_map_extracts_all_marks_and_injects_layers() {
    let Ok(map_path) = std::env::var("MM_TEST_MAP") else { return };
    let ix = Index::open(std::path::Path::new(&map_path)).unwrap();
    let vhcg = HeightGrid::parse(&ix.read("maps/dota.vhcg").unwrap().unwrap()).unwrap();
    let gnv = GridNav::parse(&ix.read("maps/dota.gnv").unwrap().unwrap()).unwrap();

    // 1. Neutral camp spawn boxes
    let camps = extract_camp_borders(&[], &ix).unwrap();
    assert_eq!(camps.len(), 28, "expected 28 neutral camps, got {}", camps.len());
    for camp in &camps {
        assert!(camp.points.len() >= 4, "camp {} has {} verts", camp.name, camp.points.len());
        let area = camp.area();
        assert!((150_000.0..=1_500_000.0).contains(&area), "camp {} area {area:.0} out of plausible range", camp.name);
        for &[x, y] in &camp.points {
            assert!(
                vhcg.highest_near(x, y, CAMP_STYLE.clear_radius).is_some(),
                "camp {} corner ({x},{y}) off height grid",
                camp.name
            );
        }
    }

    // 2. No-ward trigger zones: 5 zones, every walkable cell inside them must carry GNV bit 0x10.
    let no_wards = extract_no_ward_zones(&[], &ix).unwrap();
    assert!(no_wards.len() >= 5, "expected 5+ no-ward zones, got {}", no_wards.len());
    for z in &no_wards {
        assert!(z.points.len() >= 4, "no-ward {} has {} verts", z.name, z.points.len());
        let area = z.area();
        assert!((50_000.0..=3_000_000.0).contains(&area), "no-ward {} area {area:.0}", z.name);
        for &[x, y] in &z.points {
            assert!(
                vhcg.highest_near(x, y, NO_WARD_STYLE.clear_radius).is_some(),
                "no-ward {} vertex ({x},{y}) off height grid",
                z.name
            );
        }
        let mut checked = 0usize;
        for iy in 0..gnv.height {
            for ixc in 0..gnv.width {
                let (gx, gy) = (gnv.min_x + ixc as i32, gnv.min_y + iy as i32);
                let flags = gnv.flags_at_cell(gx, gy).unwrap();
                if flags & 1 == 0 {
                    continue;
                }
                let p = [(gx as f32 + 0.5) * gnv.cell_size, (gy as f32 + 0.5) * gnv.cell_size];
                if point_in_poly(p, &z.points) {
                    checked += 1;
                    assert!(
                        flags & 0x10 != 0,
                        "walkable cell ({},{}) inside no-ward {} missing GNV 0x10 bit (flags={flags:#04x})",
                        p[0],
                        p[1],
                        z.name
                    );
                }
            }
        }
        assert!(checked >= 5, "no-ward {} covered only {checked} walkable cells", z.name);
    }

    // 3. Cliff ward spots (models/effects/wardspot_00.vmdl in n0.vwnod_c): 4 pillars on stock map.
    let spots = extract_ward_spots(&[], &ix).unwrap();
    assert_eq!(spots.len(), 4, "expected 4 cliff ward spots, got {}", spots.len());
    for (label, ex, ey) in [
        ("Radiant Triangle cliff", -4352.0f32, -1024.0f32),
        ("Dire Triangle cliff", 4608.0, 768.0),
        ("Dire Main Jungle cliff", 1024.0, 3584.0),
        ("Radiant Main Jungle cliff", -1280.0, -4352.0),
    ] {
        let spot = spots
            .iter()
            .find(|s| (s.pos[0] - ex).hypot(s.pos[1] - ey) < 32.0)
            .unwrap_or_else(|| panic!("missing {label} near ({ex},{ey})"));
        assert!(gnv.walkable(spot.pos[0], spot.pos[1]), "{label} not walkable in GNV");
        let z = vhcg.height_at(spot.pos[0], spot.pos[1]).unwrap();
        assert!(z >= 390.0, "{label} height {z} too low for cliff pillar");
        let circle = ward_spot_circle(spot.pos, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS);
        for &[cx, cy] in &circle.points {
            let cz = vhcg.highest_near(cx, cy, WARD_STYLE.clear_radius).unwrap();
            assert!((cz - z).abs() < 12.0, "{label} ring vertex ({cx},{cy}) drifted off cliff top: {cz} vs {z}");
        }
    }

    // Optional visual review PNG for the reviewer.
    if let Ok(png_path) = std::env::var("MM_MARKS_PNG") {
        let hg_lines = derive_edges(&vhcg, &gnv);
        let hg_mesh = build_ribbon_mesh(&hg_lines, &vhcg);
        let camp_mesh =
            build_polylines_ribbon(&camps.iter().map(MarkPolygon::to_polyline).collect::<Vec<_>>(), &vhcg, CAMP_STYLE);
        let no_ward_mesh = build_polylines_ribbon(
            &no_wards.iter().map(MarkPolygon::to_polyline).collect::<Vec<_>>(),
            &vhcg,
            NO_WARD_STYLE,
        );
        let ward_mesh = build_polylines_ribbon(
            &spots.iter().map(|s| ward_spot_circle(s.pos, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS)).collect::<Vec<_>>(),
            &vhcg,
            WARD_STYLE,
        );
        render_overview_png(
            std::path::Path::new(&png_path),
            &vhcg,
            &gnv,
            &no_wards,
            &[
                (&hg_mesh, [255, 92, 52]),
                (&camp_mesh, [250, 204, 72]),
                (&no_ward_mesh, [240, 38, 62]),
                (&ward_mesh, [42, 245, 90]),
            ],
        );
    }

    // 4. End-to-end build_map with all 4 layers vs high-ground alone (byte-identity check).
    let hg_only_look = crate::map_build::MapLook { highground_line: true, ..Default::default() };
    let (hg_only_bytes, _) = crate::map_build::build_map(&ix, &ix, &hg_only_look).unwrap();
    let all_look = crate::map_build::MapLook {
        highground_line: true,
        camp_borders: true,
        ward_spots: true,
        no_ward_zones: true,
        ..Default::default()
    };
    let (all_bytes, said) = crate::map_build::build_map(&ix, &ix, &all_look).unwrap();
    assert!(said.contains("28 camps"), "{said}");
    assert!(said.contains("4 ward spots"), "{said}");
    assert!(said.contains("5 no-ward zones"), "{said}");

    let pid = std::process::id();
    let tmp_hg = std::env::temp_dir().join(format!("mm-marks-hg-{pid}.vpk"));
    let tmp_all = std::env::temp_dir().join(format!("mm-marks-all-{pid}.vpk"));
    std::fs::write(&tmp_hg, &hg_only_bytes).unwrap();
    std::fs::write(&tmp_all, &all_bytes).unwrap();
    let built_hg = Index::open(&tmp_hg).unwrap();
    let built_all = Index::open(&tmp_all).unwrap();

    assert_eq!(
        built_hg.read(HG_MODEL_COMPILED).unwrap().unwrap(),
        built_all.read(HG_MODEL_COMPILED).unwrap().unwrap(),
        "high-ground ribbon model must stay byte-identical"
    );
    for compiled in [HG_MODEL_COMPILED, CAMP_MODEL_COMPILED, WARD_MODEL_COMPILED, NO_WARD_MODEL_COMPILED] {
        assert!(built_all.has(compiled), "missing {compiled} in built map");
    }

    let orig_vwnod = ix.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    let orig_kv = kv3::read(resource::data(&orig_vwnod, "DATA", 0).unwrap()).unwrap();
    let orig_so_len = orig_kv.root.get("m_sceneObjects").unwrap().items().len();

    let vwnod = built_all.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    let vwnod_refs = resource::references(&vwnod).unwrap();
    let vmap = built_all.read("maps/dota.vmap_c").unwrap().unwrap();
    let vmap_refs = resource::references(&vmap).unwrap();
    for path in [HG_MODEL_PATH, CAMP_MODEL, WARD_MODEL, NO_WARD_MODEL] {
        assert!(vwnod_refs.iter().any(|r| r == path), "n0.vwnod_c missing ref {path}");
        assert!(vmap_refs.iter().any(|r| r == path), "dota.vmap_c missing ref {path}");
    }
    let kv = kv3::read(resource::data(&vwnod, "DATA", 0).unwrap()).unwrap();
    let so_len = kv.root.get("m_sceneObjects").unwrap().items().len();
    let li_len = kv.root.get("m_sceneObjectLayerIndices").unwrap().items().len();
    assert_eq!(so_len, orig_so_len + 4);
    assert_eq!(so_len, li_len);

    let _ = std::fs::remove_file(&tmp_hg);
    let _ = std::fs::remove_file(&tmp_all);
}
