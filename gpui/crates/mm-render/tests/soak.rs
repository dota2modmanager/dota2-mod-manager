//! Long-running leak and resize tests against the player's own game.
//!
//! `MM_TEST_GAME=<...>/dota 2 beta/game cargo test --release -p mm-render --test soak -- --ignored --nocapture`

use std::path::PathBuf;
use std::sync::Arc;

use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::loadout::dress;
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;

const MIB: u64 = 1024 * 1024;
const HERO_COUNT: usize = 40;
const REPEAT_COUNT: usize = 300;

/// Process memory in bytes: `(private, working_set)`.
#[cfg(windows)]
fn process_memory() -> (u64, u64) {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut info = Counters::default();
    let cb = std::mem::size_of::<Counters>() as u32;
    info.cb = cb;
    // SAFETY: `info` has the exact layout and size `K32GetProcessMemoryInfo` expects.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut info, cb) };
    assert!(ok != 0, "K32GetProcessMemoryInfo failed");
    (info.private_usage as u64, info.working_set_size as u64)
}

#[cfg(target_os = "linux")]
fn process_memory() -> (u64, u64) {
    let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let rss_pages = statm.split_whitespace().nth(1).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let rss = rss_pages * 4096;
    (rss, rss)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_memory() -> (u64, u64) {
    (0, 0)
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / MIB as f64
}

fn draw_frames(viewer: &mut Viewer, sizes: &[(u32, u32)], count: usize) -> mm_render::Result<()> {
    for i in 0..count {
        let (width, height) = sizes[i % sizes.len()];
        let shot = Shot {
            clip: None,
            seconds: i as f32 / 30.0,
            turn: i as f32 * 0.1,
            passed: 1.0 / 30.0,
            camera: viewer.camera().clone(),
            width,
            height,
        };
        let px = viewer.frame(&shot)?;
        assert_eq!(px.len(), (width as usize) * (height as usize) * 4);
    }
    Ok(())
}

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME and a GPU"]
fn viewer_soak_does_not_leak_or_grow() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let pak = Index::open(&game.join("dota/pak01_dir.vpk")).unwrap();
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap();
    let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap();
    let files = Files {
        game: &|p| pak.read(p).ok().flatten(),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &dll,
    };
    let text = pak.read("scripts/items/items_game.txt").unwrap().unwrap();
    let all = Game { read: files.game, has: &|p| pak.has(p), paths: &|| pak.paths().map(String::from).collect(), table: false };

    let mut all_heroes: Vec<String> = pak
        .paths()
        .filter_map(|p| {
            let hero = p.strip_prefix("scripts/npc/heroes/")?.strip_suffix(".txt")?;
            (hero.starts_with("npc_dota_hero_") && hero != "npc_dota_hero_base").then(|| hero.to_string())
        })
        .collect();
    all_heroes.sort();
    let step = (all_heroes.len() / HERO_COUNT).max(1);
    let heroes: Vec<String> = all_heroes.into_iter().step_by(step).take(HERO_COUNT).collect();
    let plans: Vec<_> = heroes
        .iter()
        .map(|h| {
            let (plan, _) = staged(&text, &all, &[], h, &[], &|_| {}).unwrap_or_else(|e| panic!("{h}: {e}"));
            (h.clone(), plan)
        })
        .collect();

    let gpu = Arc::new(Gpu::open().unwrap());
    let mut library = Library::default();
    let mut round_mem = Vec::new();
    let sizes = [(680, 420), (1600, 900)];

    for round in 1..=3 {
        let mut peak_gpu = (0usize, 0u64);
        for (hero, plan) in &plans {
            let mut viewer = Viewer::open(gpu.clone(), &files, &mut library, &dress(plan, &[], &files, &[]))
                .unwrap_or_else(|e| panic!("round {round} {hero}: {e}"));
            draw_frames(&mut viewer, &sizes, 10).unwrap_or_else(|e| panic!("round {round} {hero}: {e}"));
            let live = gpu.allocations();
            if live.1 > peak_gpu.1 {
                peak_gpu = live;
            }
            drop(viewer);
        }
        let (private, rss) = process_memory();
        let (gpu_count, gpu_bytes) = gpu.allocations();
        println!(
            "round {round} ({} heroes): private={:.1} MB rss={:.1} MB gpu={gpu_count} ({:.1} MB, peak {} / {:.1} MB)",
            plans.len(),
            mb(private),
            mb(rss),
            mb(gpu_bytes),
            peak_gpu.0,
            mb(peak_gpu.1),
        );
        assert_eq!((gpu_count, gpu_bytes), (0, 0), "round {round} left GPU allocations live");
        round_mem.push(private);
    }

    let (repeat_hero, repeat_plan) = &plans[0];
    for i in 0..REPEAT_COUNT {
        let mut viewer = Viewer::open(gpu.clone(), &files, &mut library, &dress(repeat_plan, &[], &files, &[]))
            .unwrap_or_else(|e| panic!("repeat {i} {repeat_hero}: {e}"));
        draw_frames(&mut viewer, &sizes, 2).unwrap_or_else(|e| panic!("repeat {i} {repeat_hero}: {e}"));
        drop(viewer);
    }
    let (rep_private, rep_rss) = process_memory();
    let (gpu_count, gpu_bytes) = gpu.allocations();
    println!(
        "repeat {REPEAT_COUNT}x ({repeat_hero}): private={:.1} MB rss={:.1} MB gpu={gpu_count} ({:.1} MB)",
        mb(rep_private),
        mb(rep_rss),
        mb(gpu_bytes),
    );
    assert_eq!((gpu_count, gpu_bytes), (0, 0), "repeat left GPU allocations live");

    let limit = round_mem[1] + round_mem[1] / 20 + 20 * MIB;
    assert!(
        round_mem[2] <= limit,
        "round 3 memory ({:.1} MB) grew more than 5% + 20 MB over round 2 ({:.1} MB, limit {:.1} MB)",
        mb(round_mem[2]),
        mb(round_mem[1]),
        mb(limit),
    );
    let rep_limit = round_mem[2] + round_mem[2] / 20 + 20 * MIB;
    assert!(
        rep_private <= rep_limit,
        "300x repeat memory ({:.1} MB) grew more than 5% + 20 MB over round 3 ({:.1} MB, limit {:.1} MB)",
        mb(rep_private),
        mb(round_mem[2]),
        mb(rep_limit),
    );
}

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME and a GPU"]
fn viewer_handles_extreme_and_changing_sizes() {
    let Some(game) = std::env::var_os("MM_TEST_GAME").map(PathBuf::from) else { return };
    let pak = Index::open(&game.join("dota/pak01_dir.vpk")).unwrap();
    let shaders = Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap();
    let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll")).unwrap();
    let files = Files {
        game: &|p| pak.read(p).ok().flatten(),
        shaders: &|p| shaders.read(p).ok().flatten(),
        material_system: &dll,
    };
    let text = pak.read("scripts/items/items_game.txt").unwrap().unwrap();
    let all = Game { read: files.game, has: &|p| pak.has(p), paths: &|| pak.paths().map(String::from).collect(), table: false };
    let (plan, _) = staged(&text, &all, &[], "npc_dota_hero_axe", &[], &|_| {}).unwrap();

    let gpu = Arc::new(Gpu::open().unwrap());
    let mut library = Library::default();
    let mut viewer = Viewer::open(gpu.clone(), &files, &mut library, &dress(&plan, &[], &files, &[])).unwrap();

    let shot_at = |viewer: &Viewer, width: u32, height: u32, i: u32| Shot {
        clip: None,
        seconds: i as f32 / 30.0,
        turn: i as f32 * 0.05,
        passed: 1.0 / 30.0,
        camera: viewer.camera().clone(),
        width,
        height,
    };

    // 1x1 must give a valid picture (or an Err), never panic
    let tiny = viewer.frame(&shot_at(&viewer, 1, 1, 0)).unwrap();
    assert_eq!(tiny.len(), 4);

    // zero and oversized dimensions must return Err and leave the device usable
    let max_dim = gpu.max_image_dimension_2d();
    for (w, h) in [(0, 0), (0, 100), (100, 0), (max_dim + 1, 64), (64, max_dim + 1), (max_dim + 1, max_dim + 1), (u32::MAX, u32::MAX)] {
        let res = viewer.frame(&shot_at(&viewer, w, h, 1));
        assert!(res.is_err(), "expected Err for {w}x{h} (max_image_dimension_2d={max_dim})");
    }

    // device must still work after rejected sizes
    let recovered = viewer.frame(&shot_at(&viewer, 680, 420, 2)).unwrap();
    assert_eq!(recovered.len(), 680 * 420 * 4);

    // size changing every frame
    let mut changing = vec![(1, 1), (1, 512), (512, 1), (37, 19), (1600, 900), (680, 420)];
    for k in 0..54u32 {
        changing.push((64 + k * 23, 48 + (54 - k) * 15));
    }
    for (i, &(w, h)) in changing.iter().enumerate() {
        let px = viewer.frame(&shot_at(&viewer, w, h, 3 + i as u32)).unwrap();
        assert_eq!(px.len(), (w as usize) * (h as usize) * 4);
    }

    drop(viewer);
    assert_eq!(gpu.allocations(), (0, 0), "size test left GPU allocations live");
}
