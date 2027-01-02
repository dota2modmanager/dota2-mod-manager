//! `modkit sounds`: a hero's sound events, read, changed and compiled again with sounds of your own.
//!
//!   modkit sounds necrolyte                                   every event: type and sound files
//!   modkit sounds necrolyte --show Hero_Necrolyte.DeathPulse  one event, every key
//!   modkit sounds necrolyte --addon my_mod --out work/mod \
//!     --replace Hero_Necrolyte.Attack=work/knife.wav          the event plays your sound instead
//!     --layer Hero_Necrolyte.DeathPulse=work/scream.wav@0.9   and Valve's, yours on top (volume 0.9)
//!     --add Hero_Necrolyte.Scream.ring=work/ring.wav          a new event, for a clip's AE_CL_PLAYSOUND
//!     --like Hero_Necrolyte.DeathPulse                        the event to copy for --add, and for an
//!                                                             event with no sound of its own
//!   --vo works on the hero's voice file instead (soundevents/voscripts/game_sounds_vo_<hero>):
//!   the hero picker loads only that one, so sounds of the picker's entrance go there.
//!
//! The events file is written as KV3 text into the addon and compiled by Valve's resourcecompiler,
//! as Valve's own are (the compile also lists the sounds each event uses); the .wav files go next to
//! it and compile to .vsnd. The compiled files land in --out, ready for `modkit pack`.

use std::path::Path;

use mm_core::kv3::{self, Block, Node, Value};
use mm_core::{data, js, resource};

use super::commands::{addon_folders, run_compiler};
use super::parts::{hero_id, is_addon_name, Opts};
use crate::game::{copy_file, pak01, read_file, read_game, write_file};
use crate::Out;

/// The flag of a string made here that is written as it is, without quotes. Never one of the
/// format's own: those are 1 to 5.
const LITERAL: u8 = 0xff;

fn literal(text: &str) -> Node {
    Node { value: Value::Str(text.into()), flag: LITERAL }
}
fn string(text: &str) -> Node {
    Node::new(Value::Str(text.into()))
}
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// KV3 text of a node, the way Valve's own sources are written.
pub fn kv_text(kv: &Block, n: &Node, indent: usize) -> Result<String, String> {
    let t = "\t".repeat(indent);
    Ok(match &n.value {
        Value::Str(s) if n.flag == LITERAL => s.clone(),
        Value::Str(s) => quoted(s),
        Value::Object(m) => {
            let mut out = String::from("{\n");
            for (k, v) in m.iter() {
                let plain = k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && k.bytes().next().is_some_and(|b| !b.is_ascii_digit());
                let k = if plain { k.clone() } else { quoted(k) };
                out += &format!("{t}\t{k} = {}\n", kv_text(kv, v, indent + 1)?);
            }
            out + &t + "}"
        }
        Value::Array { items, .. } => {
            let mut out = String::from("[\n");
            for v in items {
                out += &format!("{t}\t{},\n", kv_text(kv, v, indent + 1)?);
            }
            out + &t + "]"
        }
        Value::Number { cell, .. } => {
            let v = kv.number_of(n).unwrap_or(0.0);
            if !cell.is_some_and(|c| c.float) {
                js::number(v)
            } else if v.fract() == 0.0 {
                js::to_fixed(v, 1)
            } else {
                js::number(js::to_fixed(v, 6).parse().unwrap_or(v))
            }
        }
        Value::Other { ty: 2, value } => value.is_some_and(|v| v != 0).to_string(),
        Value::Other { ty: 13, .. } => "true".into(),
        Value::Other { ty: 14, .. } => "false".into(),
        Value::Other { ty: 1, .. } => "null".into(),
        Value::Other { ty, .. } => return Err(format!("no KV3 text for a value of type {ty}")),
        Value::Blob(_) => return Err("no KV3 text for a blob".into()),
    })
}

/// "Event=file.wav@0.9"
#[derive(Debug, PartialEq)]
pub struct Spec {
    pub event: String,
    pub file: String,
    pub volume: Option<f64>,
}

pub fn sound_spec(text: &str) -> Result<Spec, String> {
    let wrong = || format!("\"{text}\": write Event.Name=path/to/sound.wav, with @volume at the end if you like");
    let (event, rest) = text.split_once('=').filter(|(e, f)| !e.is_empty() && !f.is_empty()).ok_or_else(wrong)?;
    let volume = rest
        .rsplit_once('@')
        .filter(|(file, v)| !file.is_empty() && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'));
    let (file, volume) = match volume {
        Some((file, v)) => (file, Some(v.parse().map_err(|_| wrong())?)),
        None => (rest, None),
    };
    Ok(Spec { event: event.into(), file: file.into(), volume })
}

/// The sound files an event plays, whether it lists them or names one.
pub fn files_of(event: &Node) -> Vec<&str> {
    match event.get("vsnd_files").map(|f| (f.items(), f.as_str())) {
        Some((_, Some(one))) => vec![one],
        Some((list, None)) => list.iter().filter_map(Node::as_str).collect(),
        None => vec![],
    }
}

/// An event playing only this sound, made from a template event (its type, level, mix group...).
pub fn event_for(template: &Node, vsnd: &str, volume: Option<f64>) -> Node {
    let mut event = template.clone();
    if let Value::Object(m) = &mut event.value {
        let one = matches!(m.get("vsnd_files").map(|f| &f.value), Some(Value::Str(_)));
        let files = if one {
            string(vsnd)
        } else {
            Node::new(Value::Array { items: vec![string(vsnd)], element: None, ty: 8 })
        };
        m.insert("vsnd_files".into(), files);
        // the compiler measures the sound again, and the template's layers stay its own
        m.retain(|k, _| k != "vsnd_duration" && !k.starts_with("soundevent_layer"));
        if let Some(v) = volume {
            let text = js::to_fixed(v, 6);
            m.insert("volume".into(), literal(&format!("{}0", text.trim_end_matches('0'))));
        }
    }
    event
}

/// The event with another event played on top of it, in its first free layer (Valve's own start at 2).
pub fn with_layer(event: &Node, layer: &str) -> Node {
    let mut event = event.clone();
    if let Value::Object(m) = &mut event.value {
        let key = (2..).map(|n| format!("soundevent_layer{n}")).find(|k| !m.contains_key(k)).unwrap_or_default();
        m.insert(key.clone(), string(layer));
        m.insert(format!("{key}_on"), literal("1"));
    }
    event
}

/// What a .wav holds, as far as the compiler and the game care: its channels, or what is wrong.
pub fn wav_channels(b: &[u8]) -> Result<u16, String> {
    if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file".into());
    }
    let u16_at = |at: usize| b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |at: usize| b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let mut at = 12;
    while let Some(size) = u32_at(at + 4) {
        if &b[at..at + 4] == b"fmt " {
            let (Some(format), Some(channels), Some(rate), Some(bits)) =
                (u16_at(at + 8), u16_at(at + 10), u32_at(at + 12), u16_at(at + 22))
            else {
                break;
            };
            return if format != 1 {
                Err("not plain PCM".into())
            } else if bits != 16 {
                Err(format!("{bits}-bit, the compiler wants 16-bit"))
            } else if ![44100, 48000, 22050].contains(&rate) {
                Err(format!("{rate} Hz, use 44100"))
            } else {
                Ok(channels)
            };
        }
        at += 8 + size as usize + (size & 1) as usize;
    }
    Err("no fmt chunk".into())
}

/// A sound of one's own: the path the game knows it by, its bare name and its channels.
struct Own {
    vsnd: String,
    base: String,
    stereo: bool,
}

fn own_sound(addon: &str, file: &str) -> Result<Own, String> {
    let path = Path::new(file);
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bare = name.strip_suffix(".wav").or_else(|| name.strip_suffix(".mp3")).unwrap_or(&name);
    let mut base = String::new();
    let mut gap = false;
    for c in bare.chars() {
        let kept = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        if kept || !gap {
            base.push(if kept { c } else { '_' });
        }
        gap = !kept;
    }
    if !path.exists() {
        return Err(format!("no sound file {file}"));
    }
    let channels = if name.ends_with(".wav") {
        wav_channels(&read_file(path)?).map_err(|why| format!("{file}: {why}"))?
    } else {
        1
    };
    Ok(Own { vsnd: format!("sounds/mods/{addon}/{base}.vsnd"), base, stereo: channels == 2 })
}

const KV3_HEAD: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->";

pub fn sounds(opts: &Opts, out: Out) -> Result<u8, String> {
    let (game, index) = pak01(opts.text("game"))?;
    let target = opts.word(0).ok_or("usage: modkit sounds <hero or soundevents/...vsndevts_c> [--show Event] [--addon a --out dir --replace|--layer|--add Event=file.wav]")?;
    let rel = if target.ends_with(".vsndevts_c") {
        target.to_string()
    } else {
        let hero = hero_id(target, data::hero_display()).unwrap_or_default();
        if opts.has("vo") {
            format!("soundevents/voscripts/game_sounds_vo_{hero}.vsndevts_c")
        } else {
            format!("soundevents/game_sounds_heroes/game_sounds_{hero}.vsndevts_c")
        }
    };
    // some heroes' names are one word here: game_sounds_witchdoctor
    let joined = match rel.rsplit_once("/game_sounds_") {
        Some((folder, name)) => {
            format!("{folder}/game_sounds_{}vsndevts_c", name.trim_end_matches("vsndevts_c").replace('_', ""))
        }
        None => rel.clone(),
    };
    let rel = if !index.has(&rel) && index.has(&joined) { joined } else { rel };
    let raw = read_game(&index, &rel)?.ok_or_else(|| format!("no {rel} in pak01 (modkit find vsndevts {target})"))?;
    let mut kv = kv3::read(resource::data_block(&raw).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut root = std::mem::replace(&mut kv.root, Node::new(Value::Other { ty: 1, value: None }));
    let Value::Object(events) = &mut root.value else { return Err(format!("{rel} holds no events")) };

    if let Some(name) = opts.text("show") {
        let event = events.get(name).ok_or_else(|| format!("no event {name} in {rel}"))?;
        tell!(out, "{name} = {}", kv_text(&kv, event, 0)?);
        return Ok(0);
    }
    let mut edits = Vec::new();
    for what in ["replace", "layer", "add"] {
        for spec in opts.list(what) {
            edits.push((what, sound_spec(spec)?));
        }
    }
    if edits.is_empty() {
        for (name, event) in events.iter() {
            let ty = event.get("type").and_then(Node::as_str).unwrap_or("");
            tell!(out, "{name:<48} {ty:<24} {}", files_of(event).join(", "));
        }
        tell!(out, "\n{} events in {rel}", events.len());
        return Ok(0);
    }

    let (Some(addon), Some(dir)) = (opts.text("addon").filter(|a| is_addon_name(a)), opts.text("out")) else {
        return Err("changing events needs --addon <name> (lower case, digits, _) and --out <dir>".into());
    };
    let (content, compiled) = addon_folders(&game, addon);
    let like = match opts.text("like") {
        Some(name) => Some(events.get(name).cloned().ok_or_else(|| format!("no event {name} to copy"))?),
        None => None,
    };
    // the path the game knows a sound by, and the file; a sound used twice is copied once
    let mut wavs: Vec<(String, String)> = Vec::new();
    for (what, Spec { event, file, volume }) in edits {
        let own = own_sound(addon, &file)?;
        wavs.retain(|(vsnd, _)| *vsnd != own.vsnd);
        wavs.push((own.vsnd.clone(), file));
        let there = events.get(&event).cloned();
        let template = || {
            let plays = there.as_ref().filter(|e| !files_of(e).is_empty());
            plays.or(like.as_ref()).ok_or_else(|| {
                let kind = there
                    .as_ref()
                    .map_or("no such event", |e| e.get("type").and_then(Node::as_str).unwrap_or("no type"));
                format!("{event} plays no sound of its own ({kind}): give --like <an event that does>")
            })
        };
        match what {
            "replace" => {
                let made = event_for(template()?, &own.vsnd, volume);
                events.insert(event.clone(), made);
            }
            "add" => {
                if there.is_some() {
                    return Err(format!("{event} is there already: use --replace"));
                }
                let like = like.as_ref().ok_or("--add needs --like <event to copy>")?;
                events.insert(event.clone(), event_for(like, &own.vsnd, volume));
            }
            _ => {
                let under = there.as_ref().ok_or_else(|| format!("no event {event} in {rel}"))?;
                let name = format!("{event}.mod_{}", own.base);
                events.insert(name.clone(), event_for(template()?, &own.vsnd, volume));
                events.insert(event.clone(), with_layer(under, &name));
            }
        }
        let note = if own.stereo { " (stereo: mono sounds right in the world, stereo only for the UI)" } else { "" };
        tell!(out, "{what} {event}: {}{note}", own.vsnd);
    }

    let mut sources = Vec::new();
    for (vsnd, file) in &wavs {
        let ext = Path::new(file).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let to = content.join(Path::new(vsnd).with_extension(ext));
        copy_file(Path::new(file), &to)?;
        sources.push(js::path_join(&[&to.to_string_lossy()]));
    }
    let events_source = content.join(rel.strip_suffix("_c").unwrap_or(&rel));
    write_file(&events_source, format!("{KV3_HEAD}\n{}\n", kv_text(&kv, &root, 0)?).as_bytes())?;
    sources.push(js::path_join(&[&events_source.to_string_lossy()]));
    std::fs::create_dir_all(&compiled).map_err(|e| format!("{}: {e}", compiled.display()))?;
    run_compiler(&game, &sources, &[])?.or_fail()?;
    for p in std::iter::once(rel.clone()).chain(wavs.iter().map(|(vsnd, _)| format!("{vsnd}_c"))) {
        copy_file(&compiled.join(&p), &Path::new(dir).join(&p))?;
    }
    tell!(out, "compiled {rel} and {} sound(s) into {dir}", wavs.len());
    Ok(0)
}
