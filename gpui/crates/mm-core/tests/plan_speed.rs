//! How long the plan of a hero's preview takes, the first time and again, on a real install.
//!
//! `MM_TEST_GAME=<...>/dota 2 beta/game cargo test --release -p mm-core --test plan_speed -- --ignored --nocapture`
//!
//! `MM_PLAN_DUMP=<file>` writes the plans down: take one before a change and one after, and compare.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::vpk::Index;

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME"]
fn the_plan_of_every_hero() {
    let Some(root) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let pak = Index::open(&root.join("dota/pak01_dir.vpk")).unwrap();
    let text = pak.read("scripts/items/items_game.txt").unwrap().unwrap();
    let game = Game {
        read: &|p| pak.read(p).ok().flatten(),
        has: &|p| pak.has(p),
        paths: &|| pak.paths().map(String::from).collect(),
        table: false,
    };
    let hero = |p: &str| Some(p.strip_prefix("scripts/npc/heroes/npc_dota_hero_")?.strip_suffix(".txt")?.to_string());
    let mut heroes: Vec<String> = pak.paths().filter_map(hero).collect();
    heroes.sort();
    let (mut dump, mut total) = (String::new(), [0.0; 2]);
    for hero in &heroes {
        let plans = [0, 1].map(|again| {
            let start = Instant::now();
            let plan = staged(&text, &game, &[], hero, &[], &|_| {});
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            total[again] += ms;
            (format!("{plan:#?}"), ms)
        });
        assert_eq!(plans[0].0, plans[1].0, "{hero}");
        println!("{hero:<20} {:>8.1} {:>8.1}", plans[0].1, plans[1].1);
        writeln!(dump, "{hero}\n{}", plans[0].0).unwrap();
    }
    println!("{:<20} {:>8.1} {:>8.1}", "all", total[0], total[1]);
    if let Some(out) = std::env::var_os("MM_PLAN_DUMP") {
        std::fs::write(out, dump).unwrap();
    }
}
