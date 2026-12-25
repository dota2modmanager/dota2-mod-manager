//! Every item of every hero, in each of its styles, tried on and drawn: what does not open, what
//! lacks a model, and what changes nothing in the picture.
//!
//! `MM_TEST_GAME=<...>/dota 2 beta/game cargo test --release -p mm-render --test wardrobe -- --ignored --nocapture`
//!
//! `MM_WARDROBE=<folder>` keeps the report there, one line for a look, and the pictures of the looks
//! that failed a check; a run that was cut short goes on from the heroes already in the report.
//! `MM_WARDROBE_HEROES=axe,lina` takes those heroes only, `MM_WARDROBE_THREADS` is 3 when not said.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use mm_core::hero_companions::beside;
use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::item_builder_slots::{builder_slots, ItemSlot};
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::loadout::dress;
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;
use serde_json::{json, Value};

const SIZE: (u32, u32) = (480, 300);

/// A look on the hero, and what came of it.
struct Seen {
    pixels: Vec<u8>,
    missing: Vec<String>,
    undrawn: usize,
    draws: usize,
}

struct Wardrobe<'a> {
    text: &'a [u8],
    pak: Index,
    shaders: Index,
    material_system: Vec<u8>,
    gpu: Arc<Gpu>,
    library: Library,
}

impl<'a> Wardrobe<'a> {
    fn open(game: &Path, text: &'a [u8]) -> Wardrobe<'a> {
        Wardrobe {
            text,
            pak: Index::open(&game.join("dota/pak01_dir.vpk")).unwrap(),
            shaders: Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap(),
            material_system: std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap(),
            gpu: Arc::new(Gpu::open().unwrap()),
            library: Library::default(),
        }
    }

    fn look(&mut self, hero: &str, slots: &[Value]) -> Result<Seen, String> {
        let (pak, shaders) = (&self.pak, &self.shaders);
        let files = Files {
            game: &|p| pak.read(p).ok().flatten(),
            shaders: &|p| shaders.read(p).ok().flatten(),
            material_system: &self.material_system,
        };
        let all = Game { read: files.game, has: &|p| pak.has(p), paths: &|| pak.paths().map(String::from).collect() };
        let (plan, _) = staged(self.text, &all, &[], hero, slots, &|_| {})?;
        let mut near = beside(self.text, &all, &[], hero, slots, &plan)?;
        near.retain(|b| b.shown());
        let mut viewer = Viewer::open(self.gpu.clone(), &files, &mut self.library, &dress(&plan, &near, &files, &[]))
            .map_err(|e| e.to_string())?;
        viewer.run(1.0);
        let camera = viewer.camera().clone();
        let shot = Shot { clip: None, seconds: 1.0, turn: 0.0, passed: 0.0, camera, width: SIZE.0, height: SIZE.1 };
        let mut pixels = viewer.frame(&shot).map_err(|e| e.to_string())?;
        // a tail or a cape is seen from behind only
        let behind = Shot { turn: std::f32::consts::PI, ..shot };
        pixels.extend(viewer.frame(&behind).map_err(|e| e.to_string())?);
        let undrawn = viewer.undrawn().values().sum();
        Ok(Seen { pixels, missing: viewer.missing().to_vec(), undrawn, draws: viewer.draws() })
    }
}

/// The share of pixels that differ to the eye, in percent.
fn changed(a: &[u8], b: &[u8]) -> f32 {
    let differ = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 12);
    let pixels = |of| <[u8]>::as_chunks::<4>(of).0.iter().map(|p| p.as_slice());
    let n = pixels(a).zip(pixels(b)).filter(|p| differ(*p)).count();
    n as f32 * 400.0 / a.len() as f32
}

fn save(path: &Path, pixels: &[u8]) {
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), SIZE.0, SIZE.1 * 2);
    png.set_color(png::ColorType::Rgba);
    let opaque: Vec<u8> = pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    png.write_header().unwrap().write_image_data(&opaque).unwrap();
}

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME and a GPU, and takes many minutes"]
fn every_item_opens_and_changes_the_hero() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let out = std::env::var_os("MM_WARDROBE").map(PathBuf::from);
    if let Some(out) = &out {
        std::fs::create_dir_all(out).unwrap();
    }
    let only = std::env::var("MM_WARDROBE_HEROES").unwrap_or_default();
    let only: Vec<&str> = only.split(',').filter(|h| !h.is_empty()).collect();
    let text = Index::open(&game.join("dota/pak01_dir.vpk")).unwrap().read("scripts/items/items_game.txt");
    let text = text.unwrap().unwrap();
    let path = out.as_ref().map(|out| out.join("report.tsv"));
    let before = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let done: std::collections::HashSet<&str> = before.lines().filter_map(|l| l.split('\t').next()).collect();
    let threads = std::env::var("MM_WARDROBE_THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    let mut heroes: HashMap<String, Vec<ItemSlot>> = HashMap::new();
    for slot in builder_slots(&text).unwrap() {
        // an ability's effects are not on the hero in the window either, and a voice is not seen
        if slot.ability_fx.is_some() || slot.slot.ends_with(":voice") {
            continue;
        }
        for hero in &slot.hero_ids {
            let name = hero.trim_start_matches("npc_dota_hero_");
            if !done.contains(name) && (only.is_empty() || only.contains(&name)) {
                heroes.entry(hero.clone()).or_default().push(slot.clone());
            }
        }
    }
    let heroes: Vec<_> = heroes.into_iter().collect();
    let (next, report) = (AtomicUsize::new(0), Mutex::new(Vec::<String>::new()));
    let (looks, failed) = (AtomicUsize::new(0), Mutex::new(Vec::<String>::new()));
    let started = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut wardrobe = Wardrobe::open(&game, &text);
                while let Some((hero, slots)) = heroes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = hero.trim_start_matches("npc_dota_hero_");
                    // a later form of the hero has a body of its own to compare with
                    let mut stock: HashMap<Option<u64>, Seen> = HashMap::new();
                    let mut lines = Vec::new();
                    for slot in slots {
                        let bare = json!({ "slot": slot.slot, "stock": slot.target_id, "form": slot.form });
                        if let std::collections::hash_map::Entry::Vacant(e) = stock.entry(slot.form) {
                            match wardrobe.look(hero, std::slice::from_ref(&bare)) {
                                Ok(seen) => drop(e.insert(seen)),
                                Err(e) => {
                                    failed.lock().unwrap().push(format!("{name}: {e}"));
                                    continue;
                                }
                            }
                        }
                        let stock = &stock[&slot.form];
                        for option in &slot.options {
                            for style in 0..option.styles.as_ref().map_or(1, |s| s.len().max(1)) {
                                let effect = if style == 0 { String::new() } else { format!("style-{style}") };
                                let mut worn = bare.clone();
                                worn["tryOn"] = json!({ "itemId": option.id, "effectId": effect });
                                looks.fetch_add(1, Ordering::Relaxed);
                                let (verdict, seen) = match wardrobe.look(hero, &[worn]) {
                                    Ok(seen) => {
                                        let share = changed(&stock.pixels, &seen.pixels);
                                        let verdict = match () {
                                            _ if !seen.missing.is_empty() => format!("missing {}", seen.missing.join(" ")),
                                            _ if share < 0.02 => "same".into(),
                                            _ => "ok".into(),
                                        };
                                        (format!("{verdict}\t{share:.2}\t{}\t{}", seen.undrawn, seen.draws), Some(seen))
                                    }
                                    Err(e) => {
                                        let line = format!("{name} {} {} {style}: {e}", slot.slot, option.id);
                                        failed.lock().unwrap().push(line);
                                        (format!("error {e}\t0\t0\t0"), None)
                                    }
                                };
                                if let (Some(out), Some(seen), false) = (&out, &seen, verdict.starts_with("ok")) {
                                    let part = slot.slot.rsplit(':').next().unwrap_or("");
                                    save(&out.join(format!("{name}-{part}-{}-{style}.png", option.id)), &seen.pixels);
                                }
                                let line = format!("{name}\t{}\t{}\t{}\t{style}\t{verdict}", slot.slot, option.id, option.name);
                                lines.push(line);
                            }
                        }
                    }
                    // a hero is written once he is done
                    let mut report = report.lock().unwrap();
                    if let Some(path) = &path {
                        let mut file = std::fs::File::options().create(true).append(true).open(path).unwrap();
                        lines.iter().for_each(|l| writeln!(file, "{l}").unwrap());
                    }
                    report.append(&mut lines);
                }
            });
        }
    });
    let report = report.into_inner().unwrap();
    let count = |what: &str| report.iter().filter(|l| l.split('\t').nth(5).is_some_and(|v| v.starts_with(what))).count();
    println!("{} looks of {} heroes in {} s", looks.into_inner(), heroes.len(), started.elapsed().as_secs());
    println!("{} with a model missing, {} that change nothing", count("missing"), count("same"));
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "{failed:#?}");
}
