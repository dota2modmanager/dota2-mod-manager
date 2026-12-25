//! Every effect of the heroes and their items, read from the player's own game and run.
//!
//! `MM_TEST_GAME=<...>/dota 2 beta/game cargo test -p mm-render --test particles -- --ignored`

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_particles::model_particle_entries;
use mm_core::particle_spec::{hero_loadout_particles, item_particles, particle_def};
use mm_core::{schema, unusual_effects::effects_of, vpk::Index};
use mm_render::particle::Effect;

/// The systems the heroes and what they wear start by themselves, and those a player adds to an item.
fn effects(index: &Index) -> BTreeSet<String> {
    let read = |path: &str| index.read(path).ok().flatten();
    let on_model = |model: &str| {
        let file = read(&format!("{}_c", model.to_lowercase()));
        model_particle_entries(file.as_deref()).into_iter().map(|e| e.path).collect::<Vec<_>>()
    };
    let mut all = Vec::new();
    let text = read("scripts/items/items_game.txt").unwrap();
    for item in schema::items_of(&text).unwrap().iter() {
        if item.prefab != "wearable" && item.prefab != "default_item" {
            continue;
        }
        all.extend(item_particles(&text[item.start..item.end], 0.0));
        if !item.model.is_empty() {
            all.extend(on_model(&item.model));
        }
    }
    all.extend(effects_of(&text).unwrap().iter().map(|e| e.system.clone()).filter(|s| !s.is_empty()));
    for path in index.paths().map(String::from).collect::<Vec<_>>() {
        let hero = path.strip_prefix("scripts/npc/heroes/").and_then(|p| p.strip_suffix(".txt"));
        let Some(hero) = hero else { continue };
        all.extend(hero_loadout_particles(&read(&path).unwrap()).unwrap_or_default());
        if let Ok(model) = hero_model_path(&read, hero) {
            all.extend(on_model(&model));
        }
    }
    all.into_iter().map(|p| p.to_lowercase()).collect()
}

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME"]
fn the_effects_of_every_hero_item_run() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let index = Index::open(&game.join("dota/pak01_dir.vpk")).unwrap();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    let (mut systems, mut missing, mut alive, mut broken) = (0, 0, 0, Vec::new());
    for path in effects(&index) {
        let mut read = |path: &str| index.read(path).ok().flatten();
        let Some(def) = particle_def(&mut read, &path, &mut 256, 0, &HashMap::new()) else {
            missing += 1;
            continue;
        };
        let mut effect = Effect::read(&def, &|_| vec![1.0], 7);
        systems += effect.systems().count();
        for (class, n) in &effect.unknown {
            *unknown.entry(class.clone()).or_default() += n;
        }
        for _ in 0..40 {
            effect.update(0.05);
        }
        alive += usize::from(effect.count() > 0);
        let fine = |p: &mm_render::particle::state::Particle| {
            p.now.pos.length().is_finite() && p.now.radius.is_finite() && p.now.alpha.is_finite()
        };
        if !effect.systems().all(|(_, node)| node.particles.iter().all(fine)) {
            broken.push(path);
        }
    }
    println!("{systems} systems, {missing} files missing, {alive} effects with particles after two seconds");
    println!("not read: {unknown:#?}");
    // what is left is rare: none of it is in more than one system of a hundred
    let common: Vec<_> = unknown.iter().filter(|(_, n)| **n * 100 > systems).collect();
    assert!(common.is_empty(), "{common:?}");
    assert!(broken.is_empty(), "{} effects lose their particles: {broken:#?}", broken.len());
}
