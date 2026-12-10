//! Map ground mark overlays built alongside the high-ground line (`highground.rs`):
//! - Neutral camp spawn boxes (`terrain:camp-borders`): brush footprints of `trigger_multiple`
//!   volumes referenced by `npc_dota_neutral_spawner.VolumeName`.
//! - Cliff ward spots (`terrain:ward-spots`): `r = 64` circles centered on the carved-eye cliff
//!   markers (`models/effects/wardspot_00.vmdl` in `maps/dota/worldnodes/n0.vwnod_c`), which match
//!   the isolated walkable high-ground 2x2 pillars and `bad_result_position` triggers (the map's
//!   `info_target` `ward_spot_*` entities are stale bot hints, most sitting on flat low ground).
//! - No-ward zones (`terrain:no-ward-zones`): brush footprints of `trigger_no_wards` entities
//!   (fountains, Roshan pits, Dire secret shop). `world_physics.vmdl_c` carries no no-ward brushes.

use std::collections::BTreeSet;
use std::f32::consts::TAU;

use crate::highground::{
    build_polylines_ribbon, inject_ribbon_layer, pick_tinted_material, srgb_to_linear, HeightGrid, LineMaterial,
    RibbonPolyline, RibbonStyle,
};
use crate::kv3;
use crate::resource;
use crate::vpk::{Entry, Index};

pub const CAMP_MODEL: &str = "maps/dota/worldnodes/mm_camp_borders.vmdl";
#[cfg(test)]
pub const CAMP_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_camp_borders.vmdl_c";
pub const CAMP_MATERIAL: &str = "materials/d2mm_camp_borders.vmat";
pub const CAMP_MATERIAL_COMPILED: &str = "materials/d2mm_camp_borders.vmat_c";
/// Warm amber-gold for neutral camp spawn boxes.
pub const CAMP_SRGB: [f64; 3] = [0.98, 0.78, 0.28];

pub const WARD_MODEL: &str = "maps/dota/worldnodes/mm_ward_spots.vmdl";
#[cfg(test)]
pub const WARD_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_ward_spots.vmdl_c";
pub const WARD_MATERIAL: &str = "materials/d2mm_ward_spots.vmat";
pub const WARD_MATERIAL_COMPILED: &str = "materials/d2mm_ward_spots.vmat_c";
/// Bright green for cliff ward spots.
pub const WARD_SRGB: [f64; 3] = [0.16, 0.94, 0.34];
/// Radius matching the 128x128 (2x2 GridNav cell) walkable cliff pillar tops.
pub const WARD_SPOT_RADIUS: f32 = 64.0;
pub const WARD_SPOT_SEGMENTS: usize = 24;

pub const NO_WARD_MODEL: &str = "maps/dota/worldnodes/mm_no_ward_zones.vmdl";
#[cfg(test)]
pub const NO_WARD_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_no_ward_zones.vmdl_c";
pub const NO_WARD_MATERIAL: &str = "materials/d2mm_no_ward_zones.vmat";
pub const NO_WARD_MATERIAL_COMPILED: &str = "materials/d2mm_no_ward_zones.vmat_c";
/// High-contrast red for no-ward trigger zones.
pub const NO_WARD_SRGB: [f64; 3] = [0.92, 0.14, 0.22];

/// Thin lines (half width 4.5) that mark the ground without hiding it; distinct z-lifts per layer (high-ground uses 8.0) prevent Z-fighting where outlines cross.
pub const CAMP_STYLE: RibbonStyle =
    RibbonStyle { half_width: 4.5, z_lift: 8.5, clear_radius: 32.0, max_segment_len: 64.0 };
pub const NO_WARD_STYLE: RibbonStyle =
    RibbonStyle { half_width: 4.5, z_lift: 9.0, clear_radius: 32.0, max_segment_len: 64.0 };
/// Clear radius 40 matches high-ground and keeps the ring lip at the cliff-top height instead of
/// sagging down the vertical cliff sides.
pub const WARD_STYLE: RibbonStyle =
    RibbonStyle { half_width: 4.5, z_lift: 9.5, clear_radius: 40.0, max_segment_len: 0.0 };

/// One extracted 2D footprint polygon in Source 2 world XY coordinates.
#[derive(Debug, Clone)]
pub struct MarkPolygon {
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: String,
    pub points: Vec<[f32; 2]>,
    pub fallback_z: f32,
}

impl MarkPolygon {
    #[cfg(test)]
    pub fn area(&self) -> f64 {
        polygon_area(&self.points)
    }

    pub fn to_polyline(&self) -> RibbonPolyline {
        RibbonPolyline { points: self.points.clone(), fallback_z: self.fallback_z, closed: true }
    }
}

/// One cliff ward spot center in Source 2 world coordinates.
#[derive(Debug, Clone, Copy)]
pub struct WardSpot {
    pub pos: [f32; 3],
}

/// Prepared tinted materials for each map-mark layer (cloned from pak01 when available).
#[derive(Debug, Clone, Default)]
pub struct MapMarksMaterials {
    pub camp_borders: Option<LineMaterial>,
    pub ward_spots: Option<LineMaterial>,
    pub no_ward_zones: Option<LineMaterial>,
}

/// Number of features injected per mark layer, for build logs and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct MapMarksCounts {
    pub camps: usize,
    pub ward_spots: usize,
    pub no_ward_zones: usize,
}

/// Prepare tinted solid materials from `pak01_dir.vpk` for the enabled mark layers.
pub fn pick_mark_materials(pak: &Index, camps: bool, wards: bool, no_wards: bool) -> MapMarksMaterials {
    MapMarksMaterials {
        camp_borders: if camps {
            pick_tinted_material(pak, CAMP_MATERIAL, CAMP_SRGB, srgb_to_linear(CAMP_SRGB))
        } else {
            None
        },
        ward_spots: if wards {
            pick_tinted_material(pak, WARD_MATERIAL, WARD_SRGB, srgb_to_linear(WARD_SRGB))
        } else {
            None
        },
        no_ward_zones: if no_wards {
            pick_tinted_material(pak, NO_WARD_MATERIAL, NO_WARD_SRGB, srgb_to_linear(NO_WARD_SRGB))
        } else {
            None
        },
    }
}

fn read_entry(entries: &[Entry], default_map: &Index, path: &str) -> Option<Vec<u8>> {
    let norm = path.replace('\\', "/").to_lowercase();
    entries
        .iter()
        .find(|e| e.path().eq_ignore_ascii_case(&norm))
        .map(|e| e.data.to_vec())
        .or_else(|| default_map.read(&norm).ok().flatten())
}

fn vents_blobs(entries: &[Entry], default_map: &Index) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let primary: Vec<Vec<u8>> = entries
        .iter()
        .filter(|e| e.path().to_ascii_lowercase().ends_with(".vents_c"))
        .map(|e| e.data.to_vec())
        .collect();
    let fallback: Vec<Vec<u8>> = default_map
        .paths()
        .filter(|p| p.to_ascii_lowercase().ends_with(".vents_c"))
        .filter_map(|p| default_map.read(p).ok().flatten())
        .collect();
    (primary, fallback)
}

/// Case-insensitive object member lookup (binary `.vents_c` preserves PascalCase keys like
/// `VolumeName` and `StartDisabled` that decompiled text lumps lowercase).
fn get_ci<'a>(node: &'a kv3::Node, key: &str) -> Option<&'a kv3::Node> {
    let kv3::Value::Object(map) = &node.value else { return None };
    map.get(key).or_else(|| map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
}

fn read_vec3(kv: &kv3::Block, node: Option<&kv3::Node>, default: [f64; 3]) -> [f64; 3] {
    let vals: Vec<f64> = match node.map(|n| &n.value) {
        Some(kv3::Value::Array { items, .. }) => items.iter().filter_map(|i| kv.number_of(i)).collect(),
        Some(kv3::Value::Str(t)) => t.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
        _ => Vec::new(),
    };
    if vals.len() >= 3 {
        [vals[0], vals[1], vals[2]]
    } else {
        default
    }
}

fn is_truthy(kv: &kv3::Block, node: Option<&kv3::Node>) -> bool {
    let Some(n) = node else { return false };
    match &n.value {
        kv3::Value::Other { ty: 13, .. } => true,
        kv3::Value::Other { ty: 2, value: Some(v) } => *v != 0,
        kv3::Value::Str(s) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"),
        kv3::Value::Number { .. } => kv.number_of(n).is_some_and(|v| v != 0.0),
        _ => false,
    }
}

/// Source 2 entity transform: scale, then `Rz(yaw) * Ry(pitch) * Rx(roll)`, then translate.
/// Verified 100% against `maps/dota.gnv` no-ward bits on all rotated `trigger_no_wards` brushes.
fn transform_point(p: [f32; 3], origin: [f64; 3], angles: [f64; 3], scales: [f64; 3]) -> [f32; 3] {
    let [pitch, yaw, roll] = angles.map(f64::to_radians);
    let (sp, cp, sy, cy, sr, cr) = (pitch.sin(), pitch.cos(), yaw.sin(), yaw.cos(), roll.sin(), roll.cos());
    let r = [
        [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
        [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
        [-sp, cp * sr, cp * cr],
    ];
    let x = p[0] as f64 * scales[0];
    let y = p[1] as f64 * scales[1];
    let z = p[2] as f64 * scales[2];
    [
        (r[0][0] * x + r[0][1] * y + r[0][2] * z + origin[0]) as f32,
        (r[1][0] * x + r[1][1] * y + r[1][2] * z + origin[1]) as f32,
        (r[2][0] * x + r[2][1] * y + r[2][2] * z + origin[2]) as f32,
    ]
}

/// 2D convex hull (Andrew's monotone chain), returning vertices in CCW order.
pub fn convex_hull_2d(mut pts: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])));
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-2 && (a[1] - b[1]).abs() < 1e-2);
    if pts.len() <= 2 {
        return pts;
    }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| -> f64 {
        (a[0] as f64 - o[0] as f64) * (b[1] as f64 - o[1] as f64)
            - (a[1] as f64 - o[1] as f64) * (b[0] as f64 - o[0] as f64)
    };
    let mut lower: Vec<[f32; 2]> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 1e-3 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<[f32; 2]> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 1e-3 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

pub fn polygon_area(pts: &[[f32; 2]]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    0.5 * sum.abs()
}

/// Extract local-space 3D vertex clouds for each convex hull inside a brush model's `PHYS` block.
fn read_brush_hulls(vmdl_bytes: &[u8]) -> Result<Vec<Vec<[f32; 3]>>, String> {
    let phys_raw = resource::data(vmdl_bytes, "PHYS", 0).map_err(|e| e.to_string())?;
    let phys = kv3::read(phys_raw).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let Some(parts) = phys.root.get("m_parts").map(kv3::Node::items) else { return Ok(out) };
    for part in parts {
        let Some(hulls) = part.get("m_rnShape").and_then(|s| s.get("m_hulls")).map(kv3::Node::items) else {
            continue;
        };
        for h in hulls {
            let Some(hull) = h.get("m_Hull") else { continue };
            if let Some(kv3::Value::Blob(bi)) = hull.get("m_VertexPositions").map(|n| &n.value) {
                let b = &phys.blobs[*bi];
                let pts: Vec<[f32; 3]> = b
                    .as_chunks::<12>()
                    .0
                    .iter()
                    .map(|c| {
                        [
                            f32::from_le_bytes(c[0..4].try_into().unwrap()),
                            f32::from_le_bytes(c[4..8].try_into().unwrap()),
                            f32::from_le_bytes(c[8..12].try_into().unwrap()),
                        ]
                    })
                    .collect();
                if !pts.is_empty() {
                    out.push(pts);
                    continue;
                }
            }
            if let Some(bounds) = hull.get("m_Bounds") {
                let lo = read_vec3(&phys, bounds.get("m_vMinBounds"), [0.0; 3]);
                let hi = read_vec3(&phys, bounds.get("m_vMaxBounds"), [0.0; 3]);
                if hi[0] > lo[0] && hi[1] > lo[1] {
                    out.push(vec![
                        [lo[0] as f32, lo[1] as f32, lo[2] as f32],
                        [hi[0] as f32, lo[1] as f32, lo[2] as f32],
                        [hi[0] as f32, hi[1] as f32, lo[2] as f32],
                        [lo[0] as f32, hi[1] as f32, lo[2] as f32],
                    ]);
                }
            }
        }
    }
    Ok(out)
}

/// Convert a brush entity's hulls into 2D XY outline polygon(s). When Hammer split a single convex
/// brush (like the two 5-sided fountains) into adjacent hulls whose combined convex hull matches
/// the sum of their areas, collapse them into one outer perimeter without an internal seam.
fn brush_entity_footprints(
    vmdl_bytes: &[u8],
    name: &str,
    origin: [f64; 3],
    angles: [f64; 3],
    scales: [f64; 3],
) -> Result<Vec<MarkPolygon>, String> {
    let hulls = read_brush_hulls(vmdl_bytes)?;
    let mut polys: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut all_xy: Vec<[f32; 2]> = Vec::new();
    for pts in hulls {
        let xy: Vec<[f32; 2]> = pts
            .into_iter()
            .map(|p| {
                let tp = transform_point(p, origin, angles, scales);
                [tp[0], tp[1]]
            })
            .collect();
        let hull = convex_hull_2d(xy);
        if hull.len() >= 3 {
            all_xy.extend_from_slice(&hull);
            polys.push(hull);
        }
    }
    if polys.len() > 1 {
        let combined = convex_hull_2d(all_xy);
        let sum_area: f64 = polys.iter().map(|p| polygon_area(p)).sum();
        let comb_area = polygon_area(&combined);
        if comb_area > 0.0 && (sum_area / comb_area - 1.0).abs() <= 0.02 {
            polys = vec![combined];
        }
    }
    Ok(polys
        .into_iter()
        .map(|points| MarkPolygon { name: name.to_string(), points, fallback_z: origin[2] as f32 })
        .collect())
}

fn compiled_model_path(raw: &str) -> String {
    let clean = raw.trim().trim_start_matches("resource_name:").trim().trim_matches('"').replace('\\', "/");
    if clean.to_ascii_lowercase().ends_with("_c") {
        clean
    } else {
        format!("{clean}_c")
    }
}

fn extract_camps_from_lumps(
    lumps: &[Vec<u8>],
    entries: &[Entry],
    default_map: &Index,
) -> Result<Vec<MarkPolygon>, String> {
    let mut spawner_vols: BTreeSet<String> = BTreeSet::new();
    let mut parsed_lumps = Vec::new();
    for lump in lumps {
        let Ok(data) = resource::data(lump, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(kv3::Node::items).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if get_ci(v, "classname").and_then(kv3::Node::as_str) == Some("npc_dota_neutral_spawner") {
                if let Some(vn) = get_ci(v, "volumename").and_then(kv3::Node::as_str) {
                    if !vn.is_empty() {
                        spawner_vols.insert(vn.to_string());
                    }
                }
            }
        }
        parsed_lumps.push(kv);
    }
    let mut out = Vec::new();
    for kv in &parsed_lumps {
        for e in kv.root.get("m_entityKeyValues").map(kv3::Node::items).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if get_ci(v, "classname").and_then(kv3::Node::as_str) != Some("trigger_multiple") {
                continue;
            }
            if is_truthy(kv, get_ci(v, "startdisabled")) {
                continue;
            }
            let tn = get_ci(v, "targetname").and_then(kv3::Node::as_str).unwrap_or("");
            let is_camp = if !spawner_vols.is_empty() {
                spawner_vols.contains(tn)
            } else {
                tn.to_ascii_lowercase().contains("neutralcamp")
            };
            if !is_camp {
                continue;
            }
            let Some(model) = get_ci(v, "model").and_then(kv3::Node::as_str) else { continue };
            let path = compiled_model_path(model);
            let Some(vmdl) = read_entry(entries, default_map, &path) else { continue };
            let origin = read_vec3(kv, get_ci(v, "origin"), [0.0; 3]);
            let angles = read_vec3(kv, get_ci(v, "angles"), [0.0; 3]);
            let scales = read_vec3(kv, get_ci(v, "scales"), [1.0; 3]);
            out.extend(brush_entity_footprints(&vmdl, tn, origin, angles, scales)?);
        }
    }
    Ok(out)
}

fn extract_no_wards_from_lumps(
    lumps: &[Vec<u8>],
    entries: &[Entry],
    default_map: &Index,
) -> Result<Vec<MarkPolygon>, String> {
    let mut out = Vec::new();
    for lump in lumps {
        let Ok(data) = resource::data(lump, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(kv3::Node::items).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if get_ci(v, "classname").and_then(kv3::Node::as_str) != Some("trigger_no_wards") {
                continue;
            }
            if is_truthy(&kv, get_ci(v, "startdisabled")) {
                continue;
            }
            let Some(model) = get_ci(v, "model").and_then(kv3::Node::as_str) else { continue };
            let path = compiled_model_path(model);
            let Some(vmdl) = read_entry(entries, default_map, &path) else { continue };
            let origin = read_vec3(&kv, get_ci(v, "origin"), [0.0; 3]);
            let angles = read_vec3(&kv, get_ci(v, "angles"), [0.0; 3]);
            let scales = read_vec3(&kv, get_ci(v, "scales"), [1.0; 3]);
            let label = get_ci(v, "targetname").and_then(kv3::Node::as_str).filter(|s| !s.is_empty()).unwrap_or(model);
            out.extend(brush_entity_footprints(&vmdl, label, origin, angles, scales)?);
        }
    }
    Ok(out)
}

/// Extract all neutral camp spawn box outlines from the built map (falling back to `default_map`).
pub fn extract_camp_borders(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkPolygon>, String> {
    let (primary, fallback) = vents_blobs(entries, default_map);
    let camps = extract_camps_from_lumps(&primary, entries, default_map)?;
    if !camps.is_empty() {
        return Ok(camps);
    }
    extract_camps_from_lumps(&fallback, entries, default_map)
}

/// Extract all `trigger_no_wards` zone outlines from the built map (falling back to `default_map`).
pub fn extract_no_ward_zones(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkPolygon>, String> {
    let (primary, fallback) = vents_blobs(entries, default_map);
    let zones = extract_no_wards_from_lumps(&primary, entries, default_map)?;
    if !zones.is_empty() {
        return Ok(zones);
    }
    extract_no_wards_from_lumps(&fallback, entries, default_map)
}

fn ward_spots_from_worldnode(vwnod: &[u8]) -> Result<Vec<WardSpot>, String> {
    let data = resource::data(vwnod, "DATA", 0).map_err(|e| e.to_string())?;
    let kv = kv3::read(data).map_err(|e| e.to_string())?;
    let layer_names: Vec<&str> = kv
        .root
        .get("m_layerNames")
        .map(|n| n.items().iter().filter_map(kv3::Node::as_str).collect())
        .unwrap_or_default();
    let layer_indices = kv.root.get("m_sceneObjectLayerIndices").map(kv3::Node::items).unwrap_or(&[]);
    let mut out: Vec<WardSpot> = Vec::new();
    for (i, obj) in kv.root.get("m_sceneObjects").map(kv3::Node::items).unwrap_or(&[]).iter().enumerate() {
        let Some(model) = obj.get("m_renderableModel").and_then(kv3::Node::as_str) else { continue };
        if !model.to_ascii_lowercase().contains("wardspot") {
            continue;
        }
        if let Some(li) = layer_indices.get(i).and_then(|n| kv.number_of(n)).map(|v| v as usize) {
            if layer_names.get(li).is_some_and(|name| name.to_ascii_lowercase().contains("destruction")) {
                continue;
            }
        }
        let tf = obj.get("m_vTransform").map(kv3::Node::items).unwrap_or(&[]);
        let flat: Vec<f64> = if tf.len() == 3 && !tf[0].items().is_empty() {
            tf.iter().flat_map(|r| r.items().iter().filter_map(|x| kv.number_of(x))).collect()
        } else {
            tf.iter().filter_map(|x| kv.number_of(x)).collect()
        };
        if flat.len() < 12 {
            continue;
        }
        let pos = [flat[3] as f32, flat[7] as f32, flat[11] as f32];
        if !out.iter().any(|w| (w.pos[0] - pos[0]).hypot(w.pos[1] - pos[1]) < 16.0) {
            out.push(WardSpot { pos });
        }
    }
    Ok(out)
}

/// Extract cliff ward spots from `models/effects/wardspot_00.vmdl` scene object placements in
/// `maps/dota/worldnodes/n0.vwnod_c` (falling back to `default_map`).
pub fn extract_ward_spots(entries: &[Entry], default_map: &Index) -> Result<Vec<WardSpot>, String> {
    if let Some(vwnod) = entries.iter().find(|e| e.path().eq_ignore_ascii_case("maps/dota/worldnodes/n0.vwnod_c")) {
        let spots = ward_spots_from_worldnode(&vwnod.data)?;
        if !spots.is_empty() {
            return Ok(spots);
        }
    }
    let Some(vwnod) = default_map.read("maps/dota/worldnodes/n0.vwnod_c").map_err(|e| e.to_string())? else {
        return Ok(Vec::new());
    };
    ward_spots_from_worldnode(&vwnod)
}

/// Build a closed circular polyline centered on a cliff ward spot.
pub fn ward_spot_circle(center: [f32; 3], radius: f32, segments: usize) -> RibbonPolyline {
    let segs = segments.max(8);
    let points = (0..segs)
        .map(|k| {
            let a = k as f32 * TAU / segs as f32;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect();
    RibbonPolyline { points, fallback_z: center[2], closed: true }
}

/// Inject the selected map-mark layers into `entries`, each as its own worldnode mesh & material.
pub fn add_map_marks(
    entries: &mut Vec<Entry>,
    default_map: &Index,
    camp_borders: bool,
    ward_spots: bool,
    no_ward_zones: bool,
    materials: &MapMarksMaterials,
) -> Result<MapMarksCounts, String> {
    if !camp_borders && !ward_spots && !no_ward_zones {
        return Ok(MapMarksCounts::default());
    }
    let vhcg_bytes = read_entry(entries, default_map, "maps/dota.vhcg").ok_or("map marks: maps/dota.vhcg not found")?;
    let vhcg = HeightGrid::parse(&vhcg_bytes)?;
    let mut counts = MapMarksCounts::default();

    if camp_borders {
        let camps = extract_camp_borders(entries, default_map)?;
        if !camps.is_empty() {
            let polylines: Vec<RibbonPolyline> = camps.iter().map(MarkPolygon::to_polyline).collect();
            let mesh = build_polylines_ribbon(&polylines, &vhcg, CAMP_STYLE);
            inject_ribbon_layer(
                entries,
                &mesh,
                CAMP_MODEL,
                materials.camp_borders.as_ref(),
                srgb_to_linear(CAMP_SRGB),
            )?;
            counts.camps = camps.len();
        }
    }
    if ward_spots {
        let spots = extract_ward_spots(entries, default_map)?;
        if !spots.is_empty() {
            let polylines: Vec<RibbonPolyline> =
                spots.iter().map(|s| ward_spot_circle(s.pos, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS)).collect();
            let mesh = build_polylines_ribbon(&polylines, &vhcg, WARD_STYLE);
            inject_ribbon_layer(entries, &mesh, WARD_MODEL, materials.ward_spots.as_ref(), srgb_to_linear(WARD_SRGB))?;
            counts.ward_spots = spots.len();
        }
    }
    if no_ward_zones {
        let zones = extract_no_ward_zones(entries, default_map)?;
        if !zones.is_empty() {
            let polylines: Vec<RibbonPolyline> = zones.iter().map(MarkPolygon::to_polyline).collect();
            let mesh = build_polylines_ribbon(&polylines, &vhcg, NO_WARD_STYLE);
            inject_ribbon_layer(
                entries,
                &mesh,
                NO_WARD_MODEL,
                materials.no_ward_zones.as_ref(),
                srgb_to_linear(NO_WARD_SRGB),
            )?;
            counts.no_ward_zones = zones.len();
        }
    }

    Ok(counts)
}

#[cfg(test)]
#[path = "map_marks_tests.rs"]
mod tests;
