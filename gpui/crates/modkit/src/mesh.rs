//! A model of your own in a slot of the game, with nothing but the game installed: the meshes of a
//! GLB (Blender's export) put into the slot's compiled model in place of its own (`modkit mesh`).
//! The slot keeps its bones, attachments, hitboxes, clips and physics; bones it lacks come from the
//! hero's body, so a part can hang on any of them. Pictures inside the GLB become the material.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mm_core::kv3::{self, Block, Node, Value};
use mm_core::source2::model::{bind_bones, pack_normal, Bone, Model};
use mm_core::vtex_build::{compile_normal, compile_rgba, Format, Options};
use mm_core::{kv3_text, meshopt, png_paint, resource};
use serde_json::Value as Json;

use crate::craft::{repointed, with_params};
use crate::game::{read_file, write_file};
use crate::paks::Game;
use crate::parts::{game_path, Opts};
use crate::Out;

/// Metres of a GLB in one unit of the game.
pub(crate) const UNIT: f64 = 0.0254;
/// A plain hero material with every picture a made one fills: colour, normal and both masks. Its
/// metal mirrors a cube map, without which metal is a flat grey.
const BASE: &str = "materials/models/heroes/ember_spirit/shoulder_color.vmat_c";
/// What the metal mirrors: bright and dark patches, the armour of the game's own heroes.
const MIRROR: &str = "materials/models/cubemaps/cube_metal_grey_contrast_cube_tga_bf5974b2.vtex";
/// More triangles than this in one slot and the game's own heroes look bare beside it.
const MANY: usize = 25_000;

pub(crate) type V3 = [f64; 3];
/// Rows of a 3x4 matrix.
pub(crate) type M = [f64; 12];

const ONE: M = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

pub(crate) fn mul(a: &M, b: &M) -> M {
    std::array::from_fn(|i| {
        let (r, c) = (i / 4, i % 4);
        (0..3).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum::<f64>() + if c == 3 { a[r * 4 + 3] } else { 0.0 }
    })
}

pub(crate) fn at(m: &M, v: V3) -> V3 {
    std::array::from_fn(|r| m[r * 4] * v[0] + m[r * 4 + 1] * v[1] + m[r * 4 + 2] * v[2] + m[r * 4 + 3])
}

pub(crate) fn along(m: &M, v: V3) -> V3 {
    std::array::from_fn(|r| m[r * 4] * v[0] + m[r * 4 + 1] * v[1] + m[r * 4 + 2] * v[2])
}

fn determinant(m: &M) -> f64 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8])
}

/// The inverse; what has none comes back as nothing.
pub(crate) fn undo(m: &M) -> Option<M> {
    let d = determinant(m);
    if d.abs() < 1e-12 {
        return None;
    }
    let c = |a: usize, b: usize, e: usize, f: usize| (m[a] * m[f] - m[b] * m[e]) / d;
    let r = [
        [c(5, 6, 9, 10), c(2, 1, 10, 9), c(1, 2, 5, 6)],
        [c(6, 4, 10, 8), c(0, 2, 8, 10), c(2, 0, 6, 4)],
        [c(4, 5, 8, 9), c(1, 0, 9, 8), c(0, 1, 4, 5)],
    ];
    Some(std::array::from_fn(|i| {
        let row = r[i / 4];
        if i % 4 < 3 {
            row[i % 4]
        } else {
            -(row[0] * m[3] + row[1] * m[7] + row[2] * m[11])
        }
    }))
}

fn unit(v: V3) -> V3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        v.map(|x| x / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn less(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A turn and a place as a matrix.
pub(crate) fn placed(q: [f64; 4], p: V3) -> M {
    let l = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    let [x, y, z, w] = q.map(|v| v / l);
    [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - z * w),
        2.0 * (x * z + y * w),
        p[0],
        2.0 * (x * y + z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - x * w),
        p[1],
        2.0 * (x * z - y * w),
        2.0 * (y * z + x * w),
        1.0 - 2.0 * (x * x + y * y),
        p[2],
    ]
}

/// The turn of a matrix without scale, x y z w.
pub(crate) fn turn_of(m: &M) -> [f64; 4] {
    let (a, b, c) = (m[0], m[5], m[10]);
    let t = a + b + c;
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [(m[9] - m[6]) / s, (m[2] - m[8]) / s, (m[4] - m[1]) / s, s / 4.0]
    } else if a > b && a > c {
        let s = (1.0 + a - b - c).sqrt() * 2.0;
        [s / 4.0, (m[1] + m[4]) / s, (m[2] + m[8]) / s, (m[9] - m[6]) / s]
    } else if b > c {
        let s = (1.0 + b - a - c).sqrt() * 2.0;
        [(m[1] + m[4]) / s, s / 4.0, (m[6] + m[9]) / s, (m[2] - m[8]) / s]
    } else {
        let s = (1.0 + c - a - b).sqrt() * 2.0;
        [(m[2] + m[8]) / s, (m[6] + m[9]) / s, s / 4.0, (m[4] - m[1]) / s]
    };
    let l = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|v| v / l)
}

/// A GLB's place in the game's axes and units: its x y z are the game's y z x.
fn in_game(v: V3) -> V3 {
    [v[2] / UNIT, v[0] / UNIT, v[1] / UNIT]
}

/// A carrying of the GLB's space as one of the game's, its own size taken out.
pub fn in_game_turn(m: &M) -> M {
    // the game's x, y, z are the GLB's z, x, y
    let from = [2, 0, 1];
    let mut out = ONE;
    for r in 0..3 {
        for c in 0..3 {
            out[r * 4 + c] = m[from[r] * 4 + from[c]];
        }
        out[r * 4 + 3] = m[from[r] * 4 + 3] / UNIT;
    }
    let size = determinant(&out).abs().cbrt().max(1e-9);
    for r in 0..3 {
        for c in 0..3 {
            out[r * 4 + c] /= size;
        }
    }
    out
}

/// A model's bones with their parents, and where each stands in the bind pose.
pub fn rest(model: &[u8]) -> (Vec<(String, Option<usize>)>, Vec<M>) {
    let all = bind_bones(model);
    let worlds = all.iter().map(|b| placed(b.turn.map(f64::from), b.place.map(f64::from))).collect();
    (all.into_iter().map(|b| (b.bone.name, b.bone.parent)).collect(), worlds)
}

// ---- the GLB ----

pub struct Glb {
    json: Json,
    bin: Vec<u8>,
    folder: PathBuf,
}

/// The joints of a GLB by name, and what each does to its skin at every frame.
pub struct Skins {
    pub names: Vec<String>,
    pub frames: Vec<Vec<M>>,
}

/// One primitive, in the game's axes and units.
#[derive(Default, Clone)]
pub struct Part {
    pub object: String,
    pub material: Option<usize>,
    pub place: Vec<V3>,
    pub normal: Vec<V3>,
    pub uv: Vec<[f64; 2]>,
    /// up to four bones by name with how much each pulls
    pub pulls: Vec<Vec<(String, f64)>>,
    pub faces: Vec<[u32; 3]>,
}

impl Glb {
    pub fn read(file: &[u8], folder: &Path) -> Result<Glb, String> {
        let word =
            |at: usize| file.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) as usize;
        if file.get(..4) != Some(b"glTF") {
            return Err("not a .glb (in Blender: File > Export > glTF 2.0, format glTF Binary)".into());
        }
        let n = word(12);
        let json = file.get(20..20 + n).ok_or("the .glb is cut short")?;
        let json = serde_json::from_slice(json).map_err(|e| format!("the .glb does not read: {e}"))?;
        let bin = file.get(28 + n..28 + n + word(20 + n)).unwrap_or_default().to_vec();
        Ok(Glb { json, bin, folder: folder.to_path_buf() })
    }

    fn list(&self, key: &str) -> &[Json] {
        self.json[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn view(&self, i: usize) -> Result<&[u8], String> {
        let v = &self.list("bufferViews").get(i).ok_or("the .glb names a view it has not")?;
        if v["buffer"].as_u64().unwrap_or(0) != 0 {
            return Err("the .glb keeps its data in another file: export it as one glTF Binary".into());
        }
        let (at, n) = (v["byteOffset"].as_u64().unwrap_or(0) as usize, v["byteLength"].as_u64().unwrap_or(0) as usize);
        self.bin.get(at..at + n).ok_or_else(|| "the .glb is cut short".into())
    }

    fn rows(&self, accessor: &Json) -> Result<Vec<Vec<f64>>, String> {
        let a = accessor
            .as_u64()
            .and_then(|i| self.list("accessors").get(i as usize))
            .ok_or("the .glb names an accessor it has not")?;
        if a.get("sparse").is_some() {
            return Err("the .glb has sparse accessors: export it without compression".into());
        }
        let n = a["count"].as_u64().unwrap_or(0) as usize;
        let wide = match a["type"].as_str().unwrap_or("") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            t => return Err(format!("the .glb has data of type {t}")),
        };
        let kind = a["componentType"].as_u64().unwrap_or(0);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let Some(view) = a["bufferView"].as_u64() else {
            return Err("the .glb is compressed (Draco or meshopt): export it without compression".into());
        };
        let stride = self.list("bufferViews")[view as usize]["byteStride"].as_u64().map_or(wide * size, |s| s as usize);
        let data = self.view(view as usize)?;
        let from = a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let whole = a["normalized"].as_bool() == Some(true);
        (0..n)
            .map(|i| {
                (0..wide)
                    .map(|k| {
                        let p = from + i * stride + k * size;
                        let b = data.get(p..p + size).ok_or("the .glb is cut short")?;
                        Ok(match kind {
                            5120 => f64::from(b[0] as i8) / if whole { 127.0 } else { 1.0 },
                            5121 => f64::from(b[0]) / if whole { 255.0 } else { 1.0 },
                            5122 => f64::from(i16::from_le_bytes([b[0], b[1]])) / if whole { 32767.0 } else { 1.0 },
                            5123 => f64::from(u16::from_le_bytes([b[0], b[1]])) / if whole { 65535.0 } else { 1.0 },
                            5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                            _ => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                        })
                    })
                    .collect()
            })
            .collect()
    }

    fn name(n: &Json) -> String {
        n["name"].as_str().unwrap_or("").to_string()
    }

    /// Where each node stands in the scene.
    fn worlds(&self) -> Vec<M> {
        let nodes = self.list("nodes");
        let nums = |n: &Json, key: &str| -> Option<Vec<f64>> {
            n[key].as_array().map(|a| a.iter().filter_map(Json::as_f64).collect())
        };
        let local: Vec<M> = nodes
            .iter()
            .map(|n| {
                if let Some(m) = nums(n, "matrix").filter(|m| m.len() == 16) {
                    return std::array::from_fn(|i| m[(i % 4) * 4 + i / 4]);
                }
                let q = nums(n, "rotation")
                    .filter(|q| q.len() == 4)
                    .map_or([0.0, 0.0, 0.0, 1.0], |q| [q[0], q[1], q[2], q[3]]);
                let p = nums(n, "translation").filter(|p| p.len() == 3).map_or([0.0; 3], |p| [p[0], p[1], p[2]]);
                let s = nums(n, "scale").filter(|p| p.len() == 3).map_or([1.0; 3], |p| [p[0], p[1], p[2]]);
                let m = placed(q, p);
                std::array::from_fn(|i| if i % 4 < 3 { m[i] * s[i % 4] } else { m[i] })
            })
            .collect();
        let mut parent = vec![None; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            for c in n["children"].as_array().into_iter().flatten().filter_map(Json::as_u64) {
                if let Some(p) = parent.get_mut(c as usize) {
                    *p = Some(i);
                }
            }
        }
        (0..nodes.len())
            .map(|i| {
                let (mut m, mut up) = (local[i], parent[i]);
                let mut steps = 0;
                while let Some(p) = up.filter(|_| steps < nodes.len()) {
                    (m, up, steps) = (mul(&local[p], &m), parent[p], steps + 1);
                }
                m
            })
            .collect()
    }

    /// Every mesh of the scene as it stands, in the game's axes and units.
    pub fn parts(&self) -> Result<Vec<Part>, String> {
        let worlds = self.worlds();
        let nodes = self.list("nodes");
        let mut out = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            let Some(mesh) = n["mesh"].as_u64().and_then(|m| self.list("meshes").get(m as usize)) else { continue };
            let skin = n["skin"].as_u64().and_then(|s| self.list("skins").get(s as usize));
            // a skinned mesh stands where its bones put it, whatever its own node says
            let bones: Vec<(String, M)> = match skin {
                Some(s) => {
                    let back = match s.get("inverseBindMatrices") {
                        Some(a) => self.rows(a)?,
                        None => vec![],
                    };
                    let joints = s["joints"].as_array().into_iter().flatten().filter_map(Json::as_u64);
                    joints
                        .enumerate()
                        .map(|(k, j)| {
                            let back: M = back.get(k).map_or(ONE, |m| std::array::from_fn(|i| m[(i % 4) * 4 + i / 4]));
                            let world = worlds.get(j as usize).copied().unwrap_or(ONE);
                            (nodes.get(j as usize).map(Glb::name).unwrap_or_default(), mul(&world, &back))
                        })
                        .collect()
                }
                None => vec![],
            };
            for p in mesh["primitives"].as_array().into_iter().flatten() {
                if p["mode"].as_u64().unwrap_or(4) != 4 {
                    continue;
                }
                if p["extensions"].get("KHR_draco_mesh_compression").is_some() {
                    return Err("the .glb is compressed with Draco: export it without compression".into());
                }
                let a = &p["attributes"];
                let row = |key: &str| a.get(key).map(|x| self.rows(x)).transpose();
                let place = row("POSITION")?.ok_or("a mesh of the .glb has no points")?;
                let (normal, uv) = (row("NORMAL")?, row("TEXCOORD_0")?);
                let mut pulls: Vec<Vec<(String, f64)>> = vec![vec![]; place.len()];
                let mut stands = vec![worlds[i]; place.len()];
                if !bones.is_empty() {
                    let mut all: Vec<Vec<(usize, f64)>> = vec![vec![]; place.len()];
                    for set in 0..4 {
                        let (Some(j), Some(w)) = (row(&format!("JOINTS_{set}"))?, row(&format!("WEIGHTS_{set}"))?)
                        else {
                            break;
                        };
                        for (v, (j, w)) in all.iter_mut().zip(j.iter().zip(&w)) {
                            v.extend(j.iter().zip(w).filter(|(_, w)| **w > 0.0).map(|(j, w)| (*j as usize, *w)));
                        }
                    }
                    for (k, mut v) in all.into_iter().enumerate() {
                        v.retain(|(j, _)| *j < bones.len());
                        v.sort_by(|a, b| b.1.total_cmp(&a.1));
                        v.truncate(4);
                        let sum: f64 = v.iter().map(|x| x.1).sum();
                        if sum <= 0.0 {
                            continue;
                        }
                        stands[k] = std::array::from_fn(|i| v.iter().map(|(j, w)| bones[*j].1[i] * w / sum).sum());
                        pulls[k] = v.into_iter().map(|(j, w)| (bones[j].0.clone(), w / sum)).collect();
                    }
                }
                let indices: Vec<u32> = match p.get("indices") {
                    Some(x) => self.rows(x)?.iter().map(|r| r[0] as u32).collect(),
                    None => (0..place.len() as u32).collect(),
                };
                let mut faces: Vec<[u32; 3]> = indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .copied()
                    .filter(|f| {
                        f.iter().all(|i| (*i as usize) < place.len()) && f[0] != f[1] && f[1] != f[2] && f[0] != f[2]
                    })
                    .collect();
                // mirrored in Blender: its faces look inwards once the scale is applied
                if determinant(&stands.first().copied().unwrap_or(ONE)) < 0.0 {
                    faces.iter_mut().for_each(|f| f.swap(1, 2));
                }
                let v3 = |r: &Vec<f64>| [r[0], r[1], r[2]];
                let places: Vec<V3> = place.iter().zip(&stands).map(|(r, m)| in_game(at(m, v3(r)))).collect();
                let normals = match normal {
                    Some(n) => n
                        .iter()
                        .zip(&stands)
                        .map(|(r, m)| {
                            // by the inverse's transpose, so an uneven scale keeps it upright
                            let n = match undo(m) {
                                Some(b) => std::array::from_fn(|c| b[c] * r[0] + b[4 + c] * r[1] + b[8 + c] * r[2]),
                                None => along(m, v3(r)),
                            };
                            unit([n[2], n[0], n[1]])
                        })
                        .collect(),
                    None => smooth(&places, &faces),
                };
                out.push(Part {
                    object: Glb::name(n),
                    material: p["material"].as_u64().map(|m| m as usize),
                    uv: uv.map_or_else(|| vec![[0.0; 2]; places.len()], |u| u.iter().map(|r| [r[0], r[1]]).collect()),
                    place: places,
                    normal: normals,
                    pulls,
                    faces,
                });
            }
        }
        Ok(out)
    }

    /// The empties called `attach_...`: a name, the bone each hangs on, and where it stands.
    pub fn points(&self) -> Vec<(String, String, M)> {
        let (worlds, nodes) = (self.worlds(), self.list("nodes"));
        let joints: Vec<u64> = self
            .list("skins")
            .iter()
            .flat_map(|s| s["joints"].as_array().into_iter().flatten())
            .filter_map(Json::as_u64)
            .collect();
        let up = |i: usize| {
            nodes
                .iter()
                .position(|n| n["children"].as_array().into_iter().flatten().any(|c| c.as_u64() == Some(i as u64)))
        };
        let mut out = Vec::new();
        for (i, n) in nodes.iter().enumerate().filter(|(_, n)| n["mesh"].is_null()) {
            let name = Glb::name(n);
            if !name.to_lowercase().starts_with("attach_") {
                continue;
            }
            let (mut at, mut bone) = (up(i), String::new());
            while let Some(p) = at {
                if joints.contains(&(p as u64)) {
                    bone = Glb::name(&nodes[p]);
                    break;
                }
                at = up(p);
            }
            out.push((uncopied(&name).to_string(), bone, in_game_turn(&worlds[i])));
        }
        out
    }

    /// The GLB's own bones, standing upright where it has them.
    pub fn stands(&self) -> Vec<Stand> {
        let worlds = self.worlds();
        let joints = self
            .list("skins")
            .iter()
            .flat_map(|s| s["joints"].as_array().into_iter().flatten())
            .filter_map(Json::as_u64);
        joints
            .filter_map(|j| {
                let (n, w) = (self.list("nodes").get(j as usize)?, worlds.get(j as usize)?);
                let p = in_game([w[3], w[7], w[11]]);
                let up = self
                    .list("nodes")
                    .iter()
                    .find(|n| n["children"].as_array().into_iter().flatten().any(|c| c.as_u64() == Some(j)));
                let parent = up.map(Glb::name).filter(|n| !n.is_empty());
                Some(Stand { name: Glb::name(n), parent, world: placed([0.0, 0.0, 0.0, 1.0], p) })
            })
            .collect()
    }

    /// How each joint carries its skin, frame by frame, through an action (the only one, or by name).
    pub fn skins_over(&self, action: Option<&str>, fps: f64) -> Result<(Skins, f64), String> {
        let all = self.list("animations");
        let names: Vec<String> = all.iter().map(Glb::name).collect();
        let one = match action {
            Some(a) => names.iter().position(|n| same(n, a)),
            None => (all.len() == 1).then_some(0),
        };
        let one = one.ok_or_else(|| format!("which action of the .glb? \"action\": one of {}", names.join(", ")))?;
        let skin = self.list("skins").first().ok_or("the .glb has no bones")?;
        let joints: Vec<usize> =
            skin["joints"].as_array().into_iter().flatten().filter_map(Json::as_u64).map(|j| j as usize).collect();
        let back = self.rows(&skin["inverseBindMatrices"])?;
        struct Curve {
            node: usize,
            path: String,
            times: Vec<f64>,
            values: Vec<Vec<f64>>,
            step: bool,
        }
        let mut curves = Vec::new();
        for c in all[one]["channels"].as_array().into_iter().flatten() {
            let Some(node) = c["target"]["node"].as_u64() else { continue };
            let s = &all[one]["samplers"][c["sampler"].as_u64().unwrap_or(0) as usize];
            let times: Vec<f64> = self.rows(&s["input"])?.iter().map(|r| r[0]).collect();
            let mut values = self.rows(&s["output"])?;
            let how = s["interpolation"].as_str().unwrap_or("LINEAR");
            if how == "CUBICSPLINE" {
                values = values.into_iter().skip(1).step_by(3).collect();
            }
            let path = c["target"]["path"].as_str().unwrap_or("").to_string();
            if times.len() == values.len() && !times.is_empty() && path != "weights" {
                curves.push(Curve { node: node as usize, path, times, values, step: how == "STEP" });
            }
        }
        let long = curves.iter().filter_map(|c| c.times.last()).fold(0.0f64, |a, b| a.max(*b));
        let from = curves.iter().filter_map(|c| c.times.first()).fold(long, |a, b| a.min(*b));
        let mut scene = Glb { json: self.json.clone(), bin: vec![], folder: self.folder.clone() };
        let mut frames = Vec::new();
        for f in 0..=((long - from) * fps).round() as usize {
            let t = from + f as f64 / fps;
            for c in &curves {
                let b = c.times.iter().position(|x| *x >= t).unwrap_or(c.times.len() - 1);
                let a = b.saturating_sub(1);
                let wide = c.times[b] - c.times[a];
                let p = if wide > 0.0 { ((t - c.times[a]) / wide).clamp(0.0, 1.0) } else { 1.0 };
                let p = if c.step && p < 1.0 { 0.0 } else { p };
                let (u, v) = (&c.values[a], &c.values[b]);
                let side = if c.path == "rotation" && u.iter().zip(v).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let mut now: Vec<f64> = u.iter().zip(v).map(|(a, b)| a * (1.0 - p) + b * side * p).collect();
                if c.path == "rotation" {
                    let n = now.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
                    now.iter_mut().for_each(|v| *v /= n);
                }
                scene.json["nodes"][c.node][&c.path] = Json::from(now);
            }
            let worlds = scene.worlds();
            let carried = joints.iter().enumerate().map(|(k, j)| {
                let b: M = back.get(k).map_or(ONE, |m| std::array::from_fn(|i| m[(i % 4) * 4 + i / 4]));
                mul(&worlds.get(*j).copied().unwrap_or(ONE), &b)
            });
            frames.push(carried.collect());
        }
        let nodes = self.list("nodes");
        let names = joints.iter().map(|j| nodes.get(*j).map(Glb::name).unwrap_or_default()).collect();
        Ok((Skins { names, frames }, long - from))
    }

    /// A picture of the GLB, as pixels.
    fn picture(&self, texture: &Json) -> Result<Option<Picture>, String> {
        let Some(t) = texture["index"].as_u64().and_then(|t| self.list("textures").get(t as usize)) else {
            return Ok(None);
        };
        let Some(i) = t["source"].as_u64().and_then(|i| self.list("images").get(i as usize)) else { return Ok(None) };
        let bytes = match (i["bufferView"].as_u64(), i["uri"].as_str()) {
            (Some(v), _) => self.view(v as usize)?.to_vec(),
            (None, Some(u)) if !u.contains(':') && !u.contains("..") => read_file(&self.folder.join(u))?,
            _ => return Ok(None),
        };
        let (px, w, h) = png_paint::decode_any(&bytes)?;
        Ok(Some(Picture { px, w, h }))
    }
}

/// Normals made from the faces, for a mesh that brings none.
fn smooth(place: &[V3], faces: &[[u32; 3]]) -> Vec<V3> {
    let mut n = vec![[0.0; 3]; place.len()];
    for f in faces {
        let [a, b, c] = f.map(|i| place[i as usize]);
        let face = cross(less(b, a), less(c, a));
        for i in f {
            n[*i as usize] = std::array::from_fn(|k| n[*i as usize][k] + face[k]);
        }
    }
    n.into_iter().map(unit).collect()
}

/// The direction the picture's u grows in at each vertex, and whether its v grows along
/// normal x tangent.
pub fn tangents(p: &Part) -> Vec<(V3, bool)> {
    let (mut us, mut vs) = (vec![[0.0; 3]; p.place.len()], vec![[0.0; 3]; p.place.len()]);
    for f in &p.faces {
        let [a, b, c] = f.map(|i| i as usize);
        let (e, g) = (less(p.place[b], p.place[a]), less(p.place[c], p.place[a]));
        let (du, dv) = (p.uv[b][0] - p.uv[a][0], p.uv[b][1] - p.uv[a][1]);
        let (gu, gv) = (p.uv[c][0] - p.uv[a][0], p.uv[c][1] - p.uv[a][1]);
        let d = du * gv - gu * dv;
        if d.abs() < 1e-14 {
            continue;
        }
        let u: V3 = std::array::from_fn(|k| (e[k] * gv - g[k] * dv) / d);
        let v: V3 = std::array::from_fn(|k| (g[k] * du - e[k] * gu) / d);
        // as MikkTSpace weighs them, which every baker follows: laid flat on the corner's normal, one
        // unit long, by the corner's angle. By raw length a sliver of the picture outweighs its neighbours.
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            let n = p.normal[i];
            let flat = |x: V3| -> V3 { unit(std::array::from_fn(|q| x[q] - n[q] * dot(n, x))) };
            let (to, on) = (flat(less(p.place[j], p.place[i])), flat(less(p.place[k], p.place[i])));
            let angle = dot(to, on).clamp(-1.0, 1.0).acos();
            let (u, v) = (flat(u), flat(v));
            us[i] = std::array::from_fn(|q| us[i][q] + u[q] * angle);
            vs[i] = std::array::from_fn(|q| vs[i][q] + v[q] * angle);
        }
    }
    (0..p.place.len())
        .map(|i| {
            let n = p.normal[i];
            let t: V3 = std::array::from_fn(|k| us[i][k] - n[k] * dot(n, us[i]));
            let t = if dot(t, t) > 1e-12 {
                unit(t)
            } else {
                unit(cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))
            };
            (t, dot(cross(n, t), vs[i]) >= 0.0)
        })
        .collect()
}

// ---- the material ----

#[derive(Clone)]
struct Picture {
    px: Vec<u8>,
    w: u32,
    h: u32,
}

impl Picture {
    fn plain(c: [u8; 4]) -> Picture {
        Picture { px: c.repeat(64), w: 8, h: 8 }
    }

    /// The pixel over the same place of a picture of another size.
    fn over(&self, x: u32, y: u32, w: u32, h: u32) -> [u8; 4] {
        let (x, y) = (u64::from(x) * u64::from(self.w) / u64::from(w), u64::from(y) * u64::from(self.h) / u64::from(h));
        let i = ((y * u64::from(self.w) + x) * 4) as usize;
        self.px.get(i..i + 4).map_or([0; 4], |p| [p[0], p[1], p[2], p[3]])
    }

    /// With sides of 64, 128 ... 1024, which a texture with smaller copies needs.
    fn fitted(self, max: u32) -> Picture {
        let side = |n: u32| n.next_power_of_two().clamp(8, max);
        let (w, h) = (side(self.w), side(self.h));
        if (w, h) == (self.w, self.h) {
            return self;
        }
        let px = png_paint::resized(&self.px, self.w, self.h, w, h);
        Picture { px, w, h }
    }
}

fn each(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Picture {
    Picture { px: (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y)).collect(), w, h }
}

/// Linear light as a picture stores it.
fn shown(v: f64) -> f64 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A GLB's material as the pictures of the game's hero shader: colour, normal, and two packed
/// masks (detail, warp, metal, glow; shine, rim, tint by colour, tightness of the shine).
fn pictures(glb: &Glb, m: &Json, max: u32) -> Result<[Picture; 4], String> {
    let pbr = &m["pbrMetallicRoughness"];
    let nums = |v: &Json, or: &[f64]| -> Vec<f64> {
        v.as_array()
            .map(|a| a.iter().filter_map(Json::as_f64).collect::<Vec<_>>())
            .filter(|a| a.len() == or.len())
            .unwrap_or_else(|| or.to_vec())
    };
    let tint = nums(&pbr["baseColorFactor"], &[1.0; 4]);
    let glow = nums(&m["emissiveFactor"], &[0.0; 3]);
    let strength = m["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"].as_f64().unwrap_or(1.0);
    let (metal, rough) =
        (pbr["metallicFactor"].as_f64().unwrap_or(1.0), pbr["roughnessFactor"].as_f64().unwrap_or(1.0));
    let fit = |p: Option<Picture>| p.map(|p| p.fitted(max));
    let colour = fit(glb.picture(&pbr["baseColorTexture"])?);
    let light = fit(glb.picture(&m["emissiveTexture"])?);
    let surface = fit(glb.picture(&pbr["metallicRoughnessTexture"])?);
    let normal = fit(glb.picture(&m["normalTexture"])?);

    let size = |a: &[&Option<Picture>]| a.iter().filter_map(|p| p.as_ref()).map(|p| (p.w, p.h)).max().unwrap_or((8, 8));
    let lit = |x: u32, y: u32, w: u32, h: u32| -> [f64; 3] {
        let p = light.as_ref().map_or([255; 4], |p| p.over(x, y, w, h));
        std::array::from_fn(|k| (f64::from(p[k]) / 255.0 * shown((glow[k] * strength).min(1.0))).min(1.0))
    };
    let has_glow = glow.iter().any(|g| *g > 0.0);
    let (w, h) = size(&[&colour, if has_glow { &light } else { &None }]);
    let cut = m["alphaMode"].as_str().unwrap_or("OPAQUE") != "OPAQUE";
    let c = each(w, h, |x, y| {
        let p = colour.as_ref().map_or([255; 4], |p| p.over(x, y, w, h));
        let l = if has_glow { lit(x, y, w, h) } else { [0.0; 3] };
        // what glows is drawn in the colour it glows with
        let own: [f64; 3] = std::array::from_fn(|k| f64::from(p[k]) / 255.0 * shown(tint[k]));
        let strong = l.iter().copied().fold(0.0, f64::max);
        let mix = |k: usize| ((own[k] * (1.0 - strong) + l[k].max(own[k] * strong)) * 255.0).round() as u8;
        [mix(0), mix(1), mix(2), if cut { (f64::from(p[3]) * tint[3]).round() as u8 } else { 255 }]
    });
    let (w, h) = size(&[&surface, if has_glow { &light } else { &None }]);
    let of = |x: u32, y: u32| {
        let p = surface.as_ref().map_or([255; 4], |p| p.over(x, y, w, h));
        (f64::from(p[2]) / 255.0 * metal, 1.0 - f64::from(p[1]) / 255.0 * rough)
    };
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let one = each(w, h, |x, y| {
        let l = if has_glow { lit(x, y, w, h).into_iter().fold(0.0, f64::max) } else { 0.0 };
        [0, 0, byte(of(x, y).0 * 0.8), byte(l)]
    });
    let two = each(w, h, |x, y| {
        let (m, s) = of(x, y);
        [byte(s * s * (0.35 + 0.65 * m)), byte(0.15 + 0.25 * s), byte(0.3 + 0.7 * m), byte(s * s)]
    });
    let n = match normal {
        // the game counts the picture's green downwards, a GLB upwards
        Some(p) => each(p.w, p.h, |x, y| {
            let c = p.over(x, y, p.w, p.h);
            [c[0], 255 - c[1], c[2], 255]
        }),
        None => Picture::plain([128, 128, 255, 255]),
    };
    Ok([c, n, one, two])
}

type Files = Vec<(String, Vec<u8>)>;

/// The material's file and its pictures, under `folder`.
fn material(game: &Game, glb: &Glb, m: &Json, folder: &str, name: &str, max: u32) -> Result<(String, Files), String> {
    let base = game.read(BASE).ok_or_else(|| format!("no {BASE} in the game"))?;
    let kv = mm_core::ntro::read_data(&base)?;
    let held: HashMap<String, String> = kv
        .root
        .get("m_textureParams")
        .into_iter()
        .flat_map(Node::items)
        .filter_map(|i| {
            Some((
                i.get("m_name")?.as_str()?.to_string(),
                i.get("m_pValue").or_else(|| i.get("m_value"))?.as_str()?.to_lowercase(),
            ))
        })
        .collect();
    let (mut files, mut swap) = (Files::new(), HashMap::new());
    let made = pictures(glb, m, max)?;
    for ((slot, tail), p) in
        [("g_tColor", "color"), ("g_tNormal", "normal"), ("g_tMasks1", "masks1"), ("g_tMasks2", "masks2")]
            .into_iter()
            .zip(made)
    {
        let path = format!("{folder}/{name}_{tail}.vtex");
        let png = png_paint::encode_rgba(&p.px, p.w, p.h)?;
        let see_through = p.px.as_chunks::<4>().0.iter().any(|c| c[3] != 255);
        let o = Options { format: if see_through { Format::Dxt5 } else { Format::Dxt1 }, mips: true, no_lod: false };
        let source = format!("{folder}/{name}_{tail}.png");
        let (w, h) = (p.w as usize, p.h as usize);
        let made = match tail {
            "normal" => compile_normal(&source, "dota_addons/modkit", &png, &p.px, w, h, true)?,
            _ => compile_rgba(&source, "dota_addons/modkit", &png, &p.px, w, h, &o)?,
        };
        files.push((format!("{path}_c"), made));
        swap.insert(held.get(slot).cloned().ok_or_else(|| format!("{BASE} has no {slot}"))?, path);
    }
    if let Some(cube) = held.get("g_tCubeMap").filter(|_| game.has(&format!("{MIRROR}_c"))) {
        swap.insert(cube.clone(), MIRROR.to_string());
    }
    let sets = [
        ("g_flSpecularExponent", vec![60.0]),
        ("g_flSpecularScale", vec![4.0]),
        ("g_flRimLightScale", vec![1.0]),
        ("g_flCubeMapScalar", vec![1.0]),
        ("g_vSpecularColor", vec![1.0, 1.0, 1.0]),
        ("g_vRimLightColor", vec![1.0, 1.0, 1.0]),
    ];
    let base = with_params(&base, &sets.map(|(n, v)| (n.to_string(), v)))?;
    let path = format!("{folder}/{name}.vmat");
    files.push((format!("{path}_c"), repointed(&base, &|n| swap.get(&n.to_lowercase()).cloned())?.0));
    Ok((path, files))
}

// ---- the model ----

pub(crate) fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(crate) fn put(root: &mut Node, key: &str, n: Node) {
    if let Value::Object(m) = &mut root.value {
        m.insert(key.into(), n);
    }
}

fn add(root: &mut Node, key: &str, list: Vec<Node>) {
    match root.get_mut(key).map(|n| &mut n.value) {
        Some(Value::Array { items, element, .. }) => {
            items.extend(list);
            *element = None;
        }
        _ => put(root, key, array(list)),
    }
}

pub(crate) fn array(items: Vec<Node>) -> Node {
    let mut n = kv3_text::parse("{ a = [] }")
        .ok()
        .and_then(|n| n.get("a").cloned())
        .unwrap_or_else(|| Node::new(Value::Blob(0)));
    if let Value::Array { items: held, .. } = &mut n.value {
        *held = items;
    }
    n
}

fn whole(kv: &Block, n: &Node, keys: [&str; 2]) -> Option<i64> {
    keys.iter().find_map(|k| n.get(k)).and_then(|n| kv.number_of(n)).map(|v| v as i64)
}

/// A bone the made mesh may hang on: its name, its parent's, and where it stands.
pub struct Stand {
    name: String,
    parent: Option<String>,
    world: M,
}

fn stands(model: &[u8]) -> Vec<Stand> {
    let all = bind_bones(model);
    let names: Vec<String> = all.iter().map(|b| b.bone.name.clone()).collect();
    all.iter()
        .map(|b| Stand {
            name: b.bone.name.clone(),
            parent: b.bone.parent.and_then(|p| names.get(p).cloned()),
            world: placed(b.turn.map(f64::from), b.place.map(f64::from)),
        })
        .collect()
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub(crate) fn nums(v: &[f64]) -> Node {
    array(v.iter().map(|x| kv3_text::double(f64::from(*x as f32))).collect())
}

fn halves(v: f64) -> [u8; 2] {
    half(v as f32).to_le_bytes()
}

/// A number in 16 bits, rounded to the nearest.
pub fn half(v: f32) -> u16 {
    let sign = if v.is_sign_negative() { 0x8000 } else { 0 };
    let a = v.abs();
    if a.is_nan() || a >= 65520.0 {
        return sign | 0x7bff;
    }
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round() as u16;
    }
    let bits = a.to_bits() + 0x1000;
    sign | ((bits >> 13) - (112 << 10)) as u16
}

/// How the vertices lie in the made buffer: name, DXGI format, offset, the shader's name.
const FIELDS: [(&str, u32, u32, &str); 5] = [
    ("POSITION", 6, 0, "PosXyz"),
    ("TEXCOORD", 34, 12, "LowPrecisionUv"),
    ("NORMAL", 42, 16, "OptionallyCompressedTangentFram"),
    ("BLENDINDICES", 30, 20, "BlendIndices"),
    ("BLENDWEIGHT", 28, 24, "BlendWeight"),
];
const STRIDE: usize = 28;

fn buffer_text(block: usize, count: usize, size: usize, usage: u32, fields: &str) -> String {
    format!(
        "{{ m_nBlockIndex = {block} m_nElementCount = {count} m_nElementSizeInBytes = {size} m_bMeshoptCompressed = true \
         m_bMeshoptIndexSequence = false m_nMeshoptMeshletEncodeVersion = -1 m_bCompressedZSTD = false m_bCompressedZ3 = false \
         m_bCreateBufferSRV = false m_bCreateBufferUAV = false m_bCreateRawBuffer = false m_bCreatePooledBuffer = false \
         m_nBufferUsage = {usage} m_inputLayoutFields = [ {fields} ] }}"
    )
}

/// A place effects are put at, on a bone that stands so in the bind pose; `stand` is where it is then.
pub(crate) fn put_point(mesh: &mut Node, name: &str, bone: &str, world: &M, stand: &M) -> Result<(), String> {
    let local = undo(world).map(|b| mul(&b, stand)).ok_or("a bone of the slot has no size")?;
    let none = "[0.0, 0.0, 0.0]";
    let point = kv3_text::parse(&format!(
        "{{ a = {{ key = \"{name}\" value = {{ m_name = \"{name}\" m_influenceNames = [ \"{}\", \"\", \"\" ] \
         m_vInfluenceRotations = [ {:?}, [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0] ] m_vInfluenceOffsets = [ {:?}, {none}, {none} ] \
         m_influenceWeights = [1.0, 0.0, 0.0] m_bInfluenceRootTransform = [false, false, false] m_nInfluences = 1 m_bIgnoreRotation = false }} }} }}",
        bone,
        turn_of(&local),
        [local[3], local[7], local[11]]
    ))?;
    let point = point.get("a").cloned().ok_or("nothing parsed")?;
    let held = mesh.get("m_attachments").map(|n| n.items().to_vec()).unwrap_or_default();
    let other = |n: &Node| !n.get("key").and_then(Node::as_str).is_some_and(|k| same(k, name));
    let mut list: Vec<Node> = held.into_iter().filter(other).collect();
    list.push(point);
    put(mesh, "m_attachments", array(list));
    Ok(())
}

/// The slot's model with these parts in it; `keep` leaves its own meshes beside them. Each part's
/// material is a path; `extra` are the models a bone the slot lacks is looked for in, and a bone of
/// none of them is one of `new`: nothing moves it, so what hangs on it stands still under the hero.
pub fn with_parts(
    slot: &[u8],
    parts: &[(Part, String)],
    bone: Option<&str>,
    extra: &[Vec<u8>],
    new: &[Stand],
    points: &[(String, String, M)],
    keep: bool,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut notes = Vec::new();
    let blocks = resource::blocks(slot).map_err(err)?;
    let bytes =
        |i: usize| blocks.get(i).and_then(|b| slot.get(b.at..b.at + b.size)).ok_or("the slot's model is cut short");
    let mut ctrl =
        kv3::read(resource::data(slot, "CTRL", 0).map_err(|_| "the slot's model keeps its meshes in other files")?)
            .map_err(err)?;
    let mut data = kv3::read(resource::data(slot, "DATA", 0).map_err(err)?).map_err(err)?;
    let model = Model::read(slot)?;
    let meshes = ctrl.root.get("embedded_meshes").map(|n| n.items().to_vec()).unwrap_or_default();
    let near = meshes
        .iter()
        .find(|m| {
            whole(&ctrl, m, ["m_nMeshIndex", "mesh_index"])
                .and_then(|i| model.meshes.get(i as usize))
                .is_some_and(|m| m.near())
        })
        .or(meshes.first())
        .ok_or("the slot's model has no mesh to take the place of")?
        .clone();
    let sheet = whole(&ctrl, &near, ["m_nDataBlock", "data_block"]).ok_or("the slot's mesh has no data")? as usize;
    let mut mesh = kv3::read(bytes(sheet)?).map_err(err)?;

    // the bones: the slot's own, then the ones only the made mesh uses, from the hero's body
    let mut bones = stands(slot);
    let own = bones.len();
    let more: Vec<Vec<Stand>> = extra.iter().map(|m| stands(m)).collect();
    let most = match bone {
        Some(b) => b.to_string(),
        None => main_bone(&model)
            .or_else(|| bones.first().map(|b| b.name.clone()))
            .ok_or("the slot has no bones: give --bone and --skeleton")?,
    };
    let mut place_of = |name: &str| -> Result<usize, String> {
        if let Some(i) = bones.iter().position(|b| same(&b.name, name)) {
            return Ok(i);
        }
        let found = more.iter().any(|m| m.iter().any(|b| same(&b.name, name)));
        if let Some(b) = new.iter().find(|b| !found && same(&b.name, name)) {
            let up = b.parent.as_ref().filter(|p| bones.iter().any(|b| same(&b.name, p))).cloned();
            notes.push(match &up {
                Some(p) => format!("{name} is a bone of your own on {p}: modkit animate moves it"),
                None => format!(
                    "{name} is a bone of your own: it stands still under the hero until modkit animate moves it"
                ),
            });
            bones.push(Stand { name: b.name.clone(), parent: up, world: b.world });
            return Ok(bones.len() - 1);
        }
        let Some((from, b)) = more.iter().find_map(|m| Some((m, m.iter().find(|b| same(&b.name, name))?))) else {
            let all: Vec<&str> = bones.iter().chain(more.iter().flatten()).map(|b| b.name.as_str()).collect();
            return Err(format!("no bone {name} in the slot or the hero; they have: {}", all.join(", ")));
        };
        let mut up = b.parent.clone();
        while let Some(p) = &up {
            if bones.iter().any(|b| same(&b.name, p)) {
                break;
            }
            up = from.iter().find(|b| same(&b.name, p)).and_then(|b| b.parent.clone());
        }
        bones.push(Stand { name: b.name.clone(), parent: up, world: b.world });
        Ok(bones.len() - 1)
    };
    let main = place_of(&most)?;
    let mut known: HashMap<&str, usize> = HashMap::new();
    for name in parts.iter().flat_map(|(p, _)| &p.pulls).flatten().map(|(n, _)| n.as_str()) {
        if !known.contains_key(name) {
            let up = new.iter().find(|b| same(&b.name, name)).and_then(|b| b.parent.as_deref());
            if let Some(up) = up.filter(|u| most != *u) {
                let _ = place_of(up);
            }
            known.insert(name, place_of(name)?);
        }
    }
    let (mut vertices, mut indices, mut draws) = (Vec::new(), Vec::<u32>::new(), Vec::new());
    let mut used: Vec<usize> = Vec::new();
    let mut reach: Vec<(V3, V3, f64)> = Vec::new();
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    let (mut count, mut loose) = (0usize, 0usize);
    for (p, stuff) in parts {
        let frames = tangents(p);
        let (first, start) = (count as u32, indices.len());
        let (mut area, mut flat) = (0.0, 0.0);
        for f in &p.faces {
            let [a, b, c] = f.map(|i| i as usize);
            let n = cross(less(p.place[b], p.place[a]), less(p.place[c], p.place[a]));
            area += dot(n, n).sqrt();
            let (u, v) = (p.uv[a], [p.uv[b], p.uv[c]]);
            flat += ((v[0][0] - u[0]) * (v[1][1] - u[1]) - (v[1][0] - u[0]) * (v[0][1] - u[1])).abs();
            indices.extend(f.map(|i| i + first));
        }
        for i in 0..p.place.len() {
            let mut pulls: Vec<(usize, f64)> = p.pulls[i].iter().map(|(name, w)| (known[name.as_str()], *w)).collect();
            if pulls.is_empty() {
                loose += usize::from(p.pulls.iter().any(|p| !p.is_empty()));
                pulls.push((main, 1.0));
            }
            let (mut ids, mut weights, mut left) = ([0u8; 4], [0u8; 4], 255i32);
            for (k, (b, w)) in pulls.iter().enumerate() {
                let slot = used.iter().position(|u| u == b).unwrap_or_else(|| {
                    used.push(*b);
                    reach.push(([f64::MAX; 3], [f64::MIN; 3], 0.0));
                    used.len() - 1
                });
                ids[k] = u8::try_from(slot).map_err(|_| "the mesh hangs on more than 256 bones")?;
                let w = (w * 255.0).round() as i32;
                weights[k] = w.min(left) as u8;
                left -= i32::from(weights[k]);
                if let Some(back) = undo(&bones[*b].world) {
                    let v = at(&back, p.place[i]);
                    let r = &mut reach[slot];
                    for k in 0..3 {
                        r.0[k] = r.0[k].min(v[k]);
                        r.1[k] = r.1[k].max(v[k]);
                    }
                    r.2 = r.2.max(dot(v, v).sqrt());
                }
            }
            weights[0] += left.max(0) as u8;
            for k in 0..3 {
                low[k] = low[k].min(p.place[i][k]);
                high[k] = high[k].max(p.place[i][k]);
                vertices.extend((p.place[i][k] as f32).to_le_bytes());
            }
            vertices.extend(halves(p.uv[i][0]));
            vertices.extend(halves(p.uv[i][1]));
            let (t, along) = frames[i];
            vertices.extend(pack_normal(p.normal[i].map(|v| v as f32), t.map(|v| v as f32), along).to_le_bytes());
            vertices.extend(ids);
            vertices.extend(weights);
            count += 1;
        }
        let dense = if flat > 1e-9 { (area / flat).sqrt() } else { 64.0 };
        draws.push(format!(
            "{{ m_flUvDensity = {dense:?} m_vTintColor = [1.0, 1.0, 1.0] m_flAlpha = 1.0 m_nNumMeshlets = 0 m_nFirstMeshlet = 0 \
             m_nAppliedIndexOffset = 0 m_nEmissivePrimitiveCount = -1 m_nDepthVertexBufferIndex = 255 m_nMeshletPackedIVBIndex = 255 \
             m_rigidMeshParts = [] m_rootBvhNodes = [] m_nPrimitiveType = \"RENDER_PRIM_TRIANGLES\" m_nBaseVertex = 0 \
             m_nVertexCount = {count} m_nStartIndex = {start} m_nIndexCount = {} m_indexBuffer = {{ m_hBuffer = 0 m_nBindOffsetBytes = 0 }} \
             m_meshletPackedIVB = {{ m_hBuffer = 0 m_nBindOffsetBytes = 0 }} m_material = resource:\"{stuff}\" \
             m_vertexBuffers = [ {{ m_hBuffer = 0 m_nBindOffsetBytes = 0 }} ] m_bUseCompressedNormalTangent = true }}",
            indices.len() - start
        ));
    }
    if indices.is_empty() {
        return Err("the .glb has no faces".into());
    }
    if loose > 0 {
        notes.push(format!("{loose} vertices have no weight and hang on {most}"));
    }
    if indices.len() / 3 > MANY {
        notes.push(format!(
            "{} triangles: a whole hero of the game has 5 to 15 thousand; thin it out (Decimate)",
            indices.len() / 3
        ));
    }

    // the mesh's sheet
    let three = |v: V3| format!("[{:?}, {:?}, {:?}]", v[0], v[1], v[2]);
    let scene = format!(
        "{{ a = [ {{ m_vMinBounds = {} m_vMaxBounds = {} m_drawCalls = [ {} ] m_drawBounds = [] m_meshlets = [] m_rtProxyDrawCalls = [] \
         m_vTintColor = [0.0, 0.0, 0.0, 0.0] }} ] }}",
        three(low),
        three(high),
        draws.join(", ")
    );
    let mut listed = Vec::new();
    for (k, b) in used.iter().enumerate() {
        let (stand, r) = (&bones[*b], &reach[k]);
        let back = undo(&stand.world).ok_or("a bone of the slot has no size")?;
        let middle: V3 = std::array::from_fn(|i| (r.0[i] + r.1[i]) / 2.0);
        let size: V3 = std::array::from_fn(|i| (r.1[i] - r.0[i]) / 2.0);
        let parent = stand.parent.as_ref().filter(|p| used.iter().any(|u| same(&bones[*u].name, p)));
        listed.push(format!(
            "{{ m_boneName = \"{}\" m_parentName = \"{}\" m_invBindPose = [{}] m_bbox = {{ m_vecCenter = {} m_vecSize = {} }} m_flSphereRadius = {:?} }}",
            stand.name,
            parent.map_or("", String::as_str),
            back.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(", "),
            three(middle),
            three(size),
            r.2
        ));
    }
    let skeleton =
        format!("{{ a = {{ m_bones = [ {} ] m_boneParents = [] m_nBoneWeightCount = 4 }} }}", listed.join(", "));
    let parsed = |t: &str| kv3_text::parse(t)?.get("a").cloned().ok_or_else(|| "nothing parsed".to_string());
    put(&mut mesh.root, "m_sceneObjects", parsed(&scene)?);
    put(&mut mesh.root, "m_skeleton", parsed(&skeleton)?);
    if mesh.root.get("m_morphSet").is_some() {
        put(&mut mesh.root, "m_morphSet", parsed("{ a = resource:\"\" }")?);
    }
    // the places effects are put at
    for (name, on, stand) in points {
        let on = if on.is_empty() { &most } else { on };
        let bone = bones
            .iter()
            .find(|b| same(&b.name, on))
            .ok_or_else(|| format!("{name} hangs on {on}, which nothing of the mesh does"))?;
        put_point(&mut mesh.root, name, &bone.name, &bone.world, stand)?;
    }
    let boxes: Vec<String> = mesh
        .root
        .get("m_hitboxsets")
        .into_iter()
        .flat_map(Node::items)
        .filter_map(|s| s.get("value")?.get("m_HitBoxes"))
        .flat_map(Node::items)
        .map(|b| b.get("m_sBoneName").and_then(Node::as_str).unwrap_or("").to_string())
        .collect();

    // the model's bones
    let skeleton = data.root.get_mut("m_modelSkeleton").ok_or("the slot's model has no skeleton")?;
    let long = |k: &str| skeleton.get(k).map_or(0, |n| n.items().len());
    let (sphere, scale) = (long("m_boneSphere") > 0 || own == 0, long("m_boneScaleParent") > 0);
    for b in &bones[own..] {
        let up = b.parent.as_ref().and_then(|p| bones.iter().position(|b| same(&b.name, p)));
        let local = match up.and_then(|u| undo(&bones[u].world)) {
            Some(back) => mul(&back, &b.world),
            None => b.world,
        };
        add(skeleton, "m_boneName", vec![Node::new(Value::Str(b.name.clone()))]);
        add(skeleton, "m_nParent", vec![kv3_text::int(up.map_or(-1, |u| u as i64))]);
        add(skeleton, "m_nFlag", vec![kv3_text::int(0)]);
        add(skeleton, "m_bonePosParent", vec![nums(&[local[3], local[7], local[11]])]);
        add(skeleton, "m_boneRotParent", vec![nums(&turn_of(&local))]);
        if sphere {
            add(skeleton, "m_boneSphere", vec![kv3_text::double(0.0)]);
        }
        if scale {
            add(skeleton, "m_boneScaleParent", vec![kv3_text::double(1.0)]);
        }
    }
    // in a mesh, and moving a vertex of every level of detail
    const FLAGS: i64 = 0x80 | 0x400 | 0x800;
    for (k, b) in used.iter().enumerate() {
        for (key, old) in [("m_nFlag", true), ("m_boneSphere", false)] {
            let held = data
                .root
                .get("m_modelSkeleton")
                .and_then(|s| s.get(key))
                .and_then(|l| l.items().get(*b))
                .and_then(|n| data.number_of(n));
            let Some(held) = held else { continue };
            let next = if old { kv3_text::int(held as i64 | FLAGS) } else { kv3_text::double(held.max(reach[k].2)) };
            if let Some(Value::Array { items, element, .. }) =
                data.root.get_mut("m_modelSkeleton").and_then(|s| s.get_mut(key)).map(|n| &mut n.value)
            {
                items[*b] = next;
                *element = None;
            }
        }
    }

    // the blocks: the slot's without its meshes (or with them), then the made ones
    let parts_of = |m: &Node| -> Vec<usize> {
        let mut all: Vec<usize> = [
            ["m_nDataBlock", "data_block"],
            ["m_nVBIBBlock", "vbib_block"],
            ["m_nMorphBlock", "morph_block"],
            ["m_nToolsVBBlock", "tools_vb_block"],
        ]
        .iter()
        .filter_map(|k| whole(&ctrl, m, *k))
        .chain(["m_vertexBuffers", "m_indexBuffers", "m_toolsBuffers"].iter().flat_map(|k| {
            m.get(k)
                .map(Node::items)
                .unwrap_or(&[])
                .iter()
                .filter_map(|b| whole(&ctrl, b, ["m_nBlockIndex", "m_nBlockIndex"]))
        }))
        .filter(|i| *i >= 0)
        .map(|i| i as usize)
        .collect();
        all.dedup();
        all
    };
    let gone: Vec<usize> = if keep { vec![] } else { meshes.iter().flat_map(parts_of).collect() };
    if !keep && blocks.iter().any(|b| b.name == "MRPH") {
        notes.push("the slot's face moved with the hero's speech; the made mesh has no such shapes".into());
    }
    let size = if count > 0xffff { 4 } else { 2 };
    let fields: Vec<String> = FIELDS
        .iter()
        .map(|(name, format, offset, shader)| {
            format!(
                "{{ m_pSemanticName = \"{name}\" m_nSemanticIndex = 0 m_Format = {format} m_nOffset = {offset} m_nSlot = 0 \
                 m_nSlotType = \"RENDER_SLOT_PER_VERTEX\" m_szShaderSemantic = \"{shader}\" }}"
            )
        })
        .collect();
    let kept = if keep { data.root.get("m_refMeshes").map_or(meshes.len(), |n| n.items().len()) } else { 0 };
    // the made blocks go first, where the newest models have theirs
    let entry = format!(
        "{{ a = {{ m_Name = \"modkit_model\" m_nMeshIndex = {kept} m_nDataBlock = 2 m_nMorphBlock = -1 m_vertexBuffers = [ {} ] \
         m_indexBuffers = [ {} ] m_toolsBuffers = [] m_dnaRigs = [] m_nVBIBBlock = -1 m_nToolsVBBlock = -1 }} }}",
        buffer_text(0, count, STRIDE, 1, &fields.join(", ")),
        buffer_text(1, indices.len(), size, 2, "")
    );
    let mut order: Vec<Option<usize>> = vec![None; 3];
    order.extend((0..blocks.len()).filter(|i| !gone.contains(i)).map(Some));
    let moved = |old: i64| {
        order.iter().position(|o| *o == usize::try_from(old).ok()).filter(|_| old >= 0).map_or(-1, |n| n as i64)
    };
    // the animations and the physics are named by their blocks' numbers too
    if !keep {
        put(&mut ctrl.root, "embedded_meshes", array(vec![]));
    }
    let mut root = ctrl.root.clone();
    renumber(&ctrl, &mut root, &moved);
    ctrl.root = root;
    let mut left = ctrl.root.get("embedded_meshes").map(|n| n.items().to_vec()).unwrap_or_default();
    left.push(parsed(&entry)?);
    put(&mut ctrl.root, "embedded_meshes", array(left));

    let all_lods = {
        let n = data.root.get("m_lodGroupSwitchDistances").map_or(1, |n| n.items().len()).clamp(1, 32);
        (1i64 << n) - 1
    };
    let mut table: Vec<Node> = used.iter().map(|b| kv3_text::int(*b as i64)).collect();
    table.extend(
        boxes.iter().map(|n| kv3_text::int(bones.iter().position(|b| same(&b.name, n)).map_or(-1, |i| i as i64))),
    );
    if !keep {
        for key in
            ["m_refMeshes", "m_refMeshGroupMasks", "m_refLODGroupMasks", "m_remappingTable", "m_remappingTableStarts"]
        {
            put(&mut data.root, key, array(vec![]));
        }
    }
    let start = data.root.get("m_remappingTable").map_or(0, |n| n.items().len());
    add(&mut data.root, "m_refMeshes", vec![parsed("{ a = \"\" }")?]);
    add(&mut data.root, "m_refMeshGroupMasks", vec![kv3_text::int(i64::MAX)]);
    add(&mut data.root, "m_refLODGroupMasks", vec![kv3_text::int(all_lods)]);
    add(&mut data.root, "m_remappingTable", table);
    add(&mut data.root, "m_remappingTableStarts", vec![kv3_text::int(start as i64)]);

    let packed: Vec<u8> = meshopt::encode_index_buffer(&indices)?;
    let made = [
        ("MVTX", meshopt::encode_vertex_buffer_v0(&vertices, count, STRIDE)?),
        ("MIDX", packed),
        ("MDAT", kv3::write(&mesh).map_err(err)?),
    ];
    let mut out: Vec<(String, Vec<u8>)> = made.into_iter().map(|(n, b)| (n.to_string(), b)).collect();
    for i in order.into_iter().flatten() {
        let b = &blocks[i];
        out.push((
            b.name.clone(),
            match b.name.as_str() {
                "CTRL" => kv3::write(&ctrl).map_err(err)?,
                "DATA" => kv3::write(&data).map_err(err)?,
                _ => bytes(i)?.to_vec(),
            },
        ));
    }
    let list: Vec<(&str, Vec<u8>)> = out.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let mut file = resource::made(&list);
    file[4..8].copy_from_slice(&slot[4..8]);
    let names: Vec<&str> = parts.iter().map(|(_, m)| m.as_str()).collect();
    Ok((resource::with_references(&file, &names).map_err(err)?, notes))
}

/// Every number of a block under `n` after other blocks were put before them.
pub(crate) fn renumber(kv: &Block, n: &mut Node, moved: &dyn Fn(i64) -> i64) {
    let names_block = |k: &str| k.ends_with("_block") || k.ends_with("Block") || k == "m_nBlockIndex";
    match &mut n.value {
        Value::Object(m) => {
            for (k, v) in m.iter_mut() {
                match kv.number_of(v).filter(|_| names_block(k)) {
                    Some(old) => *v = kv3_text::int(moved(old as i64)),
                    None => renumber(kv, v, moved),
                }
            }
        }
        Value::Array { items, .. } => items.iter_mut().for_each(|v| renumber(kv, v, moved)),
        _ => {}
    }
}

/// The bone most of the slot's own mesh hangs on.
fn main_bone(model: &Model) -> Option<String> {
    let mut sums: HashMap<usize, f64> = HashMap::new();
    for m in model.meshes.iter().filter(|m| m.near()) {
        for b in &m.vertex_buffers {
            let field =
                |n: &str| b.fields.iter().find(|f| f.semantic.to_uppercase().starts_with(n)).map(|f| f.offset as usize);
            let Some(ids) = field("BLENDINDICES") else { continue };
            let weights = field("BLENDWEIGHT");
            for v in b.data.chunks(b.stride as usize) {
                for k in 0..4 {
                    let w =
                        weights.map_or(f64::from(u8::from(k == 0)), |w| f64::from(v.get(w + k).copied().unwrap_or(0)));
                    if let Some(Some(bone)) = v.get(ids + k).and_then(|i| m.bones.get(usize::from(*i))) {
                        *sums.entry(*bone).or_default() += w;
                    }
                }
            }
        }
    }
    let (best, _) = sums.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
    model.bones.get(best).map(|b: &Bone| b.name.clone())
}

/// A name a file can have.
fn plain(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    s.trim_matches('_').to_string()
}

/// Blender's `name.001` is its second copy of `name`.
fn uncopied(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((n, d)) if d.len() == 3 && d.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => name,
    }
}

/// modkit mesh <slot model> <my.glb> --out <mod folder> [--bone <bone>] [--skeleton <model>]
/// [--material <name>=<vmat>]... [--keep] [--size 1024] [--as <path>]
pub fn mesh(opts: &Opts, out: Out) -> Result<u8, String> {
    let need = |v: Option<&str>, what: &str| v.map(String::from).ok_or_else(|| format!("missing {what}"));
    let slot = need(opts.word(0), "the model of the game to take the place of (models/heroes/.../weapon.vmdl)")?;
    let file = PathBuf::from(need(opts.word(1), "your model, a .glb")?);
    let dir = PathBuf::from(need(opts.text("out"), "--out <mod folder>")?);
    let max = opts
        .text("size")
        .map_or(Ok(1024), str::parse::<u32>)
        .ok()
        .filter(|n| n.is_power_of_two() && (64..=4096).contains(n));
    let max = max.ok_or("--size is 512, 1024 or 2048")?;
    let game = Game::open(opts.text("game"))?;
    let path = game_path(&slot);
    let path = if path.ends_with("_c") { path } else { path + "_c" };
    // the mod's own file of that path, where an earlier step put one
    let held = if opts.has("keep") { std::fs::read(dir.join(&path)).ok() } else { None };
    let stock = held
        .or_else(|| game.read(&path))
        .ok_or_else(|| format!("no {path} in the game: modkit find the slot's model"))?;
    let mut extra = Vec::new();
    let body = path.rsplit_once('/').map(|(f, _)| format!("{f}/{}.vmdl_c", f.rsplit('/').next().unwrap_or("")));
    for p in opts.list("skeleton").iter().map(|p| format!("{}_c", game_path(p).trim_end_matches("_c"))).chain(body) {
        match game.read(&p) {
            Some(m) => extra.push(m),
            None if !opts.list("skeleton").is_empty() => return Err(format!("no {p} in the game")),
            None => {}
        }
    }
    let glb = Glb::read(&read_file(&file)?, file.parent().unwrap_or(Path::new(".")))?;
    let stem = plain(&file.file_stem().unwrap_or_default().to_string_lossy());
    let folder = format!("materials/modkit/{stem}");
    let mut given = HashMap::new();
    for m in opts.list("material") {
        let (n, p) = m.split_once('=').ok_or_else(|| format!("not name=materials/....vmat: {m}"))?;
        given.insert(n.to_lowercase(), game_path(p).trim_end_matches("_c").to_string());
    }
    let (mut files, mut named) = (Files::new(), HashMap::<Option<usize>, String>::new());
    let mut parts = Vec::new();
    for p in glb.parts()? {
        if !named.contains_key(&p.material) {
            let m = p.material.and_then(|m| glb.list("materials").get(m)).cloned().unwrap_or(Json::Null);
            let name = uncopied(m["name"].as_str().unwrap_or("plain")).to_string();
            // a material of the game's that `modkit open` wrote keeps its path in the GLB's extras
            let games = m["extras"]["vmat"]["Name"].as_str().map(String::from).filter(|p| game.has(&format!("{p}_c")));
            let to = match given.get(&name.to_lowercase()).cloned().or(games) {
                Some(p) => p,
                None => {
                    let mut file = plain(&name);
                    while named.values().any(|v| *v == format!("{folder}/{file}.vmat")) {
                        file.push('_');
                    }
                    let (to, made) = material(&game, &glb, &m, &folder, &file, max)?;
                    files.extend(made);
                    to
                }
            };
            tell!(out, "material {name}: {to}");
            named.insert(p.material, to);
        }
        let to = named[&p.material].clone();
        tell!(
            out,
            "{} ({}): {} triangles, {} vertices",
            p.object,
            to.rsplit('/').next().unwrap_or(&to),
            p.faces.len(),
            p.place.len()
        );
        parts.push((p, to));
    }
    let (made, notes) =
        with_parts(&stock, &parts, opts.text("bone"), &extra, &glb.stands(), &glb.points(), opts.has("keep"))?;
    for n in notes {
        tell!(out, "note: {n}");
    }
    let to = opts.text("as").map_or(path, |p| format!("{}_c", game_path(p).trim_end_matches("_c")));
    write_file(&dir.join(&to), &made)?;
    for (p, d) in &files {
        write_file(&dir.join(p), d)?;
    }
    let back = Model::read(&made)?;
    let bones: Vec<&str> = back
        .meshes
        .last()
        .map(|m| m.bones.iter().flatten().filter_map(|b| back.bones.get(*b)).map(|b| b.name.as_str()).collect())
        .unwrap_or_default();
    tell!(out, "{to}: on {}", bones.iter().take(12).copied().collect::<Vec<_>>().join(", "));
    Ok(0)
}
