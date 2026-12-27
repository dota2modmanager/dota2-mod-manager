//! The renderer from the command line, for working on it.
//!
//! ```text
//! mm-render replay <folder of tools/re/rd_bundle.py> <out.png> [--until <event>] [--size WxH] [--light <0..1>]
//! mm-render hero <game folder> <npc_dota_hero_...> <out.png> [--at <seconds>] [--item <model.vmdl>] [--effect <file.vpcf>] ...
//! mm-render worn <game folder> <npc_dota_hero_...> <out.png> [--at <seconds>] [--spin <radians>] [--above <degrees>] [--pick <slot>=<item>] [--creature <n>] [--mod <pak>] ...
//! mm-render prop <game folder> <model.vmdl> <out.png> [--turn <radians>] [--at <seconds>] [--effect <file.vpcf>]
//! mm-render bench <game folder> <npc_dota_hero_...> [--pick <slot>=<item>[+<effect>]] [--mod <pak>] [--size WxH]
//! mm-render shader <game folder> <name> <vs|ps> <out.spv> [SWITCH=value ...]
//! mm-render map <world.glb> <out.png> [--zoom <0..1>] [--at <north>,<east>] [--size WxH] [--light <0..1>]
//! mm-render gpu
//! ```

mod replay;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use mm_core::hero_companions::{alone, beside};
use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::gems::{with_gems, Gem};
use mm_render::library::Library;
use mm_render::loadout::{dress, Loadout};
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;
use serde_json::json;

use mm_core::hero_abilities::HeroAbility;

type AnyError = Box<dyn std::error::Error>;

const USAGE: &str = "mm-render replay <folder> <out.png> [--until <event>] [--size WxH] [--light <0..1>]
mm-render hero <game folder> <npc_dota_hero_...> <out.png> [--at <seconds>] [--item <model.vmdl>] [--effect <file.vpcf>] [--ability <ability_id>] [--size WxH] ...
mm-render worn <game folder> <npc_dota_hero_...> <out.png> [--at <seconds>] [--spin <radians>] [--above <degrees>] [--pick <slot>=<item>[+<effect>]] [--mod <pak>] ... [--without <effect>] ... [--clip <name>|entrance|rare] [--ability <ability_id>] [--moments <t1,t2,...>]
mm-render prop <game folder> <model.vmdl> <out.png> [--turn <radians>] [--at <seconds>] [--effect <file.vpcf>]
mm-render bench <game folder> <npc_dota_hero_...> [--pick <slot>=<item>[+<effect>]] [--mod <pak>] [--size WxH]
mm-render shader <game folder> <name> <vs|ps> <out.spv> [SWITCH=value ...]
mm-render map <world.glb> <out.png> [--zoom <0..1>] [--at <north>,<east>] [--size WxH] [--light <0..1>] [--game <game folder>] [--weather <key>] [--seconds <s>] [--hide <word>] [--pick x,y]
mm-render gpu";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["replay", folder, out, rest @ ..] => replay::run(Path::new(folder), Path::new(out), rest),
        ["hero", game, name, out, rest @ ..] => hero(Path::new(game), name, Path::new(out), rest),
        ["worn", game, name, out, rest @ ..] => worn(Path::new(game), name, Path::new(out), rest),
        ["prop", game, model, out, rest @ ..] => prop(Path::new(game), model, Path::new(out), rest),
        ["bench", game, name, rest @ ..] => bench(Path::new(game), name, rest),
        ["shader", game, name, stage, out, on @ ..] => shader(Path::new(game), name, stage, Path::new(out), on),
        // which device would draw, or why none can
        ["map", glb, out, rest @ ..] => map(Path::new(glb), Path::new(out), rest),
        ["gpu"] => Gpu::open().map(|gpu| println!("{}", gpu.name)).map_err(Into::into),
        _ => Err(USAGE.into()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The hero's abilities from pak01, their clips found among `motions`.
fn abilities(pak: &Index, hero: &str, motions: &[mm_core::model_loadout::Motion]) -> Result<Vec<HeroAbility>, AnyError> {
    let script = pak.read(&format!("scripts/npc/heroes/{hero}.txt"))?.ok_or("no hero script")?;
    let parsed = mm_core::hero_abilities::parse_hero_script(&script);
    let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
    let folder = parsed.particle_folder.unwrap_or_else(|| format!("particles/units/heroes/hero_{short}"));
    let prefix = format!("{folder}/");
    let folder_paths: Vec<&str> = pak.paths().filter(|p| p.starts_with(&prefix) && p.ends_with(".vpcf_c")).collect();
    let titles = mm_core::hero_abilities::cached_ability_titles(&|p| pak.read(p).ok().flatten(), "en");
    let title = |id: &str| titles.get(id).cloned();
    Ok(mm_core::hero_abilities::list_hero_abilities(hero, &script, motions, &|p| pak.has(p), &folder_paths, &title))
}

/// One of them by its id.
fn find_ability(
    pak: &Index,
    hero: &str,
    id: &str,
    motions: &[mm_core::model_loadout::Motion],
) -> Result<HeroAbility, AnyError> {
    let list = abilities(pak, hero, motions)?;
    let known: Vec<String> = list.iter().map(|a| a.id.clone()).collect();
    let none = || format!("no ability {id} on {hero}, there are: {}", known.join(" "));
    Ok(list.into_iter().find(|a| a.id.eq_ignore_ascii_case(id)).ok_or_else(none)?)
}

/// Where the hero's body is as he stands and in the clip of every ability: the lowest and the highest
/// point, and how far to the sides and forward its middle is.
fn reaches(mut dressed: mm_render::loadout::Dressed, abilities: &[HeroAbility]) {
    let body = |dressed: &mm_render::loadout::Dressed, clip: Option<&str>, at: f32| {
        let figures = dressed.figures(&mut mm_render::loadout::Air::default(), clip, at, 0.0);
        let [least, most] = mm_render::prop::bounds(&figures)?;
        Some([least[2], most[2], (least[1] + most[1]) / 2.0, (least[0] + most[0]) / 2.0].map(|v| v.round()))
    };
    println!("REACH stands {:?}", body(&dressed, None, 0.0));
    for ab in abilities {
        dressed.level(ab.clip.as_deref());
        let at = [0.0, 0.3, 0.6, 1.0].map(|t| body(&dressed, ab.clip.as_deref(), t));
        println!("REACH {} {:?} {at:?}", ab.id, ab.clip);
    }
}

/// The hero as its loadout page shows it, in a picture the size of that page.
fn hero(game: &Path, name: &str, out: &Path, rest: &[&str]) -> Result<(), AnyError> {
    let (mut items, mut effects, mut seconds) = (Vec::new(), Vec::new(), 0.0);
    let (mut ability, mut size) = (None::<String>, (1920u32, 1020u32));
    for pair in rest.chunks(2) {
        match pair {
            ["--at", v] => seconds = v.parse()?,
            ["--item", v] => items.push(v.to_string()),
            ["--effect", v] => effects.push(v.to_string()),
            ["--ability", v] => ability = Some(v.to_string()),
            ["--size", v] => {
                let (w, h) = v.split_once('x').ok_or(USAGE)?;
                size = (w.parse()?, h.parse()?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let pak = Index::open(&game.join("dota/pak01_dir.vpk"))?;
    let engine = Index::open(&game.join("core/pak01_dir.vpk"))?;
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk"))?;
    let files = Files {
        game: &|p| [&pak, &engine].into_iter().find_map(|m| m.read(p).ok().flatten()),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &std::fs::read(game.join("bin/win64/materialsystem2.dll"))?,
    };
    let start = Instant::now();
    let (width, height) = size;
    let viewport = [0.0, 0.0, width as f32, height as f32];
    let dress = Loadout { hero: name, items: &items, effects: &effects, seconds }.dress(&files)?;
    let (pixels, draws, images) = if let Some(ab_id) = ability.as_deref() {
        let model_bytes = (files.game)(&format!("{}_c", dress.hero.model));
        let seqs = mm_core::model_loadout::all_sequences(files.game, model_bytes.as_deref());
        let motions = mm_core::model_loadout::motion_list(&seqs, &[], &std::collections::HashSet::new());
        let ab = find_ability(&pak, name, ab_id, &motions)?;
        dress.render_ability(
            Arc::new(Gpu::open()?),
            &ab,
            seconds,
            &files,
            &mut Library::default(),
            (width, height),
            viewport,
            1,
        )?
    } else {
        dress.render(Arc::new(Gpu::open()?), seconds, &files, &mut Library::default(), (width, height), viewport, 1)?
    };
    println!("{draws} draws, {images} pictures, drawn in {:.1?}", start.elapsed());
    write_png(out, width, height, &pixels)
}

/// The hero as the item builder dresses it: its own items, and those picked in their place.
fn worn(game: &Path, name: &str, out: &Path, rest: &[&str]) -> Result<(), AnyError> {
    let (mut slots, mut gems, mut seconds, mut mods) = (Vec::new(), Vec::new(), 0.0, Vec::new());
    let (mut creature, mut spin, mut above, mut film) = (None, 0.0f32, 0.0f32, 0usize);
    let (mut slow, mut size) = (1.0f32, None);
    let mut without: Vec<String> = Vec::new();
    let mut clip: Option<String> = None;
    let mut ability: Option<String> = None;
    let mut moments: Vec<f32> = Vec::new();
    let mut reach = false;
    let short = name.trim_start_matches("npc_dota_hero_");
    for pair in rest.chunks(2) {
        match pair {
            ["--at", v] => seconds = v.parse()?,
            // the hero is turned this far during the last second, as a drag turns him in the window
            ["--spin", v] => spin = v.parse()?,
            // degrees the camera goes up around him, as a drag moves it in the window
            ["--above", v] => above = v.parse()?,
            // so many frames one after another, as the window draws them: `out` with their numbers
            ["--film", v] => film = v.parse()?,
            // the film goes this many times slower: what is there moves smoothly then, and what flickers jumps
            ["--slow", v] => slow = v.parse()?,
            ["--size", v] => {
                let (w, h) = v.split_once('x').ok_or(USAGE)?;
                size = Some((w.parse()?, h.parse()?));
            }
            ["--pick", v] => {
                let (slot, item) = v.split_once('=').ok_or(USAGE)?;
                let (item, effect) = item.split_once('+').unwrap_or((item, ""));
                slots.push(json!({ "slot": format!("item:{short}:{slot}"), "tryOn": { "itemId": item, "effectId": effect } }));
            }
            // one of his forms or creatures in his place, by its number
            ["--creature", v] => creature = Some(v.parse::<usize>()?),
            ["--mod", v] => mods.push(Index::open(Path::new(v))?),
            // the effects whose path has this in it are left out: which of them draws a spot
            // he plays this clip of his; `entrance` is the one he comes onto the page with
            ["--clip", v] => clip = Some(v.to_string()),
            ["--ability", v] => ability = Some(v.to_string()),
            ["--moments", v] => {
                moments = v.split(',').map(|s| s.trim().parse::<f32>()).collect::<Result<Vec<_>, _>>()?;
            }
            ["--reach", _] => reach = true,
            ["--without", v] => without.push(v.to_string()),
            ["--gem", v] => {
                let (set, hex) = v.split_once('=').ok_or(USAGE)?;
                let [_, r, g, b] = u32::from_str_radix(hex, 16)?.to_be_bytes();
                gems.push(Gem { set: set.into(), color: [r, g, b], stock: false });
            }
            _ => return Err(USAGE.into()),
        }
    }
    let pak = Index::open(&game.join("dota/pak01_dir.vpk"))?;
    let engine = Index::open(&game.join("core/pak01_dir.vpk"))?;
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk"))?;
    let files = Files {
        // a mod's file wins over the game's, the first mod named over the next
        game: &|p| mods.iter().chain([&pak, &engine]).find_map(|m| m.read(p).ok().flatten()),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &std::fs::read(game.join("bin/win64/materialsystem2.dll"))?,
    };
    let text = pak.read("scripts/items/items_game.txt")?.ok_or("no items_game.txt")?;
    let all =
        Game { read: files.game, has: &|p| mods.iter().chain([&pak]).any(|m| m.has(p)), paths: &|| pak.paths().map(String::from).collect(), table: false };
    let (plan, _) = staged(&text, &all, &[], name, &slots, &|line| eprintln!("{line}"))?;
    let near = beside(&text, &all, &[], name, &slots, &plan)?;
    for (i, b) in near.iter().enumerate() {
        println!("creature {i}: {} \"{}\" {}", b.of, b.label, b.model);
    }
    let creature = creature.map(|i| near.get(i).ok_or("he has not so many")).transpose()?;
    let known = if reach { abilities(&pak, name, &plan.motions)? } else { vec![] };
    let resolved_ability = ability.as_deref().map(|id| find_ability(&pak, name, id, &plan.motions)).transpose()?;
    let (width, height) = size.unwrap_or((1920, 1020));
    let viewport = [0.0, 0.0, width as f32, height as f32];
    let gpu = Arc::new(Gpu::open()?);
    let (pixels, draws, images) = with_gems(&files, &gems, |files| {
        let mut dress = match creature {
            Some(b) => mm_render::loadout::creature(&alone(&plan, b, files.game), b, &plan.body, files),
            None => dress(&plan, &near, files, &gems),
        };
        match clip.as_deref() {
            Some("entrance") => dress.hero.clip = mm_core::model_loadout::Turns::first(&plan.turns.entrances).map(String::from),
            Some("rare") => dress.hero.clip = mm_core::model_loadout::Turns::first(&plan.turns.rares).map(String::from),
            Some(name) => dress.hero.clip = Some(name.into()),
            None => {}
        }
        let named = |def: &serde_json::Value| without.iter().any(|w| def["path"].as_str().is_some_and(|p| p.contains(w)));
        fn prune(def: &mut serde_json::Value, named: &dyn Fn(&serde_json::Value) -> bool) {
            if let Some(children) = def["children"].as_array_mut() {
                children.retain(|c| !named(c));
                children.iter_mut().for_each(|c| prune(c, named));
            }
        }
        dress.effects.retain(|f| !named(&f.def));
        dress.effects.iter_mut().for_each(|f| prune(&mut f.def, &named));
        println!("{} items, {} effects", dress.items.len(), dress.effects.len());
        if film > 0 {
            let mut viewer = Viewer::open(gpu.clone(), files, &mut Library::default(), &dress)?;
            let camera = viewer.camera().clone();
            let (width, height) = size.unwrap_or((width / 2, height / 2));
            let step = 1.0 / 60.0;
            let before = (seconds / step) as usize;
            let (mut pixels, mut shots) = (Vec::new(), Vec::new());
            for i in 0..before + film {
                let slowly = i.saturating_sub(before) as f32 * step / slow;
                let (seconds, camera) = (i.min(before) as f32 * step + slowly, camera.clone());
                let passed = if i > before { step / slow } else { step };
                pixels = viewer.frame(&Shot { clip: None, seconds, turn: spin * seconds, passed, camera, width, height })?;
                if i >= before {
                    shots.push(pixels.clone());
                }
            }
            for (n, shot) in shots.iter().enumerate() {
                write_png(&out.with_extension(format!("{n:03}.png")), width, height, shot).unwrap_or_else(|e| eprintln!("{n}: {e}"));
            }
            return Ok((vec![0; pixels.len() * 4], viewer.draws(), 0));
        }
        if spin != 0.0 || above != 0.0 {
            let mut viewer = Viewer::open(gpu.clone(), files, &mut Library::default(), &dress)?;
            let mut camera = viewer.camera().clone();
            let front = camera.axes()[0];
            let far: f32 = front.iter().zip(camera.position).map(|(f, p)| -f * p).sum();
            let middle: [f32; 3] = std::array::from_fn(|k| camera.position[k] + front[k] * far);
            camera.angles[0] += above;
            let front = camera.axes()[0];
            camera.position = std::array::from_fn(|k| middle[k] - front[k] * far);
            let step = 1.0 / 60.0;
            let frames = ((seconds / step) as usize).max(30);
            for i in 0..frames {
                let turn = spin * (i as f32 / (frames - 1) as f32 - (1.0 - 30.0 / frames as f32)).max(0.0) / (30.0 / frames as f32);
                viewer.frame(&Shot { clip: None, seconds, turn, passed: step, camera: camera.clone(), width: 96, height: 60 })?;
            }
            let shot = Shot { clip: None, seconds, turn: spin, passed: 0.0, camera, width, height };
            return Ok((viewer.frame(&shot)?, viewer.draws(), 0));
        }
        if reach {
            reaches(mm_render::loadout::Dressed::read(files, &dress)?, &known);
            return Ok((Vec::new(), 0, 0));
        }
        if let Some(ab) = resolved_ability.as_ref() {
            if !moments.is_empty() {
                let mut lib = Library::default();
                let mut viewer = Viewer::open(gpu.clone(), files, &mut lib, &dress)?;
                viewer.set_ability(files, &mut lib, Some(ab))?;
                let (cam, turn) = mm_render::loadout::ability_framing(viewer.camera(), ab);
                let step = 1.0 / 60.0;
                let max_t = moments.iter().copied().fold(0.0f32, f32::max);
                let total_steps = (max_t / step).ceil() as usize;
                let mut sorted: Vec<(usize, f32)> = moments.iter().copied().enumerate().collect();
                sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
                let mut next = 0;
                for i in 0..=total_steps {
                    let t = i as f32 * step;
                    let capture = next < sorted.len() && (t + step * 0.5 >= sorted[next].1);
                    let shot = Shot {
                        clip: ab.clip.clone(),
                        seconds: t,
                        turn,
                        passed: if i == 0 { 0.0 } else { step },
                        camera: cam.clone(),
                        width: if capture { width } else { 96 },
                        height: if capture { height } else { 60 },
                    };
                    let px = viewer.frame_ability(&shot, t)?;
                    while next < sorted.len() && (t + step * 0.5 >= sorted[next].1) {
                        let idx = sorted[next].0;
                        write_png(&out.with_extension(format!("{idx}.png")), width, height, &px)
                            .unwrap_or_else(|e| eprintln!("{idx}: {e}"));
                        next += 1;
                    }
                }
                return Ok((Vec::new(), viewer.draws(), 0));
            }
            return dress.render_ability(gpu.clone(), ab, seconds, files, &mut Library::default(), (width, height), viewport, 4);
        }
        println!("hero: {} skin {} clip {:?}", dress.hero.model, dress.hero.look, dress.hero.clip);
        for item in &dress.items {
            println!("item: {} skin {} hidden {:?}", item.model, item.look, item.hidden);
        }
        for model in mm_render::loadout::Dressed::read(files, &dress)?.missing {
            println!("not read: {model}");
        }
        for fx in &dress.effects {
            println!("part {}: {}", fx.part, fx.def["path"].as_str().unwrap_or("?"));
        }
        dress.render(gpu.clone(), seconds, files, &mut Library::default(), (width, height), viewport, 4)
    })?;
    println!("{draws} draws, {images} pictures");
    if pixels.is_empty() {
        return Ok(());
    }
    write_png(out, width, height, &pixels)
}

/// What the window waits for when a hero opens and when it turns: the stages of an opening, the
/// same hero opened again with the shaders already read (a new set on him), and the frames.
fn bench(game: &Path, name: &str, rest: &[&str]) -> Result<(), AnyError> {
    let (mut slots, mut mods, mut size) = (Vec::new(), Vec::new(), (1600, 900));
    let short = name.trim_start_matches("npc_dota_hero_");
    for pair in rest.chunks(2) {
        match pair {
            ["--pick", v] => {
                let (slot, item) = v.split_once('=').ok_or(USAGE)?;
                let (item, effect) = item.split_once('+').unwrap_or((item, ""));
                slots.push(json!({ "slot": format!("item:{short}:{slot}"), "tryOn": { "itemId": item, "effectId": effect } }));
            }
            ["--mod", v] => mods.push(Index::open(Path::new(v))?),
            ["--size", v] => {
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                size = (w.parse()?, h.parse()?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let ms = |t: Instant| t.elapsed().as_secs_f32() * 1000.0;
    let pak = Index::open(&game.join("dota/pak01_dir.vpk"))?;
    let engine = Index::open(&game.join("core/pak01_dir.vpk"))?;
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk"))?;
    let files = Files {
        game: &|p| mods.iter().chain([&pak, &engine]).find_map(|m| m.read(p).ok().flatten()),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &std::fs::read(game.join("bin/win64/materialsystem2.dll"))?,
    };
    let text = pak.read("scripts/items/items_game.txt")?.ok_or("no items_game.txt")?;
    let all =
        Game { read: files.game, has: &|p| mods.iter().chain([&pak]).any(|m| m.has(p)), paths: &|| pak.paths().map(String::from).collect(), table: false };
    let gpu = Arc::new(Gpu::open()?);
    let mut library = Library::default();
    let started = Instant::now();
    library.prepare(&files);
    println!("shaders {:.0} ms", ms(started));
    let mut last = None;
    for round in ["first opening", "same hero again, shaders kept"] {
        let started = Instant::now();
        let (plan, _) = staged(&text, &all, &[], name, &slots, &|_| {})?;
        let near = beside(&text, &all, &[], name, &slots, &plan)?;
        let planned = ms(started);
        let dress = dress(&plan, &near, &files, &[]);
        let mut viewer = Viewer::open(gpu.clone(), &files, &mut library, &dress)?;
        let opened = ms(started);
        let camera = viewer.camera().clone();
        let first = Instant::now();
        let shot = Shot { clip: None, seconds: 0.0, turn: 0.0, passed: 1.0 / 60.0, camera, width: size.0, height: size.1 };
        viewer.frame(&shot)?;
        println!("{round}: plan {planned:.0} ms, open {:.0} ms, first frame {:.0} ms, {} draws", opened - planned, ms(first), viewer.draws());
        last = Some(viewer);
    }
    let mut viewer = last.ok_or("no viewer")?;
    let camera = viewer.camera().clone();
    let mut times = Vec::new();
    for i in 0..90 {
        let started = Instant::now();
        let shot = Shot { clip: None, seconds: i as f32 / 60.0, turn: i as f32 * 0.05, passed: 1.0 / 60.0, camera: camera.clone(), width: size.0, height: size.1 };
        viewer.frame(&shot)?;
        times.push(ms(started));
    }
    times.sort_by(f32::total_cmp);
    println!("{}x{} frame: median {:.1} ms, slowest {:.1} ms", size.0, size.1, times[45], times[89]);
    Ok(())
}

/// A model of the game alone, as a catalog card and a world mod's window show it.
fn prop(game: &Path, model: &str, out: &Path, rest: &[&str]) -> Result<(), AnyError> {
    let (mut turn, mut seconds) = (0.0, 0.0);
    let mut effect = None;
    for pair in rest.chunks(2) {
        match pair {
            ["--turn", v] => turn = v.parse()?,
            ["--effect", v] => effect = Some(*v),
            ["--at", v] => seconds = v.parse()?,
            _ => return Err(USAGE.into()),
        }
    }
    let pak = Index::open(&game.join("dota/pak01_dir.vpk"))?;
    let engine = Index::open(&game.join("core/pak01_dir.vpk"))?;
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk"))?;
    let files = Files {
        game: &|p| [&pak, &engine].into_iter().find_map(|m| m.read(p).ok().flatten()),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &std::fs::read(game.join("bin/win64/materialsystem2.dll"))?,
    };
    let file = (files.game)(&format!("{model}_c")).ok_or("no such model")?;
    let read = mm_render::model::Model::read(&file)?;
    for (i, mesh) in read.meshes.iter().enumerate() {
        let vertices: usize = mesh.vertex_buffers.iter().map(|b| b.count).sum();
        println!("mesh {i}: {vertices} vertices, {} bones, {} weights", mesh.bones.len(), mesh.weights);
        for draw in &mesh.draws {
            println!("mesh {i}: {}", read.material(&draw.material, 0));
        }
    }
    let mut effects = vec![];
    if let Some(path) = effect {
        let def = mm_core::hero_preview::effect_def(&[], files.game, path)?.ok_or("no such effect")?;
        effects.push(mm_core::hero_preview_fx::PlannedFx { part: -1, def });
    }
    let dress = mm_render::prop::dress(&[(model.to_string(), None)], &effects, &files);
    let mut viewer = Viewer::open(Arc::new(Gpu::open()?), &files, &mut Library::default(), &dress)?;
    println!("{} draws, empty: {}, camera {:?}", viewer.draws(), viewer.is_empty(), viewer.camera());
    let (width, height) = (960, 600);
    let camera = viewer.camera().clone();
    // an effect only gets anywhere by the steps the window would have taken
    let step = 1.0 / 30.0;
    for _ in 0..(seconds / step) as usize {
        viewer.frame(&Shot { clip: None, seconds, turn, passed: step, camera: camera.clone(), width: 96, height: 60 })?;
    }
    let pixels = viewer.frame(&Shot { clip: None, seconds, turn, passed: 0.0, camera, width, height })?;
    write_png(out, width, height, &pixels)
}

fn write_png(out: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<(), AnyError> {
    let mut png = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(out)?), width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(pixels)?;
    Ok(())
}

fn shader(game: &Path, name: &str, stage: &str, out: &Path, switches: &[&str]) -> Result<(), AnyError> {
    let path = format!("shaders/vfx/{name}_vulkan_50_{stage}.vcs");
    let mut file = None;
    for pak in ["dota/shaders_vulkan_dir.vpk", "core/shaders_vulkan_dir.vpk"] {
        let pak = game.join(pak);
        if file.is_none() && pak.exists() {
            file = Index::open(&pak)?.read(&path)?;
        }
    }
    let file = file.ok_or("no such shader: is the Vulkan add-on installed?")?;
    let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll"))?;
    let mut on = Vec::new();
    for s in switches {
        let (name, value) = s.split_once('=').ok_or("a switch is NAME=value")?;
        on.push((name, value.parse()?));
    }
    let file = mm_render::vcs::ShaderFile::read(file, &dll)?;
    let compiled = file.compiled(&on)?;
    let words = compiled.spirv;
    std::fs::write(out, words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>())?;
    println!("{} bytes", words.len() * 4);
    // what it is given: where in its constants or among its pictures each lies
    for place in compiled.places {
        let (Some(v), Some(at)) = (file.variables().get(place.variable), place.at) else { continue };
        let by = if v.from_code.is_empty() { "" } else { " from " };
        println!("{:?} {at}: {} x{} = {:?}{by}{}", v.register, v.name, v.components, v.default, v.from_code);
    }
    Ok(())
}

/// The map's light copy as the Optimization window shows it, `--at` metres north and east of the middle.
fn map(glb: &Path, out: &Path, rest: &[&str]) -> Result<(), AnyError> {
    use mm_render::map::{MapShot, MapViewer};
    let (mut width, mut height) = (1600, 900);
    let mut shot = MapShot::start(width, height);
    let (mut game, mut weather) = (None, "plain");
    // materials whose path holds one of these words left out, pixels to tell what lies under
    let (mut hide, mut picks): (Vec<String>, Vec<(f32, f32)>) = (Vec::new(), Vec::new());
    let mut args = rest.iter();
    while let Some(&flag) = args.next() {
        let value = args.next().ok_or("a flag with no value")?;
        match flag {
            "--zoom" => shot.zoom = value.parse()?,
            "--seconds" => shot.seconds = value.parse()?,
            "--game" => game = Some(Path::new(*value)),
            "--weather" => weather = value,
            "--light" => shot.light = value.parse()?,
            "--at" => {
                let (north, east) = value.split_once(',').ok_or("--at north,east")?;
                shot = shot.moved(north.parse()?, east.parse()?);
            }
            "--size" => {
                let (w, h) = value.split_once('x').ok_or("--size WxH")?;
                (width, height) = (w.parse()?, h.parse()?);
            }
            "--hide" => hide.push(value.to_lowercase()),
            "--pick" => {
                let (x, y) = value.split_once(',').ok_or("--pick x,y")?;
                picks.push((x.parse()?, y.parse()?));
            }
            _ => return Err(format!("no flag {flag}").into()),
        }
    }
    (shot.width, shot.height) = (width, height);
    // the zones' light of the game's map, read only, before the map: the reading leaves work behind
    // for a few seconds that would slow the frames timed below
    let lights = game.map(mm_core::owner_preview3d::map_light_of);
    let started = Instant::now();
    let bytes = std::fs::read(glb)?;
    // the map's standing effects need the game's files and its shaders
    let packs = match game {
        Some(g) if std::env::var_os("MM_MAP_NO_FX").is_none() => Some((
            Index::open(&g.join("dota/pak01_dir.vpk"))?,
            Index::open(&g.join("core/pak01_dir.vpk"))?,
            Index::open(&g.join("dota/shaders_vulkan_dir.vpk"))?,
            std::fs::read(g.join("bin/win64/materialsystem2.dll"))?,
        )),
        _ => None,
    };
    let game_read = |p: &str| packs.as_ref().and_then(|(pak, engine, ..)| [pak, engine].into_iter().find_map(|m| m.read(p).ok().flatten()));
    let shader_read = |p: &str| packs.as_ref().and_then(|(.., s, _)| s.read(p).ok().flatten());
    let files = packs.as_ref().map(|(.., dll)| Files { game: &game_read, shaders: &shader_read, material_system: dll });
    let placed = lights.as_ref().map(|l| &l["plain"]["world_effects"]);
    let mut viewer = MapViewer::open_with_effects(Arc::new(Gpu::open()?), &bytes, files.as_ref().zip(placed))?;
    println!("opened in {} ms, {} draws, effects {:?}", started.elapsed().as_millis(), viewer.draws(), viewer.effect_counts());
    for (why, n) in viewer.effects_undrawn().into_iter().flatten() {
        println!("  {n} effects' renderers not drawn: {why}");
    }
    if let Some(h) = viewer.ground_at(shot.target[0], shot.target[2]) {
        println!("the camera looks at the ground {:.0} inches up", h / 0.0254);
    }
    if let Some(lights) = lights {
        viewer.light(lights.get(weather).unwrap_or(&lights["plain"]));
    }
    if !hide.is_empty() {
        let hidden = viewer.materials().into_iter().filter(|m| hide.iter().any(|w| m.contains(w.as_str()))).collect();
        viewer.hide(&hidden);
    }
    for &(x, y) in &picks {
        match viewer.pick(&shot, x, y)? {
            Some(p) => println!("{x},{y}: {} game {:.0},{:.0},{:.0}", p.material, p.game[0], p.game[1], p.game[2]),
            None => println!("{x},{y}: nothing"),
        }
    }
    viewer.frame(&shot)?;
    // the quickest of a few frames, the GPU warmed up
    let mut quickest = f32::MAX;
    let mut pixels = Vec::new();
    for _ in 0..8 {
        let started = Instant::now();
        pixels = viewer.frame(&shot)?;
        quickest = quickest.min(started.elapsed().as_secs_f32() * 1000.0);
    }
    println!("a frame in {quickest:.1} ms, the sun's shadows in {} ms", viewer.shadows_took().as_millis());
    write_png(out, width, height, &pixels)
}
