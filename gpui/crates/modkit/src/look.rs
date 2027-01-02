//! `modkit look <mod>`: a picture of a mod without starting Dota, drawn by the app's own renderer
//! with the game's shaders. A hero's mod stands on its hero, anything else by itself. `--stock`
//! draws the same without the mod, to compare.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mm_core::item_builder_slots::stock_item_slots;
use mm_core::owner::owner_mod_look::{stage_mod, stage_prop, ModFiles};
use mm_core::vpk::Index;
use mm_core::{data, vpk};
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::loadout::{dress, Dress};
use mm_render::viewer::{Shot, Viewer};
use mm_render::{prop, Gpu};
use serde_json::{json, Value};

use crate::game::{game_folder, index_of, items_game, read_file, resolve};
use crate::paks::Temp;
use crate::parts::{hero_id, Opts};
use crate::Out;

pub struct Shaders {
    pub paks: Vec<Index>,
    pub material_system: Vec<u8>,
}

pub fn shaders(game: &Path) -> Result<Shaders, String> {
    let paks: Vec<Index> = ["dota", "core"]
        .iter()
        .filter_map(|m| Index::open(&game.join(m).join("shaders_vulkan_dir.vpk")).ok())
        .collect();
    if paks.is_empty() {
        return Err("the game's Vulkan shaders are not installed: Steam > Dota 2 > Properties > DLC > \"Dota 2 - Vulkan support\" (free)".into());
    }
    let lib = [
        "bin/win64/materialsystem2.dll",
        "bin/linuxsteamrt64/libmaterialsystem2.so",
        "bin/osx64/libmaterialsystem2.dylib",
    ];
    let lib = lib.iter().map(|p| game.join(p)).find(|p| p.is_file()).ok_or("no materialsystem2 in the game")?;
    Ok(Shaders { paks, material_system: read_file(&lib)? })
}

pub fn write_png(file: &Path, w: u32, h: u32, px: &[u8]) -> Result<(), String> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let f = std::fs::File::create(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().and_then(|mut w| w.write_image_data(px)).map_err(|e| e.to_string())
}

fn stock_of(table: &[u8], hero: &str) -> Vec<Value> {
    let all = stock_item_slots(table).unwrap_or_default();
    all.iter()
        .filter(|s| s.ability_fx.is_none() && !s.target_id.is_empty())
        .filter(|s| s.hero_ids.iter().any(|h| h.trim_start_matches("npc_dota_hero_") == hero))
        .map(|s| json!({ "slot": s.slot, "stock": s.target_id }))
        .collect()
}

/// A zip of the mod for the app's reader of mods, whatever it was given as: the folder a mod is
/// built in, a VPK, the catalog's zip. An empty one stands for the game without the mod.
fn as_zip(from: Option<&str>, into: &Path) -> Result<PathBuf, String> {
    let entries = match from {
        Some(f) if f.to_lowercase().ends_with(".zip") => return Ok(PathBuf::from(resolve(f))),
        Some(f) => {
            crate::paks::ModFiles::open(f)?.files.into_iter().map(|(p, d)| vpk::entry_at(&p, d.into())).collect()
        }
        None => vec![vpk::entry_at("readme.txt", b"-".to_vec().into())],
    };
    let file = into.join("mod.zip");
    let zipped = stored_zip("pak01_dir.vpk", &vpk::build(&entries));
    crate::game::write_file(&file, &zipped)?;
    Ok(file)
}

/// A zip of one file, kept as it is.
fn stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
    let crc = vpk::crc32(data).to_le_bytes();
    let size = (data.len() as u32).to_le_bytes();
    let n = (name.len() as u16).to_le_bytes();
    let common = [&[20u8, 0, 0, 0, 0, 0, 0, 0, 0x21, 0][..], &crc, &size, &size, &n, &[0, 0]].concat();
    let mut out = [b"PK\x03\x04", &common[..], name.as_bytes(), data].concat();
    let at = (out.len() as u32).to_le_bytes();
    let central = [b"PK\x01\x02", &[20u8, 0][..], &common, &[0u8; 10], &0u32.to_le_bytes(), name.as_bytes()].concat();
    out.extend_from_slice(&central);
    out.extend_from_slice(
        &[b"PK\x05\x06", &[0u8, 0, 0, 0, 1, 0, 1, 0][..], &(central.len() as u32).to_le_bytes(), &at, &[0, 0]].concat(),
    );
    out
}

/// What a model can play.
fn clips(model: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    let path = if model.ends_with("_c") { model.to_string() } else { format!("{model}_c") };
    let made = read(&path).and_then(|f| mm_core::mod_doctor::clips_of(&f).ok());
    made.unwrap_or_default().into_iter().map(|c| c.name).collect()
}

/// modkit look [<mod>] --out <png> [--hero <hero>] [--category <c>] [--clip <name>] [--turn 0]
///   [--seconds 1] [--size 1280x720] [--zoom 1] [--stock]
///   [--frames 120 [--fps 30]]: a film's pictures, into the folder `--out`
pub fn look(opts: &Opts, out: Out) -> Result<u8, String> {
    let file = PathBuf::from(resolve(opts.text("out").ok_or("missing --out <picture.png>")?));
    let game = PathBuf::from(game_folder(opts.text("game"))?);
    let s = shaders(&game)?;
    let index = index_of(&game.to_string_lossy())?;
    let table = items_game(&index)?;
    let num = |k: &str, d: f32| opts.text(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h) = opts
        .text("size")
        .and_then(|v| v.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((1280u32, 720u32));
    let gone = Temp::new("look");
    let temp = gone.0.clone();
    let zip = as_zip(opts.word(0), &temp)?;
    let files = ModFiles::open(&zip, &temp.join("files"), &game)?;
    let hint = opts
        .word(0)
        .map(|f| Path::new(f).file_stem().unwrap_or_default().to_string_lossy().replace(['_', '-'], " "))
        .unwrap_or_default();
    let category = opts.text("category");
    let hero = match (opts.text("hero"), category) {
        (Some(h), _) => hero_id(h, data::hero_display()),
        (None, Some(_)) => None,
        (None, None) => files.hero(&hint),
    };
    let none = as_zip(None, &temp.join("none"))?;
    let bare = ModFiles::open(&none, &temp.join("bare"), &game)?;
    let used = if opts.has("stock") { &bare } else { &files };
    let read = |p: &str| used.read(p);
    let from = Files {
        game: &read,
        shaders: &|p| s.paks.iter().find_map(|pak| pak.read(p).ok().flatten()),
        material_system: &s.material_system,
    };
    let dressed: Dress = if let Some(hero) = &hero {
        let hero = hero.trim_start_matches("npc_dota_hero_");
        if stock_of(&table, hero).is_empty() {
            return Err(format!("no hero \"{hero}\""));
        }
        let (plan, near) = stage_mod(used, &table, hero, &|_| {})?;
        tell!(out, "{hero}: {}", plan.body);
        dress(&plan, &near, &from, &[])
    } else {
        // the models are the mod's whichever files draw them, so --stock shows the same places
        let p = stage_prop(&files, category.unwrap_or("other"), num("group", 0.0) as usize)
            .map_err(|e| format!("{e}; its effects, pictures and materials: modkit sheet <words> --mod <mod>"))?;
        for (m, _) in &p.models {
            tell!(out, "{m}");
        }
        if p.groups.len() > 1 {
            tell!(out, "{} groups, --group <n> for another: {}", p.groups.len(), p.groups.join(", "));
        }
        let effects = if opts.has("stock") { vec![] } else { p.particles };
        prop::dress(&p.models, &effects, &from)
    };
    let gpu = Arc::new(Gpu::open().map_err(|e| format!("no Vulkan: {e}"))?);
    let mut viewer = Viewer::open(gpu, &from, &mut Library::default(), &dressed).map_err(|e| e.to_string())?;
    if viewer.is_empty() {
        return Err("nothing to draw".into());
    }
    if let Some(clip) = opts.text("clip").filter(|c| viewer.length(c).is_none()) {
        let known = clips(&dressed.hero.model, &read);
        let known = known.iter().filter_map(|n| Some(format!("{n} ({:.1} s)", viewer.length(n)?)));
        let known: Vec<String> = known.collect();
        return Err(format!("no clip {clip} in {}. It has: {}", dressed.hero.model, known.join(", ")));
    }
    let seconds = num("seconds", 1.0);
    viewer.run(seconds);
    let shot = Shot {
        clip: opts.text("clip").map(String::from),
        seconds,
        turn: num("turn", 0.0).to_radians(),
        passed: 0.0,
        camera: {
            let mut c = viewer.camera().clone();
            // narrower for a closer look, wider for a weapon that leaves the picture
            c.fov = (c.fov / num("zoom", 1.0).clamp(0.2, 10.0)).min(120.0);
            c
        },
        width: w,
        height: h,
    };
    // a film for a hover video: --out is a folder, a picture a frame
    let frames = num("frames", 0.0) as u32;
    let fps = num("fps", 30.0).clamp(1.0, 60.0);
    for i in 0..frames.max(1) {
        let passed = if i == 0 { 0.0 } else { 1.0 / fps };
        let px = viewer
            .frame(&Shot { seconds: seconds + i as f32 / fps, passed, ..shot.clone() })
            .map_err(|e| e.to_string())?;
        let to = if frames > 0 { file.join(format!("{i:04}.png")) } else { file.clone() };
        write_png(&to, w, h, &px)?;
    }
    for m in viewer.missing() {
        tell!(out, "missing: {m}");
    }
    let undrawn: HashMap<&String, &usize> = viewer.undrawn().iter().collect();
    for (why, n) in undrawn {
        tell!(out, "not drawn here (the game may): {why} x{n}");
    }
    tell!(out, "{}", file.display());
    Ok(0)
}
