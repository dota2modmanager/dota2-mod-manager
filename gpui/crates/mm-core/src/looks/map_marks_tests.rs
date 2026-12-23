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

    // 24-segment circle centered at (0, 0), radius 44.
    let circle = circle_polyline([0.0, 0.0, 400.0], RUNE_SPOT_RADIUS, RUNE_SPOT_SEGMENTS);
    assert_eq!(circle.points.len(), 24);
    let cmesh = build_polylines_ribbon(&[circle], &vhcg, RUNE_STYLE);
    assert_eq!(cmesh.positions.len(), (24 + 1) * 2);
    assert_eq!(cmesh.indices.len(), 24 * 6);
    for p in &cmesh.positions {
        let r = p[0].hypot(p[1]);
        assert!(
            (r - (RUNE_SPOT_RADIUS + RUNE_STYLE.half_width)).abs() < 1.0
                || (r - (RUNE_SPOT_RADIUS - RUNE_STYLE.half_width)).abs() < 1.0,
            "unexpected circle vertex radius {r}"
        );
    }
}

#[test]
fn ward_spot_outline_traces_non_circular_gridnav_and_vhcg_shapes() {
    let make_gnv = |walkable: &[(i32, i32)]| -> GridNav {
        let (gw, gh) = (12usize, 12usize);
        let mut raw = vec![0u8; 32 + gw * gh];
        raw[0..4].copy_from_slice(&0xfade_beadu32.to_le_bytes());
        raw[4..8].copy_from_slice(&64.0f32.to_le_bytes());
        raw[8..12].copy_from_slice(&32.0f32.to_le_bytes());
        raw[12..16].copy_from_slice(&32.0f32.to_le_bytes());
        raw[16..20].copy_from_slice(&(gw as i32).to_le_bytes());
        raw[20..24].copy_from_slice(&(gh as i32).to_le_bytes());
        raw[24..28].copy_from_slice(&(-6i32).to_le_bytes());
        raw[28..32].copy_from_slice(&(-6i32).to_le_bytes());
        raw[32..].fill(0x10);
        for &(gx, gy) in walkable {
            let (ix, iy) = ((gx + 6) as usize, (gy + 6) as usize);
            raw[32 + iy * gw + ix] = 0x01;
        }
        GridNav::parse(&raw).unwrap()
    };
    let vhcg = flat_height_grid(528.0);

    // 2x2 walkable square centered at (0, 0): 4 corners, area 128*128, non-circular, contains center.
    let sq_gnv = make_gnv(&[(-1, -1), (0, -1), (-1, 0), (0, 0)]);
    let sq = ward_spot_outline(WardSpot { pos: [0.0, 0.0, 528.0] }, Some(&sq_gnv), &vhcg);
    assert!(sq.closed);
    assert_eq!(sq.points.len(), 4);
    assert!((polygon_area(&sq.points) - 16_384.0).abs() < 1e-2);
    assert!(point_in_poly([0.0, 0.0], &sq.points));
    assert!(point_in_poly([60.0, 60.0], &sq.points), "corner outside r=64 circle must be inside");
    assert!(!point_in_poly([70.0, 0.0], &sq.points), "point outside cardinal edge must be outside");

    // Non-convex L-shaped 3-cell pillar: 6 corners, excludes missing (+x,+y) quadrant, contains center.
    let l_gnv = make_gnv(&[(-1, -1), (0, -1), (-1, 0)]);
    let l_poly = ward_spot_outline(WardSpot { pos: [-32.0, -32.0, 528.0] }, Some(&l_gnv), &vhcg);
    assert!(l_poly.closed);
    assert_eq!(l_poly.points.len(), 6);
    assert!((polygon_area(&l_poly.points) - 3.0 * 64.0 * 64.0).abs() < 1e-2);
    assert!(point_in_poly([-32.0, -32.0], &l_poly.points));
    assert!(!point_in_poly([32.0, 32.0], &l_poly.points));

    // When GridNav is absent and HeightGrid is an unbounded flat plane, falls back cleanly to a circle.
    let fb = ward_spot_outline(WardSpot { pos: [0.0, 0.0, 528.0] }, None, &vhcg);
    assert!(fb.closed && fb.points.len() == WARD_SPOT_SEGMENTS);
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
        .map(|v| Node::new(Value::Number { ty: 19, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) }))
        .collect();
    vp.insert("m_value".into(), Node::new(Value::Array { items: white, element: None, ty: 8 }));
    mat_map.insert(
        "m_vectorParams".into(),
        Node::new(Value::Array { items: vec![Node::new(Value::Object(vp.into()))], element: None, ty: 8 }),
    );
    let data = kv3::write(&Block::made(Node::new(Value::Object(mat_map.into())))).unwrap();
    let vmat = resource::made(&[("DATA", data)]);
    let units_txt = br#""DOTAUnits"
{
    // comment with { brace }
    "npc_dota_observer_wards"
    {
        "BaseClass"            "npc_dota_ward_base"
        "VisionDaytimeRange"   "1500" // daytime range
        "VisionNighttimeRange" "1500"
    }
}
"#;
    let pak_bytes = crate::vpk::build(&[
        entry_at("materials/dev/white.vmat_c", vmat.into()),
        entry_at(UNITS_SCRIPT_PATH, units_txt.as_slice().into()),
    ]);
    let tmp = std::env::temp_dir().join(format!("mm-marks-mat-{}.vpk", std::process::id()));
    std::fs::write(&tmp, &pak_bytes).unwrap();
    let pak = Index::open(&tmp).unwrap();

    let all_flags = MapMarksFlags {
        camp_borders: true,
        ward_spots: true,
        no_ward_zones: true,
        rune_spots: true,
        ward_vision: true,
        roshan_pit: true,
        tormentor_area: true,
    };
    let mats = pick_mark_materials(&pak, all_flags, &crate::map_line_style::LineStyle::default());
    assert_eq!(mats.ward_vision_radius, Some(1500.0));
    for (mat, path, srgb) in [
        (mats.camp_borders.as_ref().unwrap(), CAMP_MATERIAL, CAMP_SRGB),
        (mats.ward_spots.as_ref().unwrap(), WARD_MATERIAL, WARD_SRGB),
        (mats.no_ward_zones.as_ref().unwrap(), NO_WARD_MATERIAL, NO_WARD_SRGB),
        (mats.rune_spots.as_ref().unwrap(), RUNE_MATERIAL, RUNE_SRGB),
        (mats.ward_vision.as_ref().unwrap(), WARD_VISION_MATERIAL, WARD_VISION_SRGB),
        (mats.roshan_pit.as_ref().unwrap(), ROSHAN_MATERIAL, ROSHAN_SRGB),
        (mats.tormentor_area.as_ref().unwrap(), TORMENTOR_MATERIAL, TORMENTOR_SRGB),
    ] {
        assert_eq!(mat.path, path);
        assert_eq!(mat.tint_linear, [1.0, 1.0, 1.0]);
        let parsed = crate::loadout_material::read_loadout_material(mat.bytes.as_deref()).unwrap();
        let tint = parsed.vectors.get("g_vColorTint").unwrap();
        let want = crate::highground::dim_srgb(srgb);
        for c in 0..3 {
            assert!((tint[c] - want[c]).abs() < 1e-4, "{path} channel {c}: {} vs {}", tint[c], want[c]);
        }
    }
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn unit_script_parser_and_is_plain_gating() {
    let script = br#""DOTAUnits"
{
    "other_unit" { "VisionDaytimeRange" "1800" }
    // inline { brace } in comment
    "npc_dota_lantern"
    {
        "VisionDaytimeRange" "800"
        "VisionNighttimeRange" "450"
    }
}
"#;
    assert_eq!(parse_unit_property(script, b"npc_dota_lantern", b"VisionDaytimeRange"), Some(800.0));
    assert_eq!(parse_unit_property(script, b"npc_dota_lantern", b"MissingKey"), None);

    assert!(crate::map_build::MapLook::default().is_plain());
    for (label, look) in [
        ("camp_borders", crate::map_build::MapLook { camp_borders: true, ..Default::default() }),
        ("ward_spots", crate::map_build::MapLook { ward_spots: true, ..Default::default() }),
        ("no_ward_zones", crate::map_build::MapLook { no_ward_zones: true, ..Default::default() }),
        ("rune_spots", crate::map_build::MapLook { rune_spots: true, ..Default::default() }),
        ("ward_vision", crate::map_build::MapLook { ward_vision: true, ..Default::default() }),
        ("roshan_pit", crate::map_build::MapLook { roshan_pit: true, ..Default::default() }),
        ("tormentor_area", crate::map_build::MapLook { tormentor_area: true, ..Default::default() }),
    ] {
        assert!(!look.is_plain(), "{label} must make MapLook::is_plain false");
        assert!(look.mark_flags().any(), "{label} must set MapMarksFlags::any");
    }

    // All flags off must short-circuit without touching maps/dota.vhcg.
    let empty_vpk = crate::vpk::build(&[]);
    let tmp = std::env::temp_dir().join(format!("mm-marks-empty-{}.vpk", std::process::id()));
    std::fs::write(&tmp, &empty_vpk).unwrap();
    let ix = Index::open(&tmp).unwrap();
    let mut entries = Vec::new();
    let counts = add_map_marks(
        &mut entries,
        &ix,
        MapMarksFlags::default(),
        &MapMarksMaterials::default(),
        &crate::map_line_style::LineStyle::default(),
    )
    .unwrap();
    assert_eq!(counts.rune_spots + counts.ward_hills + counts.roshan_pits + counts.tormentors, 0);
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

    // 3. Cliff ward spots (models/effects/wardspot_00.vmdl in n0.vwnod_c): 4 pillars on stock map,
    //    each outlined by its walkable, non-no-ward GridNav plateau (128x128 square on stock map).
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
        let outline = ward_spot_outline(*spot, Some(&gnv), &vhcg);
        assert!(outline.closed, "{label} outline must be closed");
        assert_eq!(outline.points.len(), 4, "{label} expected 4-corner 2x2 GridNav square");
        assert!(point_in_poly([spot.pos[0], spot.pos[1]], &outline.points), "{label} outline must contain center");
        let area = polygon_area(&outline.points);
        assert!((area - 16_384.0).abs() < 1.0, "{label} area {area:.1} != 128x128");
        // Non-circular: corners reach ~90.5u while edge midpoints sit at 64u.
        let corner_r = (outline.points[0][0] - spot.pos[0]).hypot(outline.points[0][1] - spot.pos[1]);
        assert!(corner_r > 85.0, "{label} corner radius {corner_r:.1} looks circular");
        // HeightGrid-only fallback traces the same 128x128 flat cliff top.
        let vhcg_only = ward_spot_outline(*spot, None, &vhcg);
        assert!(vhcg_only.closed && (polygon_area(&vhcg_only.points) - 16_384.0).abs() < 1.0);
        for &[cx, cy] in &outline.points {
            let cz = vhcg.highest_near(cx, cy, WARD_STYLE.clear_radius).unwrap();
            assert!((cz - z).abs() < 12.0, "{label} outline vertex ({cx},{cy}) drifted off cliff top: {cz} vs {z}");
        }
    }

    // 4. Rune spawn spots (`dota_item_rune_spawner*`): 2 power/water river + 2 jungle bounty = 4.
    let runes = extract_rune_spots(&[], &ix).unwrap();
    assert_eq!(runes.len(), 4, "expected 4 rune spots, got {}", runes.len());
    for (label, ex, ey) in [
        ("Top river power/water rune", -1640.0f32, 1112.0f32),
        ("Bot river power/water rune", 1180.0, -1216.0),
        ("Dire jungle bounty rune", -996.5, 4431.4),
        ("Radiant jungle bounty rune", 595.0, -4660.0),
    ] {
        let spot = runes
            .iter()
            .find(|r| (r.pos[0] - ex).hypot(r.pos[1] - ey) < 32.0)
            .unwrap_or_else(|| panic!("missing {label} near ({ex},{ey})"));
        assert!(!spot.name.is_empty(), "{label} missing entity name");
        assert!(gnv.walkable(spot.pos[0], spot.pos[1]), "{label} not walkable in GNV");
        let circle = circle_polyline(spot.pos, RUNE_SPOT_RADIUS, RUNE_SPOT_SEGMENTS);
        for &[cx, cy] in &circle.points {
            assert!(
                vhcg.highest_near(cx, cy, RUNE_STYLE.clear_radius).is_some(),
                "{label} ring vertex ({cx},{cy}) off height grid"
            );
        }
    }

    // 5. Ward vision: one dashed Observer Ward circle per hill of ward spots, on the height grid.
    let hills = ward_hills(&spots);
    assert!(!hills.is_empty() && hills.len() <= spots.len(), "{} hills from {} spots", hills.len(), spots.len());
    let ward_r = std::path::Path::new(&map_path)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("pak01-props.vpk"))
        .filter(|p| p.is_file())
        .and_then(|p| Index::open(&p).ok())
        .map(|pak| read_ward_vision_radius(&pak))
        .unwrap_or(WARD_VISION_RADIUS);
    let dashes: Vec<RibbonPolyline> =
        hills.iter().flat_map(|h| dashed_circle(*h, ward_r, WARD_VISION_DASHES)).collect();
    assert_eq!(dashes.len(), hills.len() * WARD_VISION_DASHES);

    // 6. Roshan pit borders (`trigger_boss_attackable`): 2 pits enclosing both Roshan spawn centers.
    let roshan_pits = extract_roshan_pits(&[], &ix).unwrap();
    assert_eq!(roshan_pits.len(), 2, "expected 2 Roshan pits, got {}", roshan_pits.len());
    for pit in &roshan_pits {
        assert!(pit.points.len() >= 6, "roshan pit {} has {} verts", pit.name, pit.points.len());
        let area = pit.area();
        assert!((350_000.0..=550_000.0).contains(&area), "roshan pit {} area {area:.0}", pit.name);
        for &[x, y] in &pit.points {
            assert!(
                vhcg.highest_near(x, y, ROSHAN_STYLE.clear_radius).is_some(),
                "roshan pit {} vertex ({x},{y}) off height grid",
                pit.name
            );
        }
    }
    for (label, rx, ry) in [("Bot Roshan pit", 2859.8f32, -2764.8f32), ("Top Roshan pit", -3194.3, 2394.6)] {
        assert!(
            roshan_pits.iter().any(|p| point_in_poly([rx, ry], &p.points)),
            "{label} spawn ({rx},{ry}) not enclosed by any Roshan pit polygon"
        );
    }

    // 7. Tormentor areas (`npc_dota_miniboss_spawner` + `miniboss_location_*`): 2 corner spawns, r = 1200.
    let tormentors = extract_tormentors(&[], &ix).unwrap();
    assert_eq!(tormentors.len(), 2, "expected 2 Tormentor spawns, got {}", tormentors.len());
    for (label, tx, ty) in
        [("Radiant corner Tormentor", 7744.0f32, -6208.0f32), ("Dire corner Tormentor", -7680.0, 6336.0)]
    {
        let spot = tormentors
            .iter()
            .find(|t| (t.pos[0] - tx).hypot(t.pos[1] - ty) < 32.0)
            .unwrap_or_else(|| panic!("missing {label} near ({tx},{ty})"));
        assert!(!spot.name.is_empty(), "{label} missing entity name");
        assert!(vhcg.height_at(spot.pos[0], spot.pos[1]).is_some(), "{label} off height grid");
        let circle = circle_polyline(spot.pos, TORMENTOR_AREA_RADIUS, TORMENTOR_SEGMENTS);
        for &[cx, cy] in &circle.points {
            assert!(
                vhcg.highest_near(cx, cy, TORMENTOR_STYLE.clear_radius).is_some(),
                "{label} ring vertex ({cx},{cy}) off height grid"
            );
        }
    }

    // Optional visual review PNG for the reviewer.
    if let Ok(png_path) = std::env::var("MM_MARKS_PNG") {
        let hg_lines = derive_edges(&vhcg, &gnv);
        let hg_mesh = build_ribbon_mesh(&hg_lines, &vhcg, crate::highground::RIBBON_HALF_WIDTH);
        let camp_mesh =
            build_polylines_ribbon(&camps.iter().map(MarkPolygon::to_polyline).collect::<Vec<_>>(), &vhcg, CAMP_STYLE);
        let no_ward_mesh = build_polylines_ribbon(
            &no_wards.iter().map(MarkPolygon::to_polyline).collect::<Vec<_>>(),
            &vhcg,
            NO_WARD_STYLE,
        );
        let ward_mesh = build_polylines_ribbon(
            &spots.iter().map(|s| ward_spot_outline(*s, Some(&gnv), &vhcg)).collect::<Vec<_>>(),
            &vhcg,
            WARD_STYLE,
        );
        let rune_mesh = build_polylines_ribbon(
            &runes.iter().map(|r| circle_polyline(r.pos, RUNE_SPOT_RADIUS, RUNE_SPOT_SEGMENTS)).collect::<Vec<_>>(),
            &vhcg,
            RUNE_STYLE,
        );
        let vision_mesh = build_polylines_ribbon(&dashes, &vhcg, WARD_VISION_STYLE);
        let roshan_mesh = build_polylines_ribbon(
            &roshan_pits.iter().map(MarkPolygon::to_polyline).collect::<Vec<_>>(),
            &vhcg,
            ROSHAN_STYLE,
        );
        let tormentor_mesh = build_polylines_ribbon(
            &tormentors
                .iter()
                .map(|t| circle_polyline(t.pos, TORMENTOR_AREA_RADIUS, TORMENTOR_SEGMENTS))
                .collect::<Vec<_>>(),
            &vhcg,
            TORMENTOR_STYLE,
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
                (&tormentor_mesh, [245, 62, 199]),
                (&vision_mesh, [219, 230, 255]),
                (&roshan_mesh, [250, 122, 31]),
                (&rune_mesh, [31, 224, 245]),
            ],
        );
    }

    // 8. End-to-end build_map with all 8 layers vs high-ground alone (byte-identity check).
    let hg_only_look = crate::map_build::MapLook { highground_line: true, ..Default::default() };
    let (hg_only_bytes, _) = crate::map_build::build_map(&ix, &ix, &hg_only_look).unwrap();
    let all_look = crate::map_build::MapLook {
        highground_line: true,
        camp_borders: true,
        ward_spots: true,
        no_ward_zones: true,
        rune_spots: true,
        ward_vision: true,
        roshan_pit: true,
        tormentor_area: true,
        ..Default::default()
    };
    let (all_bytes, said) = crate::map_build::build_map(&ix, &ix, &all_look).unwrap();
    assert!(said.contains("28 camps"), "{said}");
    assert!(said.contains("4 ward spots"), "{said}");
    assert!(said.contains("5 no-ward zones"), "{said}");
    assert!(said.contains("4 runes"), "{said}");
    assert!(said.contains(&format!("{} ward hills", hills.len())), "{said}");
    assert!(said.contains("2 roshan pits"), "{said}");
    assert!(said.contains("2 tormentors"), "{said}");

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
    for compiled in [
        HG_MODEL_COMPILED,
        CAMP_MODEL_COMPILED,
        WARD_MODEL_COMPILED,
        NO_WARD_MODEL_COMPILED,
        RUNE_MODEL_COMPILED,
        WARD_VISION_MODEL_COMPILED,
        ROSHAN_MODEL_COMPILED,
        TORMENTOR_MODEL_COMPILED,
    ] {
        assert!(built_all.has(compiled), "missing {compiled} in built map");
    }

    let orig_vwnod = ix.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    let orig_kv = kv3::read(resource::data(&orig_vwnod, "DATA", 0).unwrap()).unwrap();
    let orig_so_len = orig_kv.root.get("m_sceneObjects").unwrap().items().len();

    let vwnod = built_all.read("maps/dota/worldnodes/n0.vwnod_c").unwrap().unwrap();
    let vwnod_refs = resource::references(&vwnod).unwrap();
    let vmap = built_all.read("maps/dota.vmap_c").unwrap().unwrap();
    let vmap_refs = resource::references(&vmap).unwrap();
    for path in [
        HG_MODEL_PATH,
        CAMP_MODEL,
        WARD_MODEL,
        NO_WARD_MODEL,
        RUNE_MODEL,
        WARD_VISION_MODEL,
        ROSHAN_MODEL,
        TORMENTOR_MODEL,
    ] {
        assert!(vwnod_refs.iter().any(|r| r == path), "n0.vwnod_c missing ref {path}");
        assert!(vmap_refs.iter().any(|r| r == path), "dota.vmap_c missing ref {path}");
    }
    let kv = kv3::read(resource::data(&vwnod, "DATA", 0).unwrap()).unwrap();
    let so_len = kv.root.get("m_sceneObjects").unwrap().items().len();
    let li_len = kv.root.get("m_sceneObjectLayerIndices").unwrap().items().len();
    assert_eq!(so_len, orig_so_len + 8);
    assert_eq!(so_len, li_len);

    let _ = std::fs::remove_file(&tmp_hg);
    let _ = std::fs::remove_file(&tmp_all);
}

/// A mark on the river bed (z 0) stands above the river's water (z 16), where it can be seen.
#[test]
fn marks_on_the_river_bed_stay_above_the_water() {
    let vhcg = flat_height_grid(0.0);
    let circle = circle_polyline([0.0, 0.0, 0.0], 90.0, 24);
    let mesh = build_polylines_ribbon(&[circle], &vhcg, WARD_STYLE);
    assert!(!mesh.positions.is_empty());
    for p in &mesh.positions {
        assert!((p[2] - (crate::highground::RIVER_WATER_Z + WARD_STYLE.z_lift)).abs() < 1e-3, "z {}", p[2]);
    }
}

#[test]
fn ward_spots_close_together_are_one_hill() {
    let at = |x: f32, y: f32| WardSpot { pos: [x, y, 128.0] };
    // a chain 300 apart is one hill even though its ends are 600 apart; the far spot is its own
    let hills = ward_hills(&[at(0.0, 0.0), at(5000.0, 0.0), at(600.0, 0.0), at(300.0, 0.0)]);
    assert_eq!(hills.len(), 2, "{hills:?}");
    assert!(hills.iter().any(|h| (h[0] - 300.0).abs() < 1e-3 && h[1].abs() < 1e-3), "{hills:?}");
    assert!(hills.iter().any(|h| (h[0] - 5000.0).abs() < 1e-3), "{hills:?}");
}

#[test]
fn dashed_circle_is_open_arcs_on_the_radius() {
    let arcs = dashed_circle([100.0, -50.0, 0.0], 1600.0, WARD_VISION_DASHES);
    assert_eq!(arcs.len(), WARD_VISION_DASHES);
    for a in &arcs {
        assert!(!a.closed);
        for p in &a.points {
            let d = (p[0] - 100.0).hypot(p[1] + 50.0);
            assert!((d - 1600.0).abs() < 0.5, "{d}");
        }
    }
}
