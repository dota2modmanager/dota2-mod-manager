//! Map ground mark overlays built alongside the high-ground line (`highground.rs`):
//! - Neutral camp spawn boxes (`terrain:camp-borders`): brush footprints of `trigger_multiple`
//!   volumes referenced by `npc_dota_neutral_spawner.VolumeName`.
//! - Cliff ward spots (`terrain:ward-spots`): walkable, wardable cliff-top outlines around the
//!   carved-eye markers (`models/effects/wardspot_00.vmdl` in `maps/dota/worldnodes/n0.vwnod_c`),
//!   flood-filled from `maps/dota.gnv` (walkable bit `0x01`, no-ward bit `0x10` clear; falls back
//!   to `maps/dota.vhcg` flat-top cells if `gnv` is absent). The map's `info_target` `ward_spot_*`
//!   entities are stale bot hints, most sitting on flat low ground.
//! - No-ward zones (`terrain:no-ward-zones`): brush footprints of `trigger_no_wards` entities
//!   (fountains, Roshan pits, Dire secret shop). `world_physics.vmdl_c` carries no no-ward brushes.
//! - Rune spots (`terrain:rune-spots`): `r = 44` circles hugging the spawn glow around
//!   `dota_item_rune_spawner*` entities (power/water river spawns and jungle bounty spawns, plus
//!   wisdom/water spawners if a map carries them; current 7.38+ replaces Wisdom Runes with
//!   `npc_dota_xp_fountain` shrines).
//! - Ward vision from cliffs (`terrain:ward-vision`): a dashed pale circle of an Observer Ward's
//!   vision (`npc_dota_observer_wards` `VisionDaytimeRange = 1600`) around each hill of cliff ward
//!   spots: what a ward placed there would see. Dashed, so it reads as a preview, not a ward.
//!   A Watcher circle was here until 2026-12-11. Its vision is 800 by day and 450 by night, a
//!   static mark cannot switch, and world effects copied into the map's entity lumps spawned but
//!   never drew, so the mark was dropped rather than left wrong half the game.
//! - Roshan pit border (`terrain:roshan-pit`): brush footprints of `trigger_boss_attackable`
//!   volumes defining both Roshan pits' playable/attackable interior and entrance line.
//! - Tormentor area (`terrain:tormentor-area`): `r = 1200` circles around both Tormentor spawns
//!   (`npc_dota_miniboss_spawner` and `info_player_start_dota` `miniboss_location_*`), matching
//!   Unyielding Shield's damage-reflection split radius (`miniboss_reflect`) and unit vision range.

use std::collections::BTreeSet;
use std::f32::consts::TAU;

use crate::highground::{
    build_polylines_ribbon, inject_ribbon_layer, pick_tinted_material, srgb_to_linear, GridNav, HeightGrid,
    LineMaterial, RibbonPolyline, RibbonStyle,
};
use crate::kv;
use crate::kv3;
use crate::map_line_style::LineStyle;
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

pub const RUNE_MODEL: &str = "maps/dota/worldnodes/mm_rune_spots.vmdl";
#[cfg(test)]
pub const RUNE_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_rune_spots.vmdl_c";
pub const RUNE_MATERIAL: &str = "materials/d2mm_rune_spots.vmat";
pub const RUNE_MATERIAL_COMPILED: &str = "materials/d2mm_rune_spots.vmat_c";
/// Bright cyan for rune spawn circles (dimmed uniformly by `LINE_TINT_SCALE`).
pub const RUNE_SRGB: [f64; 3] = [0.12, 0.88, 0.96];
/// Hugs the rune spawn glow (~40-46u in game; `rune_haste01` `select_low` hitbox half-width 37.5u).
pub const RUNE_SPOT_RADIUS: f32 = 44.0;
pub const RUNE_SPOT_SEGMENTS: usize = 24;

pub const WARD_VISION_MODEL: &str = "maps/dota/worldnodes/mm_ward_vision.vmdl";
#[cfg(test)]
pub const WARD_VISION_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_ward_vision.vmdl_c";
pub const WARD_VISION_MATERIAL: &str = "materials/d2mm_ward_vision.vmat";
pub const WARD_VISION_MATERIAL_COMPILED: &str = "materials/d2mm_ward_vision.vmat_c";
/// Pale white: a hint of where a ward could see, apart from every coloured mark of what is there.
pub const WARD_VISION_SRGB: [f64; 3] = [0.86, 0.9, 1.0];
/// An Observer Ward's vision from `scripts/npc/npc_units.txt` (`npc_dota_observer_wards`
/// `VisionDaytimeRange = 1600`, the same at night). Overridden at build time when the script is
/// readable from `pak01_dir.vpk`.
pub const WARD_VISION_RADIUS: f32 = 1600.0;
/// The circle in this many dashes, each as long as the gap after it.
pub const WARD_VISION_DASHES: usize = 72;
/// Ward spots closer than this are the one hill: one circle from its middle.
pub const WARD_HILL_GAP: f32 = 400.0;

pub const ROSHAN_MODEL: &str = "maps/dota/worldnodes/mm_roshan_pit.vmdl";
#[cfg(test)]
pub const ROSHAN_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_roshan_pit.vmdl_c";
pub const ROSHAN_MATERIAL: &str = "materials/d2mm_roshan_pit.vmat";
pub const ROSHAN_MATERIAL_COMPILED: &str = "materials/d2mm_roshan_pit.vmat_c";
/// Vivid orange for Roshan pit boundaries (distinct from amber camps and red no-ward zones).
pub const ROSHAN_SRGB: [f64; 3] = [0.98, 0.48, 0.12];

pub const TORMENTOR_MODEL: &str = "maps/dota/worldnodes/mm_tormentor_area.vmdl";
#[cfg(test)]
pub const TORMENTOR_MODEL_COMPILED: &str = "maps/dota/worldnodes/mm_tormentor_area.vmdl_c";
pub const TORMENTOR_MATERIAL: &str = "materials/d2mm_tormentor_area.vmat";
pub const TORMENTOR_MATERIAL_COMPILED: &str = "materials/d2mm_tormentor_area.vmat_c";
/// Vivid magenta for Tormentor areas.
pub const TORMENTOR_SRGB: [f64; 3] = [0.96, 0.24, 0.78];
/// Tormentor Unyielding Shield damage-reflection split radius (`miniboss_reflect = 1200`), which
/// also equals `npc_dota_miniboss` `VisionDaytimeRange`/`VisionNighttimeRange` (1200) in
/// `scripts/npc/npc_units.txt` — heroes inside this circle split reflected damage.
pub const TORMENTOR_AREA_RADIUS: f32 = 1200.0;
pub const TORMENTOR_SEGMENTS: usize = 72;

const UNITS_SCRIPT_PATH: &str = "scripts/npc/npc_units.txt";

/// Shared half-width (3.5 -> 7u wide, was 9u) so every ground mark stays thin and unobtrusive.
pub const MARK_HALF_WIDTH: f32 = 3.5;
/// Distinct z-lifts per layer (high-ground uses 8.0) prevent Z-fighting where outlines cross.
pub const CAMP_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 8.5, clear_radius: 32.0, max_segment_len: 64.0 };
pub const NO_WARD_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 9.0, clear_radius: 32.0, max_segment_len: 64.0 };
/// Clear radius 40 matches high-ground and keeps the outline at cliff-top height instead of sagging
/// down the vertical cliff sides.
pub const WARD_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 9.5, clear_radius: 40.0, max_segment_len: 32.0 };
pub const ROSHAN_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 10.0, clear_radius: 32.0, max_segment_len: 64.0 };
pub const TORMENTOR_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 10.5, clear_radius: 32.0, max_segment_len: 64.0 };
pub const WARD_VISION_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 11.0, clear_radius: 32.0, max_segment_len: 64.0 };
pub const RUNE_STYLE: RibbonStyle =
    RibbonStyle { half_width: MARK_HALF_WIDTH, z_lift: 11.5, clear_radius: 32.0, max_segment_len: 0.0 };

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

/// One point-based map marker (rune spawn, Tormentor) in Source 2 world coordinates.
#[derive(Debug, Clone)]
pub struct MarkSpot {
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: String,
    pub pos: [f32; 3],
}

/// Toggle flags for every map ground-mark layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MapMarksFlags {
    pub camp_borders: bool,
    pub ward_spots: bool,
    pub no_ward_zones: bool,
    pub rune_spots: bool,
    pub ward_vision: bool,
    pub roshan_pit: bool,
    pub tormentor_area: bool,
}

impl MapMarksFlags {
    pub fn any(&self) -> bool {
        self.camp_borders
            || self.ward_spots
            || self.no_ward_zones
            || self.rune_spots
            || self.ward_vision
            || self.roshan_pit
            || self.tormentor_area
    }
}

/// Prepared tinted materials for each map-mark layer (cloned from pak01 when available).
#[derive(Debug, Clone, Default)]
pub struct MapMarksMaterials {
    pub camp_borders: Option<LineMaterial>,
    pub ward_spots: Option<LineMaterial>,
    pub no_ward_zones: Option<LineMaterial>,
    pub rune_spots: Option<LineMaterial>,
    pub ward_vision: Option<LineMaterial>,
    pub roshan_pit: Option<LineMaterial>,
    pub tormentor_area: Option<LineMaterial>,
    /// An Observer Ward's vision read from `scripts/npc/npc_units.txt` when available.
    pub ward_vision_radius: Option<f32>,
}

/// Number of features injected per mark layer, for build logs and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct MapMarksCounts {
    pub camps: usize,
    pub ward_spots: usize,
    pub no_ward_zones: usize,
    pub rune_spots: usize,
    pub ward_hills: usize,
    pub roshan_pits: usize,
    pub tormentors: usize,
}

fn script_block_bounds(text: &[u8], from: usize) -> Option<kv::Bounds> {
    let mut i = kv::skip_gap(text, from);
    while i < text.len() && text[i] != b'{' {
        if text[i] == b'"' {
            let end = memchr::memchr(b'"', &text[i + 1..])?;
            i += end + 2;
        } else {
            i += 1;
        }
        i = kv::skip_gap(text, i);
    }
    if i >= text.len() || text[i] != b'{' {
        return None;
    }
    let open = i;
    let mut depth = 0i32;
    while i < text.len() {
        i = kv::skip_gap(text, i);
        if i >= text.len() {
            break;
        }
        match text[i] {
            b'"' => {
                let end = memchr::memchr(b'"', &text[i + 1..])?;
                i += end + 2;
            }
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => i += 1,
        }
    }
    None
}

fn script_find_child<'a>(
    text: &'a [u8],
    bounds: kv::Bounds,
    want: &[u8],
) -> Option<(Option<&'a [u8]>, Option<kv::Bounds>)> {
    let mut i = bounds.0 + 1;
    let limit = bounds.1.saturating_sub(1);
    while i < limit {
        let Some((key, _, next)) = kv::read_token(text, i).ok()? else { break };
        let j = kv::skip_gap(text, next);
        if j >= limit {
            break;
        }
        if text[j] == b'{' {
            let body = script_block_bounds(text, j)?;
            if key.eq_ignore_ascii_case(want) {
                return Some((None, Some(body)));
            }
            i = body.1;
        } else {
            let Some((val, _, after)) = kv::read_token(text, j).ok()? else { break };
            if key.eq_ignore_ascii_case(want) {
                return Some((Some(val), None));
            }
            i = after;
        }
    }
    None
}

/// Read a positive numeric property of a unit block in `scripts/npc/npc_units.txt`.
pub(crate) fn parse_unit_property(text: &[u8], unit_key: &[u8], prop_key: &[u8]) -> Option<f32> {
    let root = script_block_bounds(text, 0)?;
    let (_, unit) = script_find_child(text, root, unit_key)?;
    let (val, _) = script_find_child(text, unit?, prop_key)?;
    let v: f32 = std::str::from_utf8(val?).ok()?.split_whitespace().next()?.parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// Read an Observer Ward's vision from `pak01`'s `scripts/npc/npc_units.txt`
/// (`npc_dota_observer_wards` `VisionDaytimeRange`), falling back to [`WARD_VISION_RADIUS`].
pub fn read_ward_vision_radius(pak: &Index) -> f32 {
    pak.read(UNITS_SCRIPT_PATH)
        .ok()
        .flatten()
        .and_then(|bytes| parse_unit_property(&bytes, b"npc_dota_observer_wards", b"VisionDaytimeRange"))
        .unwrap_or(WARD_VISION_RADIUS)
}

/// The cliffs a ward stands on, one per hill: ward spots closer than [`WARD_HILL_GAP`] to each
/// other (or through a chain of them) are one hill, its middle where a ward would see from.
pub fn ward_hills(spots: &[WardSpot]) -> Vec<[f32; 3]> {
    let mut hills: Vec<Vec<[f32; 3]>> = Vec::new();
    for s in spots {
        let near: Vec<usize> = hills
            .iter()
            .enumerate()
            .filter(|(_, h)| h.iter().any(|p| (p[0] - s.pos[0]).hypot(p[1] - s.pos[1]) < WARD_HILL_GAP))
            .map(|(i, _)| i)
            .collect();
        let mut hill = vec![s.pos];
        for i in near.into_iter().rev() {
            hill.extend(hills.remove(i));
        }
        hills.push(hill);
    }
    hills
        .iter()
        .map(|h| {
            let n = h.len() as f32;
            let sum = h.iter().fold([0.0f32; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
            [sum[0] / n, sum[1] / n, sum[2] / n]
        })
        .collect()
}

/// A circle as `dashes` open arcs, each as long as the gap after it.
pub fn dashed_circle(center: [f32; 3], radius: f32, dashes: usize) -> Vec<RibbonPolyline> {
    let n = dashes.max(4);
    let step = TAU / n as f32;
    (0..n)
        .map(|k| {
            let a0 = k as f32 * step;
            let points = (0..=4)
                .map(|j| {
                    let a = a0 + step * 0.5 * j as f32 / 4.0;
                    [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
                })
                .collect();
            RibbonPolyline { points, fallback_z: center[2], closed: false }
        })
        .collect()
}

/// Prepare tinted solid materials from `pak01_dir.vpk` for the enabled mark layers.
/// Prepare tinted solid materials from `pak01_dir.vpk` using custom `style` colours and brightness.
pub fn pick_mark_materials(pak: &Index, flags: MapMarksFlags, style: &LineStyle) -> MapMarksMaterials {
    let pick = |on: bool, key: &str, path: &str, srgb: [f64; 3]| {
        if on {
            let tinted = style.tint(key, srgb);
            pick_tinted_material(pak, path, tinted, srgb_to_linear(tinted))
        } else {
            None
        }
    };
    MapMarksMaterials {
        camp_borders: pick(flags.camp_borders, crate::map_make::CAMP_BORDERS, CAMP_MATERIAL, CAMP_SRGB),
        ward_spots: pick(flags.ward_spots, crate::map_make::WARD_SPOTS, WARD_MATERIAL, WARD_SRGB),
        no_ward_zones: pick(flags.no_ward_zones, crate::map_make::NO_WARD_ZONES, NO_WARD_MATERIAL, NO_WARD_SRGB),
        rune_spots: pick(flags.rune_spots, crate::map_make::RUNE_SPOTS, RUNE_MATERIAL, RUNE_SRGB),
        ward_vision: pick(flags.ward_vision, crate::map_make::WARD_VISION, WARD_VISION_MATERIAL, WARD_VISION_SRGB),
        roshan_pit: pick(flags.roshan_pit, crate::map_make::ROSHAN_PIT, ROSHAN_MATERIAL, ROSHAN_SRGB),
        tormentor_area: pick(flags.tormentor_area, crate::map_make::TORMENTOR_AREA, TORMENTOR_MATERIAL, TORMENTOR_SRGB),
        ward_vision_radius: flags.ward_vision.then(|| read_ward_vision_radius(pak)),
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

fn extract_brush_class_from_lumps(
    lumps: &[Vec<u8>],
    entries: &[Entry],
    default_map: &Index,
    classname: &str,
) -> Result<Vec<MarkPolygon>, String> {
    let mut out = Vec::new();
    for lump in lumps {
        let Ok(data) = resource::data(lump, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(kv3::Node::items).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if !get_ci(v, "classname").and_then(kv3::Node::as_str).is_some_and(|c| c.eq_ignore_ascii_case(classname)) {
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

fn extract_spots_from_lumps(
    lumps: &[Vec<u8>],
    dedup_dist: f32,
    matches: impl Fn(&kv3::Block, &kv3::Node, &str, &str) -> bool,
) -> Vec<MarkSpot> {
    let mut out: Vec<MarkSpot> = Vec::new();
    for lump in lumps {
        let Ok(data) = resource::data(lump, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(kv3::Node::items).unwrap_or(&[]) {
            let Some(v) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            let Some(cn) = get_ci(v, "classname").and_then(kv3::Node::as_str) else { continue };
            if is_truthy(&kv, get_ci(v, "startdisabled")) || is_truthy(&kv, get_ci(v, "disabled")) {
                continue;
            }
            let tn = get_ci(v, "targetname").and_then(kv3::Node::as_str).unwrap_or("");
            if !matches(&kv, v, cn, tn) {
                continue;
            }
            let o = read_vec3(&kv, get_ci(v, "origin"), [0.0; 3]);
            let pos = [o[0] as f32, o[1] as f32, o[2] as f32];
            if !out.iter().any(|s| (s.pos[0] - pos[0]).hypot(s.pos[1] - pos[1]) < dedup_dist) {
                let label = if tn.is_empty() { cn } else { tn };
                out.push(MarkSpot { name: label.to_string(), pos });
            }
        }
    }
    out
}

fn with_lump_fallback<T>(
    entries: &[Entry],
    default_map: &Index,
    extract: impl Fn(&[Vec<u8>]) -> Result<Vec<T>, String>,
) -> Result<Vec<T>, String> {
    let (primary, fallback) = vents_blobs(entries, default_map);
    let found = extract(&primary)?;
    if !found.is_empty() {
        return Ok(found);
    }
    extract(&fallback)
}

/// Extract all neutral camp spawn box outlines from the built map (falling back to `default_map`).
pub fn extract_camp_borders(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkPolygon>, String> {
    with_lump_fallback(entries, default_map, |lumps| extract_camps_from_lumps(lumps, entries, default_map))
}

/// Extract all `trigger_no_wards` zone outlines from the built map (falling back to `default_map`).
pub fn extract_no_ward_zones(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkPolygon>, String> {
    with_lump_fallback(entries, default_map, |lumps| {
        extract_brush_class_from_lumps(lumps, entries, default_map, "trigger_no_wards")
    })
}

/// Extract both Roshan pit boundaries from `trigger_boss_attackable` brushes (the exact playable
/// pit volume where Roshan can be seen and attacked, sitting inside the larger `trigger_no_wards`
/// and `trigger_roshan_obstruction` brushes).
pub fn extract_roshan_pits(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkPolygon>, String> {
    with_lump_fallback(entries, default_map, |lumps| {
        extract_brush_class_from_lumps(lumps, entries, default_map, "trigger_boss_attackable")
    })
}

/// Extract rune spawn spots from `dota_item_rune_spawner*` entities (power/water river spawns,
/// jungle bounty spawns, plus wisdom/water spawners if present on older or custom maps; current
/// 7.38+ replaced Wisdom Runes with `npc_dota_xp_fountain` shrines).
pub fn extract_rune_spots(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkSpot>, String> {
    with_lump_fallback(entries, default_map, |lumps| {
        Ok(extract_spots_from_lumps(lumps, 16.0, |_, _, cn, _| {
            cn.to_ascii_lowercase().starts_with("dota_item_rune_spawner")
        }))
    })
}

/// Extract Tormentor spawn positions. Dota 7.38+ alternates a single Tormentor across two corner
/// pads (`info_player_start_dota` `miniboss_location_1`/`2`, with one `npc_dota_miniboss_spawner`
/// sharing pad 2); older maps carry two `npc_dota_miniboss_spawner` entities.
pub fn extract_tormentors(entries: &[Entry], default_map: &Index) -> Result<Vec<MarkSpot>, String> {
    with_lump_fallback(entries, default_map, |lumps| {
        Ok(extract_spots_from_lumps(lumps, 64.0, |_, _, cn, tn| {
            cn.eq_ignore_ascii_case("npc_dota_miniboss_spawner")
                || (cn.eq_ignore_ascii_case("info_player_start_dota")
                    && tn.to_ascii_lowercase().contains("miniboss_location"))
        }))
    })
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

#[path = "map_marks_ward.rs"]
mod ward;
pub use ward::ward_spot_outline;

/// Build a closed circular polyline centered on a world point.
pub fn circle_polyline(center: [f32; 3], radius: f32, segments: usize) -> RibbonPolyline {
    let segs = segments.max(8);
    let points = (0..segs)
        .map(|k| {
            let a = k as f32 * TAU / segs as f32;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect();
    RibbonPolyline { points, fallback_z: center[2], closed: true }
}

fn inject_polylines(
    entries: &mut Vec<Entry>,
    vhcg: &HeightGrid,
    polylines: &[RibbonPolyline],
    style: RibbonStyle,
    model_path: &str,
    material: Option<&LineMaterial>,
    tinted_srgb: [f64; 3],
) -> Result<usize, String> {
    if polylines.is_empty() {
        return Ok(0);
    }
    let mesh = build_polylines_ribbon(polylines, vhcg, style);
    inject_ribbon_layer(entries, &mesh, model_path, material, srgb_to_linear(tinted_srgb))?;
    Ok(polylines.len())
}

/// Inject the selected map-mark layers into `entries`, each as its own worldnode mesh & material.
/// Inject the selected map-mark layers into `entries`, each as its own worldnode mesh & material, scaling ribbon widths and fallback tint colours with `line_style`.
pub fn add_map_marks(
    entries: &mut Vec<Entry>,
    default_map: &Index,
    flags: MapMarksFlags,
    materials: &MapMarksMaterials,
    line_style: &LineStyle,
) -> Result<MapMarksCounts, String> {
    if !flags.any() {
        return Ok(MapMarksCounts::default());
    }
    let vhcg_bytes = read_entry(entries, default_map, "maps/dota.vhcg").ok_or("map marks: maps/dota.vhcg not found")?;
    let vhcg = HeightGrid::parse(&vhcg_bytes)?;
    let mut counts = MapMarksCounts::default();
    let rs = |s: RibbonStyle| RibbonStyle { half_width: line_style.half_width(s.half_width), ..s };

    if flags.camp_borders {
        let polys: Vec<RibbonPolyline> =
            extract_camp_borders(entries, default_map)?.iter().map(MarkPolygon::to_polyline).collect();
        let tint = line_style.tint(crate::map_make::CAMP_BORDERS, CAMP_SRGB);
        counts.camps = inject_polylines(
            entries,
            &vhcg,
            &polys,
            rs(CAMP_STYLE),
            CAMP_MODEL,
            materials.camp_borders.as_ref(),
            tint,
        )?;
    }
    if flags.ward_spots {
        let gnv = read_entry(entries, default_map, "maps/dota.gnv").and_then(|b| GridNav::parse(&b).ok());
        let polys: Vec<RibbonPolyline> = extract_ward_spots(entries, default_map)?
            .iter()
            .map(|s| ward_spot_outline(*s, gnv.as_ref(), &vhcg))
            .collect();
        let tint = line_style.tint(crate::map_make::WARD_SPOTS, WARD_SRGB);
        counts.ward_spots =
            inject_polylines(entries, &vhcg, &polys, rs(WARD_STYLE), WARD_MODEL, materials.ward_spots.as_ref(), tint)?;
    }
    if flags.no_ward_zones {
        let polys: Vec<RibbonPolyline> =
            extract_no_ward_zones(entries, default_map)?.iter().map(MarkPolygon::to_polyline).collect();
        let tint = line_style.tint(crate::map_make::NO_WARD_ZONES, NO_WARD_SRGB);
        counts.no_ward_zones = inject_polylines(
            entries,
            &vhcg,
            &polys,
            rs(NO_WARD_STYLE),
            NO_WARD_MODEL,
            materials.no_ward_zones.as_ref(),
            tint,
        )?;
    }
    if flags.rune_spots {
        let polys: Vec<RibbonPolyline> = extract_rune_spots(entries, default_map)?
            .iter()
            .map(|s| circle_polyline(s.pos, RUNE_SPOT_RADIUS, RUNE_SPOT_SEGMENTS))
            .collect();
        let tint = line_style.tint(crate::map_make::RUNE_SPOTS, RUNE_SRGB);
        counts.rune_spots =
            inject_polylines(entries, &vhcg, &polys, rs(RUNE_STYLE), RUNE_MODEL, materials.rune_spots.as_ref(), tint)?;
    }
    if flags.ward_vision {
        let radius = materials.ward_vision_radius.unwrap_or(WARD_VISION_RADIUS);
        let hills = ward_hills(&extract_ward_spots(entries, default_map)?);
        let polys: Vec<RibbonPolyline> =
            hills.iter().flat_map(|h| dashed_circle(*h, radius, WARD_VISION_DASHES)).collect();
        let tint = line_style.tint(crate::map_make::WARD_VISION, WARD_VISION_SRGB);
        inject_polylines(
            entries,
            &vhcg,
            &polys,
            rs(WARD_VISION_STYLE),
            WARD_VISION_MODEL,
            materials.ward_vision.as_ref(),
            tint,
        )?;
        counts.ward_hills = hills.len();
    }
    if flags.roshan_pit {
        let polys: Vec<RibbonPolyline> =
            extract_roshan_pits(entries, default_map)?.iter().map(MarkPolygon::to_polyline).collect();
        let tint = line_style.tint(crate::map_make::ROSHAN_PIT, ROSHAN_SRGB);
        counts.roshan_pits = inject_polylines(
            entries,
            &vhcg,
            &polys,
            rs(ROSHAN_STYLE),
            ROSHAN_MODEL,
            materials.roshan_pit.as_ref(),
            tint,
        )?;
    }
    if flags.tormentor_area {
        let polys: Vec<RibbonPolyline> = extract_tormentors(entries, default_map)?
            .iter()
            .map(|s| circle_polyline(s.pos, TORMENTOR_AREA_RADIUS, TORMENTOR_SEGMENTS))
            .collect();
        let tint = line_style.tint(crate::map_make::TORMENTOR_AREA, TORMENTOR_SRGB);
        counts.tormentors = inject_polylines(
            entries,
            &vhcg,
            &polys,
            rs(TORMENTOR_STYLE),
            TORMENTOR_MODEL,
            materials.tormentor_area.as_ref(),
            tint,
        )?;
    }

    Ok(counts)
}

#[cfg(test)]
#[path = "map_marks_tests.rs"]
mod tests;
