//! `modkit sheet <words>`: everything of the game those words find, drawn in one picture with a
//! number on each. A picture of a mod, or what somebody describes, is most often something the
//! game already has under a name nobody would guess: the eye finds it where a search cannot.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mm_core::hero_preview_fx::PlannedFx;
use mm_core::particle_spec::particle_def;
use mm_core::{resource, vtex_decode};
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::stage::Camera;
use mm_render::viewer::{Shot, Viewer};
use mm_render::{prop, Gpu};
use serde_json::{json, Value};

use crate::game::game_folder;
use crate::look::{shaders, write_png};
use crate::paks::{Game, ModFiles};
use crate::parts::{find_paths, Opts};
use crate::Out;

const CELL: (usize, usize) = (320, 240);
const GROUND: [u8; 4] = [24, 26, 32, 255];
/// 3x5 digits, a row a number of three bits.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// A grid of cells with room for `n`.
struct Grid {
    cols: usize,
    wide: usize,
    px: Vec<u8>,
}

impl Grid {
    fn new(n: usize) -> Grid {
        let cols = n.clamp(1, 5);
        let wide = cols * CELL.0;
        Grid { cols, wide, px: GROUND.repeat(wide * CELL.1 * n.div_ceil(cols)) }
    }
    fn put(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        let at = (y * self.wide + x) * 4;
        let Some(to) = self.px.get_mut(at..at + 3) else { return };
        for (t, c) in to.iter_mut().zip(rgba) {
            *t = ((u32::from(c) * u32::from(rgba[3]) + u32::from(*t) * (255 - u32::from(rgba[3]))) / 255) as u8;
        }
    }
    /// A picture fitted into a cell, then the cell's number over it.
    fn cell(&mut self, i: usize, px: &[u8], w: usize, h: usize) {
        let (x0, y0) = (i % self.cols * CELL.0, i / self.cols * CELL.1);
        let by = (CELL.0 as f64 / w as f64).min(CELL.1 as f64 / h as f64).min(4.0);
        let (fw, fh) = ((w as f64 * by) as usize, (h as f64 * by) as usize);
        for y in 0..fh {
            for x in 0..fw {
                let at = ((y as f64 / by) as usize * w + (x as f64 / by) as usize) * 4;
                if let Some(p) = px.get(at..at + 4) {
                    self.put(x0 + (CELL.0 - fw) / 2 + x, y0 + (CELL.1 - fh) / 2 + y, [p[0], p[1], p[2], p[3]]);
                }
            }
        }
        for (n, d) in (i + 1).to_string().bytes().enumerate() {
            for (r, row) in DIGITS[usize::from(d - b'0')].iter().enumerate() {
                for c in (0..3).filter(|c| row >> (2 - c) & 1 == 1) {
                    for k in 0..16 {
                        self.put(x0 + 6 + n * 16 + c * 4 + k % 4, y0 + 6 + r * 4 + k / 4, [255, 220, 60, 255]);
                    }
                }
            }
        }
    }
}

/// A drawn frame on the sheet's ground. Its colours are multiplied by alpha already, and a glow adds light
/// with no alpha at all, so it is added here and not blended. What is faint is made brighter.
fn on_ground(px: &[u8]) -> Vec<u8> {
    let most = px.iter().enumerate().filter(|(i, _)| i % 4 != 3).map(|(_, v)| *v).max().unwrap_or(0);
    let gain = if most == 0 { 1.0 } else { (150.0 / f32::from(most)).clamp(1.0, 6.0) };
    let mut out = px.to_vec();
    for p in out.as_chunks_mut::<4>().0 {
        let through = 1.0 - f32::from(p[3]) / 255.0;
        *p = std::array::from_fn(|i| {
            if i == 3 {
                255
            } else {
                (f32::from(p[i]) * gain + f32::from(GROUND[i]) * through).min(255.0) as u8
            }
        });
    }
    out
}

/// How much of a frame something is drawn on, and how much of its edge: a good picture has much of the
/// first and nothing of the second.
fn seen(px: &[u8], wide: usize) -> (usize, usize) {
    let (mut all, mut edge) = (0, 0);
    let high = px.len() / 4 / wide;
    for (i, p) in px.as_chunks::<4>().0.iter().enumerate() {
        if p[..3].iter().any(|v| *v > 10) {
            let (x, y) = (i % wide, i / wide);
            all += 1;
            edge += usize::from(x == 0 || y == 0 || x + 1 == wide || y + 1 == high);
        }
    }
    (all, edge)
}

/// Cameras that look down at the ground from nearer and farther: a ring lying there is a line from the side.
fn from_above(side: &Camera) -> [Camera; 4] {
    let (sin, cos) = 50f32.to_radians().sin_cos();
    [180.0, 450.0, 1100.0, 2800.0].map(|far| Camera {
        position: [far * cos, 0.0, far * sin],
        angles: [50.0, 180.0, 0.0],
        fov: side.fov,
        far: side.far.max(far * 4.0),
    })
}

/// Of effects found together, those that no other of them starts: the ones the game asks for.
fn roots(paths: Vec<String>, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    let started: std::collections::HashSet<String> = paths
        .iter()
        .filter_map(|p| resource::references(&read(p)?).ok())
        .flatten()
        .map(|r| r.to_lowercase() + "_c")
        .collect();
    let own: Vec<String> = paths.iter().filter(|p| !started.contains(*p)).cloned().collect();
    if own.is_empty() {
        paths
    } else {
        own
    }
}

/// An effect between two places, a beam or a projectile, has the second one given where Valve's own
/// preview of it names none.
fn aimed(mut def: Value, points: &[(i64, Vec<f64>)]) -> Value {
    let Some(tree) = def.get_mut("tree").and_then(Value::as_object_mut) else { return def };
    let all = tree.entry("m_controlPointConfigurations").or_insert_with(|| json!([]));
    let Some(all) = all.as_array_mut() else { return def };
    if all.is_empty() {
        all.push(json!({ "m_name": "preview", "m_drivers": [] }));
    }
    for c in all {
        let Some(c) = c.as_object_mut() else { continue };
        let Some(drivers) = c.entry("m_drivers").or_insert_with(|| json!([])).as_array_mut() else { continue };
        let is = |d: &Value, n: i64| d.get("m_iControlPoint").and_then(Value::as_f64).unwrap_or(0.0) == n as f64;
        drivers.retain(|d| !points.iter().any(|(n, _)| is(d, *n)));
        let far = (1, vec![0.0, 300.0, 60.0]);
        let far = (!points.iter().any(|(n, _)| *n == 1) && !drivers.iter().any(|d| is(d, 1))).then_some(&far);
        for (n, at) in points.iter().chain(far) {
            drivers.push(json!({ "m_iControlPoint": n, "m_iAttachType": "PATTACH_WORLDORIGIN", "m_vecOffset": at, "m_entityName": "self" }));
        }
    }
    def
}

/// modkit sheet <words or path> --out <png> [--kind model|effect|picture] [--mod <mod>] [--page 1]
///   [--seconds 1] [--cp 2=400,0,0]...: a control point the game would set
pub fn sheet(opts: &Opts, out: Out) -> Result<u8, String> {
    let file = PathBuf::from(opts.text("out").ok_or("missing --out <picture.png>")?);
    let game = Game::open(opts.text("game"))?;
    let of_mod = opts.text("mod").map(ModFiles::open).transpose()?;
    let read = |p: &str| of_mod.as_ref().and_then(|m| m.get(p).map(<[u8]>::to_vec)).or_else(|| game.read(p));
    let paths: Vec<&str> = match &of_mod {
        // a mod is looked at whole unless words narrow it
        Some(m) => m.files.iter().map(|(p, _)| p.as_str()).collect(),
        None => game.paths().collect(),
    };
    if opts.words.is_empty() && of_mod.is_none() {
        return Err("missing words to look for, as modkit find takes them".into());
    }
    let hits = |ext: &str| -> Vec<String> {
        find_paths(paths.iter().copied(), &opts.words, Some(ext), 400).into_iter().map(String::from).collect()
    };
    let kinds = [("model", "vmdl_c"), ("effect", "vpcf_c"), ("picture", "vtex_c")];
    let (kind, mut list) = match opts.text("kind") {
        Some(k) => kinds
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(n, e)| (*n, hits(e)))
            .ok_or("--kind is model, effect or picture")?,
        None => kinds
            .iter()
            .map(|(n, e)| (*n, hits(e)))
            .find(|(_, l)| !l.is_empty())
            .ok_or("nothing of the game matches")?,
    };
    if kind == "effect" {
        list = roots(list, &read);
    }
    let (all, per) = (list.len(), 20);
    let page = opts.text("page").and_then(|p| p.parse::<usize>().ok()).unwrap_or(1).max(1);
    let list: Vec<String> = list.into_iter().skip((page - 1) * per).take(per).collect();
    if list.is_empty() {
        return Err(format!("nothing to draw: {all} {kind}(s) match"));
    }
    let mut points = Vec::new();
    for c in opts.list("cp") {
        let one = c.split_once('=').and_then(|(n, v)| {
            let at: Vec<f64> = v.split(',').map_while(|v| v.trim().parse().ok()).collect();
            Some((n.trim().parse::<i64>().ok()?, at)).filter(|(_, at)| at.len() == 3)
        });
        points.push(one.ok_or_else(|| format!("not point=x,y,z: {c}"))?);
    }
    if kind != "picture" {
        tell!(out, "whose item it is: modkit item-plan <its path>");
    }
    let mut grid = Grid::new(list.len());
    let mut drawn: Vec<String> = Vec::new();
    if kind == "picture" {
        for (i, p) in list.iter().enumerate() {
            let pic = read(p).ok_or("gone".to_string()).and_then(|f| vtex_decode::rgba_of(&f));
            drawn.push(match pic {
                Ok(t) => {
                    grid.cell(i, &t.pixels, t.width as usize, t.height as usize);
                    format!("{p}  {}x{}", t.width, t.height)
                }
                Err(e) => format!("{p}  not drawn: {e}"),
            });
        }
    } else {
        let s = shaders(Path::new(&game_folder(opts.text("game"))?))?;
        let from = Files {
            game: &read,
            shaders: &|p| s.paks.iter().find_map(|pak| pak.read(p).ok().flatten()),
            material_system: &s.material_system,
        };
        let gpu = Arc::new(Gpu::open().map_err(|e| format!("no Vulkan: {e}"))?);
        let mut library = Library::default();
        let asked: Option<f32> = opts.text("seconds").and_then(|v| v.parse().ok());
        let seconds = asked.unwrap_or(if kind == "effect" { 1.8 } else { 1.0 });
        for (i, p) in list.iter().enumerate() {
            let source = p.trim_end_matches("_c").to_string();
            let dressed = if kind == "model" {
                prop::dress(&[(source, None)], &[], &from)
            } else {
                let none = std::collections::HashMap::new();
                let def = particle_def(&mut |p| read(p), &source, &mut 256, 0, &none);
                prop::dress(
                    &[],
                    &def.map(|def| PlannedFx { part: -1, def: aimed(def, &points) }).into_iter().collect::<Vec<_>>(),
                    &from,
                )
            };
            let shot = Viewer::open(gpu.clone(), &from, &mut library, &dressed).map_err(|e| e.to_string()).and_then(
                |mut v| {
                    if v.is_empty() {
                        return Err("nothing in it".to_string());
                    }
                    let (width, height) = (CELL.0 as u32, CELL.1 as u32);
                    let shot =
                        Shot { clip: None, seconds, turn: 0.0, passed: 0.0, camera: v.camera().clone(), width, height };
                    // a flash is over in a moment: of an effect's first seconds, the one with the most to see
                    let steps = if kind == "effect" && asked.is_none() { 9 } else { 1 };
                    let mut best = (0, vec![]);
                    for _ in 0..steps {
                        v.run(seconds / steps as f32);
                        let px = v.frame(&shot).map_err(|e| e.to_string())?;
                        let light = px
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                            .sum::<u64>();
                        if best.1.is_empty() || light > best.0 {
                            best = (light, px);
                        }
                    }
                    // little to see from the side: the same moments again, from above
                    if kind == "effect" && seen(&best.1, CELL.0).0 < CELL.0 * CELL.1 / 50 {
                        let mut first = (0, vec![]);
                        for camera in from_above(v.camera()) {
                            let shot = Shot { camera, ..shot.clone() };
                            for _ in 0..3 {
                                v.run(seconds / 6.0);
                                let px = v.frame(&shot).map_err(|e| e.to_string())?;
                                let (all, edge) = seen(&px, CELL.0);
                                // cut off by the edge is worth little
                                let worth = if edge > 6 { all / 20 } else { all };
                                if worth > first.0 {
                                    first = (worth, px);
                                }
                            }
                        }
                        if first.0 > seen(&best.1, CELL.0).0 {
                            best.1 = first.1;
                        }
                    }
                    if seen(&best.1, CELL.0).0 == 0 {
                        return Err(
                            "nothing seen: it may wait for a control point (--cp) or last a moment (--seconds)".into(),
                        );
                    }
                    Ok(on_ground(&best.1))
                },
            );
            drawn.push(match shot {
                Ok(px) => {
                    grid.cell(i, &px, CELL.0, CELL.1);
                    p.clone()
                }
                Err(e) => {
                    grid.cell(i, &[], 1, 1);
                    format!("{p}  not drawn: {e}")
                }
            });
        }
    }
    for (i, d) in drawn.iter().enumerate() {
        tell!(out, "{:>3}  {d}", i + 1);
    }
    if all > per {
        tell!(out, "{all} match, --page {} for more", page + 1);
    }
    let high = grid.px.len() / 4 / grid.wide;
    write_png(&file, grid.wide as u32, high as u32, &grid.px)?;
    tell!(out, "{}", file.display());
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glow_without_alpha_shows_on_the_sheet() {
        let made = on_ground(&[0, 0, 0, 0, 100, 50, 0, 0, 200, 200, 200, 255]);
        assert_eq!(made[..4], GROUND);
        assert!(made[4] > 120 && made[7] == 255);
        assert_eq!(made[8..], [200, 200, 200, 255]);
        assert_eq!(seen(&[0, 0, 0, 0, 100, 50, 0, 0], 2), (1, 1));
    }
}
