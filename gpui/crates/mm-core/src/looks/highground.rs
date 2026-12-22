//! High-ground boundary derivation from Dota 2's heightfield (`maps/dota.vhcg`) and navigation
//! grid (`maps/dota.gnv`): traces the walkable ramp contours where elevation tier switches (every
//! 128 units, 32 units below each plateau: z = 96, 224, 352, 480 — where high-ground vision and
//! uphill miss chance flip) and extrudes them into a terrain-hugging flat ribbon mesh.
//! Binary `.vmdl_c` / `n0.vwnod_c` injection lives in `highground_vmdl.rs`.

use std::collections::HashMap;

#[cfg(test)]
pub use super::highground_vmdl::dim_srgb;
pub use super::highground_vmdl::{
    add_highground_line, inject_ribbon_layer, pick_line_material, pick_tinted_material, srgb_to_linear, LineMaterial,
    LINE_MATERIAL_COMPILED, LINE_TINT_SCALE,
};

/// Dota's elevation step height (`_dotatilegrid_stepheight` in worldspawn) and the offset below
/// each plateau where high-ground vision and uphill miss chance switch.
const STEP_HEIGHT: f32 = 128.0;
const THRESHOLD_OFFSET: f32 = 32.0;
/// Elevation thresholds to trace (river->low 96, low->high 224, high->fountain 352, cliff 480).
pub const LEVELS: [f32; 4] = [
    STEP_HEIGHT - THRESHOLD_OFFSET,
    2.0 * STEP_HEIGHT - THRESHOLD_OFFSET,
    3.0 * STEP_HEIGHT - THRESHOLD_OFFSET,
    4.0 * STEP_HEIGHT - THRESHOLD_OFFSET,
];

/// Ribbon visual geometry: 12 units wide (was 20: thinner so the line stays quiet) and
/// lifted slightly off the heightfield so neither dirt slopes nor stair steps poke through it.
pub const RIBBON_HALF_WIDTH: f32 = 6.0;
const RIBBON_Z_LIFT: f32 = 8.0;
/// How far around a ribbon point the highest ground is looked for: stair steps and props rise above
/// the coarse height grid, and a ribbon at the grid's height hid under them in game (2026-12-10).
const RIBBON_CLEAR_RADIUS: f32 = 40.0;
/// Discard isolated ramp-corner stubs shorter than one gridnav cell (64 units).
const MIN_POLYLINE_LEN: f32 = 64.0;
/// Distance along the uphill/downhill slope tested for walkability to exclude steep cliff walls.
const WALK_PROBE: f32 = 24.0;

const EMPTY_Z: f32 = -10_000.0;

fn u32_le(b: &[u8], at: usize) -> Result<u32, String> {
    let s: [u8; 4] = b.get(at..at + 4).ok_or("unexpected end of data")?.try_into().unwrap();
    Ok(u32::from_le_bytes(s))
}

fn i32_le(b: &[u8], at: usize) -> Result<i32, String> {
    let s: [u8; 4] = b.get(at..at + 4).ok_or("unexpected end of data")?.try_into().unwrap();
    Ok(i32::from_le_bytes(s))
}

fn f32_le(b: &[u8], at: usize) -> Result<f32, String> {
    let s: [u8; 4] = b.get(at..at + 4).ok_or("unexpected end of data")?.try_into().unwrap();
    Ok(f32::from_le_bytes(s))
}

/// Dota's 64x64 navigation grid (`maps/dota.gnv`). Bit 0 marks a walkable cell.
#[derive(Debug, Clone)]
pub struct GridNav {
    pub cell_size: f32,
    pub width: usize,
    pub height: usize,
    pub min_x: i32,
    pub min_y: i32,
    cells: Vec<u8>,
}

impl GridNav {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 32 || u32_le(data, 0)? != 0xfade_bead {
            return Err("gnv: bad header".into());
        }
        let cell_size = f32_le(data, 4)?;
        let width = i32_le(data, 16)?;
        let height = i32_le(data, 20)?;
        let min_x = i32_le(data, 24)?;
        let min_y = i32_le(data, 28)?;
        if cell_size <= 0.0 || width <= 0 || height <= 0 {
            return Err("gnv: invalid dimensions".into());
        }
        let (w, h) = (width as usize, height as usize);
        let need = 32usize.checked_add(w.checked_mul(h).ok_or("gnv: size overflow")?).ok_or("gnv: size overflow")?;
        if data.len() < need {
            return Err("gnv: truncated cell grid".into());
        }
        Ok(Self { cell_size, width: w, height: h, min_x, min_y, cells: data[32..need].to_vec() })
    }

    pub fn flags_at_cell(&self, gx: i32, gy: i32) -> Option<u8> {
        let ix = gx.checked_sub(self.min_x)?;
        let iy = gy.checked_sub(self.min_y)?;
        if ix < 0 || iy < 0 || (ix as usize) >= self.width || (iy as usize) >= self.height {
            return None;
        }
        Some(self.cells[iy as usize * self.width + ix as usize])
    }

    pub fn walkable(&self, wx: f32, wy: f32) -> bool {
        let gx = (wx / self.cell_size).floor() as i32;
        let gy = (wy / self.cell_size).floor() as i32;
        self.flags_at_cell(gx, gy).is_some_and(|f| f & 1 != 0)
    }

    pub fn world_bounds(&self) -> (f32, f32, f32, f32) {
        let x0 = self.min_x as f32 * self.cell_size;
        let y0 = self.min_y as f32 * self.cell_size;
        let x1 = (self.min_x + self.width as i32) as f32 * self.cell_size;
        let y1 = (self.min_y + self.height as i32) as f32 * self.cell_size;
        (x0, y0, x1, y1)
    }
}

/// Dota's Valve Height Collision Grid (`maps/dota.vhcg`): a 128-unit coarse grid whose subdivided
/// cells hold a `sub x sub` (5x5, 32-unit) fine heightfield.
#[derive(Debug, Clone)]
pub struct HeightGrid {
    pub nx: usize,
    pub ny: usize,
    pub sub: usize,
    pub cell_size: f32,
    pub min_x: f32,
    pub min_y: f32,
    /// Constant ground Z per coarse cell when not subdivided; `<= -10000.0` means empty.
    coarse_z: Vec<f32>,
    /// Index into `fine` for subdivided coarse cells, or `u32::MAX` when flat/empty.
    fine_idx: Vec<u32>,
    /// Packed `sub * sub` ground heights for every subdivided coarse cell.
    fine: Vec<f32>,
}

impl HeightGrid {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 36 || &data[0..4] != b"vhcg" {
            return Err("vhcg: bad header".into());
        }
        let header_size = u32_le(data, 8)? as usize;
        let nx = u32_le(data, 12)? as usize;
        let ny = u32_le(data, 16)? as usize;
        let sub = u32_le(data, 20)? as usize;
        let cell_size = f32_le(data, 24)?;
        let min_x = f32_le(data, 28)?;
        let min_y = f32_le(data, 32)?;
        if header_size < 36 || nx == 0 || ny == 0 || sub < 2 || cell_size <= 0.0 {
            return Err("vhcg: invalid header fields".into());
        }
        let coarse_count = nx.checked_mul(ny).ok_or("vhcg: grid overflow")?;
        let coarse_bytes = coarse_count.checked_mul(9).ok_or("vhcg: coarse overflow")?;
        let fine_start = header_size.checked_add(coarse_bytes).ok_or("vhcg: offset overflow")?;
        if data.len() < fine_start {
            return Err("vhcg: truncated coarse grid".into());
        }
        let mut coarse_z = Vec::with_capacity(coarse_count);
        let mut fine_idx = Vec::with_capacity(coarse_count);
        let mut fine_cells = 0u32;
        for i in 0..coarse_count {
            let off = header_size + i * 9;
            let z = f32_le(data, off)?;
            let has_fine = data[off + 8];
            coarse_z.push(z);
            if has_fine != 0 {
                fine_idx.push(fine_cells);
                fine_cells = fine_cells.checked_add(1).ok_or("vhcg: fine count overflow")?;
            } else {
                fine_idx.push(u32::MAX);
            }
        }
        let floats_per_cell = sub.checked_mul(sub).ok_or("vhcg: sub overflow")?;
        let total_floats = (fine_cells as usize).checked_mul(floats_per_cell).ok_or("vhcg: fine float overflow")?;
        let fine_bytes = total_floats.checked_mul(4).ok_or("vhcg: fine byte overflow")?;
        if data.len() < fine_start + fine_bytes {
            return Err("vhcg: truncated fine heightfield".into());
        }
        let mut fine = Vec::with_capacity(total_floats);
        for i in 0..total_floats {
            fine.push(f32_le(data, fine_start + i * 4)?);
        }
        Ok(Self { nx, ny, sub, cell_size, min_x, min_y, coarse_z, fine_idx, fine })
    }

    pub fn fine_step(&self) -> f32 {
        self.cell_size / (self.sub - 1) as f32
    }

    /// Bilinearly interpolated terrain Z at world `(wx, wy)`, or `None` outside valid terrain.
    /// The highest ground within `r` of a point, sampled on a 5x5 grid.
    pub fn highest_near(&self, wx: f32, wy: f32, r: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for i in -2..=2 {
            for j in -2..=2 {
                if let Some(z) = self.height_at(wx + i as f32 * r / 2.0, wy + j as f32 * r / 2.0) {
                    best = Some(best.map_or(z, |b: f32| b.max(z)));
                }
            }
        }
        best
    }

    pub fn height_at(&self, wx: f32, wy: f32) -> Option<f32> {
        let cx = ((wx - self.min_x) / self.cell_size).floor() as isize;
        let cy = ((wy - self.min_y) / self.cell_size).floor() as isize;
        if cx < 0 || cy < 0 || (cx as usize) >= self.nx || (cy as usize) >= self.ny {
            return None;
        }
        let idx = cy as usize * self.nx + cx as usize;
        let fi = self.fine_idx[idx];
        if fi == u32::MAX {
            let z = self.coarse_z[idx];
            return (z > EMPTY_Z).then_some(z);
        }
        let fstep = self.fine_step();
        let lx = (wx - (self.min_x + cx as f32 * self.cell_size)) / fstep;
        let ly = (wy - (self.min_y + cy as f32 * self.cell_size)) / fstep;
        let ix = (lx.floor() as isize).clamp(0, (self.sub - 2) as isize) as usize;
        let iy = (ly.floor() as isize).clamp(0, (self.sub - 2) as isize) as usize;
        let fx = (lx - ix as f32).clamp(0.0, 1.0);
        let fy = (ly - iy as f32).clamp(0.0, 1.0);
        let base = fi as usize * self.sub * self.sub;
        let z00 = self.fine[base + iy * self.sub + ix];
        let z10 = self.fine[base + iy * self.sub + ix + 1];
        let z01 = self.fine[base + (iy + 1) * self.sub + ix];
        let z11 = self.fine[base + (iy + 1) * self.sub + ix + 1];
        if z00 <= EMPTY_Z || z10 <= EMPTY_Z || z01 <= EMPTY_Z || z11 <= EMPTY_Z {
            return None;
        }
        let lo = z00 * (1.0 - fx) + z10 * fx;
        let hi = z01 * (1.0 - fx) + z11 * fx;
        Some(lo * (1.0 - fy) + hi * fy)
    }
}

/// One connected high-ground boundary polyline across a walkable ramp.
#[derive(Debug, Clone)]
pub struct EdgeLine {
    pub z_threshold: f32,
    pub points: Vec<[f32; 3]>,
}

impl EdgeLine {
    pub fn length(&self) -> f32 {
        self.points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
    }
}

/// Derive all walkable high-ground boundary polylines from `vhcg` and `gnv` via Marching Squares
/// on the 32-unit fine heightfield.
pub fn derive_edges(vhcg: &HeightGrid, gnv: &GridNav) -> Vec<EdgeLine> {
    let (gx0, gy0, gx1, gy1) = gnv.world_bounds();
    let fstep = vhcg.fine_step();
    let mut segs: Vec<([f32; 3], [f32; 3], f32)> = Vec::new();

    for cy in 0..vhcg.ny {
        let by = vhcg.min_y + cy as f32 * vhcg.cell_size;
        if by + vhcg.cell_size < gy0 || by > gy1 {
            continue;
        }
        for cx in 0..vhcg.nx {
            let fi = vhcg.fine_idx[cy * vhcg.nx + cx];
            if fi == u32::MAX {
                continue;
            }
            let bx = vhcg.min_x + cx as f32 * vhcg.cell_size;
            if bx + vhcg.cell_size < gx0 || bx > gx1 {
                continue;
            }
            let base = fi as usize * vhcg.sub * vhcg.sub;
            for iy in 0..vhcg.sub - 1 {
                let y0 = by + iy as f32 * fstep;
                let y1 = y0 + fstep;
                for ix in 0..vhcg.sub - 1 {
                    let z00 = vhcg.fine[base + iy * vhcg.sub + ix];
                    let z10 = vhcg.fine[base + iy * vhcg.sub + ix + 1];
                    let z11 = vhcg.fine[base + (iy + 1) * vhcg.sub + ix + 1];
                    let z01 = vhcg.fine[base + (iy + 1) * vhcg.sub + ix];
                    if z00 <= EMPTY_Z || z10 <= EMPTY_Z || z11 <= EMPTY_Z || z01 <= EMPTY_Z {
                        continue;
                    }
                    let z_min = z00.min(z10).min(z11).min(z01);
                    let z_max = z00.max(z10).max(z11).max(z01);
                    let x0 = bx + ix as f32 * fstep;
                    let x1 = x0 + fstep;
                    let gx = ((z10 - z00) + (z11 - z01)) * 0.5;
                    let gy = ((z01 - z00) + (z11 - z10)) * 0.5;
                    let glen = gx.hypot(gy).max(1e-6);
                    let (nxu, nyu) = (gx / glen, gy / glen);
                    let center = 0.25 * (z00 + z10 + z11 + z01);

                    for &t in &LEVELS {
                        if t <= z_min || t > z_max {
                            continue;
                        }
                        let mask = u8::from(z00 >= t)
                            | (u8::from(z10 >= t) << 1)
                            | (u8::from(z11 >= t) << 2)
                            | (u8::from(z01 >= t) << 3);
                        if mask == 0 || mask == 15 {
                            continue;
                        }
                        let interp = |a: f32, b: f32, za: f32, zb: f32| {
                            let d = zb - za;
                            if d.abs() < 1e-6 {
                                0.5 * (a + b)
                            } else {
                                a + (b - a) * ((t - za) / d).clamp(0.0, 1.0)
                            }
                        };
                        let edge_pt = |e: u8| -> [f32; 2] {
                            match e {
                                0 => [interp(x0, x1, z00, z10), y0],
                                1 => [x1, interp(y0, y1, z10, z11)],
                                2 => [interp(x0, x1, z01, z11), y1],
                                _ => [x0, interp(y0, y1, z00, z01)],
                            }
                        };
                        let pairs: &[(u8, u8)] = match mask {
                            1 | 14 => &[(3, 0)],
                            2 | 13 => &[(0, 1)],
                            3 | 12 => &[(3, 1)],
                            4 | 11 => &[(1, 2)],
                            5 if center >= t => &[(3, 2), (0, 1)],
                            5 => &[(3, 0), (1, 2)],
                            6 | 9 => &[(0, 2)],
                            7 | 8 => &[(3, 2)],
                            10 if center >= t => &[(3, 0), (1, 2)],
                            10 => &[(3, 2), (0, 1)],
                            _ => &[],
                        };
                        for &(e0, e1) in pairs {
                            let (p0, p1) = (edge_pt(e0), edge_pt(e1));
                            let (mx, my) = (0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1]));
                            // Require walkability across the ramp (both uphill and downhill) so
                            // steep cliff walls between plateaus are excluded.
                            if gnv.walkable(mx, my)
                                && gnv.walkable(mx + nxu * WALK_PROBE, my + nyu * WALK_PROBE)
                                && gnv.walkable(mx - nxu * WALK_PROBE, my - nyu * WALK_PROBE)
                            {
                                segs.push(([p0[0], p0[1], t], [p1[0], p1[1], t], t));
                            }
                        }
                    }
                }
            }
        }
    }

    chain_segments(&segs)
}

fn pt_key(p: [f32; 3]) -> (i32, i32, i32) {
    ((p[0] * 4.0).round() as i32, (p[1] * 4.0).round() as i32, p[2].round() as i32)
}

fn chain_segments(segs: &[([f32; 3], [f32; 3], f32)]) -> Vec<EdgeLine> {
    let mut adj: HashMap<(i32, i32, i32), Vec<(usize, u8)>> = HashMap::new();
    for (i, &(a, b, _)) in segs.iter().enumerate() {
        adj.entry(pt_key(a)).or_default().push((i, 0));
        adj.entry(pt_key(b)).or_default().push((i, 1));
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let z_threshold = segs[i].2;
        let mut pts = vec![segs[i].0, segs[i].1];
        loop {
            let k = pt_key(*pts.last().unwrap());
            let Some(&(ni, end)) = adj.get(&k).and_then(|v| v.iter().find(|&&(j, _)| !used[j])) else { break };
            used[ni] = true;
            pts.push(if end == 0 { segs[ni].1 } else { segs[ni].0 });
        }
        loop {
            let k = pt_key(pts[0]);
            let Some(&(pi, end)) = adj.get(&k).and_then(|v| v.iter().find(|&&(j, _)| !used[j])) else { break };
            used[pi] = true;
            pts.insert(0, if end == 0 { segs[pi].1 } else { segs[pi].0 });
        }
        let line = EdgeLine { z_threshold, points: pts };
        if line.length() >= MIN_POLYLINE_LEN {
            out.push(line);
        }
    }
    out
}

/// Ribbon triangle mesh in Source 2 world coordinates (inches, Z-up).
#[derive(Debug, Clone)]
pub struct RibbonMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// One world-space open or closed polyline to extrude into a terrain-hugging flat ribbon strip.
#[derive(Debug, Clone)]
pub struct RibbonPolyline {
    /// XY vertices along the strip (for `closed = true`, do not repeat the first point at the end).
    pub points: Vec<[f32; 2]>,
    /// Fallback ground Z used when a vertex lies outside `HeightGrid`.
    pub fallback_z: f32,
    /// Connect the last point back to the first with mitered corners.
    pub closed: bool,
}

/// The river's water surface on the default map: every `water_generic` model there is flat at
/// z 16 over a bed at z 0, so a mark drawn on the river bed would sit under the water and vanish.
pub const RIVER_WATER_Z: f32 = 16.0;

/// Visual geometry parameters for a generalized ribbon mesh layer.
#[derive(Debug, Clone, Copy)]
pub struct RibbonStyle {
    pub half_width: f32,
    pub z_lift: f32,
    pub clear_radius: f32,
    /// Subdivide segments longer than this (world units) so straight borders hug terrain slopes;
    /// `0.0` disables subdivision.
    pub max_segment_len: f32,
}

fn subdivide_xy(pts: &[[f32; 2]], closed: bool, max_len: f32) -> Vec<[f32; 2]> {
    let mut clean: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    for &p in pts {
        if clean.last().is_none_or(|&q| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-3) {
            clean.push(p);
        }
    }
    if closed && clean.len() > 1 {
        let first = clean[0];
        let last = *clean.last().unwrap();
        if (first[0] - last[0]).hypot(first[1] - last[1]) <= 1e-3 {
            clean.pop();
        }
    }
    if max_len <= 0.0 || clean.len() < 2 {
        return clean;
    }
    let seg_count = if closed { clean.len() } else { clean.len() - 1 };
    let mut out = Vec::with_capacity(clean.len() * 2);
    for i in 0..seg_count {
        let a = clean[i];
        let b = clean[(i + 1) % clean.len()];
        out.push(a);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let steps = (len / max_len).ceil().max(1.0) as usize;
        for s in 1..steps {
            let t = s as f32 / steps as f32;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if !closed {
        out.push(*clean.last().unwrap());
    }
    out
}

fn emit_upward_quad(positions: &[[f32; 3]], indices: &mut Vec<u32>, a: u32, b: u32, c: u32, d: u32) {
    // Source 2 world meshes face +Z with CCW winding in XY (verified against Valve's flat
    // overlays via Source2Viewer-CLI). Ensure each triangle faces upward even on tight bends.
    for [i0, i1, i2] in [[a, b, c], [b, d, c]] {
        let (p0, p1, p2) = (positions[i0 as usize], positions[i1 as usize], positions[i2 as usize]);
        let cross_z = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        if cross_z >= 0.0 {
            indices.extend_from_slice(&[i0, i1, i2]);
        } else {
            indices.extend_from_slice(&[i0, i2, i1]);
        }
    }
}

fn finalize_ribbon(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, indices: Vec<u32>) -> RibbonMesh {
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &positions {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    if positions.is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    RibbonMesh { positions, uvs, indices, min, max }
}

/// Extrude arbitrary open or closed world-space polylines (rectangles, polygons, circles) into a
/// single terrain-hugging flat ribbon strip with mitered corners.
pub fn build_polylines_ribbon(lines: &[RibbonPolyline], vhcg: &HeightGrid, style: RibbonStyle) -> RibbonMesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for line in lines {
        let pts = subdivide_xy(&line.points, line.closed, style.max_segment_len);
        let n = pts.len();
        if (line.closed && n < 3) || (!line.closed && n < 2) {
            continue;
        }
        let base_v = positions.len() as u32;
        let mut dist = 0.0f32;
        for i in 0..n {
            let p = pts[i];
            if i > 0 {
                dist += (p[0] - pts[i - 1][0]).hypot(p[1] - pts[i - 1][1]);
            }
            let (ox, oy) = if !line.closed && i == 0 {
                let (bx, by) = (pts[1][0] - p[0], pts[1][1] - p[1]);
                let bl = bx.hypot(by).max(1e-6);
                (-by / bl * style.half_width, bx / bl * style.half_width)
            } else if !line.closed && i + 1 == n {
                let (ax, ay) = (p[0] - pts[i - 1][0], p[1] - pts[i - 1][1]);
                let al = ax.hypot(ay).max(1e-6);
                (-ay / al * style.half_width, ax / al * style.half_width)
            } else {
                let prev = pts[(i + n - 1) % n];
                let next = pts[(i + 1) % n];
                let (ax, ay) = (p[0] - prev[0], p[1] - prev[1]);
                let al = ax.hypot(ay).max(1e-6);
                let (bx, by) = (next[0] - p[0], next[1] - p[1]);
                let bl = bx.hypot(by).max(1e-6);
                let (nax, nay) = (-ay / al, ax / al);
                let (nbx, nby) = (-by / bl, bx / bl);
                let (mx, my) = (nax + nbx, nay + nby);
                let mlen = mx.hypot(my);
                if mlen < 1e-4 {
                    (nax * style.half_width, nay * style.half_width)
                } else {
                    let (ux, uy) = (mx / mlen, my / mlen);
                    let denom = (ux * nax + uy * nay).max(0.5);
                    let miter = style.half_width / denom;
                    (ux * miter, uy * miter)
                }
            };
            let (lx, ly) = (p[0] + ox, p[1] + oy);
            let (rx, ry) = (p[0] - ox, p[1] - oy);
            // never under the river: its bed is at z 0 and its water surface at RIVER_WATER_Z
            let floor = RIVER_WATER_Z + style.z_lift;
            let lz =
                (vhcg.highest_near(lx, ly, style.clear_radius).unwrap_or(line.fallback_z) + style.z_lift).max(floor);
            let rz =
                (vhcg.highest_near(rx, ry, style.clear_radius).unwrap_or(line.fallback_z) + style.z_lift).max(floor);
            let u = (dist / 64.0).fract();
            positions.push([lx, ly, lz]);
            uvs.push([u, 0.25]);
            positions.push([rx, ry, rz]);
            uvs.push([u, 0.75]);
            if i > 0 {
                let a = base_v + ((i - 1) * 2) as u32;
                emit_upward_quad(&positions, &mut indices, a, a + 1, a + 2, a + 3);
            }
        }
        if line.closed {
            // Duplicate the first vertex pair at the closing UV so texture coordinates stay
            // continuous across the seam back to corner 0.
            dist += (pts[0][0] - pts[n - 1][0]).hypot(pts[0][1] - pts[n - 1][1]);
            let u = (dist / 64.0).fract();
            let first_l = positions[base_v as usize];
            let first_r = positions[base_v as usize + 1];
            positions.push(first_l);
            uvs.push([u, 0.25]);
            positions.push(first_r);
            uvs.push([u, 0.75]);
            let a = base_v + ((n - 1) * 2) as u32;
            emit_upward_quad(&positions, &mut indices, a, a + 1, a + 2, a + 3);
        }
    }

    finalize_ribbon(positions, uvs, indices)
}

/// Extrude each high-ground polyline into a terrain-hugging flat ribbon strip.
pub fn build_ribbon_mesh(lines: &[EdgeLine], vhcg: &HeightGrid, half_width: f32) -> RibbonMesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for line in lines {
        let pts = &line.points;
        if pts.len() < 2 {
            continue;
        }
        let base_v = positions.len() as u32;
        let mut dist = 0.0f32;
        for (i, &p) in pts.iter().enumerate() {
            if i > 0 {
                dist += (p[0] - pts[i - 1][0]).hypot(p[1] - pts[i - 1][1]);
            }
            // Average adjacent segment tangents at interior vertices for clean joins.
            let (tx, ty) = if i == 0 {
                (pts[1][0] - p[0], pts[1][1] - p[1])
            } else if i + 1 == pts.len() {
                (p[0] - pts[i - 1][0], p[1] - pts[i - 1][1])
            } else {
                let (ax, ay) = (p[0] - pts[i - 1][0], p[1] - pts[i - 1][1]);
                let al = ax.hypot(ay).max(1e-6);
                let (bx, by) = (pts[i + 1][0] - p[0], pts[i + 1][1] - p[1]);
                let bl = bx.hypot(by).max(1e-6);
                (ax / al + bx / bl, ay / al + by / bl)
            };
            let tlen = tx.hypot(ty).max(1e-6);
            let (px, py) = (-ty / tlen, tx / tlen);
            let lx = p[0] + px * half_width;
            let ly = p[1] + py * half_width;
            let rx = p[0] - px * half_width;
            let ry = p[1] - py * half_width;
            // the highest ground around each ribbon edge, so the strip clears the stair steps
            let lz = vhcg.highest_near(lx, ly, RIBBON_CLEAR_RADIUS).unwrap_or(line.z_threshold) + RIBBON_Z_LIFT;
            let rz = vhcg.highest_near(rx, ry, RIBBON_CLEAR_RADIUS).unwrap_or(line.z_threshold) + RIBBON_Z_LIFT;
            let u = (dist / 64.0).fract();
            positions.push([lx, ly, lz]);
            uvs.push([u, 0.25]);
            positions.push([rx, ry, rz]);
            uvs.push([u, 0.75]);
            if i > 0 {
                let a = base_v + ((i - 1) * 2) as u32;
                emit_upward_quad(&positions, &mut indices, a, a + 1, a + 2, a + 3);
            }
        }
    }

    finalize_ribbon(positions, uvs, indices)
}

#[cfg(test)]
#[path = "highground_tests.rs"]
mod tests;
