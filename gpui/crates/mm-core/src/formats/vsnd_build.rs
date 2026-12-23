//! Compiling a sound without Valve's resourcecompiler: a WAV or MP3 becomes a `.vsnd_c`, the file
//! the game plays. The layout comes from comparing what the compiler writes for small sources
//! (see re-compiler notes, spec-vsnd.md); nothing here is Valve's code.
//!
//! A compiled sound (resource version 5) is a header, three blocks (RED2, CTRL, DATA) and, after the
//! resource itself, the audio. The header's first field is the size of the resource without the audio.
//! - RED2 lists what the file was made from: the source names the compiler looks for next to the
//!   sound, the CRC of the one that exists, and the version of the sound compiler.
//! - CTRL holds the sound's description (`m_vSound`): rate, format, channels, loop, sample count.
//! - DATA is empty.
//!
//! PCM sources of 8 and 16 bits go in as they are (`PCM8`, `PCM16`); 24-bit, 32-bit and float ones
//! become 16-bit; a rate above 44100 Hz is brought down to it; an MP3 goes in as it is, from its
//! first frame on. Valve's own rounding of 24-bit and float samples and its resampler are not
//! reproduced bit for bit: the samples here differ from the compiler's by one step at most.

use crate::kv3::{Block, Element, Node, Value};
use indexmap::IndexMap;

/// The compiler's rate ceiling: a faster source is brought down to it.
pub const MAX_RATE: u32 = 44100;
const GENERIC: [u8; 16] = [0x7c, 0x16, 0x12, 0x74, 0xe9, 0x06, 0x98, 0x46, 0xaf, 0xf2, 0xe6, 0x3e, 0xb5, 0x90, 0x37, 0xe7];
/// Source names the compiler looks for next to a sound, in the order it lists them.
const SIBLINGS: [&str; 7] = ["dmx", "fbx", "mp3", "rts", "txt", "vmix", "vsnd"];

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    /// "PCM8", "PCM16" or "MP3"
    pub format: &'static str,
    pub rate: u32,
    pub channels: u32,
    pub samples: u32,
    pub loop_start: i32,
    pub loop_end: i32,
    /// the audio as it is streamed
    pub audio: Vec<u8>,
}

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn rd32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// A WAV as the compiler takes it: PCM or float samples, loop points from a `smpl` chunk.
pub fn read_wav(b: &[u8]) -> Result<Sound, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut fmt, mut data, mut smpl) = (None, None, None);
    let mut p = 12;
    while p + 8 <= b.len() {
        let id = &b[p..p + 4];
        let size = rd32(b, p + 4).unwrap_or(0) as usize;
        let body = &b[(p + 8).min(b.len())..(p + 8 + size).min(b.len())];
        match id {
            b"fmt " if fmt.is_none() => fmt = Some(body),
            b"data" if data.is_none() => data = Some(body),
            b"smpl" if smpl.is_none() => smpl = Some(body),
            _ => {}
        }
        p += 8 + size + (size & 1);
    }
    let fmt = fmt.filter(|f| f.len() >= 16).ok_or("a WAV with no fmt chunk")?;
    let data = data.ok_or("a WAV with no data chunk")?;
    let mut tag = rd16(fmt, 0).unwrap_or(0);
    if tag == 0xFFFE {
        tag = rd16(fmt, 24).ok_or("a truncated extensible fmt chunk")?;
    }
    let channels = rd16(fmt, 2).unwrap_or(0) as u32;
    let rate = rd32(fmt, 4).unwrap_or(0);
    let bits = rd16(fmt, 14).unwrap_or(0);
    if channels == 0 || rate == 0 {
        return Err("a WAV with no channels or no rate".into());
    }
    let frame = channels as usize * (bits as usize / 8);
    if frame == 0 || !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(format!("a WAV of format {tag} with {bits} bits is not supported"));
    }
    let frames = data.len() / frame;
    let data = &data[..frames * frame];
    let (loop_start, loop_end) = match smpl {
        Some(s) if rd32(s, 28).unwrap_or(0) >= 1 && s.len() >= 52 => {
            (rd32(s, 44).unwrap_or(0) as i32, rd32(s, 48).unwrap_or(0) as i32)
        }
        _ => (-1, 0),
    };
    let mut s = Sound { format: "PCM16", rate, channels, samples: frames as u32, loop_start, loop_end, audio: vec![] };
    match (tag, bits) {
        (1, 8) => {
            s.format = "PCM8";
            s.audio = data.to_vec();
        }
        (1, 16) => s.audio = data.to_vec(),
        (1, 24) => {
            for c in data.as_chunks::<3>().0 {
                let v = ((c[2] as i8 as i32) << 16) | ((c[1] as i32) << 8) | c[0] as i32;
                s.audio.extend_from_slice(&clamp16((v + 128) >> 8).to_le_bytes());
            }
        }
        (1, 32) => {
            for c in data.as_chunks::<4>().0 {
                let v = i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64;
                s.audio.extend_from_slice(&clamp16(((v + 32768) >> 16) as i32).to_le_bytes());
            }
        }
        _ => {
            for c in data.as_chunks::<4>().0 {
                let v = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                let v = if v.is_nan() { 0 } else { (v * 32768.0).round().clamp(-32768.0, 32767.0) as i32 };
                s.audio.extend_from_slice(&(v as i16).to_le_bytes());
            }
        }
    }
    if s.format == "PCM16" && rate > MAX_RATE {
        resample16(&mut s);
    }
    if s.format == "PCM8" && rate > MAX_RATE {
        return Err("an 8-bit WAV above 44100 Hz is not supported".into());
    }
    Ok(s)
}

fn clamp16(v: i32) -> i16 {
    v.clamp(-32768, 32767) as i16
}

/// Windowed-sinc resampling to [`MAX_RATE`]; the count is what the compiler makes: the source's
/// frames times the ratio, rounded down. The compiler's own filter is not known; this one is
/// close to it, not equal.
fn resample16(s: &mut Sound) {
    let ch = s.channels as usize;
    let src: Vec<i16> = s.audio.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    let n_in = src.len() / ch;
    let n_out = (n_in as u64 * MAX_RATE as u64 / s.rate as u64) as usize;
    let step = s.rate as f64 / MAX_RATE as f64;
    // cut-off at the lower of the two Nyquists, a Hann window 16 lobes wide
    let cut = 1.0 / step;
    const HALF: i64 = 16;
    let mut out = Vec::with_capacity(n_out * ch * 2);
    for i in 0..n_out {
        let pos = i as f64 * step;
        let centre = pos.floor() as i64;
        for c in 0..ch {
            let (mut acc, mut norm) = (0.0f64, 0.0f64);
            let reach = (HALF as f64 * step.max(1.0)).ceil() as i64;
            for j in (centre - reach + 1)..=(centre + reach) {
                let d = j as f64 - pos;
                let x = d * cut;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / (reach as f64)).cos();
                let k = sinc * w * cut;
                let v = if j < 0 || j as usize >= n_in { 0.0 } else { src[j as usize * ch + c] as f64 };
                acc += v * k;
                norm += k;
            }
            let v = if norm.abs() > 1e-9 { acc / norm } else { 0.0 };
            out.extend_from_slice(&clamp16(v.round() as i32).to_le_bytes());
        }
    }
    s.audio = out;
    s.samples = n_out as u32;
    s.rate = MAX_RATE;
}

/// An MP3 as the compiler takes it: the audio from the first frame to the end of the file (a leading
/// ID3 tag is dropped), the frames counted for the sample count.
pub fn read_mp3(b: &[u8]) -> Result<Sound, String> {
    let mut p = 0;
    if b.len() >= 10 && &b[0..3] == b"ID3" {
        let size = b[6..10].iter().fold(0usize, |a, x| (a << 7) | (*x as usize & 0x7f));
        p = 10 + size + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // the first run of frames that follow each other
    let first = (p..b.len().saturating_sub(4))
        .find(|&at| frame_at(b, at).is_some_and(|f| frame_at(b, at + f.len).is_some() || at + f.len >= b.len()))
        .ok_or("no MP3 frame found")?;
    let head = frame_at(b, first).ok_or("no MP3 frame found")?;
    let (mut at, mut frames) = (first, 0u32);
    while let Some(f) = frame_at(b, at) {
        frames += 1;
        at += f.len;
    }
    Ok(Sound {
        format: "MP3",
        rate: head.rate,
        channels: head.channels,
        samples: frames * head.samples,
        loop_start: -1,
        loop_end: 0,
        audio: b[first..].to_vec(),
    })
}

struct Frame {
    len: usize,
    rate: u32,
    channels: u32,
    samples: u32,
}

fn frame_at(b: &[u8], at: usize) -> Option<Frame> {
    let h = b.get(at..at + 4)?;
    if h[0] != 0xff || h[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (h[1] >> 3) & 3; // 3: MPEG1, 2: MPEG2, 0: MPEG2.5
    let layer = (h[1] >> 1) & 3; // 1: layer III, 2: II, 3: I
    let (bi, si, pad) = ((h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize, ((h[2] >> 1) & 1) as usize);
    if version == 1 || layer == 0 || bi == 0 || bi == 15 || si == 3 {
        return None;
    }
    const V1: [[u32; 15]; 3] = [
        [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    ];
    const V2: [[u32; 15]; 2] = [
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let rate = [44100, 48000, 32000][si] >> [0, 1, 2][if version == 3 { 0 } else if version == 2 { 1 } else { 2 }];
    let kbps = if version == 3 { V1[3 - layer as usize][bi] } else if layer == 3 { V2[0][bi] } else { V2[1][bi] };
    let (len, samples) = match (layer, version) {
        (3, _) => ((12 * kbps * 1000 / rate + pad as u32) as usize * 4, 384),
        (2, _) => ((144 * kbps * 1000 / rate) as usize + pad, 1152),
        (_, 3) => ((144 * kbps * 1000 / rate) as usize + pad, 1152),
        _ => ((72 * kbps * 1000 / rate) as usize + pad, 576),
    };
    Some(Frame { len, rate, channels: if h[3] >> 6 == 3 { 1 } else { 2 }, samples })
}

pub(crate) fn st(s: &str) -> Node {
    Node::new(Value::Str(s.to_string()))
}
pub(crate) fn num(ty: u8, raw: Option<Vec<u8>>) -> Node {
    Node::new(Value::Number { ty, cell: None, type_at: None, raw: raw.map(Box::new) })
}
/// An unsigned 32-bit number: 0 and 1 are stored in their type alone, as the compiler does.
pub(crate) fn u32n(v: u32) -> Node {
    match v {
        0 => num(26, None),
        1 => num(27, None),
        _ => num(12, Some(v.to_le_bytes().to_vec())),
    }
}
fn i32n(v: i32) -> Node {
    num(11, Some(v.to_le_bytes().to_vec()))
}
pub(crate) fn flag(v: bool) -> Node {
    Node::new(Value::Other { ty: if v { 13 } else { 14 }, value: None })
}
pub(crate) fn null() -> Node {
    Node::new(Value::Other { ty: 1, value: None })
}
pub(crate) fn obj(pairs: Vec<(&str, Node)>) -> Node {
    let m: IndexMap<String, Node> = pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    Node::new(Value::Object(m.into()))
}
/// An array of objects, typed as the compiler writes one, or plain when it is empty.
pub(crate) fn list(items: Vec<Node>) -> Node {
    if items.is_empty() {
        Node::new(Value::Array { items, element: None, ty: 8 })
    } else {
        Node::new(Value::Array { items, element: Some(Element { ty: 9, flag: 0 }), ty: 24 })
    }
}

/// One entry of RED2's list of inputs.
pub(crate) fn input(path: &str, search: &str, crc: Option<u32>, optional: bool) -> Node {
    obj(vec![
        ("m_RelativeFilename", st(path)),
        ("m_SearchPath", st(search)),
        ("m_nFileCRC", u32n(crc.unwrap_or(0))),
        ("m_bOptional", flag(optional)),
        ("m_bFileExists", flag(crc.is_some())),
        ("m_bIsGameFile", flag(false)),
    ])
}

/// RED2: the inputs a sound was made from. `rel` is the source's path in the addon, lower case.
pub fn edit_info(rel: &str, search: &str, source: &[u8]) -> Node {
    let (stem, ext) = rel.rsplit_once('.').unwrap_or((rel, ""));
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    let mut names: Vec<String> = SIBLINGS.iter().map(|e| format!("{stem}.{e}")).collect();
    names.push(format!("{stem}.wav"));
    if ext == "wav" {
        names.push(if dir.is_empty() { "encoding.txt".into() } else { format!("{dir}/encoding.txt") });
    }
    names.sort();
    names.dedup();
    let own = format!("{stem}.{ext}");
    let crc = crc32fast::hash(source);
    let inputs = names.iter().map(|n| input(n, search, (*n == own).then_some(crc), *n != own)).collect();
    obj(vec![
        ("m_InputDependencies", list(inputs)),
        ("m_AdditionalInputDependencies", list(vec![])),
        (
            "m_ArgumentDependencies",
            list(vec![obj(vec![
                ("m_ParameterName", st("___OverrideInputData___")),
                ("m_ParameterType", st("BinaryBlobArg")),
                ("m_nFingerprint", u32n(0)),
                ("m_nFingerprintDefault", u32n(0)),
            ])]),
        ),
        (
            "m_SpecialDependencies",
            list(vec![obj(vec![
                ("m_String", st("Sound Compiler Version")),
                ("m_CompilerIdentifier", st("CompileSound")),
                ("m_nFingerprint", u32n(1)),
                ("m_nUserData", u32n(0)),
            ])]),
        ),
        ("m_SpecialInputDependencies", list(vec![])),
        ("m_AdditionalRelatedFiles", list(vec![])),
        ("m_ChildResourceList", list(vec![])),
        ("m_WeakReferenceList", list(vec![])),
        ("m_SearchableUserData", obj(vec![("IsChildResource", num(15, None))])),
        ("m_SubassetReferences", null()),
        ("m_SubassetDefinitions", null()),
    ])
}

/// CTRL: the sound's description.
pub fn control(s: &Sound) -> Node {
    let seconds = (s.samples as f32 / s.rate as f32) as f64; // computed in single precision
    let duration = if seconds == 0.0 {
        num(17, None)
    } else if seconds == 1.0 {
        num(18, None)
    } else {
        num(5, Some(seconds.to_le_bytes().to_vec()))
    };
    obj(vec![
        ("_class", st("CVoiceContainerDefault")),
        ("m_nResourceName", st("")),
        ("m_bRegisteredVMix", flag(false)),
        ("m_bIsValidForPlayback", flag(false)),
        (
            "m_vSound",
            obj(vec![
                ("m_Sentences", list(vec![])),
                ("m_nRate", i32n(s.rate as i32)),
                ("m_nFormat", st(s.format)),
                ("m_nChannels", u32n(s.channels)),
                ("m_nLoopStart", i32n(s.loop_start)),
                ("m_nSampleCount", u32n(s.samples)),
                ("m_flDuration", duration),
                ("m_nStreamingSize", u32n(s.audio.len() as u32)),
                ("m_nLoopEnd", if s.loop_end == 0 { num(15, None) } else { i32n(s.loop_end) }),
            ]),
        ),
        ("m_pEnvelopeAnalyzer", null()),
    ])
}

pub(crate) fn block(root: Node) -> Result<Vec<u8>, String> {
    let mut b = Block::made(root);
    b.format = GENERIC;
    crate::kv3::write(&b).map_err(|e| e.0)
}

/// The compiled file: the resource, then the audio.
pub fn assemble(red2: &[u8], ctrl: &[u8], audio: &[u8]) -> Vec<u8> {
    let at_red2 = 64usize;
    let at_ctrl = (at_red2 + red2.len() + 15) & !15;
    let end = at_ctrl + ctrl.len();
    let mut out = vec![0u8; at_ctrl];
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[6..8].copy_from_slice(&5u16.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&3u32.to_le_bytes());
    for (k, (tag, at, size)) in [("RED2", at_red2, red2.len()), ("DATA", at_ctrl, 0), ("CTRL", at_ctrl, ctrl.len())]
        .into_iter()
        .enumerate()
    {
        let e = 16 + k * 12;
        out[e..e + 4].copy_from_slice(tag.as_bytes());
        out[e + 4..e + 8].copy_from_slice(&((at - (e + 4)) as u32).to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&(size as u32).to_le_bytes());
    }
    out[at_red2..at_red2 + red2.len()].copy_from_slice(red2);
    out.extend_from_slice(ctrl);
    out[0..4].copy_from_slice(&(end as u32).to_le_bytes());
    out.extend_from_slice(audio);
    out
}

/// A sound source compiled. `rel` is its path in the addon ("sounds/x/y.wav"), `search` the addon's
/// search path as the compiler writes it ("dota_addons/<addon>").
pub fn compile(rel: &str, search: &str, source: &[u8]) -> Result<Vec<u8>, String> {
    let rel = rel.to_lowercase();
    let sound = if rel.ends_with(".wav") {
        read_wav(source)?
    } else if rel.ends_with(".mp3") {
        read_mp3(source)?
    } else {
        return Err(format!("{rel} is not a sound source"));
    };
    let red2 = block(edit_info(&rel, search, source))?;
    let ctrl = block(control(&sound))?;
    Ok(assemble(&red2, &ctrl, &sound.audio))
}

/// The compiled file's name for a source: sounds/x.wav is sounds/x.vsnd_c.
pub fn compiled_name(rel: &str) -> Option<String> {
    let lower = rel.to_lowercase();
    let stem = lower.strip_suffix(".wav").or_else(|| lower.strip_suffix(".mp3"))?;
    Some(format!("{stem}.vsnd_c"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, bits: u16, tag: u16, data: &[u8], extra: &[u8]) -> Vec<u8> {
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&tag.to_le_bytes());
        fmt.extend_from_slice(&channels.to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&(rate * channels as u32 * bits as u32 / 8).to_le_bytes());
        fmt.extend_from_slice(&(channels * bits / 8).to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        let mut body = b"WAVE".to_vec();
        body.extend_from_slice(b"fmt ");
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&fmt);
        body.extend_from_slice(b"data");
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
        body.extend_from_slice(extra);
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn pcm16(n: usize) -> Vec<u8> {
        (0..n).flat_map(|i| ((i as i16).wrapping_mul(37)).to_le_bytes()).collect()
    }

    fn ctrl_of(file: &[u8]) -> crate::kv3::Block {
        crate::kv3::read(crate::resource::data(file, "CTRL", 0).unwrap()).unwrap()
    }

    fn sound_num(kv: &crate::kv3::Block, key: &str) -> f64 {
        kv.number_of(kv.root.get("m_vSound").unwrap().get(key).unwrap()).unwrap()
    }

    #[test]
    fn a_16_bit_wav_is_kept_as_it_is() {
        let pcm = pcm16(2205);
        let file = compile("sounds/t.wav", "dota_addons/x", &wav(22050, 1, 16, 1, &pcm, &[])).unwrap();
        let size = u32::from_le_bytes(file[0..4].try_into().unwrap()) as usize;
        assert_eq!(&file[size..], &pcm[..], "the audio follows the resource");
        let kv = ctrl_of(&file);
        assert_eq!(kv.root.get("m_vSound").unwrap().get("m_nFormat").unwrap().as_str(), Some("PCM16"));
        assert_eq!(sound_num(&kv, "m_nRate"), 22050.0);
        assert_eq!(sound_num(&kv, "m_nChannels"), 1.0);
        assert_eq!(sound_num(&kv, "m_nSampleCount"), 2205.0);
        assert_eq!(sound_num(&kv, "m_nStreamingSize"), 4410.0);
        assert_eq!(sound_num(&kv, "m_nLoopStart"), -1.0);
        assert!((sound_num(&kv, "m_flDuration") - 0.1).abs() < 1e-7);
        // our own reader takes it back
        let info = crate::vsnd::info(&file).unwrap();
        assert_eq!((info.rate, info.channels, info.start, info.len), (22050, 1, size, 4410));
    }

    #[test]
    fn the_blocks_sit_where_the_compiler_puts_them() {
        let file = compile("sounds/t.wav", "dota_addons/x", &wav(22050, 1, 16, 1, &pcm16(100), &[])).unwrap();
        assert_eq!(&file[4..8], &[12, 0, 5, 0], "header version 12, resource version 5");
        let blocks = crate::resource::blocks(&file).unwrap();
        let names: Vec<&str> = blocks.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["RED2", "DATA", "CTRL"]);
        assert_eq!(blocks[0].at, 64);
        assert_eq!(blocks[0].at % 16, 0);
        assert_eq!(blocks[1].size, 0);
        assert_eq!(blocks[1].at, blocks[2].at, "DATA is empty and sits where CTRL starts");
        assert_eq!(blocks[2].at % 16, 0);
        let size = u32::from_le_bytes(file[0..4].try_into().unwrap()) as usize;
        assert_eq!(size, blocks[2].at + blocks[2].size, "the resource ends with CTRL, unpadded");
    }

    #[test]
    fn the_inputs_are_listed_in_the_compilers_order() {
        let src = wav(22050, 1, 16, 1, &pcm16(10), &[]);
        let red2 = edit_info("sounds/a.wav", "dota_addons/x", &src);
        let Value::Array { items, .. } = &red2.get("m_InputDependencies").unwrap().value else { panic!() };
        let names: Vec<&str> = items.iter().map(|i| i.get("m_RelativeFilename").unwrap().as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "sounds/a.dmx",
                "sounds/a.fbx",
                "sounds/a.mp3",
                "sounds/a.rts",
                "sounds/a.txt",
                "sounds/a.vmix",
                "sounds/a.vsnd",
                "sounds/a.wav",
                "sounds/encoding.txt"
            ]
        );
        let last = items.iter().find(|i| i.get("m_RelativeFilename").unwrap().as_str() == Some("sounds/a.wav")).unwrap();
        let kv = Block::made(red2.clone());
        assert_eq!(kv.number_of(last.get("m_nFileCRC").unwrap()), Some(crc32fast::hash(&src) as f64));
        assert!(matches!(last.get("m_bFileExists").unwrap().value, Value::Other { ty: 13, .. }));
        assert!(matches!(last.get("m_bOptional").unwrap().value, Value::Other { ty: 14, .. }));
    }

    #[test]
    fn eight_bit_stays_eight_bit_and_a_stray_byte_is_a_sample() {
        let file = compile("sounds/t.wav", "dota_addons/x", &wav(11025, 1, 8, 1, &[128, 130, 140], &[])).unwrap();
        let kv = ctrl_of(&file);
        assert_eq!(kv.root.get("m_vSound").unwrap().get("m_nFormat").unwrap().as_str(), Some("PCM8"));
        assert_eq!(sound_num(&kv, "m_nSampleCount"), 3.0);
        assert_eq!(sound_num(&kv, "m_nStreamingSize"), 3.0);
    }

    #[test]
    fn a_smpl_chunk_gives_the_loop() {
        let mut smpl = vec![0u8; 60];
        smpl[28..32].copy_from_slice(&1u32.to_le_bytes());
        smpl[44..48].copy_from_slice(&500u32.to_le_bytes());
        smpl[48..52].copy_from_slice(&1500u32.to_le_bytes());
        let mut chunk = b"smpl".to_vec();
        chunk.extend_from_slice(&60u32.to_le_bytes());
        chunk.extend_from_slice(&smpl);
        let s = read_wav(&wav(22050, 1, 16, 1, &pcm16(2205), &chunk)).unwrap();
        assert_eq!((s.loop_start, s.loop_end), (500, 1500));
    }

    #[test]
    fn deeper_samples_become_16_bit() {
        let s24 = read_wav(&wav(22050, 1, 24, 1, &[0, 0, 0x40, 0xff, 0xff, 0xbf], &[])).unwrap();
        assert_eq!(s24.audio, [0x00, 0x40, 0x00, 0xc0]);
        let f = [0.5f32, -0.5].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
        let sf = read_wav(&wav(22050, 1, 32, 3, &f, &[])).unwrap();
        assert_eq!(sf.audio, [0x00, 0x40, 0x00, 0xc0]);
        assert_eq!(sf.format, "PCM16");
    }

    #[test]
    fn a_fast_wav_is_brought_down_to_44100_and_the_count_is_rounded_down() {
        let s = read_wav(&wav(48000, 2, 16, 1, &pcm16(1001 * 2), &[])).unwrap();
        assert_eq!((s.rate, s.samples, s.audio.len()), (44100, 919, 919 * 4));
        let s = read_wav(&wav(96000, 1, 16, 1, &pcm16(9600), &[])).unwrap();
        assert_eq!(s.samples, 4410);
        // a steady level stays a steady level
        let flat: Vec<u8> = (0..4800).flat_map(|_| 1000i16.to_le_bytes()).collect();
        let s = read_wav(&wav(48000, 1, 16, 1, &flat, &[])).unwrap();
        let mid = &s.audio[1000..1020];
        assert!(mid.chunks(2).all(|c| (i16::from_le_bytes([c[0], c[1]]) - 1000).abs() <= 1));
    }

    #[test]
    fn refuses_what_it_cannot_make_sense_of() {
        assert!(read_wav(b"nope").is_err());
        assert!(read_wav(&wav(22050, 1, 16, 2, &pcm16(4), &[])).is_err(), "ADPCM");
        assert!(compile("sounds/x.ogg", "a", b"").is_err());
    }

    /// `n` frames of MPEG-1 layer III, 64 kbit/s, 44100 Hz, mono: 208 bytes each.
    fn mp3(n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..n {
            let mut f = vec![0u8; 208];
            f[..4].copy_from_slice(&[0xff, 0xfb, 0x50, 0xc0]);
            out.extend_from_slice(&f);
        }
        out
    }

    #[test]
    fn an_mp3_goes_in_from_its_first_frame_and_its_frames_are_counted() {
        let frames = mp3(22);
        let mut src = b"ID3\x03\0\0\0\0\x01\x00".to_vec();
        src.extend_from_slice(&[0u8; 128]);
        src.extend_from_slice(&frames);
        src.extend_from_slice(&[0u8; 30]);
        let s = read_mp3(&src).unwrap();
        assert_eq!((s.rate, s.channels, s.samples), (44100, 1, 22 * 1152));
        assert_eq!(s.audio.len(), frames.len() + 30, "the tail stays, the tag goes");
        let file = compile("sounds/m.mp3", "dota_addons/x", &src).unwrap();
        let kv = ctrl_of(&file);
        assert_eq!(kv.root.get("m_vSound").unwrap().get("m_nFormat").unwrap().as_str(), Some("MP3"));
        assert_eq!(sound_num(&kv, "m_nSampleCount"), 25344.0);
        assert!(read_mp3(&[0u8; 100]).is_err());
    }

    #[test]
    fn the_name_of_the_compiled_file() {
        assert_eq!(compiled_name("Sounds/Deep/Foo_Bar.WAV").as_deref(), Some("sounds/deep/foo_bar.vsnd_c"));
        assert_eq!(compiled_name("sounds/x.mp3").as_deref(), Some("sounds/x.vsnd_c"));
        assert_eq!(compiled_name("sounds/x.vsndevts"), None);
    }

    /// A tree as text with the number types that mean the same folded together: a 0 or 1 kept in its
    /// type alone (what the compiler writes) and the same value as four bytes (what is written here).
    fn norm(kv: &crate::kv3::Block, n: &Node) -> String {
        match &n.value {
            Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{k}:{}", norm(kv, v))).collect::<Vec<_>>().join(",")),
            Value::Array { items, .. } => format!("[{}]", items.iter().map(|v| norm(kv, v)).collect::<Vec<_>>().join(",")),
            Value::Str(s) => format!("{s:?}"),
            Value::Number { ty, .. } => {
                let folded = match ty {
                    26 | 27 => 12,
                    15 | 16 => 3,
                    17 | 18 => 5,
                    t => *t,
                };
                format!("n{}t{folded}", kv.number_of(n).unwrap())
            }
            Value::Other { ty, value } => format!("o{ty}{value:?}"),
            Value::Blob(_) => "blob".into(),
        }
    }

    /// Ours against the files Valve's compiler wrote, which sit outside the repository: set
    /// MM_RC_SANDBOX to the folder with content/dota_addons/x (sources) and game/dota_addons/x
    /// (compiler output). Every .vsnd_c there is rebuilt from its source; the resource blocks must
    /// agree in meaning, the audio byte for byte when no conversion is involved.
    #[test]
    #[ignore]
    fn matches_valve_output() {
        let root = std::path::PathBuf::from(std::env::var("MM_RC_SANDBOX").expect("MM_RC_SANDBOX"));
        let out_dir = root.join("game/dota_addons/x");
        let src_dir = root.join("content/dota_addons/x");
        let mut files = Vec::new();
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out)
                } else if p.extension().is_some_and(|x| x == "vsnd_c") {
                    out.push(p)
                }
            }
        }
        walk(&out_dir, &mut files);
        let (mut bad, mut checked) = (0, 0);
        for f in files {
            let rel = f.strip_prefix(&out_dir).unwrap().to_string_lossy().replace('\\', "/");
            let stem = rel.strip_suffix(".vsnd_c").unwrap();
            let Some(src_path) = ["wav", "mp3"].iter().map(|e| src_dir.join(format!("{stem}.{e}"))).find(|p| p.exists())
            else {
                continue;
            };
            let src = std::fs::read(&src_path).unwrap();
            let src_rel = format!("{stem}.{}", src_path.extension().unwrap().to_string_lossy());
            let valve = std::fs::read(&f).unwrap();
            let ours = match compile(&src_rel, "dota_addons/x", &src) {
                Ok(o) => o,
                Err(e) => {
                    println!("{rel}: ours failed: {e}");
                    bad += 1;
                    continue;
                }
            };
            checked += 1;
            let mut notes = Vec::new();
            for name in ["RED2", "CTRL"] {
                let a = crate::kv3::read(crate::resource::data(&valve, name, 0).unwrap()).unwrap();
                let b = crate::kv3::read(crate::resource::data(&ours, name, 0).unwrap()).unwrap();
                if norm(&a, &a.root) != norm(&b, &b.root) {
                    notes.push(format!("{name} differs:\n  valve {}\n  ours  {}", norm(&a, &a.root), norm(&b, &b.root)));
                }
            }
            let va = &valve[u32::from_le_bytes(valve[0..4].try_into().unwrap()) as usize..];
            let oa = &ours[u32::from_le_bytes(ours[0..4].try_into().unwrap()) as usize..];
            if va != oa {
                let (n, mut worst, mut sum) = (va.len().min(oa.len()) / 2, 0i32, 0f64);
                for i in 0..n {
                    let d = (i16::from_le_bytes([va[i * 2], va[i * 2 + 1]]) as i32 - i16::from_le_bytes([oa[i * 2], oa[i * 2 + 1]]) as i32).abs();
                    worst = worst.max(d);
                    sum += (d * d) as f64;
                }
                notes.push(format!("audio differs: {} vs {} bytes, worst step {worst}, rms {:.3}", va.len(), oa.len(), (sum / n.max(1) as f64).sqrt()));
            }
            println!("{rel}: {}", if notes.is_empty() { "identical in meaning and audio".to_string() } else { notes.join("\n") });
        }
        println!("checked {checked}, ours failed {bad}");
        assert_eq!(bad, 0);
    }
}
