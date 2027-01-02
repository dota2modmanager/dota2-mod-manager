//! The motions kept in a model: which sequences it has and where its bones stand at a moment of one.
//!
//! `AGRP` names the bones and gives every moving thing (a bone's position, its turn, its scale, a
//! face shape) a number. `ANIM` holds the clips: a clip is cut into blocks of frames, a block into
//! segments, and a segment has one decoder and values for a few of those numbers. `ASEQ` names the
//! sequences the game plays and the clips they take.

use std::collections::{HashMap, HashSet};

use crate::kv3::{self, Block, Node, Value};
use crate::{ntro, resource};

use super::model::{floats, items, number, text, truth, whole, Bone};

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
    /// `(decoder_base, bytes)` so several `.vanim_c` files can share one `Animations`.
    segments: Vec<(usize, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub name: String,
    pub activities: Vec<String>,
    pub looping: bool,
    /// The clips it blends, by the place in `Animations::clips`. A plain sequence has one.
    pub clips: Vec<usize>,
    /// How long it takes to come in over the sequence before it and to go out under the next, in
    /// seconds.
    pub fades: [f32; 2],
}

/// What Valve's compiler writes for a sequence that does not say.
const FADES: [f32; 2] = [0.2, 0.2];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    pub fps: f32,
    pub frames: usize,
    pub looping: bool,
    /// Its values are added to another pose, they are not a pose by themselves.
    pub delta: bool,
    /// The particles it starts on its way.
    pub cues: Vec<Cue>,
    /// The body groups it sets on everyone it plays on, each with its choice.
    pub groups: Vec<(String, f64)>,
    blocks: Vec<FrameBlock>,
}

impl Clip {
    /// How long it lasts.
    pub fn seconds(&self) -> f32 {
        self.frames.saturating_sub(1) as f32 / self.fps.max(1.0)
    }
}

/// A particle system a clip starts at a moment of its own: the dust under a landing hero.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Seconds into the clip.
    pub at: f32,
    /// `particles/....vpcf`.
    pub path: String,
    /// The control point configuration of the system it goes by.
    pub config: String,
    /// Where its points are when no configuration says so: which, how it is attached and to what.
    pub points: Vec<(i64, String, String)>,
    /// It ends with the clip.
    pub ends: bool,
    /// Or at this second of the clip, by an event of its own.
    pub until: Option<f32>,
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

impl Stand {
    /// Part of the way to another stand.
    pub fn toward(&self, to: &Stand, part: f32) -> Stand {
        Stand {
            position: std::array::from_fn(|i| self.position[i] + (to.position[i] - self.position[i]) * part),
            rotation: between(self.rotation, to.rotation, part),
            scale: self.scale + (to.scale - self.scale) * part,
        }
    }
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
pub fn packed_turn(b: &[u8]) -> [f32; 4] {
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

impl Clip {
    /// How many frames the blocks hold. A clip can say it has more frames than it stores.
    pub fn stored(&self) -> usize {
        self.blocks.iter().map(|b| b.last + 1).max().map_or(self.frames, |n| n.min(self.frames))
    }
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
        let mut out = Self::from_group(&group);
        out.append_anim(&anim, false);
        if let Some(seq) = tree("ASEQ")? {
            out.sequences = out.named_by(&seq);
        }
        Ok(out)
    }

    /// Read a standalone `.vagrp_c` file together with the `.vanim_c` and `.vseq_c` files it names.
    pub fn read_group(group_file: &[u8], read: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Animations, String> {
        let group = ntro::read_data(group_file).map_err(|e| format!("animation: {e}"))?;
        let mut out = Self::from_group(&group);
        for path in items(group.root.get("m_localHAnimArray")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
            let Some(bytes) = read(&format!("{path}_c")) else { continue };
            let anim = ntro::read_data(&bytes).map_err(|e| format!("animation: {path}: {e}"))?;
            out.append_anim(&anim, true);
        }
        let seq_path = text(group.root.get("m_directHSeqGroup"));
        if !seq_path.is_empty() {
            if let Some(bytes) = read(&format!("{seq_path}_c")) {
                let seq = ntro::read_data(&bytes).map_err(|e| format!("animation: {seq_path}: {e}"))?;
                out.add_sequences(&seq, false);
            }
        }
        Ok(out)
    }

    /// Embedded motions plus any external `.vagrp_c` / `.vseq_c` groups named by `file`.
    pub fn read_with(file: &[u8], read: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<Animations>, String> {
        let mut out = Vec::new();
        let own = Self::read(file)?;
        if !own.clips.is_empty() || !own.sequences.is_empty() {
            out.push(own);
        }
        let data = ntro::read_data(file).map_err(|e| format!("animation: {e}"))?;
        let mut queue: Vec<String> =
            items(data.root.get("m_refAnimGroups")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()).collect();
        let mut seq_paths: Vec<String> = items(data.root.get("m_refSequenceGroups"))
            .iter()
            .map(|n| text(Some(n)))
            .filter(|s| !s.is_empty())
            .collect();
        let mut seen_groups = HashSet::new();
        let mut groups = Vec::new();
        while let Some(path) = queue.pop() {
            if !seen_groups.insert(path.to_lowercase()) {
                continue;
            }
            let Some(bytes) = read(&format!("{path}_c")) else { continue };
            let group = ntro::read_data(&bytes).map_err(|e| format!("animation: {path}: {e}"))?;
            let direct_seq = text(group.root.get("m_directHSeqGroup"));
            if !direct_seq.is_empty() {
                seq_paths.push(direct_seq);
            }
            for inc in items(group.root.get("m_includedGroupArray")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
                queue.push(inc);
            }
            let mut anims = Self::from_group(&group);
            for ap in items(group.root.get("m_localHAnimArray")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
                let Some(ab) = read(&format!("{ap}_c")) else { continue };
                let anim = ntro::read_data(&ab).map_err(|e| format!("animation: {ap}: {e}"))?;
                anims.append_anim(&anim, true);
            }
            if !anims.clips.is_empty() {
                groups.push(anims);
            }
        }
        // A sequence group may live in a clip-less `.vagrp` and name clips from sibling groups.
        let mut seen_seqs = HashSet::new();
        for sp in seq_paths {
            if !seen_seqs.insert(sp.to_lowercase()) {
                continue;
            }
            let Some(bytes) = read(&format!("{sp}_c")) else { continue };
            let seq = ntro::read_data(&bytes).map_err(|e| format!("animation: {sp}: {e}"))?;
            for g in &mut groups {
                g.add_sequences(&seq, true);
            }
        }
        out.extend(groups);
        Ok(out)
    }

    fn from_group(group: &Block) -> Animations {
        let key = group.root.get("m_decodeKey");
        let bones = key_bones(group, key);
        let shapes = key_shapes(key);
        Animations { targets: targets(group, key, &bones, &shapes), bones, shapes, ..Animations::default() }
    }

    fn append_anim(&mut self, anim: &Block, clip_sequences: bool) {
        let dec_base = self.decoders.len();
        let seg_base = self.segments.len();
        self.decoders
            .extend(items(anim.root.get("m_decoderArray")).iter().map(|d| Decoder::named(&text(d.get("m_szName")))));
        self.segments.extend(items(anim.root.get("m_segmentArray")).iter().map(|s| {
            let bytes = match s.get("m_container").map(|c| &c.value) {
                Some(Value::Blob(i)) => anim.blobs.get(*i).cloned().unwrap_or_default(),
                _ => Vec::new(),
            };
            (dec_base, bytes)
        }));
        for c in items(anim.root.get("m_animArray")) {
            let idx = self.clips.len();
            let parsed = clip(anim, c, seg_base);
            if clip_sequences {
                let acts: Vec<String> = items(c.get("m_activityArray"))
                    .iter()
                    .map(|a| text(a.get("m_name")))
                    .filter(|s| !s.is_empty())
                    .collect();
                if !acts.is_empty() {
                    self.sequences.push(Sequence {
                        name: parsed.name.clone(),
                        activities: acts,
                        looping: parsed.looping,
                        clips: vec![idx],
                        fades: FADES,
                    });
                }
            }
            self.clips.push(parsed);
        }
    }

    fn add_sequences(&mut self, seq: &Block, matched_only: bool) {
        for s in self.named_by(seq) {
            if matched_only && s.clips.is_empty() {
                continue;
            }
            if !self.sequences.iter().any(|old| old.name.eq_ignore_ascii_case(&s.name)) {
                self.sequences.push(s);
            }
        }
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
                fades: ["m_flFadeInTime", "m_flFadeOutTime"].map(|k| {
                    let time = s.get("m_transition").and_then(|t| number(seq, t.get(k)));
                    time.map_or(FADES[0], |t| t as f32)
                }),
            })
            .collect()
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// How long the clip's sequence takes to come in and to go out, in seconds.
    pub fn fades(&self, clip: &Clip) -> [f32; 2] {
        let of = |s: &&Sequence| s.clips.first().and_then(|c| self.clips.get(*c)).is_some_and(|c| c.name == clip.name);
        self.sequences.iter().find(of).map_or(FADES, |s| s.fades)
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
            .map(|(a, b)| a.toward(&b, part))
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
        for (dec_base, segment) in block.segments.iter().filter_map(|s| self.segments.get(*s)) {
            self.apply(*dec_base, segment, frame - block.first, &mut put);
        }
    }

    fn apply(&self, dec_base: usize, segment: &[u8], frame: usize, put: &mut impl FnMut(Target, [f32; 4])) -> Option<()> {
        let decoder = *self.decoders.get(dec_base + usize::from(short(segment, 0)?))?;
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

fn cues(anim: &Block, events: &[Node], fps: f32) -> Vec<Cue> {
    let mut out: Vec<Cue> = events.iter().filter_map(|e| cue(anim, e, fps)).collect();
    for e in events.iter().filter(|e| e.get("m_sEventName").and_then(Node::as_str) == Some("AE_CL_STOP_PARTICLE_EFFECT")) {
        let path = text(e.get("m_EventData").and_then(|d| d.get("name")));
        let at = number(anim, e.get("m_nFrame")).unwrap_or(0.0) as f32 / fps.max(1.0);
        out.iter_mut().filter(|c| c.path == path && c.at < at && c.until.is_none()).for_each(|c| c.until = Some(at));
    }
    out
}

/// Mars's stand turns on the spear in his hand, which no item does.
fn group(anim: &Block, event: &Node) -> Option<(String, f64)> {
    let data = event.get("m_EventData")?;
    let (name, choice) = match event.get("m_sEventName")?.as_str()? {
        "AE_CL_ENABLE_BODYGROUP" => (data.get("name"), 1.0),
        "AE_BODYGROUP_SET_VALUE" => (data.get("bodygroup"), number(anim, data.get("value"))?),
        _ => return None,
    };
    Some((text(name), choice)).filter(|(n, _)| !n.is_empty())
}

fn cue(anim: &Block, event: &Node, fps: f32) -> Option<Cue> {
    let data = event.get("m_EventData")?;
    let point = |i: i64, kind: &str, to: &str| {
        Some((i, text(data.get(kind)), text(data.get(to)))).filter(|p| !p.1.is_empty() && (i == 0 || !p.2.is_empty()))
    };
    let points = match event.get("m_sEventName")?.as_str()? {
        "AE_CL_CREATE_PARTICLE_EFFECT_CFG" => vec![],
        "AE_CL_CREATE_PARTICLE_EFFECT" => {
            let own = point(0, "attachment_type", "attachment_point");
            own.into_iter().chain(point(1, "attachment_type_cp1", "attachment_point_cp1")).collect()
        }
        _ => return None,
    };
    Some(Cue {
        at: number(anim, event.get("m_nFrame"))?.max(0.0) as f32 / fps.max(1.0),
        path: Some(text(data.get("name"))).filter(|p| !p.is_empty())?,
        config: text(data.get("config")),
        points,
        ends: truth(data.get("stop_on_seq_change")),
        until: None,
    })
}

fn clip(anim: &Block, c: &Node, seg_base: usize) -> Clip {
    let data = c.get("m_pData");
    let flag = |name: &str| truth(c.get("m_flags").and_then(|f| f.get(name)));
    let fps = number(anim, c.get("fps")).unwrap_or(30.0) as f32;
    Clip {
        name: text(c.get("m_name")),
        fps,
        frames: whole(anim, data.and_then(|d| d.get("m_nFrames"))).unwrap_or(0),
        looping: flag("m_bLooping"),
        delta: flag("m_bDelta"),
        cues: cues(anim, items(c.get("m_eventArray")), fps),
        groups: items(c.get("m_eventArray")).iter().filter_map(|e| group(anim, e)).collect(),
        blocks: items(data.and_then(|d| d.get("m_frameblockArray")))
            .iter()
            .map(|b| FrameBlock {
                first: whole(anim, b.get("m_nStartFrame")).unwrap_or(0),
                last: whole(anim, b.get("m_nEndFrame")).unwrap_or(0),
                segments: items(b.get("m_segmentIndexArray"))
                    .iter()
                    .filter_map(|n| whole(anim, Some(n)).map(|i| i + seg_base))
                    .collect(),
            })
            .collect(),
    }
}
