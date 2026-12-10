//! Cliff ward-spot outline tracing (`map_marks.rs`): flood-fills the walkable, non-no-ward
//! `GridNav` plateau (`0x01` set, `0x10` clear) around each `wardspot_00` marker and traces its
//! outer orthogonal boundary. Falls back to `HeightGrid` flat-top cells when `GridNav` is absent,
//! and finally to a `WARD_SPOT_RADIUS` circle if the region is missing or unbounded.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{circle_polyline, WardSpot, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS};
use crate::highground::{GridNav, HeightGrid, RibbonPolyline};

const WARD_CLIFF_HEIGHT_TOL: f32 = 24.0;
const WARD_VHCG_FLAT_TOL: f32 = 8.0;
const MAX_WARD_GNV_CELLS: usize = 25;
const MAX_WARD_VHCG_CELLS: usize = 64;

fn flood_fill(seeds: &[(i32, i32)], max_cells: usize, ok: impl Fn(i32, i32) -> bool) -> Option<BTreeSet<(i32, i32)>> {
    if seeds.is_empty() || seeds.len() > max_cells {
        return None;
    }
    let mut visited: BTreeSet<(i32, i32)> = seeds.iter().copied().collect();
    let mut queue: VecDeque<(i32, i32)> = visited.iter().copied().collect();
    while let Some((x, y)) = queue.pop_front() {
        for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if !visited.contains(&(nx, ny)) && ok(nx, ny) {
                visited.insert((nx, ny));
                if visited.len() > max_cells {
                    return None;
                }
                queue.push_back((nx, ny));
            }
        }
    }
    Some(visited)
}

/// Trace the outer CCW perimeter of filled grid cells into a simplified world-space polygon.
fn trace_grid_boundary(cells: &BTreeSet<(i32, i32)>, step: f32, ox: f32, oy: f32) -> Vec<[f32; 2]> {
    let mut out_edges: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for &(gx, gy) in cells {
        for (nb, a, b) in [
            ((gx, gy - 1), (gx, gy), (gx + 1, gy)),
            ((gx + 1, gy), (gx + 1, gy), (gx + 1, gy + 1)),
            ((gx, gy + 1), (gx + 1, gy + 1), (gx, gy + 1)),
            ((gx - 1, gy), (gx, gy + 1), (gx, gy)),
        ] {
            if !cells.contains(&nb) {
                out_edges.entry(a).or_default().push(b);
            }
        }
    }
    let (mut best_loop, mut best_area) = (Vec::new(), 0i64);
    while let Some((&start, nexts)) = out_edges.iter_mut().find(|(_, v)| !v.is_empty()) {
        let (mut prev, mut cur, mut pts) = (start, nexts.remove(0), vec![start]);
        while cur != start {
            pts.push(cur);
            let (dx, dy) = (cur.0 - prev.0, cur.1 - prev.1);
            let Some(cands) = out_edges.get_mut(&cur).filter(|v| !v.is_empty()) else { break };
            // Prefer the rightmost turn at diagonal pinches so outer loops do not cross into holes.
            let pick = (0..cands.len())
                .min_by_key(|&i| match (cands[i].0 - cur.0, cands[i].1 - cur.1) {
                    u if u == (dy, -dx) => 0u8,
                    u if u == (dx, dy) => 1,
                    _ => 2,
                })
                .unwrap();
            prev = cur;
            cur = cands.remove(pick);
        }
        let area2: i64 = (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1)
            })
            .sum();
        if area2 > best_area {
            best_area = area2;
            best_loop = pts;
        }
    }
    let n = best_loop.len();
    (0..n)
        .filter_map(|i| {
            let (a, b, c) = (best_loop[(i + n - 1) % n], best_loop[i], best_loop[(i + 1) % n]);
            let cross = i64::from(b.0 - a.0) * i64::from(c.1 - b.1) - i64::from(b.1 - a.1) * i64::from(c.0 - b.0);
            (cross != 0).then_some([ox + b.0 as f32 * step, oy + b.1 as f32 * step])
        })
        .collect()
}

/// Trace the actual wardable cliff-top outline around `spot` (Dota 2 tests `GridNav` walkable bit
/// `0x01` with no-ward bit `0x10` clear; falls back to `HeightGrid` flat-top cells, then a circle).
pub fn ward_spot_outline(spot: WardSpot, gnv: Option<&GridNav>, vhcg: &HeightGrid) -> RibbonPolyline {
    let top_z = vhcg.height_at(spot.pos[0], spot.pos[1]).unwrap_or(spot.pos[2]);
    let seed_around = |ox: f32, oy: f32, step: f32, ok: &dyn Fn(i32, i32) -> bool| -> Vec<(i32, i32)> {
        let mut s = Vec::new();
        for dx in [-1.0f32, 1.0] {
            for dy in [-1.0f32, 1.0] {
                let c =
                    (((spot.pos[0] + dx - ox) / step).floor() as i32, ((spot.pos[1] + dy - oy) / step).floor() as i32);
                if ok(c.0, c.1) && !s.contains(&c) {
                    s.push(c);
                }
            }
        }
        s
    };
    if let Some(gnv) = gnv {
        let cell = gnv.cell_size;
        let ok = |gx: i32, gy: i32| {
            let Some(f) = gnv.flags_at_cell(gx, gy) else { return false };
            f & 0x01 != 0
                && f & 0x10 == 0
                && vhcg
                    .height_at((gx as f32 + 0.5) * cell, (gy as f32 + 0.5) * cell)
                    .is_none_or(|z| (z - top_z).abs() <= WARD_CLIFF_HEIGHT_TOL)
        };
        if let Some(cells) = flood_fill(&seed_around(0.0, 0.0, cell, &ok), MAX_WARD_GNV_CELLS, ok) {
            let points = trace_grid_boundary(&cells, cell, 0.0, 0.0);
            if points.len() >= 3 {
                return RibbonPolyline { points, fallback_z: top_z, closed: true };
            }
        }
    }
    let step = vhcg.fine_step();
    if step > 0.0 {
        let ok = |ix: i32, iy: i32| {
            let (x0, y0) = (vhcg.min_x + ix as f32 * step, vhcg.min_y + iy as f32 * step);
            [(x0, y0), (x0 + step, y0), (x0, y0 + step), (x0 + step, y0 + step)]
                .into_iter()
                .all(|(x, y)| vhcg.height_at(x, y).is_some_and(|z| (z - top_z).abs() <= WARD_VHCG_FLAT_TOL))
        };
        if let Some(cells) = flood_fill(&seed_around(vhcg.min_x, vhcg.min_y, step, &ok), MAX_WARD_VHCG_CELLS, ok) {
            let points = trace_grid_boundary(&cells, step, vhcg.min_x, vhcg.min_y);
            if points.len() >= 3 {
                return RibbonPolyline { points, fallback_z: top_z, closed: true };
            }
        }
    }
    circle_polyline(spot.pos, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS)
}
