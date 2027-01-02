//! The app's own compiler: the sources a compile job stages, compiled without Valve's
//! resourcecompiler or the Workshop Tools. Sounds (.wav, .mp3) become .vsnd_c, sound events
//! (.vsndevts) and particles (.vpcf) their KV3 resources, a hero-shader material (.vmat) the
//! textures it names, a Panorama style the pictures it names. A job with a source of a kind not
//! known here is refused whole, and the caller falls back to Valve's compiler where it has one.

use std::collections::HashMap;

use crate::kv3::{Node, Value};
use crate::resource_compiler::{compiled_of, CompileJob};
use crate::vpk::Entry;
use crate::vsnd_build::{block, input, list, null, num, obj, st, u32n};
use crate::vtex_build::{Format, Options};

/// Whether every source this job compiles is one the app compiles itself.
pub fn knows(job: &CompileJob) -> bool {
    job.compile.iter().all(|rel| kind(rel).is_some())
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Sound,
    Events,
    Kv3,
    Material,
    Style,
    Script,
    Layout,
    Picture,
}

fn kind(rel: &str) -> Option<Kind> {
    let l = rel.to_lowercase();
    let ext = l.rsplit_once('.').map(|(_, e)| e)?;
    Some(match ext {
        "wav" | "mp3" => Kind::Sound,
        "vsndevts" => Kind::Events,
        "vpcf" => Kind::Kv3,
        "vmat" => Kind::Material,
        "css" if l.starts_with("panorama/") => Kind::Style,
        "js" if l.starts_with("panorama/") => Kind::Script,
        "xml" if l.starts_with("panorama/") => Kind::Layout,
        "png" | "tga" | "jpg" | "jpeg" if l.starts_with("panorama/images/") => Kind::Picture,
        _ => return None,
    })
}

/// The job compiled: the files it made, at their paths, as Valve's compiler would name them.
pub fn compile(job: &CompileJob, log: &mut dyn FnMut(String)) -> Result<Vec<Entry>, String> {
    let started = std::time::Instant::now();
    let search = format!("dota_addons/d2mm_{}", job.id);
    let files: HashMap<String, &[u8]> =
        job.files.iter().map(|f| (f.path.to_lowercase(), f.data.as_slice())).collect();
    // the sounds first: an event's length is its longest sound's
    let mut durations: HashMap<String, f32> = HashMap::new();
    let mut out: Vec<Entry> = Vec::new();
    let made = |path: String, data: Vec<u8>, out: &mut Vec<Entry>| {
        if !out.iter().any(|e| e.path() == path) {
            out.push(crate::vpk::entry_at(&path, data.into()));
        }
    };
    let mut order: Vec<&String> = job.compile.iter().collect();
    order.sort_by_key(|r| kind(r) != Some(Kind::Sound));
    for rel in order {
        let k = kind(rel).ok_or_else(|| format!("{rel}: the app does not compile this kind of file itself"))?;
        let data = get(&files, rel)?;
        match k {
            Kind::Sound => {
                let lower = rel.to_lowercase();
                let sound = if lower.ends_with(".wav") {
                    crate::vsnd_build::read_wav(data)?
                } else {
                    crate::vsnd_build::read_mp3(data)?
                };
                if sound.rate > 0 {
                    let stem = &lower[..lower.len() - 4];
                    durations.insert(format!("{stem}.vsnd"), sound.samples as f32 / sound.rate as f32);
                }
                made(compiled_of(rel), crate::vsnd_build::compile(rel, &search, data)?, &mut out);
            }
            Kind::Events => {
                let text = String::from_utf8_lossy(data);
                made(compiled_of(rel), events(rel, &search, &text, data, &durations)?, &mut out);
            }
            Kind::Kv3 => {
                let text = String::from_utf8_lossy(data);
                made(compiled_of(rel), kv3_resource(rel, &search, &text, data)?, &mut out);
            }
            Kind::Material => {
                for (path, bytes) in material(rel, &search, &String::from_utf8_lossy(data), &files)? {
                    made(path, bytes, &mut out);
                }
            }
            Kind::Style => {
                let css = String::from_utf8_lossy(data).into_owned();
                for pic in crate::panorama_files::css_images(&css) {
                    // the style names the compiled picture; its source is the PNG beside the style
                    let stem = pic.strip_suffix("_png.vtex").unwrap_or(&pic);
                    let png = format!("{stem}.png");
                    if let Ok(p) = get(&files, &png) {
                        made(format!("{pic}_c"), picture(&png, &search, p)?, &mut out);
                    }
                }
                made(compiled_of(rel), style(rel, &search, &css, &out)?, &mut out);
            }
            Kind::Script => made(compiled_of(rel), script(rel, &search, data)?, &mut out),
            Kind::Layout => made(compiled_of(rel), layout(rel, &search, data, &out)?, &mut out),
            Kind::Picture => {
                let stem = rel.rsplit_once('.').map_or(rel.as_str(), |(s, _)| s);
                made(format!("{stem}_png.vtex_c"), picture(rel, &search, data)?, &mut out);
            }
        }
    }
    log(format!(
        "own compiler: {} with {} file(s) in {} ms",
        job.id,
        out.len(),
        started.elapsed().as_millis()
    ));
    Ok(out)
}

/// A staged source by its path.
fn get<'a>(files: &HashMap<String, &'a [u8]>, rel: &str) -> Result<&'a [u8], String> {
    files.get(&rel.to_lowercase()).copied().ok_or_else(|| format!("{rel} is to be compiled and is not among the sources"))
}

/// What the game checks a compiled file against: the compiler's name for a version, its
/// identifier, the version (fingerprint) and its user data, as Valve's compiler writes them.
type Special = (&'static str, &'static str, u32, u32);

const PARTICLE: [Special; 2] =
    [("KV3 Compiler Version", "CompileParticle", 2, 0), ("Particle Compiler Version", "CompileParticle", 2, 0)];
const SOUND_EVENTS: [Special; 2] = [
    ("Sound Event Script Fingerprint", "CompileSoundEventScript", 0, 0),
    ("Sound Event Script Version", "CompileSoundEventScript", 11, 0),
];
const LAYOUT: [Special; 2] = [
    ("Panorama Layout Compiler Version", "CompilePanorama", 16, 0),
    ("Panorama Preprocessor Presence/Version", "CompilePanorama", 0, 0),
];
const SCRIPT: [Special; 2] = [
    ("JavaScript Compiler Version", "CompileJavaScript", 4, 0),
    ("Panorama Preprocessor Presence/Version", "CompileJavaScript", 0, 0),
];
const STYLE: [Special; 6] = [
    ("Panorama Preprocessor Presence/Version", "CompilePanorama", 0, 0),
    ("Panorama Style Compiler Version", "CompilePanorama", 11, 0),
    ("Texture Compiler Version", "CompileTexture", 11, 0),
    ("Texture Compiler Version Image Dilate Color", "CompileTexture", 1, 0),
    ("Texture Compiler Version Mip None", "CompileTexture", 1, 0),
    ("Texture Encode Quality", "CompileTexture", 1, 3),
];

fn strings(items: &[String]) -> Node {
    Node::new(Value::Array { items: items.iter().map(|s| st(s)).collect(), element: None, ty: 8 })
}

/// RED2 of a compiled file: the source it was made from, what the game checks its version
/// against, the pictures compiled with it, and the names it defines (a sound event script's events).
fn edit_info(
    rel: &str,
    search: &str,
    source: &[u8],
    specials: &[Special],
    children: &[String],
    subassets: Option<Node>,
) -> Node {
    let special = specials
        .iter()
        .map(|(s, id, v, u)| {
            obj(vec![("m_String", st(s)), ("m_CompilerIdentifier", st(id)), ("m_nFingerprint", u32n(*v)), ("m_nUserData", u32n(*u))])
        })
        .collect();
    obj(vec![
        ("m_InputDependencies", list(vec![input(&rel.to_lowercase(), search, Some(crc32fast::hash(source)), false)])),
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
        ("m_SpecialDependencies", list(special)),
        ("m_SpecialInputDependencies", list(vec![])),
        ("m_AdditionalRelatedFiles", list(vec![])),
        ("m_ChildResourceList", strings(children)),
        ("m_WeakReferenceList", strings(children)),
        ("m_SearchableUserData", obj(vec![("IsChildResource", num(15, None))])),
        ("m_SubassetReferences", null()),
        ("m_SubassetDefinitions", subassets.unwrap_or_else(null)),
    ])
}

/// A resource file of these blocks: the header with the version of its kind (the game refuses
/// a file whose version is not the one it reads), the block table, each block at 16 bytes.
fn resource(version: u16, blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let table = 16;
    let mut out = vec![0u8; table + blocks.len() * 12];
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[6..8].copy_from_slice(&version.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&(blocks.len() as u32).to_le_bytes());
    for (k, (name, bytes)) in blocks.iter().enumerate() {
        out.resize((out.len() + 15) & !15, 0);
        let e = table + k * 12;
        let at = out.len();
        out[e..e + 4].copy_from_slice(&name.as_bytes()[..4]);
        out[e + 4..e + 8].copy_from_slice(&((at - (e + 4)) as u32).to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    let len = out.len() as u32;
    out[0..4].copy_from_slice(&len.to_le_bytes());
    out
}

/// RERL: the resources a file names, each with its id.
fn references(names: &[String]) -> Vec<u8> {
    let mut entries = vec![0u8; names.len() * 16];
    let mut text = Vec::new();
    let mut at = 8 + entries.len();
    for (k, n) in names.iter().enumerate() {
        let e = k * 16;
        entries[e..e + 8].copy_from_slice(&crate::resource::resource_id(n).to_le_bytes());
        entries[e + 8..e + 12].copy_from_slice(&((at - (8 + e + 8)) as u32).to_le_bytes());
        text.extend_from_slice(n.as_bytes());
        text.push(0);
        at += n.len() + 1;
    }
    let mut b = 8u32.to_le_bytes().to_vec();
    b.extend_from_slice(&(names.len() as u32).to_le_bytes());
    b.extend_from_slice(&entries);
    b.extend_from_slice(&text);
    b
}

/// A KV3 source compiled: RED2, the references its resource strings name, and DATA.
fn kv3_resource(rel: &str, search: &str, text: &str, source: &[u8]) -> Result<Vec<u8>, String> {
    let root = crate::kv3_text::parse(text)?;
    let mut names = Vec::new();
    crate::kv3_text::resources(&root, &mut names);
    // a file naming itself does not list itself, as Valve's compiler writes it
    names.retain(|n| !n.eq_ignore_ascii_case(rel));
    let mut b = crate::kv3::Block::made(root);
    b.format = crate::kv3_text::format_of(text).unwrap_or(crate::kv3_text::GENERIC);
    let data = crate::kv3::write(&b).map_err(|e| e.0)?;
    let red2 = block(edit_info(rel, search, source, &PARTICLE, &[], None))?;
    let mut blocks = vec![("RED2", red2)];
    if !names.is_empty() {
        blocks.push(("RERL", references(&names)));
    }
    blocks.push(("DATA", data));
    Ok(resource(1, &blocks))
}

/// Sound events compiled: the text as it is, each event with `vsnd_duration`, its longest sound
/// compiled in this job (an event of the game's sounds keeps the length it has).
fn events(
    rel: &str,
    search: &str,
    text: &str,
    source: &[u8],
    durations: &HashMap<String, f32>,
) -> Result<Vec<u8>, String> {
    let mut root = crate::kv3_text::parse(text)?;
    if let Value::Object(evs) = &mut root.value {
        for ev in evs.values_mut() {
            let Value::Object(m) = &mut ev.value else { continue };
            let mut longest: Option<f32> = None;
            for (k, v) in m.iter() {
                if !k.starts_with("vsnd_files") {
                    continue;
                }
                let names: Vec<&str> = match &v.value {
                    Value::Str(s) => vec![s.as_str()],
                    Value::Array { items, .. } => items.iter().filter_map(|n| n.as_str()).collect(),
                    _ => vec![],
                };
                for n in names {
                    if let Some(d) = durations.get(&n.to_lowercase()) {
                        longest = Some(longest.map_or(*d, |l| l.max(*d)));
                    }
                }
            }
            if let Some(d) = longest {
                m.insert("vsnd_duration".into(), crate::kv3_text::double(d as f64));
            }
        }
    }
    let names: Vec<String> = match &root.value {
        Value::Object(m) => m.keys().cloned().collect(),
        _ => vec![],
    };
    let mut b = crate::kv3::Block::made(root);
    b.format = crate::kv3_text::GENERIC;
    let data = crate::kv3::write(&b).map_err(|e| e.0)?;
    let defined = obj(vec![("soundevent", strings(&names))]);
    let red2 = block(edit_info(rel, search, source, &SOUND_EVENTS, &[], Some(defined)))?;
    Ok(resource(1, &[("RED2", red2), ("DATA", data)]))
}

/// The textures a material names, as Valve's compiler makes them for it: each picture compiled
/// as `<its stem>_png_<hash>.vtex_c`; the four masks of a hero material packed, channel by
/// channel, into one named after the first. The material itself stays out (the app never keeps it).
fn material(
    rel: &str,
    search: &str,
    text: &str,
    files: &HashMap<String, &[u8]>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut pics: Vec<(String, String)> = Vec::new();
    let mut masks = false;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, rest)) = line.split_once(char::is_whitespace) else { continue };
        let value = rest.trim().trim_matches('"');
        if key.starts_with("F_MASKS_") && value != "0" {
            masks = true;
        }
        if key.starts_with("Texture") && value.to_lowercase().ends_with(".png") {
            pics.push((key.to_string(), value.to_string()));
        }
    }
    if pics.is_empty() {
        return Err(format!("{rel}: a material with no picture to compile"));
    }
    let child = |png: &str, bytes: &[u8]| {
        let stem = png.strip_suffix(".png").unwrap_or(png).to_lowercase();
        format!("{stem}_png_{:08x}.vtex_c", crc32fast::hash(bytes))
    };
    let mut out = Vec::new();
    if masks {
        // every mask picture one channel of the packed texture, in the order the material names them
        let first = &pics[0].1;
        let mut packed: Option<(Vec<u8>, u32, u32)> = None;
        for (ch, (_, png)) in pics.iter().enumerate().take(4) {
            let (px, w, h) = crate::png_paint::decode_rgba(get(files, png)?)?;
            let p = packed.get_or_insert_with(|| {
                let mut v = vec![0u8; (w * h * 4) as usize];
                v.chunks_mut(4).for_each(|c| c[3] = 255);
                (v, w, h)
            });
            if (p.1, p.2) != (w, h) {
                return Err(format!("{rel}: its masks are not all one size"));
            }
            for (d, s) in p.0.chunks_mut(4).zip(px.chunks(4)) {
                d[ch] = s[0];
            }
        }
        let (px, w, h) = packed.unwrap_or_default();
        let png = crate::png_paint::encode_rgba(&px, w, h)?;
        let o = options(&px, w, h, true);
        out.push((child(first, &png), crate::vtex_build::compile_rgba(first, search, &png, &px, w as usize, h as usize, &o)?));
    } else {
        for (_, png) in &pics {
            let bytes = get(files, png)?;
            let (px, w, h) = crate::png_paint::decode_rgba(bytes)?;
            let o = options(&px, w, h, false);
            out.push((child(png, bytes), crate::vtex_build::compile_rgba(png, search, bytes, &px, w as usize, h as usize, &o)?));
        }
    }
    Ok(out)
}

/// How a material's picture is stored: block-compressed with the whole mip chain, DXT1 when it
/// is all opaque, DXT5 when it has alpha or is a mask; mips only where the sides allow them.
fn options(px: &[u8], w: u32, h: u32, mask: bool) -> Options {
    let opaque = px.chunks(4).all(|c| c[3] == 255);
    let mips = w.is_power_of_two() && h.is_power_of_two() && w >= 4 && h >= 4;
    let format = if !mips && (!w.is_multiple_of(4) || !h.is_multiple_of(4)) {
        Format::Rgba8888
    } else if opaque && !mask {
        Format::Dxt1
    } else {
        Format::Dxt5
    };
    Options { format, mips, no_lod: !mips }
}

/// A Panorama picture: as it is, one level, as the compiler stores the UI's pictures.
fn picture(rel: &str, search: &str, png: &[u8]) -> Result<Vec<u8>, String> {
    let o = Options { format: Format::Rgba8888, mips: false, no_lod: true };
    crate::vtex_build::compile(rel, search, png, &o)
}

/// A Panorama style: the CRC of its text, the pictures it names with their sizes and CRCs (from
/// the ones compiled beside it; a game picture it names is listed without them), then the text.
fn style(rel: &str, search: &str, css: &str, made: &[Entry]) -> Result<Vec<u8>, String> {
    let body = css.as_bytes();
    let pics = crate::panorama_files::css_images(css);
    let mut data = crate::vpk::crc32(body).to_le_bytes().to_vec();
    data.extend_from_slice(&(pics.len() as u16).to_le_bytes());
    let mut names = Vec::new();
    for p in &pics {
        let compiled = made.iter().find(|e| e.path() == format!("{p}_c"));
        let (w, h) = compiled
            .and_then(|e| crate::panorama_files::texture_size(&e.data).ok())
            .unwrap_or((0, 0));
        let crc = compiled.map_or(0, |e| crate::vpk::crc32(&e.data));
        data.extend_from_slice(p.as_bytes());
        data.push(0);
        data.extend_from_slice(&w.to_le_bytes());
        data.extend_from_slice(&h.to_le_bytes());
        data.extend_from_slice(&crc.to_le_bytes());
        names.push(p.clone());
    }
    data.extend_from_slice(body);
    let red2 = block(edit_info(rel, search, body, &STYLE, &names, None))?;
    let mut blocks = vec![("RED2", red2)];
    if !names.is_empty() {
        blocks.push(("RERL", references(&names)));
    }
    blocks.push(("DATA", data));
    // version 3: the one that lists a CRC a picture
    Ok(resource(3, &blocks))
}

/// A Panorama layout: its parsed tree (LaCo), the pictures it names (RERL, and in DATA with
/// their sizes when they were compiled beside it), version 3.
pub(crate) fn layout(rel: &str, search: &str, source: &[u8], made: &[Entry]) -> Result<Vec<u8>, String> {
    let text = String::from_utf8_lossy(source);
    let (tree, refs) = crate::panorama_layout::tree(&crate::panorama_layout::parse_xml(&text)?)?;
    let mut b = crate::kv3::Block::made(tree);
    b.format = crate::kv3_text::GENERIC;
    let laco = crate::kv3::write(&b).map_err(|e| e.0)?;
    let pics: Vec<String> = refs.iter().filter(|r| r.ends_with(".vtex") || r.ends_with(".vsvg")).cloned().collect();
    let mut data = crate::vpk::crc32(source).to_le_bytes().to_vec();
    data.extend_from_slice(&(pics.len() as u16).to_le_bytes());
    for p in &pics {
        let compiled = made.iter().find(|e| e.path() == format!("{p}_c"));
        let (w, h) = compiled.and_then(|e| crate::panorama_files::texture_size(&e.data).ok()).unwrap_or((0, 0));
        data.extend_from_slice(p.as_bytes());
        data.push(0);
        data.extend_from_slice(&w.to_le_bytes());
        data.extend_from_slice(&h.to_le_bytes());
        data.extend_from_slice(&compiled.map_or(0, |e| crate::vpk::crc32(&e.data)).to_le_bytes());
    }
    let red2 = block(edit_info(rel, search, source, &LAYOUT, &[], None))?;
    let mut blocks = vec![];
    // RERL lists the pictures the game loads as textures; a vector one only in DATA
    let textures: Vec<String> = pics.iter().filter(|p| p.ends_with(".vtex")).cloned().collect();
    if !textures.is_empty() {
        blocks.push(("RERL", references(&textures)));
    }
    blocks.push(("RED2", red2));
    blocks.push(("DATA", data));
    blocks.push(("LaCo", laco));
    Ok(resource(3, &blocks))
}

/// A Panorama script: its text as DATA, version 4, as the game's own are stored now.
fn script(rel: &str, search: &str, text: &[u8]) -> Result<Vec<u8>, String> {
    let red2 = block(edit_info(rel, search, text, &SCRIPT, &[], None))?;
    Ok(resource(4, &[("RED2", red2), ("DATA", text.to_vec())]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_compiler::SourceFile;

    fn wav(seconds: f32) -> Vec<u8> {
        let rate = 44100u32;
        let n = (rate as f32 * seconds) as usize;
        let mut data = Vec::new();
        for i in 0..n {
            data.extend_from_slice(&(((i as f32 * 0.05).sin() * 8000.0) as i16).to_le_bytes());
        }
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        b
    }

    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i % 13) as u8 * 9, 40, alpha]).collect();
        crate::png_paint::encode_rgba(&px, w, h).unwrap()
    }

    #[test]
    fn a_sound_and_its_events_compile_with_the_events_length() {
        let ev = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tHero.Spell = {\n\t\ttype = \"dota_src1_3d\"\n\t\tvsnd_files = [\n\t\t\t\"sounds/x/a.vsnd\",\n\t\t\t\"sounds/x/b.vsnd\",\n\t\t]\n\t}\n}\n";
        let job = CompileJob {
            id: "snd_test".into(),
            files: vec![
                SourceFile { path: "sounds/x/a.wav".into(), data: wav(0.25) },
                SourceFile { path: "sounds/x/b.wav".into(), data: wav(0.5) },
                SourceFile { path: "soundevents/x.vsndevts".into(), data: ev.as_bytes().to_vec() },
            ],
            compile: vec!["soundevents/x.vsndevts".into(), "sounds/x/a.wav".into(), "sounds/x/b.wav".into()],
        };
        assert!(knows(&job));
        let out = compile(&job, &mut |_| {}).unwrap();
        let paths: Vec<String> = out.iter().map(|e| e.path()).collect();
        assert_eq!(paths, ["sounds/x/a.vsnd_c", "sounds/x/b.vsnd_c", "soundevents/x.vsndevts_c"]);
        let kv = crate::kv3::read(crate::resource::data_block(&out[2].data).unwrap()).unwrap();
        let e = kv.root.get("Hero.Spell").unwrap();
        let d = kv.number_of(e.get("vsnd_duration").unwrap()).unwrap();
        assert!((d - 0.5).abs() < 0.001, "the longest sound's length, got {d}");
        assert_eq!(e.get("vsnd_files").unwrap().items().len(), 2);
    }

    #[test]
    fn a_hero_material_gives_its_colour_and_its_packed_masks() {
        let colour = "Layer0\n{\n\tshader \"hero.vfx\"\n\tTextureColor \"materials/d2mm_paint/t0.png\"\n}\n";
        let masks = "Layer0\n{\n\tshader \"hero.vfx\"\n\tF_MASKS_1 1\n\tTextureDetailMask \"materials/d2mm_paint/m0_detail.png\"\n\tTextureDiffuseWarpMask \"materials/d2mm_paint/m0_warp.png\"\n\tTextureMetalnessMask \"materials/d2mm_paint/m0_metal.png\"\n\tTextureSelfIllumMask \"materials/d2mm_paint/m0_illum.png\"\n}\n";
        let mut files = vec![
            SourceFile { path: "materials/d2mm_paint/t0.png".into(), data: png(64, 32, 255) },
            SourceFile { path: "materials/d2mm_paint/t0.vmat".into(), data: colour.into() },
            SourceFile { path: "materials/d2mm_paint/m0.vmat".into(), data: masks.into() },
        ];
        for s in ["detail", "warp", "metal", "illum"] {
            files.push(SourceFile { path: format!("materials/d2mm_paint/m0_{s}.png"), data: png(16, 16, 255) });
        }
        let job = CompileJob {
            id: "hero_paint".into(),
            files,
            compile: vec!["materials/d2mm_paint/t0.vmat".into(), "materials/d2mm_paint/m0.vmat".into()],
        };
        let out = compile(&job, &mut |_| {}).unwrap();
        let own = regex::Regex::new(r"^materials/d2mm_paint/(t\d+)_png_[0-9a-f]+\.vtex_c$").unwrap();
        let mask = regex::Regex::new(r"^materials/d2mm_paint/(m\d+_(?:detail|spec))_png_[0-9a-f]+\.vtex_c$").unwrap();
        assert_eq!(out.len(), 2);
        assert!(own.is_match(&out[0].path()), "{}", out[0].path());
        assert!(mask.is_match(&out[1].path()), "{}", out[1].path());
        let (px, w, h) = crate::png_paint::decode_rgba(&crate::vtex_decode::png_of(&out[0].data).unwrap()).unwrap();
        assert_eq!((w, h), (64, 32));
        assert!(px.len() == 64 * 32 * 4);
    }

    #[test]
    fn a_panorama_style_brings_its_pictures() {
        let css = ".p0 { background-image: url(\"file://{images}/heroes/x.png\"); }";
        let job = CompileJob {
            id: "hero_paint".into(),
            files: vec![
                SourceFile { path: "panorama/images/heroes/x.png".into(), data: png(32, 16, 200) },
                SourceFile { path: "panorama/styles/d2mm_hero_paint.css".into(), data: css.into() },
            ],
            compile: vec!["panorama/styles/d2mm_hero_paint.css".into()],
        };
        let out = compile(&job, &mut |_| {}).unwrap();
        let paths: Vec<String> = out.iter().map(|e| e.path()).collect();
        assert_eq!(paths, ["panorama/images/heroes/x_png.vtex_c", "panorama/styles/d2mm_hero_paint.vcss_c"]);
        let (images, text) = crate::panorama_files::read_style(&out[1].data).unwrap();
        assert_eq!(images[0].path, "panorama/images/heroes/x_png.vtex");
        assert_eq!((images[0].width, images[0].height), (32, 16));
        assert_eq!(text, css);
    }

    #[test]
    fn a_particle_lists_what_it_names() {
        let vpcf = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:vpcf36:version{d15c9157-10e0-47bc-9333-1ac81da07b8d} -->\n{\n\t_class = \"CParticleSystemDefinition\"\n\tm_Renderers = [\n\t\t{\n\t\t\t_class = \"C_OP_RenderSprites\"\n\t\t\tm_hTexture = resource:\"materials/particle/x.vtex\"\n\t\t},\n\t]\n}\n";
        let job = CompileJob {
            id: "fx".into(),
            files: vec![SourceFile { path: "particles/x.vpcf".into(), data: vpcf.into() }],
            compile: vec!["particles/x.vpcf".into()],
        };
        let out = compile(&job, &mut |_| {}).unwrap();
        assert_eq!(out[0].path(), "particles/x.vpcf_c");
        assert_eq!(crate::resource::references(&out[0].data).unwrap(), ["materials/particle/x.vtex"]);
        let kv = crate::kv3::read(crate::resource::data_block(&out[0].data).unwrap()).unwrap();
        assert_eq!(kv.root.get("_class").and_then(|n| n.as_str()), Some("CParticleSystemDefinition"));
    }

    #[test]
    fn a_job_with_a_model_is_left_to_valve() {
        let job = CompileJob { id: "m".into(), files: vec![], compile: vec!["models/x.vmdl".into()] };
        assert!(!knows(&job));
    }
}

#[cfg(test)]
mod in_the_game {
    use super::*;

    /// Every KV3 resource of the game (MM_TEST_GAME, its `game` folder) of the kinds in
    /// MM_TEST_EXT (default vpcf_c,vsndevts_c), written as text, compiled again here, and compared:
    /// the same tree as text, and the same references.
    #[test]
    #[ignore = "reads the whole game, run by hand"]
    fn the_games_kv3_resources_compile_back_the_same() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let exts = std::env::var("MM_TEST_EXT").unwrap_or("vpcf_c,vsndevts_c".into());
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let paths: Vec<String> = pak
            .paths()
            .filter(|p| exts.split(',').any(|e| p.ends_with(&format!(".{e}"))))
            .map(String::from)
            .collect();
        let (mut same, mut text_differs, mut refs_differ, mut failed) = (0, 0, 0, 0);
        let started = std::time::Instant::now();
        for p in &paths {
            let Some(file) = pak.read(p).ok().flatten() else { continue };
            let Ok(data) = crate::resource::data_block(&file) else { continue };
            let Ok(kv) = crate::kv3::read(data) else { continue };
            let text = crate::kv3_text::to_text(&kv);
            let src = &p[..p.len() - 2];
            let made = match kv3_resource(src, "dota_addons/x", &text, text.as_bytes()) {
                Ok(m) => m,
                Err(e) => {
                    failed += 1;
                    if failed <= 5 {
                        println!("{p}: {e}");
                    }
                    continue;
                }
            };
            let back = crate::kv3::read(crate::resource::data_block(&made).unwrap()).unwrap();
            let mut ok = true;
            if crate::kv3_text::to_text(&back) != text {
                text_differs += 1;
                ok = false;
                if text_differs <= 3 {
                    println!("{p}: the text differs");
                }
            }
            let mut theirs = crate::resource::references(&file).unwrap_or_default();
            let mut ours = crate::resource::references(&made).unwrap_or_default();
            theirs.sort();
            ours.sort();
            if theirs != ours {
                refs_differ += 1;
                ok = false;
                if refs_differ <= 5 {
                    let only_theirs: Vec<_> = theirs.iter().filter(|r| !ours.contains(r)).take(3).collect();
                    let only_ours: Vec<_> = ours.iter().filter(|r| !theirs.contains(r)).take(3).collect();
                    println!("{p}: references differ: only Valve's {only_theirs:?}, only ours {only_ours:?}");
                }
            }
            if ok {
                same += 1;
            }
        }
        println!(
            "{} files in {} s: {same} the same, {text_differs} text differs, {refs_differ} references differ, {failed} failed",
            paths.len(),
            started.elapsed().as_secs()
        );
        assert_eq!(failed, 0);
    }
}

#[cfg(test)]
mod a_mod_to_try {
    use super::*;
    use crate::resource_compiler::SourceFile;

    fn chequer(side: u32, cell: u32, a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
        let mut px = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let c = if (x / cell + y / cell).is_multiple_of(2) { a } else { b };
                px.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        crate::png_paint::encode_rgba(&px, side, side).unwrap()
    }

    fn notes(hz: &[f64], seconds: usize) -> Vec<u8> {
        let rate = 44_100usize;
        let mut pcm = Vec::new();
        for i in 0..rate * seconds {
            let note = hz[(i / (rate / 2)) % hz.len()];
            let v = (i as f64 * note * std::f64::consts::TAU / rate as f64).sin() * 9000.0;
            pcm.extend_from_slice(&(v as i16).to_le_bytes());
        }
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&[1, 0, 1, 0]);
        w.extend_from_slice(&(rate as u32).to_le_bytes());
        w.extend_from_slice(&(rate as u32 * 2).to_le_bytes());
        w.extend_from_slice(&[2, 0, 16, 0]);
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(&pcm);
        w
    }

    /// A mod made only by the app's own compiler, to try in the game: MM_TEST_GAME the game's
    /// `game` folder, MM_TEST_MOD the .vpk to write. Axe's voice events point at a sound of two
    /// notes; every particle of Axe compiled again from its text; his body's colour a chequer
    /// through a hero material; three ability icons a chequer through a Panorama style.
    #[test]
    #[ignore = "writes a mod to try in the game"]
    fn writes_a_mod_to_try() {
        let (Ok(game), Ok(out)) = (std::env::var("MM_TEST_GAME"), std::env::var("MM_TEST_MOD")) else { return };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let text_of = |p: &str| {
            let f = pak.read(p).unwrap().unwrap_or_else(|| panic!("{p}: not in the game"));
            crate::kv3_text::to_text(&crate::kv3::read(crate::resource::data_block(&f).unwrap()).unwrap())
        };
        let mut files = Vec::new();
        let mut compile = Vec::new();
        // the voice: every event of Axe's voice plays our two notes
        let vo = "soundevents/voscripts/game_sounds_vo_axe.vsndevts";
        let mut kv = crate::kv3::read(crate::resource::data_block(&pak.read(&format!("{vo}_c")).unwrap().unwrap()).unwrap()).unwrap();
        let mut n = 0;
        if let Value::Object(evs) = &mut kv.root.value {
            for ev in evs.values_mut() {
                if let Some(f) = ev.get_mut("vsnd_files") {
                    *f = Node::new(Value::Str("sounds/mm_try/voice.vsnd".into()));
                    n += 1;
                }
            }
        }
        println!("{n} voice events");
        files.push(SourceFile { path: vo.into(), data: crate::kv3_text::to_text(&kv).into_bytes() });
        compile.push(vo.to_string());
        files.push(SourceFile { path: "sounds/mm_try/voice.wav".into(), data: notes(&[2500.0, 3100.0], 6) });
        compile.push("sounds/mm_try/voice.wav".into());
        files.push(SourceFile { path: "sounds/mm_try.wav".into(), data: notes(&[700.0, 1100.0, 1900.0], 20) });
        compile.push("sounds/mm_try.wav".into());
        // the particles: each of Axe's as text and back
        let fx: Vec<String> = pak
            .paths()
            .filter(|p| p.starts_with("particles/units/heroes/hero_axe/") && p.ends_with(".vpcf_c"))
            .map(String::from)
            .collect();
        println!("{} particles", fx.len());
        for p in &fx {
            let src = p[..p.len() - 2].to_string();
            files.push(SourceFile { path: src.clone(), data: text_of(p).into_bytes() });
            compile.push(src);
        }
        // the body: a hero material of a chequer
        // the game's own pictures, read out and compiled again: they must look as they did
        let real = std::env::var("MM_TEST_REAL").is_ok();
        let decoded = |p: &str| crate::vtex_decode::png_of(&pak.read(p).unwrap().unwrap()).unwrap();
        let body_png = if real {
            decoded("materials/models/heroes/axe/axe_body_color_psd_dc021791.vtex_c")
        } else {
            chequer(512, 64, [255, 0, 255], [0, 220, 0])
        };
        files.push(SourceFile { path: "materials/d2mm_try/t0.png".into(), data: body_png });
        files.push(SourceFile {
            path: "materials/d2mm_try/t0.vmat".into(),
            data: b"Layer0\n{\n\tshader \"hero.vfx\"\n\tTextureColor \"materials/d2mm_try/t0.png\"\n}\n".to_vec(),
        });
        compile.push("materials/d2mm_try/t0.vmat".into());
        // the icons: a style naming them
        let mut css = String::new();
        for (k, name) in ["berserkers_call", "battle_hunger", "counter_helix"].iter().enumerate() {
            files.push(SourceFile {
                path: format!("panorama/images/spellicons/axe_{name}.png"),
                data: if real {
                    decoded(&format!("panorama/images/spellicons/axe_{name}_png.vtex_c"))
                } else {
                    chequer(128, 32, [255, 0, 255], [0, 220, 0])
                },
            });
            css.push_str(&format!(".p{k} {{ background-image: url(\"file://{{images}}/spellicons/axe_{name}.png\"); }}\n"));
        }
        files.push(SourceFile { path: "panorama/styles/d2mm_try.css".into(), data: css.into_bytes() });
        compile.push("panorama/styles/d2mm_try.css".into());

        let job = CompileJob { id: "try".into(), files, compile };
        let started = std::time::Instant::now();
        let made = super::compile(&job, &mut |m| println!("{m}")).unwrap();
        println!("compiled {} files in {} ms", made.len(), started.elapsed().as_millis());
        let root = std::path::Path::new(&out).with_extension("files");
        let _ = std::fs::remove_dir_all(&root);
        let put = |p: &str, b: &[u8]| {
            let to = root.join(p);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, b).unwrap();
        };
        let body = regex::Regex::new(r"^materials/d2mm_try/t0_png_[0-9a-f]+\.vtex_c$").unwrap();
        for e in &made {
            let p = e.path();
            if body.is_match(&p) {
                put("materials/models/heroes/axe/axe_body_color_psd_dc021791.vtex_c", &e.data);
            } else if !p.starts_with("panorama/styles/") {
                put(&p, &e.data);
            }
        }
        std::fs::write(&out, crate::vpk_pack::pack_folder(&root).unwrap()).unwrap();
        println!("{out}");
    }
}

#[cfg(test)]
mod kinds_in_the_game {
    /// Every kind of compiled file in the game (MM_TEST_GAME): how many, their resource
    /// versions, and the blocks of the first few, to know what the compiler has to write.
    #[test]
    #[ignore = "reads the whole game, run by hand"]
    #[allow(clippy::type_complexity)]
    fn what_the_game_holds() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let mut by: std::collections::BTreeMap<String, (usize, std::collections::BTreeMap<String, usize>, Vec<String>)> =
            Default::default();
        for p in pak.paths() {
            let Some(ext) = p.rsplit_once('.').map(|(_, e)| e.to_string()) else { continue };
            if !ext.ends_with("_c") {
                continue;
            }
            let e = by.entry(ext).or_default();
            e.0 += 1;
            if e.0 > 40 {
                continue;
            }
            let Some(f) = pak.read(p).ok().flatten() else { continue };
            let v = f.get(6..8).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            let blocks: Vec<String> = crate::resource::blocks(&f)
                .map(|b| b.iter().map(|x| format!("{}:{}", x.name, x.size)).collect())
                .unwrap_or_default();
            let names: Vec<&str> = blocks.iter().map(|b| b.split(':').next().unwrap()).collect();
            *e.1.entry(format!("v{v} {}", names.join(","))).or_default() += 1;
            if e.2.len() < 2 {
                e.2.push(format!("{p} {}", blocks.join(" ")));
            }
        }
        for (ext, (n, shapes, samples)) in by {
            println!("{ext}: {n}");
            for (s, c) in shapes {
                println!("    {c} x {s}");
            }
            for s in samples {
                println!("    e.g. {s}");
            }
        }
    }
}

#[cfg(test)]
mod panorama_in_the_game {
    /// A few of the game's layouts, styles and TypeScript as their blocks read: the DATA bytes,
    /// and each KV3 block as text (MM_TEST_GAME; MM_TEST_FILES, comma separated, picks them).
    #[test]
    #[ignore = "reads the game, run by hand"]
    fn dump_some() {
        let (Ok(game), Ok(list)) = (std::env::var("MM_TEST_GAME"), std::env::var("MM_TEST_FILES")) else { return };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        for p in list.split(',') {
            let Some(f) = pak.read(p).unwrap() else {
                println!("==== {p}: not in the game");
                continue;
            };
            println!("==== {p} v{}", u16::from_le_bytes([f[6], f[7]]));
            for b in crate::resource::blocks(&f).unwrap() {
                let d = &f[b.at..b.at + b.size];
                match crate::kv3::read(d) {
                    Ok(kv) => println!("--- {} (kv3)\n{}", b.name, crate::kv3_text::to_text(&kv)),
                    Err(_) => println!("--- {} {} bytes: {:02x?}", b.name, d.len(), &d[..d.len().min(64)]),
                }
            }
        }
    }
}

#[cfg(test)]
mod layouts_in_the_game {
    use crate::kv3::{Node, Value};

    fn walk(n: &Node, parent: &str, seen: &mut std::collections::BTreeMap<String, (usize, String)>) {
        let Value::Object(m) = &n.value else { return };
        let ty = m.get("eType").and_then(|t| t.as_str()).unwrap_or("?").to_string();
        let keys: Vec<String> = m
            .iter()
            .map(|(k, v)| {
                let t = match &v.value {
                    Value::Str(_) => "s",
                    Value::Object(_) => "o",
                    Value::Array { .. } => "a",
                    Value::Number { .. } => "n",
                    _ => "x",
                };
                format!("{k}:{t}")
            })
            .collect();
        let e = seen.entry(format!("{ty} in {parent} [{}]", keys.join(" "))).or_default();
        e.0 += 1;
        if e.1.is_empty() {
            if let Some(nm) = m.get("name").and_then(|x| x.as_str()) {
                e.1 = nm.chars().take(80).collect();
            }
        }
        for (k, v) in m.iter() {
            if k == "child" {
                walk(v, &ty, seen);
            }
            if k == "vecChildren" {
                v.items().iter().for_each(|c| walk(c, &ty, seen));
            }
        }
    }

    /// Every kind of node the game's layouts hold (MM_TEST_GAME): what the layout compiler writes.
    #[test]
    #[ignore = "reads the game, run by hand"]
    fn kinds_of_nodes() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let mut seen = Default::default();
        let mut data6 = std::collections::BTreeMap::<usize, usize>::new();
        let mut top = std::collections::BTreeSet::new();
        for p in pak.paths().filter(|p| p.ends_with(".vxml_c")).map(String::from).collect::<Vec<_>>() {
            let f = pak.read(&p).unwrap().unwrap();
            let d = crate::resource::data(&f, "DATA", 0).map(|d| d.to_vec()).unwrap_or_default();
            let n = data6.entry(d.len()).or_default();
            *n += 1;
            if *n == 1 && (d.len() == 6 || d.len() == 62 || d.len() > 400) && d.len() < 2000 {
                let refs = crate::resource::references(&f).unwrap_or_default();
                println!("{p}: DATA {:02x?}\n   as text {:?}\n   refs {refs:?}", &d[..d.len().min(48)], String::from_utf8_lossy(&d));
            }
            let Ok(laco) = crate::resource::data(&f, "LaCo", 0) else { continue };
            let kv = crate::kv3::read(laco).unwrap();
            if let Value::Object(m) = &kv.root.value {
                top.insert(m.keys().cloned().collect::<Vec<_>>().join(","));
                if let Some(ast) = m.get("m_AST").and_then(|a| a.get("m_pRoot")) {
                    walk(ast, "-", &mut seen);
                }
            }
        }
        println!("DATA sizes {data6:?}\ntop keys {top:?}");
        for (k, (n, e)) in seen {
            println!("{n:6} {k}   e.g. {e}");
        }
    }
}

#[cfg(test)]
mod layouts_back {
    /// Every layout of the game (MM_TEST_GAME) written as XML from its tree and compiled again:
    /// the same tree (lines and columns aside, ours are of the XML written here), the same
    /// pictures in RERL and in DATA.
    #[test]
    #[ignore = "reads the game, run by hand"]
    fn the_games_layouts_compile_back_the_same() {
        let Ok(game) = std::env::var("MM_TEST_GAME") else { return };
        let pak = crate::vpk_shared::shared_index(&std::path::Path::new(&game).join("dota/pak01_dir.vpk")).unwrap();
        let lc = regex::Regex::new(r"(?s)sourceLineColumn = \[.*?\]").unwrap();
        let text = |kv: &crate::kv3::Block| lc.replace_all(&crate::kv3_text::to_text(kv), "").into_owned();
        let pics = |f: &[u8]| -> Vec<String> {
            let d = crate::resource::data(f, "DATA", 0).unwrap();
            let n = u16::from_le_bytes([d[4], d[5]]) as usize;
            let mut at = 6;
            let mut out = Vec::new();
            for _ in 0..n {
                let end = at + d[at..].iter().position(|&c| c == 0).unwrap();
                out.push(String::from_utf8_lossy(&d[at..end]).into_owned());
                at = end + 1 + 8;
            }
            out.sort();
            out
        };
        let (mut same, mut tree_differs, mut refs_differ, mut data_differs, mut failed, mut all) = (0, 0, 0, 0, 0, 0);
        for p in pak.paths().filter(|p| p.ends_with(".vxml_c")).map(String::from).collect::<Vec<_>>() {
            let f = pak.read(&p).unwrap().unwrap();
            let Ok(laco) = crate::resource::data(&f, "LaCo", 0) else { continue };
            all += 1;
            let kv = crate::kv3::read(laco).unwrap();
            let xml = crate::panorama_layout::to_xml(&kv).unwrap();
            let src = format!("{}.xml", &p[..p.len() - ".vxml_c".len()]);
            let made = match super::layout(&src, "dota_addons/x", xml.as_bytes(), &[]) {
                Ok(m) => m,
                Err(e) => {
                    failed += 1;
                    if failed <= 5 {
                        println!("{p}: {e}");
                    }
                    continue;
                }
            };
            let back = crate::kv3::read(crate::resource::data(&made, "LaCo", 0).unwrap()).unwrap();
            let mut ok = true;
            if text(&back) != text(&kv) {
                ok = false;
                tree_differs += 1;
                if tree_differs <= 3 {
                    let (a, b) = (text(&kv), text(&back));
                    let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(0);
                    println!("{p}: the tree differs at\n  Valve: {:?}\n  ours:  {:?}", &a[at.saturating_sub(80)..(at + 120).min(a.len())], &b[at.saturating_sub(80)..(at + 120).min(b.len())]);
                }
            }
            let mut r1 = crate::resource::references(&f).unwrap_or_default();
            let mut r2 = crate::resource::references(&made).unwrap_or_default();
            r1.sort();
            r2.sort();
            if r1 != r2 {
                ok = false;
                refs_differ += 1;
                if refs_differ <= 3 {
                    println!("{p}: references: only Valve's {:?} only ours {:?}", r1.iter().filter(|r| !r2.contains(r)).take(3).collect::<Vec<_>>(), r2.iter().filter(|r| !r1.contains(r)).take(3).collect::<Vec<_>>());
                }
            }
            if pics(&f) != pics(&made) {
                ok = false;
                data_differs += 1;
                if data_differs <= 3 {
                    println!("{p}: DATA pictures: Valve {:?} ours {:?}", pics(&f).iter().take(3).collect::<Vec<_>>(), pics(&made).iter().take(3).collect::<Vec<_>>());
                }
            }
            if ok {
                same += 1;
            }
        }
        println!("{all} layouts: {same} the same, {tree_differs} tree differs, {refs_differ} references differ, {data_differs} DATA differs, {failed} failed");
        assert_eq!(failed, 0);
    }
}
