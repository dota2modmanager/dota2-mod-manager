//! Every hero as the item builder shows it, read from the player's own game, opened and drawn.
//!
//! `MM_TEST_GAME=<...>/dota 2 beta/game cargo test --release -p mm-render --test heroes -- --ignored --nocapture`

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use mm_core::hero_companions::{alone, beside};
use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::loadout::{creature, dress};
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME and a GPU"]
fn every_hero_opens_and_draws_with_its_particles() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let pak = Index::open(&game.join("dota/pak01_dir.vpk")).unwrap();
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap();
    let files = Files {
        game: &|p| pak.read(p).ok().flatten(),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap(),
    };
    let text = pak.read("scripts/items/items_game.txt").unwrap().unwrap();
    let all = Game { read: files.game, has: &|p| pak.has(p), paths: &|| pak.paths().map(String::from).collect(), table: false };
    let gpu = Arc::new(Gpu::open().unwrap());
    let mut library = Library::default();
    let heroes = pak.paths().filter_map(|p| {
        let hero = p.strip_prefix("scripts/npc/heroes/")?.strip_suffix(".txt")?;
        // what the others are copied from is no hero and has no model
        (hero.starts_with("npc_dota_hero_") && hero != "npc_dota_hero_base").then(|| hero.to_string())
    });
    let mut undrawn: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let (mut failed, mut took, mut slowest) = (Vec::new(), Vec::new(), Vec::new());
    for hero in heroes.collect::<Vec<_>>() {
        let started = Instant::now();
        let opened = staged(&text, &all, &[], &hero, &[], &|_| {})
            .and_then(|(plan, _)| {
                let beside = beside(&text, &all, &[], &hero, &[], &plan)?;
                for b in &beside {
                    let dress = creature(&alone(&plan, b, files.game), b, &plan.body, &files);
                    let viewer = Viewer::open(gpu.clone(), &files, &mut library, &dress);
                    let mut viewer = viewer.map_err(|e| format!("{}: {e}", b.model))?;
                    let camera = viewer.camera().clone();
                    let shot = Shot { clip: None, seconds: 1.0, turn: 0.0, passed: 0.0, camera, width: 680, height: 420 };
                    viewer.frame(&shot).map_err(|e| format!("{}: {e}", b.model))?;
                    println!("{hero}: {} in \"{}\", \"{}\"", b.of, b.slot, b.label);
                }
                let dress = dress(&plan, &beside, &files, &[]);
                Viewer::open(gpu.clone(), &files, &mut library, &dress).map_err(|e| e.to_string())
            });
        let mut viewer = match opened {
            Ok(viewer) => viewer,
            Err(e) => {
                failed.push(format!("{hero}: {e}"));
                continue;
            }
        };
        let opening = started.elapsed().as_millis();
        took.push(opening);
        for (why, n) in viewer.undrawn() {
            undrawn.entry(why.clone()).or_default().push(format!("{hero} {n}"));
        }
        // long enough for the particles to be there
        let started = Instant::now();
        for i in 0..60 {
            let camera = viewer.camera().clone();
            let seconds = i as f32 / 30.0;
            let shot = Shot { clip: None, seconds, turn: 0.0, passed: 1.0 / 30.0, camera, width: 680, height: 420 };
            if let Err(e) = viewer.frame(&shot) {
                failed.push(format!("{hero}: frame {i}: {e}"));
                break;
            }
        }
        let frame = started.elapsed().as_secs_f32() * 1000.0 / 60.0;
        slowest.push((frame, hero, opening, viewer.particles()));
    }
    took.sort_unstable();
    slowest.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{} heroes, opened in {} ms, the slowest in {}", took.len(), took[took.len() / 2], took[took.len() - 1]);
    for (frame, hero, opening, particles) in slowest.iter().take(8) {
        println!("{frame:.1} ms a frame, {particles} particles, opened in {opening} ms: {hero}");
    }
    for (why, heroes) in &undrawn {
        println!("not drawn, {why}: {}", heroes.join(", "));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
