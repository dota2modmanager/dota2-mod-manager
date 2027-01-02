//! `modkit animate <model> <moves.json> --out <mod folder>`: new motion, without Valve's compiler.
//!
//! A clip is bones over time, and the model holds it as numbers this writes itself. The moves come
//! as keys over a clip the model has (or over its bind pose), or from a GLB that `modkit open
//! --clips` wrote and Blender changed. Clips of a model that has some are changed in place: the
//! server names a motion by its number, so their list stays as it is. A model with none gets its own.
//!
//! In a match the game sews what a hero wears into his body, and a sewn piece has no motion but the
//! body's (a pet, a ward, a courier and an item the table keeps apart have their own). So a part that
//! moves by itself hangs on bones of the body nobody else needs, such as the legs of the mount it takes
//! the place of, and the body's clips move those: wheels that turn on the run, an engine that shakes.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use mm_core::kv3::{self, Block, Node, Value};
use mm_core::source2::animation::{Animations, Clip, Stand};
use mm_core::{kv3_text, resource};
use serde_json::Value as Json;

use crate::game::{read_file, write_file};
use crate::mesh::{
    array, at, err, in_game_turn, mul, nums, placed, put, put_point, rest, same, turn_of, undo, Glb, M, V3,
};
use crate::paks::Game;
use crate::parts::{game_path, Opts};
use crate::Out;

const FPS: f64 = 30.0;
/// The most bytes one segment's length can say.
const LONG: usize = 60_000;

const DECODERS: [(&str, u8); 10] = [
    ("CCompressedStaticFloat", 1),
    ("CCompressedFullFloat", 1),
    ("CCompressedStaticVector3", 3),
    ("CCompressedStaticFullVector3", 3),
    ("CCompressedAnimVector3", 3),
    ("CCompressedDeltaVector3", 3),
    ("CCompressedFullVector3", 3),
    ("CCompressedStaticQuaternion", 4),
    ("CCompressedAnimQuaternion", 4),
    ("CCompressedFullQuaternion", 4),
];

/// A unit turn in six bytes: the three smaller parts in 15 bits each, and which part was left out.
pub fn pack_turn(q: [f32; 4]) -> [u8; 6] {
    let most = (0..4).max_by(|a, b| q[*a].abs().total_cmp(&q[*b].abs())).unwrap_or(3);
    // the order the reader takes them in, by the two top bits
    let (order, top) = match most {
        0 => ([1, 2, 3], [false, true]),
        1 => ([2, 3, 0], [true, false]),
        2 => ([3, 0, 1], [true, true]),
        _ => ([0, 1, 2], [false, false]),
    };
    let bits = [top[0], top[1], q[most] < 0.0];
    let mut out = [0; 6];
    for (k, i) in order.into_iter().enumerate() {
        let v = (q[i] * std::f32::consts::SQRT_2 * 16383.0 + 16384.0).round().clamp(0.0, 32767.0) as u16;
        out[k * 2..k * 2 + 2].copy_from_slice(&(v | if bits[k] { 0x8000 } else { 0 }).to_le_bytes());
    }
    out
}

/// What is written of a model's moving things: a number of the game's for each bone.
struct Track<'a> {
    /// 0 places, 1 turns, 2 sizes: the channel's place in the group's list, its numbers and masks by bone.
    channel: usize,
    bones: Vec<(usize, u16, i64)>,
    value: &'a dyn Fn(&Stand) -> Vec<f32>,
    /// still and moving
    decoders: [usize; 2],
    kind: u16,
}

struct Segment {
    channel: usize,
    mask: i64,
    data: Vec<u8>,
}

/// Which track of the model's three it is, and its bones with their numbers and masks.
type ModelTrack = (usize, Vec<(usize, u16, i64)>);
/// The numbers of one track out of a bone's stand.
type Part<'a> = &'a dyn Fn(&Stand) -> Vec<f32>;

fn segments(track: &Track, frames: &[Vec<Stand>]) -> Vec<Segment> {
    let close = |a: &[f32], b: &[f32]| {
        let far = if track.kind == 4 && a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        a.iter().zip(b).all(|(a, b)| (a - b * far).abs() < 1e-5)
    };
    let (still, moving): (Vec<_>, Vec<_>) = track.bones.iter().partition(|(b, _, _)| {
        let first = (track.value)(&frames[0][*b]);
        frames.iter().all(|f| close(&first, &(track.value)(&f[*b])))
    });
    let mut out = Vec::new();
    for (list, decoder, count) in [(still, track.decoders[0], 1), (moving, track.decoders[1], frames.len())] {
        let wide = match track.kind {
            4 => 6,
            3 => 12,
            _ => 4,
        };
        let most = ((LONG - 8) / (2 + wide * count)).max(1);
        for part in list.chunks(most) {
            let mut data = Vec::new();
            for v in [decoder as u16, track.kind, part.len() as u16, 0] {
                data.extend(v.to_le_bytes());
            }
            part.iter().for_each(|(_, number, _)| data.extend(number.to_le_bytes()));
            for f in &frames[..count] {
                for (b, _, _) in part {
                    let v = (track.value)(&f[*b]);
                    match track.kind {
                        4 => data.extend(pack_turn([v[0], v[1], v[2], v[3]])),
                        _ => v.iter().for_each(|x| data.extend(x.to_le_bytes())),
                    }
                }
            }
            let long = data.len() as u16;
            data[6..8].copy_from_slice(&long.to_le_bytes());
            out.push(Segment { channel: track.channel, mask: part.iter().fold(0, |m, p| m | p.2), data });
        }
    }
    out
}

// ---- the moves ----

fn numbers(v: &Json) -> Vec<f64> {
    v.as_array().into_iter().flatten().filter_map(Json::as_f64).collect()
}

/// A value between its keys `[seconds, ...]`, eased in and out of each unless `even`.
fn between(keys: &[Vec<f64>], t: f64, even: bool) -> Option<Vec<f64>> {
    let first = keys.first()?;
    if t <= first[0] {
        return Some(first[1..].to_vec());
    }
    for w in keys.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if t <= b[0] {
            let p = (t - a[0]) / (b[0] - a[0]).max(1e-9);
            let p = if even { p } else { p * p * (3.0 - 2.0 * p) };
            return Some(a[1..].iter().zip(&b[1..]).map(|(a, b)| a + (b - a) * p).collect());
        }
    }
    keys.last().map(|k| k[1..].to_vec())
}

/// Degrees around x (rolls), y (nods) and z (looks about), one after another.
fn turned(d: &[f64]) -> M {
    let half = |i: usize| d.get(i).copied().unwrap_or(0.0) * PI / 360.0;
    let one = |i: usize| {
        let mut q = [0.0, 0.0, 0.0, half(i).cos()];
        q[i] = half(i).sin();
        placed(q, [0.0; 3])
    };
    mul(&one(2), &mul(&one(1), &one(0)))
}

/// What a recipe asks of one bone.
struct Ask {
    bone: usize,
    turn: Vec<Vec<f64>>,
    spin: Vec<f64>,
    moved: Vec<Vec<f64>>,
    size: Vec<Vec<f64>>,
    even: bool,
    /// by the bone's own axes, not the hero's
    own: bool,
    /// stands where the bind pose has it, whatever its parents do; or stays by a bone as if nailed to it
    hold: bool,
    by: Option<usize>,
    /// the point it turns about, where that is in the bind pose; its own place otherwise
    around: Option<V3>,
}

const WORDS: [&str; 8] = ["turn", "spin", "move", "size", "even", "own", "hold", "around"];

fn keys(v: &Json, wide: usize, what: &str) -> Result<Vec<Vec<f64>>, String> {
    let list: Vec<Vec<f64>> = v.as_array().into_iter().flatten().map(numbers).collect();
    match list.iter().all(|k| k.len() == wide + 1) && list.windows(2).all(|w| w[0][0] <= w[1][0]) {
        true => Ok(list),
        false => Err(format!("{what}: a list of keys in order, each [second{}]", ", number".repeat(wide))),
    }
}

fn asks(clip: &Json, names: &[String], what: &str) -> Result<Vec<Ask>, String> {
    let mut out = Vec::new();
    for (name, v) in clip["bones"].as_object().into_iter().flatten() {
        let bone = names
            .iter()
            .position(|n| same(n, name))
            .ok_or_else(|| format!("{what}: no bone {name}; the model's clips move {}", names.join(", ")))?;
        if let Some(k) = v.as_object().and_then(|o| o.keys().find(|k| !WORDS.contains(&k.as_str()))) {
            return Err(format!("{what}, {name}: no \"{k}\" here, only {}", WORDS.join(", ")));
        }
        let of = format!("{what}, {name}");
        out.push(Ask {
            bone,
            turn: keys(&v["turn"], 3, &format!("{of}, turn"))?,
            spin: numbers(&v["spin"]),
            moved: keys(&v["move"], 3, &format!("{of}, move"))?,
            size: keys(&v["size"], 1, &format!("{of}, size"))?,
            even: v["even"] == true,
            own: v["own"] == true,
            hold: v["hold"] == true || v["hold"].is_string(),
            by: match v["hold"].as_str() {
                Some(b) => Some(
                    names.iter().position(|n| same(n, b)).ok_or_else(|| format!("{of}: no bone {b} to hold it by"))?,
                ),
                None => None,
            },
            around: Some(numbers(&v["around"])).filter(|a| a.len() == 3).map(|a| [a[0], a[1], a[2]]),
        });
    }
    out.sort_by_key(|a| a.bone);
    Ok(out)
}

fn local(s: &Stand) -> M {
    placed(s.rotation.map(f64::from), s.position.map(f64::from))
}

fn stand(m: &M, scale: f32) -> Stand {
    Stand { position: [m[3], m[7], m[11]].map(|v| v as f32), rotation: turn_of(m).map(|v| v as f32), scale }
}

/// What each clip is asked: a name with `*` in it stands for every clip like it, and what is said of
/// one more exactly goes over that. The last of the three: asked through a `*` alone.
fn wanted(clips: &serde_json::Map<String, Json>, all: &[String]) -> Vec<(String, Json, bool)> {
    let like = |pattern: &str, name: &str| {
        let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
        let parts: Vec<&str> = pattern.split('*').collect();
        let mut at = 0;
        parts.iter().enumerate().all(|(i, p)| match name[at..].find(p) {
            Some(f) if i > 0 || f == 0 => {
                at += f + p.len();
                i + 1 < parts.len() || p.is_empty() || name.ends_with(p)
            }
            _ => false,
        })
    };
    let (many, one): (Vec<_>, Vec<_>) = clips.iter().partition(|(k, _)| k.contains('*'));
    let mut out: Vec<(String, Json, bool)> = Vec::new();
    for name in all {
        let mut asked = Json::Null;
        let own = one.iter().find(|(k, _)| same(k, name));
        for (_, v) in many.iter().filter(|(k, _)| like(k, name)).chain(own) {
            match asked.as_object_mut() {
                None => asked = (*v).clone(),
                Some(o) => {
                    for (k, v) in v.as_object().into_iter().flatten() {
                        match (k.as_str(), o.get_mut(k).and_then(Json::as_object_mut), v.as_object()) {
                            ("bones", Some(held), Some(more)) => held.extend(more.clone()),
                            _ => {
                                o.insert(k.clone(), v.clone());
                            }
                        }
                    }
                }
            }
        }
        if !asked.is_null() {
            out.push((name.clone(), asked, own.is_none()));
        }
    }
    out.extend(
        one.iter().filter(|(k, _)| !all.iter().any(|n| same(k, n))).map(|(k, v)| ((*k).clone(), (*v).clone(), false)),
    );
    out
}

/// The clips played on top of other motion: a clip can say so, and so can the sequence that plays it
/// (the turns of a running hero).
fn added(seq: &Block, clips: &[Clip]) -> Vec<String> {
    let none: Vec<Node> = vec![];
    let list = |n: Option<&Node>| n.map_or(&none[..], Node::items).to_vec();
    let names = list(seq.root.get("m_localSequenceNameArray"));
    let yes = |n: Option<&Node>| matches!(n.map(|n| &n.value), Some(Value::Other { ty, value }) if value.map_or(*ty == 13, |v| v != 0));
    let mut out: Vec<String> = clips.iter().filter(|c| c.delta).map(|c| c.name.clone()).collect();
    for s in list(seq.root.get("m_localS1SeqDescArray")) {
        if yes(s.get("m_flags").and_then(|f| f.get("m_bLegacyDelta"))) {
            for r in list(s.get("m_fetch").and_then(|f| f.get("m_localReferenceArray"))) {
                let at = seq.number_of(&r).map(|v| v as usize);
                out.extend(at.and_then(|i| names.get(i)).and_then(Node::as_str).map(String::from));
            }
        }
    }
    out
}

/// A segment without some of its bones, the rest byte for byte; None when nothing is left.
fn without(data: &[u8], gone: &dyn Fn(u16) -> bool, decoder: &str) -> Option<Vec<u8>> {
    let word = |i: usize| data.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let n = usize::from(word(4));
    let (once, each) = match decoder {
        "CCompressedStaticFloat" | "CCompressedFullFloat" => (0, 4),
        "CCompressedStaticVector3" | "CCompressedAnimVector3" => (0, 6),
        "CCompressedStaticFullVector3" | "CCompressedFullVector3" => (0, 12),
        "CCompressedDeltaVector3" => (12, 6),
        "CCompressedStaticQuaternion" | "CCompressedAnimQuaternion" => (0, 6),
        "CCompressedFullQuaternion" => (0, 16),
        _ => return Some(data.to_vec()),
    };
    let stay: Vec<usize> = (0..n).filter(|i| !gone(word(8 + i * 2))).collect();
    if stay.len() == n {
        return Some(data.to_vec());
    }
    if stay.is_empty() {
        return None;
    }
    let mut out = data[..8].to_vec();
    out[4..6].copy_from_slice(&(stay.len() as u16).to_le_bytes());
    stay.iter().for_each(|i| out.extend(&data[8 + i * 2..10 + i * 2]));
    let body = data.get(8 + n * 2..)?;
    stay.iter().for_each(|i| out.extend(body.get(i * once..(i + 1) * once).unwrap_or_default()));
    for row in body.get(n * once..)?.chunks_exact(n * each) {
        stay.iter().for_each(|i| out.extend(&row[i * each..(i + 1) * each]));
    }
    let long = out.len() as u16;
    out[6..8].copy_from_slice(&long.to_le_bytes());
    Some(out)
}

/// One frame with the asked moves over it. Parents come before their children in the game's lists.
fn moved(pose: &mut [Stand], parents: &[Option<usize>], bind: &[M], asks: &[Ask], t: f64, long: f64, delta: bool) {
    for a in asks {
        if delta {
            // added to another pose: nothing of it may reach a bone that is held
            if a.hold {
                pose[a.bone] = Stand { position: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: pose[a.bone].scale };
            }
            continue;
        }
        let world = |pose: &[Stand], bone: Option<usize>| {
            let (mut m, mut p, mut steps) = (mm_one(), bone, 0);
            while let Some(i) = p.filter(|_| steps < parents.len()) {
                (m, p, steps) = (mul(&local(&pose[i]), &m), parents[i], steps + 1);
            }
            m
        };
        let up = world(pose, parents[a.bone]);
        let mut m = match (a.hold, a.by.and_then(|b| Some((b, undo(&bind[b])?)))) {
            (true, Some((b, back))) => mul(&world(pose, Some(b)), &mul(&back, &bind[a.bone])),
            (true, None) => bind[a.bone],
            _ => mul(&up, &local(&pose[a.bone])),
        };
        let pivot = match (a.around, undo(&bind[a.bone])) {
            (Some(p), Some(back)) => at(&m, at(&back, p)),
            _ => [m[3], m[7], m[11]],
        };
        let mut turns = Vec::new();
        if a.spin.len() == 3 {
            turns.push(a.spin.iter().map(|v| v * 360.0 * t / long.max(1e-9)).collect::<Vec<_>>());
        }
        turns.extend(between(&a.turn, t, a.even));
        for d in turns {
            m = if a.own {
                mul(&m, &turned(&d))
            } else {
                for (k, p) in pivot.iter().enumerate() {
                    m[k * 4 + 3] -= p;
                }
                let mut m = mul(&turned(&d), &m);
                for (k, p) in pivot.iter().enumerate() {
                    m[k * 4 + 3] += p;
                }
                m
            };
        }
        if let Some(d) = between(&a.moved, t, a.even) {
            let d: V3 = if a.own { crate::mesh::along(&m, [d[0], d[1], d[2]]) } else { [d[0], d[1], d[2]] };
            (m[3], m[7], m[11]) = (m[3] + d[0], m[7] + d[1], m[11] + d[2]);
        }
        let held = if a.hold { 1.0 } else { pose[a.bone].scale };
        let scale = held * between(&a.size, t, a.even).map_or(1.0, |s| s[0] as f32);
        if let Some(back) = undo(&up) {
            pose[a.bone] = stand(&mul(&back, &m), scale);
        }
    }
}

fn mm_one() -> M {
    placed([0.0, 0.0, 0.0, 1.0], [0.0; 3])
}

/// The frames of an action of a GLB, for the bones it has; the others stand as `base` has them.
fn from_glb(
    glb: &Glb,
    action: Option<&str>,
    names: &[String],
    parents: &[Option<usize>],
    bind: &[M],
    base: &dyn Fn(f64) -> Vec<Stand>,
) -> Result<Vec<Vec<Stand>>, String> {
    let (skins, seconds) = glb.skins_over(action, FPS)?;
    let places: Vec<(usize, usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| skins.names.iter().position(|s| same(s, n)).map(|s| (i, s)))
        .collect();
    if places.is_empty() {
        return Err(format!("the .glb has none of the model's bones ({})", names.join(", ")));
    }
    Ok(skins
        .frames
        .iter()
        .enumerate()
        .map(|(f, skin)| {
            let mut pose = base((f as f64 / FPS).min(seconds));
            let mut world: Vec<M> = Vec::new();
            for i in 0..names.len() {
                let up = parents[i].map_or(mm_one(), |p| world[p]);
                if let Some((_, s)) = places.iter().find(|(b, _)| *b == i) {
                    let m = mul(&in_game_turn(&skin[*s]), &bind[i]);
                    if let Some(back) = undo(&up) {
                        pose[i] = stand(&mul(&back, &m), pose[i].scale);
                    }
                }
                world.push(mul(&up, &local(&pose[i])));
            }
            pose
        })
        .collect())
}

// ---- the model's blocks ----

fn read_block(file: &[u8], name: &str) -> Option<Block> {
    kv3::read(resource::data(file, name, 0).ok()?).ok()
}

fn parsed(t: &str) -> Result<Node, String> {
    kv3_text::parse(&format!("{{ a = {t} }}"))?.get("a").cloned().ok_or_else(|| "nothing parsed".into())
}

fn made_block(t: &str) -> Result<Block, String> {
    kv3::read(&kv3_text::compile(t)?).map_err(err)
}

fn quoted(names: &[String]) -> String {
    names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")
}

/// The three blocks of a model that had no motion: its bones numbered, and no clips yet.
fn fresh(path: &str, names: &[String], parents: &[Option<usize>], pose: &[Stand]) -> Result<[Block; 3], String> {
    let n = names.len();
    let bones: Vec<String> = (0..n)
        .map(|i| {
            let s = &pose[i];
            format!(
                "{{ m_name = \"{}\" m_parent = {} m_pos = {:?} m_quat = {:?} m_scale = 1.0 m_qAlignment = [0.0, 0.0, 0.0, 0.0] m_flags = 64 }}",
                names[i],
                parents[i].map_or(-1, |p| p as i64),
                s.position,
                s.rotation
            )
        })
        .collect();
    let masks: Vec<String> = (0..n).map(|i| (1i64 << (i * 32 / n)).to_string()).collect();
    let channels: Vec<String> = [("Position", 3), ("Angle", 4), ("Scale", 1)]
        .iter()
        .enumerate()
        .map(|(c, (name, kind))| {
            format!(
                "{{ m_szChannelClass = \"BoneChannel\" m_szVariableName = \"{name}\" m_nFlags = 0 m_nType = {kind} m_szGrouping = \"\" \
                 m_szDescription = \"\" m_szElementNameArray = [ {} ] m_nElementIndexArray = [ {} ] m_nElementMaskArray = [ {} ] }}",
                quoted(names),
                (c * n..c * n + n).map(|i| i.to_string()).collect::<Vec<_>>().join(", "),
                masks.join(", ")
            )
        })
        .collect();
    let group = format!(
        "{{ m_nFlags = 0 m_name = \"\" m_localHAnimArray = [ \"\" ] m_includedGroupArray = [] m_directHSeqGroup = resource:\"\" \
         m_decodeKey = {{ m_name = \"\" m_boneArray = [ {} ] m_userArray = [] m_morphArray = [] m_nChannelElements = {} \
         m_dataChannelArray = [ {} ] }} m_szScripts = [] }}",
        bones.join(", "),
        n * 3,
        channels.join(", ")
    );
    let decoders: Vec<String> =
        DECODERS.iter().map(|(n, t)| format!("{{ m_szName = \"{n}\" m_nVersion = 0 m_nType = {t} }}")).collect();
    let anim = format!(
        "{{ m_name = \"\" m_animArray = [] m_decoderArray = [ {} ] m_nMaxUniqueFrameIndex = 0 m_segmentArray = [] }}",
        decoders.join(", ")
    );
    let seq = format!(
        "{{ m_sName = \"!embedded_sequence_data!{path}\" m_nFlags = 0 m_localSequenceNameArray = [] m_localS1SeqDescArray = [ {} ] \
         m_localMultiSeqDescArray = [] m_localSynthAnimDescArray = [] m_localCmdSeqDescArray = [] m_localBoneMaskArray = [ \
         {{ m_sName = \"default\" m_nLocalBoneArray = [] m_flBoneWeightArray = [] m_flDefaultMorphCtrlWeight = 1.0 m_morphCtrlWeightArray = [] }} ] \
         m_localScaleSetArray = [] m_localBoneNameArray = [] m_localNodeName = \"\" m_localPoseParamArray = [] m_keyValues = null \
         m_localIKAutoplayLockArray = [] }}",
        sequence("", None, false, &[])
    );
    Ok([made_block(&group)?, made_block(&anim)?, made_block(&seq)?])
}

fn sequence(name: &str, clip: Option<usize>, looping: bool, plays: &[String]) -> String {
    let at = clip.map_or(String::new(), |c| c.to_string());
    let (size, key) = if clip.is_some() { ("1, 1", "0.0") } else { ("0, 0", "") };
    format!(
        "{{ m_sName = \"{name}\" m_flags = {{ m_bLooping = {looping} m_bSnap = false m_bAutoplay = false m_bPost = false m_bHidden = false \
         m_bMulti = false m_bLegacyDelta = false m_bLegacyWorldspace = false m_bLegacyCyclepose = false m_bLegacyRealtime = false m_bModelDoc = true }} \
         m_fetch = {{ m_flags = {{ m_bRealtime = false m_bCylepose = false m_b0D = true m_b1D = false m_b2D = false m_b2D_TRI = false }} \
         m_localReferenceArray = [ {at} ] m_nGroupSize = [ {size} ] m_nLocalPose = [ -1, -1 ] m_poseKeyArray0 = [ {key} ] m_poseKeyArray1 = [ {key} ] \
         m_nLocalCyclePoseParameter = -1 m_bCalculatePoseParameters = false m_bFixedBlendWeight = false m_flFixedBlendWeightVals = [ 0.0, 0.0 ] }} \
         m_nLocalWeightlist = 0 m_autoLayerArray = [] m_IKLockArray = [] m_transition = {{ m_flFadeInTime = 0.2 m_flFadeOutTime = 0.2 }} \
         m_SequenceKeys = {} m_keyValueText = \"\" m_activityArray = [ {} ] m_footMotion = [] }}",
        if clip.is_some() { "null" } else { "{ bind_pose = true }" },
        activities(plays)
    )
}

fn activities(plays: &[String]) -> String {
    let one = |p: &String| format!("{{ m_name = \"{p}\" m_nActivity = 0 m_nFlags = 0 m_nWeight = 1 }}");
    plays.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn items_mut<'a>(n: &'a mut Node, key: &str) -> Result<&'a mut Vec<Node>, String> {
    match n.get_mut(key).map(|n| &mut n.value) {
        Some(Value::Array { items, element, .. }) => {
            *element = None;
            Ok(items)
        }
        _ => Err(format!("no {key} in the model")),
    }
}

/// The clip's events: sounds and particles at their second.
fn events(list: &Json, frames: usize, fps: f64, what: &str) -> Result<Vec<Node>, String> {
    let mut out = Vec::new();
    for e in list.as_array().into_iter().flatten() {
        let at = e["at"].as_f64().ok_or_else(|| format!("{what}: an event needs \"at\", its second"))?;
        let frame = (at * fps).round().clamp(0.0, frames.saturating_sub(1) as f64);
        let ends = e["ends"] == true;
        let (kind, data) = match (e["sound"].as_str(), e["particle"].as_str()) {
            (Some(s), None) => (
                "AE_CL_PLAYSOUND",
                format!("name = \"{s}\" stop_on_seq_change = {ends} use_layer_sequence = false tags = \"\""),
            ),
            (None, Some(p)) => {
                let to = e["attachment"].as_str().map_or("null".into(), |a| format!("\"{a}\""));
                let how = if to == "null" { "absorigin_follow" } else { "point_follow" };
                (
                    "AE_CL_CREATE_PARTICLE_EFFECT",
                    format!(
                        "name = resource:\"{}\" detach_from_owner = false always_run = false stop_on_seq_change = {ends} \
                         stop_immediately = false use_layer_sequence = false tags = null attachment_point = {to} attachment_type = \"{how}\" \
                         attachment_point_cp1 = null attachment_type_cp1 = \"point_follow\"",
                        game_path(p).trim_end_matches("_c")
                    ),
                )
            }
            _ => {
                return Err(format!("{what}: an event has a \"sound\" (an event's name) or a \"particle\" (its path)"))
            }
        };
        out.push(parsed(&format!(
            "{{ m_nFrame = {frame} m_nEndFrame = -1 m_flCycle = {:?} m_flDuration = 0.0 m_EventData = {{ {data} }} m_sOptions = \"\" \
             m_sEventName = \"{kind}\" }}",
            frame / (frames.saturating_sub(1)).max(1) as f64
        ))?);
    }
    Ok(out)
}

/// The model with its clips as the recipe asks. The motion is read from `stock`, the game's own model
/// of the path, so a recipe run twice gives what it gives once. `folder` is where its GLBs are.
pub fn animated(
    path: &str,
    file: &[u8],
    stock: &[u8],
    recipe: &Json,
    folder: &Path,
    say: &mut dyn FnMut(String),
) -> Result<Vec<u8>, String> {
    let clips = recipe["clips"].as_object().ok_or("the recipe has no \"clips\": { \"<name>\": { ... } }")?;
    let old = Animations::read(stock)?;
    let has = !old.clips.is_empty();
    let (bones, worlds) = rest(file);
    let (names, parents, base): (Vec<String>, Vec<Option<usize>>, Vec<Stand>) = if has {
        let of = |b: &mm_core::source2::model::Bone| Stand { position: b.position, rotation: b.rotation, scale: 1.0 };
        (
            old.bones.iter().map(|b| b.name.clone()).collect(),
            old.bones.iter().map(|b| b.parent).collect(),
            old.bones.iter().map(of).collect(),
        )
    } else {
        if bones.is_empty() {
            return Err("the model has no bones to move".into());
        }
        let place = |m: &M| stand(m, 1.0);
        let locals = bones.iter().enumerate().map(|(i, (_, p))| {
            let up = p.and_then(|p| undo(&worlds[p])).unwrap_or_else(mm_one);
            place(&mul(&up, &worlds[i]))
        });
        (bones.iter().map(|b| b.0.clone()).collect(), bones.iter().map(|b| b.1).collect(), locals.collect())
    };
    let bind: Vec<M> =
        names.iter().map(|n| bones.iter().position(|(b, _)| same(b, n)).map_or_else(mm_one, |i| worlds[i])).collect();
    let [group, mut anim, mut seq] = if has {
        let block = |n: &str| read_block(file, n).ok_or_else(|| format!("no {n} in the model"));
        [block("AGRP")?, block("ANIM")?, block("ASEQ")?]
    } else {
        fresh(path, &names, &parents, &base)?
    };
    let none: Vec<Node> = vec![];
    let channels =
        group.root.get("m_decodeKey").and_then(|k| k.get("m_dataChannelArray")).map_or(&none[..], Node::items);
    let track = |variable: &str| -> (usize, Vec<(usize, u16, i64)>) {
        let found = channels.iter().enumerate().find(|(_, c)| {
            c.get("m_szChannelClass").and_then(Node::as_str) == Some("BoneChannel")
                && c.get("m_szVariableName").and_then(Node::as_str) == Some(variable)
        });
        let Some((i, c)) = found else { return (0, vec![]) };
        let list = |k: &str| c.get(k).map_or(&none[..], Node::items);
        let numbered = |n: &Node| group.number_of(n).unwrap_or(0.0) as i64;
        let all =
            list("m_szElementNameArray").iter().zip(list("m_nElementIndexArray")).zip(list("m_nElementMaskArray"));
        let all = all.filter_map(|((n, at), mask)| {
            let bone = names.iter().position(|b| same(b, n.as_str().unwrap_or("")))?;
            Some((bone, numbered(at) as u16, numbered(mask)))
        });
        (i, all.collect())
    };
    let tracks: Vec<ModelTrack> = ["Position", "Angle", "Scale"].map(track).into();
    let bone_channels: Vec<i64> = channels
        .iter()
        .enumerate()
        .filter(|(_, c)| c.get("m_szChannelClass").and_then(Node::as_str) == Some("BoneChannel"))
        .map(|(i, _)| i as i64)
        .collect();
    let decoder_names: Vec<String> = anim
        .root
        .get("m_decoderArray")
        .map_or(&none[..], Node::items)
        .iter()
        .map(|d| d.get("m_szName").and_then(Node::as_str).unwrap_or("").to_string())
        .collect();
    let decoder = |n: &str| {
        decoder_names.iter().position(|d| d == n).ok_or_else(|| format!("the model's clips have no decoder {n}"))
    };
    let decoders = [
        [decoder("CCompressedStaticFullVector3")?, decoder("CCompressedFullVector3")?],
        [decoder("CCompressedStaticQuaternion")?, decoder("CCompressedAnimQuaternion")?],
        [decoder("CCompressedStaticFloat")?, decoder("CCompressedFullFloat")?],
    ];
    let mut names_of_clips: Vec<String> = old.clips.iter().map(|c| c.name.clone()).collect();
    let (mut paths, mut done) = (Vec::new(), 0);

    let on_top = added(&seq, &old.clips);
    let all: Vec<String> = old.clips.iter().map(|c| c.name.clone()).collect();
    for (name, want, shared) in wanted(clips, &all) {
        let (name, want) = (&name, &want);
        let known = old.clip(name);
        if has && known.is_none() {
            let all: Vec<&str> = old.clips.iter().map(|c| c.name.as_str()).collect();
            return Err(format!(
                "no clip {name} in {path}. Clips of a model that has some are changed, never added: the server names them by number. It has: {}",
                all.join(", ")
            ));
        }
        const ASKED: [&str; 8] = ["from", "glb", "action", "seconds", "loop", "play", "bones", "events"];
        if let Some(k) = want.as_object().and_then(|o| o.keys().find(|k| !ASKED.contains(&k.as_str()))) {
            return Err(format!("{name}: no \"{k}\" in a clip, only {}", ASKED.join(", ")));
        }
        let source: Option<&Clip> = match want["from"].as_str() {
            Some(f) => Some(old.clip(f).ok_or_else(|| format!("{name}: no clip {f} to take it from"))?),
            None => known,
        };
        let looping = want["loop"].as_bool().unwrap_or_else(|| source.is_none_or(|c| c.looping));
        let base_at = |t: f64| source.map_or_else(|| base.clone(), |c| old.stand(c, t as f32));
        // as fast as it was, whatever that is; a new one and one from a GLB at Dota's usual rate
        let fps = source.filter(|c| want["glb"].is_null() && c.fps > 0.0).map_or(FPS, |c| f64::from(c.fps));
        let mut frames: Vec<Vec<Stand>> = match want["glb"].as_str() {
            Some(g) => {
                let at: PathBuf = folder.join(g);
                let glb = Glb::read(&read_file(&at)?, at.parent().unwrap_or(Path::new(".")))?;
                from_glb(&glb, want["action"].as_str(), &names, &parents, &bind, &base_at)?
            }
            None => {
                let whole = source.map(|c| f64::from(c.seconds()));
                let seconds =
                    want["seconds"].as_f64().or(whole).ok_or_else(|| format!("{name}: how long? \"seconds\""))?;
                // another length of the same motion: the whole of it, faster or slower
                let pace = whole.filter(|w| *w > 0.0 && seconds > 0.0).map_or(1.0, |w| w / seconds);
                let n = (seconds * fps).round() as usize + 1;
                let last = whole.unwrap_or(f64::MAX);
                // the very end of a loop is its start again: read a hair before it
                (0..n).map(|f| base_at((f as f64 / fps * pace).min(last - 1e-4).max(0.0))).collect()
            }
        };
        let asked = asks(want, &names, name)?;
        for a in asked.iter().filter(|a| looping && a.spin.iter().any(|d| d.fract() != 0.0)) {
            say(format!(
                "note: {name}: {} does not come round and will jump at the loop's end: whole turns in \"spin\"",
                names[a.bone]
            ));
        }
        let delta = on_top.iter().any(|n| same(n, name));
        if delta && asked.iter().any(|a| !a.hold) && !shared {
            say(format!("note: {name} is added to other motion, so only \"hold\" does anything in it"));
        }
        let long = (frames.len() - 1) as f64 / fps;
        for (f, pose) in frames.iter_mut().enumerate() {
            moved(pose, &parents, &bind, &asked, f as f64 / fps, long, delta);
        }

        // as segments of the model
        let value: [Part; 3] = [&|s| s.position.to_vec(), &|s| s.rotation.to_vec(), &|s| vec![s.scale]];
        let list = anim.root.get("m_animArray").map_or(&none[..], Node::items);
        let place = list.iter().position(|c| c.get("m_name").and_then(Node::as_str).is_some_and(|n| same(n, name)));
        let numbered = |n: Option<&Node>| n.and_then(|n| anim.number_of(n)).map(|v| v as i64);
        // what else the clip moves (a face) stays, when the clip stays as long as it was
        let old_blocks: Vec<(usize, usize, Vec<i64>)> = place
            .and_then(|i| list[i].get("m_pData")?.get("m_frameblockArray"))
            .map_or(&none[..], Node::items)
            .iter()
            .map(|b| {
                let at = |k: &str| numbered(b.get(k)).unwrap_or(0).max(0) as usize;
                let held = b.get("m_segmentIndexArray").map_or(&none[..], Node::items);
                (at("m_nStartFrame"), at("m_nEndFrame"), held.iter().filter_map(|n| numbered(Some(n))).collect())
            })
            .collect();
        let as_long = known.is_some_and(|c| c.frames == frames.len()) && old_blocks.iter().all(|b| b.1 < frames.len());
        let held = anim.root.get("m_segmentArray").map_or(&none[..], Node::items);
        let face = |i: &i64| {
            let channel =
                usize::try_from(*i).ok().and_then(|i| held.get(i)).and_then(|s| numbered(s.get("m_nLocalChannel")));
            channel.is_some_and(|c| !bone_channels.contains(&c))
        };
        // only some bones of the clip itself: the tracks of the others stay as the game has them
        let some = as_long && want["glb"].is_null() && source.zip(known).is_some_and(|(a, b)| a.name == b.name);
        let touched: Vec<usize> = asked.iter().map(|a| a.bone).collect();
        let mut others: Vec<Vec<i64>> = Vec::new();
        let blocks: Vec<(usize, usize, Vec<i64>)> = if as_long {
            let bones = |i: &i64| !face(i);
            others.extend(old_blocks.iter().map(|b| b.2.iter().filter(|i| some && bones(i)).copied().collect()));
            old_blocks.into_iter().map(|(a, b, s)| (a, b, s.into_iter().filter(|i| face(i)).collect())).collect()
        } else {
            if old_blocks.iter().any(|b| b.2.iter().any(&face)) {
                say(format!("note: {name} has another length now, so the face stays still in it"));
            }
            vec![(0, frames.len() - 1, vec![])]
        };
        let per_block =
            place.filter(|_| as_long).and_then(|i| numbered(list[i].get("m_pData")?.get("m_nFramesPerBlock")));
        let mut unique = numbered(anim.root.get("m_nMaxUniqueFrameIndex")).unwrap_or(0);
        let mut count = held.len();
        let (mut segs, mut blobs, mut shown) = (Vec::new(), Vec::new(), Vec::new());
        for (b, (first, last, mut kept)) in blocks.into_iter().enumerate() {
            for i in others.get(b).into_iter().flatten() {
                let Some(from) = usize::try_from(*i).ok().and_then(|i| held.get(i)) else { continue };
                let channel = numbered(from.get("m_nLocalChannel")).unwrap_or(-1);
                let Some(track) = tracks.iter().find(|t| t.0 as i64 == channel && !t.1.is_empty()) else { continue };
                let Some(Value::Blob(blob)) = from.get("m_container").map(|c| &c.value) else { continue };
                let data = anim.blobs.get(*blob).map_or(&[][..], Vec::as_slice);
                let gone = |n: u16| track.1.iter().any(|(b, at, _)| *at == n && touched.contains(b));
                let named = data.first().map_or("", |d| decoder_names.get(usize::from(*d)).map_or("", String::as_str));
                match without(data, &gone, named) {
                    Some(rest) if rest.len() == data.len() => kept.push(*i),
                    Some(rest) => {
                        unique += 1;
                        let mask = (0..usize::from(u16::from_le_bytes([rest[4], rest[5]])))
                            .map(|k| u16::from_le_bytes([rest[8 + k * 2], rest[9 + k * 2]]))
                            .filter_map(|n| track.1.iter().find(|t| t.1 == n))
                            .fold(0, |m, t| m | t.2);
                        let mut n = parsed(&format!(
                            "{{ m_nUniqueFrameIndex = {unique} m_nLocalElementMasks = {mask} m_nLocalChannel = {channel} }}"
                        ))?;
                        put(&mut n, "m_container", Node::new(Value::Blob(anim.blobs.len() + blobs.len())));
                        blobs.push(rest);
                        segs.push(n);
                        kept.push(count as i64);
                        count += 1;
                    }
                    None => {}
                }
            }
            for k in 0..3 {
                let t = Track {
                    channel: tracks[k].0,
                    bones: tracks[k].1.iter().filter(|t| !some || touched.contains(&t.0)).copied().collect(),
                    value: value[k],
                    decoders: decoders[k],
                    kind: [3, 4, 1][k],
                };
                for s in segments(&t, &frames[first..=last]) {
                    unique += 1;
                    let mut n = parsed(&format!(
                        "{{ m_nUniqueFrameIndex = {unique} m_nLocalElementMasks = {} m_nLocalChannel = {} }}",
                        s.mask, s.channel
                    ))?;
                    put(&mut n, "m_container", Node::new(Value::Blob(anim.blobs.len() + blobs.len())));
                    blobs.push(s.data);
                    segs.push(n);
                    kept.push(count as i64);
                    count += 1;
                }
            }
            let list: Vec<String> = kept.iter().map(i64::to_string).collect();
            shown.push(format!(
                "{{ m_nStartFrame = {first} m_nEndFrame = {last} m_segmentIndexArray = [ {} ] }}",
                list.join(", ")
            ));
        }
        let bits = vec!["255"; names.len().max(1)].join(", ");
        let data = parsed(&format!(
            "{{ m_fileName = \"\" m_nFrames = {} m_nFramesPerBlock = {} m_frameblockArray = [ {} ] m_usageDifferences = {{ m_boneArray = [] \
             m_morphArray = [] m_userArray = [] m_bHasRotationBitArray = [ {bits} ] m_bHasMovementBitArray = [ {bits} ] \
             m_bHasMorphBitArray = [] m_bHasUserBitArray = [] }} }}",
            frames.len(),
            per_block.unwrap_or(0),
            shown.join(", ")
        ))?;
        // where the bones get to, which the game culls by
        let (mut low, mut high) = (vec![[f64::MAX; 3]; names.len()], vec![[f64::MIN; 3]; names.len()]);
        for pose in &frames {
            let mut world: Vec<M> = Vec::new();
            for i in 0..names.len() {
                let m = parents[i].map_or(local(&pose[i]), |p| mul(&world[p], &local(&pose[i])));
                for (k, v) in [m[3], m[7], m[11]].into_iter().enumerate() {
                    low[i][k] = low[i][k].min(v);
                    high[i][k] = high[i][k].max(v);
                }
                world.push(m);
            }
        }
        let boxes = |v: &[V3]| array(v.iter().map(|p| nums(p)).collect());
        let mut plays: Vec<String> =
            want["play"].as_array().into_iter().flatten().filter_map(Json::as_str).map(String::from).collect();
        if let (Some(p), true) = (want["play"].as_str(), plays.is_empty()) {
            plays.push(p.to_string());
        }
        if !has && plays.is_empty() {
            return Err(format!(
                "{name}: when is it played? \"play\": [\"ACT_DOTA_RUN\"] (or ACT_DOTA_IDLE, ACT_DOTA_ATTACK, ...)"
            ));
        }
        if has && !plays.is_empty() {
            return Err(format!("{name}: \"play\" is for a model without clips; the game's keep their own"));
        }
        let made = events(&want["events"], frames.len(), fps, name)?;
        for e in want["events"].as_array().into_iter().flatten() {
            paths.extend(e["particle"].as_str().map(|p| game_path(p).trim_end_matches("_c").to_string()));
        }
        anim.blobs.extend(blobs);
        items_mut(&mut anim.root, "m_segmentArray")?.extend(segs);
        put(&mut anim.root, "m_nMaxUniqueFrameIndex", kv3_text::int(unique));
        let place = match place {
            Some(p) => p,
            None => {
                let list = items_mut(&mut anim.root, "m_animArray")?;
                list.push(parsed(&format!(
                    "{{ m_name = \"{name}\" m_flags = {{ m_bLooping = {looping} m_bAllZeros = false m_bHidden = false m_bDelta = false \
                     m_bLegacyWorldspace = false m_bModelDoc = true m_bImplicitSeqIgnoreDelta = false m_bAnimGraphAdditive = false }} fps = {FPS:?} \
                     m_pData = null m_movementArray = [] m_eventArray = [] m_activityArray = [ {} ] m_hierarchyArray = [] framestalltime = 0.0 \
                     m_vecRootMin = [0.0, 0.0, 0.0] m_vecRootMax = [0.0, 0.0, 0.0] m_vecBoneWorldMin = [] m_vecBoneWorldMax = [] \
                     m_sequenceParams = {{ m_flFadeInTime = 0.2 m_flFadeOutTime = 0.2 }} }}",
                    activities(&plays)
                ))?);
                let at = list.len() - 1;
                names_of_clips.push(name.clone());
                items_mut(&mut seq.root, "m_localSequenceNameArray")?.push(Node::new(Value::Str(name.clone())));
                items_mut(&mut seq.root, "m_localS1SeqDescArray")?.push(parsed(&sequence(
                    name,
                    Some(at),
                    looping,
                    &plays,
                ))?);
                at
            }
        };
        let clip = &mut items_mut(&mut anim.root, "m_animArray")?[place];
        match clip.get_mut("m_pData").filter(|_| some) {
            Some(held) => {
                if let Some(list) = data.get("m_frameblockArray") {
                    put(held, "m_frameblockArray", list.clone());
                }
                // the game takes a bone's place from the bind pose where this says nothing moves it
                let (new, old) = (data.get("m_usageDifferences"), held.get_mut("m_usageDifferences"));
                if let (Some(new), Some(old)) = (new, old) {
                    for k in ["m_bHasRotationBitArray", "m_bHasMovementBitArray"] {
                        put(old, k, new.get(k).cloned().ok_or("no bits")?);
                    }
                }
            }
            None => put(clip, "m_pData", data),
        }
        put(clip, "fps", kv3_text::double(fps));
        if !made.is_empty() {
            items_mut(clip, "m_eventArray")?.extend(made);
        }
        let root = parents.iter().position(Option::is_none).unwrap_or(0);
        if !some {
            put(clip, "m_vecRootMin", nums(&low[root]));
            put(clip, "m_vecRootMax", nums(&high[root]));
            put(clip, "m_vecBoneWorldMin", boxes(&low));
            put(clip, "m_vecBoneWorldMax", boxes(&high));
        }
        if known.is_none_or(|c| c.looping != looping) {
            if let Some(f) = clip.get_mut("m_flags") {
                put(f, "m_bLooping", parsed(&looping.to_string())?);
            }
        }
        done += 1;
        if shared {
            continue;
        }
        say(format!("{name}: {} frames, {:.2} s{}", frames.len(), long, if looping { ", loops" } else { "" }));
    }
    say(format!("{done} clip(s) changed or made"));
    tidy(&mut anim)?;
    let mut out = with_blocks(file, &[("ANIM", &anim), ("ASEQ", &seq), ("AGRP", &group)])?;
    let mut points = Vec::new();
    for (name, v) in recipe["points"].as_object().into_iter().flatten() {
        let (bone, place) = (v["bone"].as_str().unwrap_or(""), numbers(&v["at"]));
        if !names.iter().any(|n| same(n, bone)) || place.len() != 3 {
            return Err(format!("points, {name}: needs \"bone\" (one of the model's) and \"at\": [x, y, z]"));
        }
        points.push((name.clone(), bone.to_string(), placed([0.0, 0.0, 0.0, 1.0], [place[0], place[1], place[2]])));
    }
    if !points.is_empty() {
        out = with_points(&out, &points)?;
    }
    if !paths.is_empty() {
        let list: Vec<&str> = paths.iter().map(String::as_str).collect();
        out = resource::with_references(&out, &list).map_err(err)?;
    }
    Ok(out)
}

/// The blocks in place of the model's own, or put in and named in CTRL when it had none.
fn with_blocks(file: &[u8], made: &[(&str, &Block); 3]) -> Result<Vec<u8>, String> {
    let write = |b: &Block| kv3::write(b).map_err(err);
    if resource::data(file, "ANIM", 0).is_ok() {
        let mut out = file.to_vec();
        for (name, b) in made {
            out = resource::replace(&out, name, 0, &write(b)?).map_err(err)?;
        }
        return Ok(out);
    }
    let blocks = resource::blocks(file).map_err(err)?;
    let ctrl_at = blocks.iter().position(|b| b.name == "CTRL").ok_or("the model keeps its meshes in other files")?;
    let mut ctrl = read_block(file, "CTRL").ok_or("the model's CTRL does not read")?;
    // put before CTRL, as Valve's compiler does; what came after moves three on
    let moved = |old: i64| if old >= ctrl_at as i64 { old + 3 } else { old };
    let mut root = ctrl.root.clone();
    crate::mesh::renumber(&ctrl, &mut root, &moved);
    ctrl.root = root;
    put(
        &mut ctrl.root,
        "embedded_animation",
        parsed(&format!(
            "{{ group_data_block = {} anim_data_block = {ctrl_at} seqgroup_data_block = {} }}",
            ctrl_at + 2,
            ctrl_at + 1
        ))?,
    );
    let mut out: Vec<(&str, Vec<u8>)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        if i == ctrl_at {
            for (n, b) in made {
                out.push((n, write(b)?));
            }
            out.push(("CTRL", write(&ctrl)?));
        } else {
            out.push((b.name.as_str(), file[b.at..b.at + b.size].to_vec()));
        }
    }
    let mut made = resource::made(&out);
    made[4..8].copy_from_slice(&file[4..8]);
    Ok(made)
}

/// Without the segments no clip plays any more.
fn tidy(anim: &mut Block) -> Result<(), String> {
    let mut root = anim.root.clone();
    let mut at: HashMap<i64, i64> = HashMap::new();
    let mut order = Vec::new();
    for clip in items_mut(&mut root, "m_animArray")? {
        let Some(data) = clip.get_mut("m_pData").filter(|d| d.get("m_frameblockArray").is_some()) else { continue };
        for b in items_mut(data, "m_frameblockArray")? {
            for n in items_mut(b, "m_segmentIndexArray")? {
                let old = anim.number_of(n).unwrap_or(0.0) as i64;
                let new = *at.entry(old).or_insert_with(|| {
                    order.push(old);
                    order.len() as i64 - 1
                });
                *n = kv3_text::int(new);
            }
        }
    }
    let held = root.get("m_segmentArray").map(|n| n.items().to_vec()).unwrap_or_default();
    let mut blobs = Vec::new();
    let mut list = Vec::new();
    for i in order {
        let mut s =
            usize::try_from(i).ok().and_then(|i| held.get(i)).cloned().ok_or("a clip names a segment it has not")?;
        if let Some(Value::Blob(b)) = s.get_mut("m_container").map(|c| &mut c.value) {
            blobs.push(anim.blobs.get(*b).cloned().unwrap_or_default());
            *b = blobs.len() - 1;
        }
        list.push(s);
    }
    put(&mut root, "m_segmentArray", array(list));
    anim.root = root;
    anim.blobs = blobs;
    Ok(())
}

/// The places effects are put at, in every mesh of the model.
fn with_points(file: &[u8], points: &[(String, String, M)]) -> Result<Vec<u8>, String> {
    let (bones, worlds) = rest(file);
    let mut out = file.to_vec();
    for nth in 0..resource::blocks(file).map_err(err)?.iter().filter(|b| b.name == "MDAT").count() {
        let mut mesh = kv3::read(resource::data(&out, "MDAT", nth).map_err(err)?).map_err(err)?;
        for (name, on, stand) in points {
            let world = bones.iter().position(|b| same(&b.0, on)).map(|i| &worlds[i]);
            put_point(&mut mesh.root, name, on, world.ok_or_else(|| format!("no bone {on} in the model"))?, stand)?;
        }
        out = resource::replace(&out, "MDAT", nth, &kv3::write(&mesh).map_err(err)?).map_err(err)?;
    }
    Ok(out)
}

/// modkit animate <model> <moves.json> --out <mod folder>
pub fn animate(opts: &Opts, out: Out) -> Result<u8, String> {
    let (Some(slot), Some(recipe), Some(dir)) = (opts.word(0), opts.word(1), opts.text("out")) else {
        return Err("usage: modkit animate <model of the game or the mod> <moves.json> --out <mod folder>".into());
    };
    let game = Game::open(opts.text("game"))?;
    let path = game_path(slot).trim_end_matches("_c").to_string() + "_c";
    let dir = Path::new(dir);
    // the mod's own model first: `modkit mesh` has put it there
    let file = std::fs::read(dir.join(&path)).ok().or_else(|| game.read(&path));
    let file = file.ok_or_else(|| format!("no {path} in {} or the game", dir.display()))?;
    let stock = game.read(&path).unwrap_or_else(|| file.clone());
    let recipe = Path::new(recipe);
    let text = read_file(recipe)?;
    let json: Json = serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", recipe.display()))?;
    let mut said = Vec::new();
    let folder = recipe.parent().unwrap_or(Path::new("."));
    let made = animated(path.trim_end_matches("_c"), &file, &stock, &json, folder, &mut |l| said.push(l))?;
    for l in said {
        tell!(out, "{l}");
    }
    let back = Animations::read(&made)?;
    write_file(&dir.join(&path), &made)?;
    let all: HashMap<&str, ()> = back.clips.iter().map(|c| (c.name.as_str(), ())).collect();
    tell!(out, "{path}: {} clip(s) in all. Look: modkit look <mod> --clip <name> --seconds 0.3", all.len());
    Ok(0)
}

#[cfg(test)]
#[path = "animate_tests.rs"]
mod tests;
