//! The motions kept in a model: which sequences it has and where its bones stand at a moment of one.
//!
//! `AGRP` names the bones and gives every moving thing (a bone's position, its turn, its scale, a
//! face shape) a number. `ANIM` holds the clips: a clip is cut into blocks of frames, a block into
//! segments, and a segment has one decoder and values for a few of those numbers. `ASEQ` names the
//! sequences the game plays and the clips they take.

use std::collections::HashMap;

use mm_core::kv3::{self, Block, Node, Value};
use mm_core::resource;

use crate::model::{floats, items, number, text, truth, whole, Bone};

#[derive(Debug, Clone, Default)]
pub struct Animations {
    pub sequences: Vec<Sequence>,
    pub clips: Vec<Clip>,
    /// The bones the clips were made for; a model's own may be fewer or in another order.
    pub bones: Vec<Bone>,
    /// What moves the faces, by name.
    pub shapes: Vec<String>,
    targets: HashMap<u16, Target>,
    decoders: Vec<Decoder>,
    segments: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub name: String,
    pub activities: Vec<String>,
    pub looping: bool,
    /// The clips it blends, by the place in `Animations::clips`. A plain sequence has one.
    pub clips: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    pub fps: f32,
    pub frames: usize,
    pub looping: bool,
    /// Its values are added to another pose, they are not a pose by themselves.
    pub delta: bool,
    blocks: Vec<FrameBlock>,
}

#[derive(Debug, Clone, PartialEq)]
struct FrameBlock {
    first: usize,
    last: usize,
    segments: Vec<usize>,
}

/// Where a bone stands within its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    pub position: [f32; 3],
    /// x, y, z, w.
    pub rotation: [f32; 4],
    pub scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Position(usize),
    Rotation(usize),
    Scale(usize),
    Shape(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Decoder {
    StaticFloat,
    FullFloat,
    StaticVector,
    StaticFullVector,
    AnimVector,
    DeltaVector,
    FullVector,
    StaticTurn,
    AnimTurn,
    FullTurn,
    /// For user data and whatever is newer than this reader; no bone moves by it.
    Other,
}

impl Decoder {
    fn named(name: &str) -> Decoder {
        match name {
            "CCompressedStaticFloat" => Decoder::StaticFloat,
            "CCompressedFullFloat" => Decoder::FullFloat,
            "CCompressedStaticVector3" => Decoder::StaticVector,
            "CCompressedStaticFullVector3" => Decoder::StaticFullVector,
            "CCompressedAnimVector3" => Decoder::AnimVector,
            "CCompressedDeltaVector3" => Decoder::DeltaVector,
            "CCompressedFullVector3" => Decoder::FullVector,
            "CCompressedStaticQuaternion" => Decoder::StaticTurn,
            "CCompressedAnimQuaternion" => Decoder::AnimTurn,
            "CCompressedFullQuaternion" => Decoder::FullTurn,
            _ => Decoder::Other,
        }
    }

    /// One thing's value at a frame. `of` things lie side by side, frame after frame.
    fn value(self, data: &[u8], thing: usize, of: usize, frame: usize) -> Option<[f32; 4]> {
        let place = frame * of + thing;
        let three = |v: [f32; 3]| [v[0], v[1], v[2], 0.0];
        Some(match self {
            Decoder::StaticFloat => [float(data, thing * 4)?, 0.0, 0.0, 0.0],
            Decoder::FullFloat => [float(data, place * 4)?, 0.0, 0.0, 0.0],
            Decoder::StaticVector => three(halves(data, thing * 6)?),
            Decoder::StaticFullVector => three(vector(data, thing * 12)?),
            Decoder::AnimVector => three(halves(data, place * 6)?),
            Decoder::DeltaVector => {
                let (base, step) = (vector(data, thing * 12)?, halves(data, of * 12 + place * 6)?);
                three(std::array::from_fn(|i| base[i] + step[i]))
            }
            Decoder::FullVector => three(vector(data, place * 12)?),
            Decoder::StaticTurn => packed_turn(data.get(thing * 6..thing * 6 + 6)?),
            Decoder::AnimTurn => packed_turn(data.get(place * 6..place * 6 + 6)?),
            Decoder::FullTurn => {
                let v = vector(data, place * 16)?;
                [v[0], v[1], v[2], float(data, place * 16 + 12)?]
            }
            Decoder::Other => return None,
        })
    }
}

fn float(data: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn vector(data: &[u8], at: usize) -> Option<[f32; 3]> {
    Some([float(data, at)?, float(data, at + 4)?, float(data, at + 8)?])
}

fn halves(data: &[u8], at: usize) -> Option<[f32; 3]> {
    Some([half(short(data, at)?), half(short(data, at + 2)?), half(short(data, at + 4)?)])
}

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let (power, rest) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.0);
    sign * match power {
        0 => rest * 2f32.powi(-14),
        31 if rest == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + rest) * 2f32.powi(power - 15),
    }
}

/// Six bytes: the three smaller parts of a unit quaternion in 15 bits each, and in the top bits
/// which part was left out and its sign.
fn packed_turn(b: &[u8]) -> [f32; 4] {
    let raw = |i: usize| u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
    let part = |i: usize| (f32::from(raw(i) & 0x7fff) - 16384.0) * std::f32::consts::FRAC_1_SQRT_2 / 16383.0;
    let top = |i: usize| raw(i) & 0x8000 != 0;
    let (x, y, z) = (part(0), part(1), part(2));
    let rest = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    let w = if top(2) { -rest } else { rest };
    match (top(0), top(1)) {
        (true, true) => [y, z, w, x],
        (true, false) => [z, w, x, y],
        (false, true) => [w, x, y, z],
        (false, false) => [x, y, z, w],
    }
}

/// The shorter way between two turns.
fn between(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let side = if a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    let mixed: [f32; 4] = std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * side * t);
    let length = mixed.iter().map(|v| v * v).sum::<f32>().sqrt();
    mixed.map(|v| v / length)
}

/// The models whose clips a model plays besides its own, `models/....vmdl`: each of Tiny's sets is a
/// body without a clip that names his.
pub fn included(file: &[u8]) -> Vec<String> {
    let data = resource::data(file, "DATA", 0).ok().and_then(|d| kv3::read(d).ok());
    let names = data.as_ref().map_or(&[][..], |d| items(d.root.get("m_refAnimIncludeModels")));
    names.iter().map(|n| text(Some(n))).collect()
}

impl Animations {
    /// The motions in the model's own file. A model with none gives an empty list.
    pub fn read(file: &[u8]) -> Result<Animations, String> {
        let blocks = resource::blocks(file).map_err(|e| e.to_string())?;
        let tree = |name: &str| -> Result<Option<Block>, String> {
            let Some(b) = blocks.iter().find(|b| b.name == name) else { return Ok(None) };
            let data = file.get(b.at..b.at + b.size).ok_or("animation: a block past the end")?;
            kv3::read(data).map(Some).map_err(|e| format!("animation: {name}: {e}"))
        };
        let (Some(group), Some(anim)) = (tree("AGRP")?, tree("ANIM")?) else { return Ok(Animations::default()) };
        let key = group.root.get("m_decodeKey");
        let bones = key_bones(&group, key);
        let shapes = key_shapes(key);
        let mut out = Animations {
            targets: targets(&group, key, &bones, &shapes),
            bones,
            shapes,
            clips: items(anim.root.get("m_animArray")).iter().map(|c| clip(&anim, c)).collect(),
            decoders: items(anim.root.get("m_decoderArray"))
                .iter()
                .map(|d| Decoder::named(&text(d.get("m_szName"))))
                .collect(),
            segments: items(anim.root.get("m_segmentArray"))
                .iter()
                .map(|s| match s.get("m_container").map(|c| &c.value) {
                    Some(Value::Blob(i)) => anim.blobs.get(*i).cloned().unwrap_or_default(),
                    _ => Vec::new(),
                })
                .collect(),
            ..Animations::default()
        };
        if let Some(seq) = tree("ASEQ")? {
            out.sequences = out.named_by(&seq);
        }
        Ok(out)
    }

    /// The sequences, with their clips found by name: a sequence counts in its own list of names.
    fn named_by(&self, seq: &Block) -> Vec<Sequence> {
        let names: Vec<String> =
            items(seq.root.get("m_localSequenceNameArray")).iter().map(|n| text(Some(n))).collect();
        let clip = |n: &Node| {
            let name = names.get(whole(seq, Some(n))?)?;
            self.clips.iter().position(|c| c.name.eq_ignore_ascii_case(name))
        };
        items(seq.root.get("m_localS1SeqDescArray"))
            .iter()
            .map(|s| Sequence {
                name: text(s.get("m_sName")),
                activities: items(s.get("m_activityArray")).iter().map(|a| text(a.get("m_name"))).collect(),
                looping: truth(s.get("m_flags").and_then(|f| f.get("m_bLooping"))),
                clips: items(s.get("m_fetch").and_then(|f| f.get("m_localReferenceArray")))
                    .iter()
                    .filter_map(clip)
                    .collect(),
            })
            .collect()
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// The frame a moment of the clip falls on, in seconds from its start, and how far it is past it.
    fn moment(clip: &Clip, seconds: f32) -> (usize, f32) {
        let last = clip.frames.saturating_sub(1);
        let mut at = (seconds * clip.fps).max(0.0);
        if clip.looping && last > 0 {
            at %= last as f32;
        }
        let at = at.min(last as f32);
        (at.floor() as usize, at.fract())
    }

    /// The value of each of `self.shapes` at a moment of the clip.
    pub fn shape(&self, clip: &Clip, seconds: f32) -> Vec<f32> {
        let (frame, part) = Self::moment(clip, seconds);
        let at = |frame| {
            let mut out = vec![0.0; self.shapes.len()];
            self.each(clip, frame, |target, v| {
                if let Target::Shape(shape) = target {
                    out[shape] = v[0];
                }
            });
            out
        };
        let now = at(frame);
        if part == 0.0 {
            return now;
        }
        now.iter().zip(at(frame + 1)).map(|(a, b)| a + (b - a) * part).collect()
    }

    /// Where each of `self.bones` stands at a moment of the clip.
    pub fn stand(&self, clip: &Clip, seconds: f32) -> Vec<Stand> {
        let (frame, part) = Self::moment(clip, seconds);
        let now = self.frame(clip, frame);
        if part == 0.0 {
            return now;
        }
        let next = self.frame(clip, frame + 1);
        now.into_iter()
            .zip(next)
            .map(|(a, b)| Stand {
                position: std::array::from_fn(|i| a.position[i] + (b.position[i] - a.position[i]) * part),
                rotation: between(a.rotation, b.rotation, part),
                scale: a.scale + (b.scale - a.scale) * part,
            })
            .collect()
    }

    /// One frame as it is stored. A bone the clip says nothing of stays where the decode key has it.
    pub fn frame(&self, clip: &Clip, frame: usize) -> Vec<Stand> {
        let still = Stand { position: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: 1.0 };
        let mut out: Vec<Stand> = self
            .bones
            .iter()
            .map(|b| if clip.delta { still } else { Stand { position: b.position, rotation: b.rotation, scale: 1.0 } })
            .collect();
        self.each(clip, frame, |target, v| match target {
            Target::Position(bone) => out[bone].position = [v[0], v[1], v[2]],
            Target::Rotation(bone) => out[bone].rotation = v,
            Target::Scale(bone) => out[bone].scale = v[0],
            Target::Shape(_) => {}
        });
        out
    }

    /// Everything the clip says of a frame.
    fn each(&self, clip: &Clip, frame: usize, mut put: impl FnMut(Target, [f32; 4])) {
        let Some(block) = clip.blocks.iter().find(|b| (b.first..=b.last).contains(&frame)) else { return };
        for segment in block.segments.iter().filter_map(|s| self.segments.get(*s)) {
            self.apply(segment, frame - block.first, &mut put);
        }
    }

    fn apply(&self, segment: &[u8], frame: usize, put: &mut impl FnMut(Target, [f32; 4])) -> Option<()> {
        let decoder = *self.decoders.get(usize::from(short(segment, 0)?))?;
        let count = usize::from(short(segment, 4)?);
        let data = segment.get(8 + count * 2..)?;
        for thing in 0..count {
            let Some(target) = self.targets.get(&short(segment, 8 + thing * 2)?) else { continue };
            put(*target, decoder.value(data, thing, count, frame)?);
        }
        Some(())
    }
}

fn key_bones(group: &Block, key: Option<&Node>) -> Vec<Bone> {
    items(key.and_then(|k| k.get("m_boneArray")))
        .iter()
        .map(|b| Bone {
            name: text(b.get("m_name")),
            parent: whole(group, b.get("m_parent")),
            position: floats(group, b.get("m_pos")).unwrap_or_default(),
            rotation: floats(group, b.get("m_quat")).unwrap_or([0.0, 0.0, 0.0, 1.0]),
        })
        .collect()
}

fn channels(key: Option<&Node>) -> &[Node] {
    items(key.and_then(|k| k.get("m_dataChannelArray")))
}

fn key_shapes(key: Option<&Node>) -> Vec<String> {
    let faces = channels(key).iter().filter(|c| text(c.get("m_szChannelClass")) == "MorphChannel");
    faces.flat_map(|c| items(c.get("m_szElementNameArray"))).map(|n| text(Some(n))).collect()
}

fn targets(group: &Block, key: Option<&Node>, bones: &[Bone], shapes: &[String]) -> HashMap<u16, Target> {
    let mut out = HashMap::new();
    for channel in channels(key) {
        let (class, name) = (text(channel.get("m_szChannelClass")), text(channel.get("m_szVariableName")));
        let target = match (class.as_str(), name.as_str()) {
            ("BoneChannel", "Position") => Target::Position,
            ("BoneChannel", "Angle") => Target::Rotation,
            ("BoneChannel", "Scale") => Target::Scale,
            ("MorphChannel", "data") => Target::Shape,
            _ => continue,
        };
        let numbers = items(channel.get("m_nElementIndexArray"));
        for (name, at) in items(channel.get("m_szElementNameArray")).iter().zip(numbers) {
            let name = text(Some(name));
            let thing = match class.as_str() {
                "BoneChannel" => bones.iter().position(|b| b.name.eq_ignore_ascii_case(&name)),
                _ => shapes.iter().position(|s| *s == name),
            };
            if let (Some(thing), Some(at)) = (thing, whole(group, Some(at))) {
                out.insert(at as u16, target(thing));
            }
        }
    }
    out
}

fn clip(anim: &Block, c: &Node) -> Clip {
    let data = c.get("m_pData");
    let flag = |name: &str| truth(c.get("m_flags").and_then(|f| f.get(name)));
    Clip {
        name: text(c.get("m_name")),
        fps: number(anim, c.get("fps")).unwrap_or(30.0) as f32,
        frames: whole(anim, data.and_then(|d| d.get("m_nFrames"))).unwrap_or(0),
        looping: flag("m_bLooping"),
        delta: flag("m_bDelta"),
        blocks: items(data.and_then(|d| d.get("m_frameblockArray")))
            .iter()
            .map(|b| FrameBlock {
                first: whole(anim, b.get("m_nStartFrame")).unwrap_or(0),
                last: whole(anim, b.get("m_nEndFrame")).unwrap_or(0),
                segments: items(b.get("m_segmentIndexArray")).iter().filter_map(|n| whole(anim, Some(n))).collect(),
            })
            .collect(),
    }
}
