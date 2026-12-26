//! Every catalog mod the window shows in 3D, unpacked and drawn at 0.5 s and 1.5 s: what opens,
//! what is empty or blank, what lacks a model, what leaves a hero unchanged, and which particle
//! renderers are skipped.
//!
//! `MM_TEST_GAME="<...>/dota 2 beta/game" MM_TEST_MODS="<...>/downloads" MM_MODS_OUT=<folder> cargo test --release -p mm-render --test mods -- --ignored --nocapture`
//!
//! `MM_MODS_OUT` keeps `report.tsv`, one row per hero mod or prop group; an interrupted run skips
//! `(category, file)` pairs already in `report.tsv`. `MM_MODS_ONLY` filters to one category (or a
//! comma-separated list). `MM_MODS_THREADS` is 3 when not set. `MM_TEST_CAPTURE` saves stacked
//! 0.5 s + 1.5 s PNGs (into `MM_MODS_OUT/shots` when set to `1`/`true`, or into its value as a path).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use mm_core::hero_preview::Game;
use mm_core::hero_preview_staged::staged;
use mm_core::item_builder_slots::stock_item_slots;
use mm_core::owner::owner_mod_look::{stage_mod, stage_prop, ModFiles};
use mm_core::vpk::Index;
use mm_core::vpk_shared::shared_index;
use mm_render::assembly::Files;
use mm_render::backdrop::Backdrop;
use mm_render::library::Library;
use mm_render::loadout::{dress, Dress, Worn};
use mm_render::prop;
use mm_render::stage::Stage;
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;
use serde_json::{json, Value};

const SIZE: (u32, u32) = (680, 420);
const HERO_CATEGORIES: [&str; 2] = ["heroes", "hero-items"];

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Drawn {
    f05: Vec<u8>,
    f15: Vec<u8>,
    empty: bool,
    draws: usize,
    missing: Vec<String>,
    undrawn: BTreeMap<String, usize>,
}

type StockFrames = Result<(Vec<u8>, Vec<u8>), String>;

struct Group {
    models: Vec<(String, Option<String>)>,
    particles: Vec<mm_core::hero_preview_fx::PlannedFx>,
    name: String,
}

impl From<&mm_core::owner::owner_mod_look::StagedProp> for Group {
    fn from(p: &mm_core::owner::owner_mod_look::StagedProp) -> Group {
        Group {
            models: p.models.clone(),
            particles: p.particles.clone(),
            name: p.groups.get(p.index).cloned().unwrap_or_default(),
        }
    }
}

struct Worker {
    game: PathBuf,
    vanilla: Arc<Vec<u8>>,
    stock_slots: Arc<HashMap<String, Vec<Value>>>,
    pak: Arc<Index>,
    shaders: Vec<Index>,
    material_system: Arc<Vec<u8>>,
    gpu: Arc<Gpu>,
    library: Library,
    stock_hero: HashMap<String, StockFrames>,
    bare_prop: Vec<u8>,
}

impl Worker {
    fn open(
        game: PathBuf,
        vanilla: Arc<Vec<u8>>,
        stock_slots: Arc<HashMap<String, Vec<Value>>>,
        pak: Arc<Index>,
        material_system: Arc<Vec<u8>>,
    ) -> Worker {
        let mut shaders = vec![Index::open(&game.join("dota/shaders_vulkan_dir.vpk")).unwrap()];
        if let Ok(core) = Index::open(&game.join("core/shaders_vulkan_dir.vpk")) {
            shaders.push(core);
        }
        let gpu = Arc::new(Gpu::open().unwrap());
        let mut library = Library::default();
        let bare_prop = render_bare_prop(gpu.clone(), &shaders, &material_system, &mut library);
        Worker {
            game,
            vanilla,
            stock_slots,
            pak,
            shaders,
            material_system,
            gpu,
            library,
            stock_hero: HashMap::new(),
            bare_prop,
        }
    }

    fn shader(&self, path: &str) -> Option<Vec<u8>> {
        self.shaders.iter().find_map(|pak| pak.read(path).ok().flatten())
    }

    fn draw_dress(&mut self, read: &dyn Fn(&str) -> Option<Vec<u8>>, dress: &Dress) -> Result<Drawn, String> {
        let shaders = &self.shaders;
        let files = Files {
            game: read,
            shaders: &|p| shaders.iter().find_map(|pak| pak.read(p).ok().flatten()),
            material_system: &self.material_system,
        };
        let mut viewer = Viewer::open(self.gpu.clone(), &files, &mut self.library, dress).map_err(|e| e.to_string())?;
        let empty = viewer.is_empty();
        let draws = viewer.draws();
        let missing = viewer.missing().to_vec();
        let undrawn = viewer.undrawn().clone();
        let camera = viewer.camera().clone();

        viewer.run(0.5);
        let shot05 = Shot {
            clip: None,
            seconds: 0.5,
            turn: 0.0,
            passed: 0.0,
            camera: camera.clone(),
            width: SIZE.0,
            height: SIZE.1,
        };
        let f05 = viewer.frame(&shot05).map_err(|e| e.to_string())?;

        viewer.run(1.0);
        let shot15 = Shot { seconds: 1.5, ..shot05 };
        let f15 = viewer.frame(&shot15).map_err(|e| e.to_string())?;

        Ok(Drawn { f05, f15, empty, draws, missing, undrawn })
    }

    /// Stock hero at 0.5 s and 1.5 s, cached per hero on this worker thread.
    fn stock_frames(&mut self, hero: &str) -> StockFrames {
        if let Some(cached) = self.stock_hero.get(hero) {
            return cached.clone();
        }
        let pak = self.pak.clone();
        let slots = self.stock_slots.get(hero).cloned().unwrap_or_default();
        let read = |p: &str| pak.read(p).ok().flatten();
        let has = |p: &str| pak.has(p);
        let paths = || pak.paths().map(String::from).collect::<Vec<_>>();
        let game = Game { read: &read, has: &has, paths: &paths, table: false };
        let res = staged(&self.vanilla, &game, &[], hero, &slots, &|_| {}).and_then(|(plan, _)| {
            let files = Files {
                game: &read,
                shaders: &|p| self.shader(p),
                material_system: &self.material_system,
            };
            let dressed = dress(&plan, &[], &files, &[]);
            self.draw_dress(&read, &dressed).map(|d| (d.f05, d.f15))
        });
        self.stock_hero.insert(hero.to_string(), res.clone());
        res
    }

    fn run_mod(
        &mut self,
        category: &str,
        file: &str,
        zip: &Path,
        unpack_dir: &Path,
        capture: Option<&Path>,
    ) -> Vec<String> {
        let _clean = TempDir(unpack_dir.to_path_buf());
        let files = match ModFiles::open(zip, unpack_dir, &self.game) {
            Ok(f) => f,
            Err(e) => return vec![row(category, file, "", &format!("error {}", clean_cell(&e)), "")],
        };
        if HERO_CATEGORIES.contains(&category) {
            vec![self.run_hero_mod(category, file, &files, capture)]
        } else {
            self.run_prop_mod(category, file, &files, capture)
        }
    }

    fn run_hero_mod(&mut self, category: &str, file: &str, mod_files: &ModFiles, capture: Option<&Path>) -> String {
        let hint = hint_of_file(file);
        let Some(hero) = mod_files.hero(&hint) else {
            return row(category, file, "", "error no hero detected", "");
        };
        let (plan, near) = match stage_mod(mod_files, &self.vanilla, &hero, &|_| {}) {
            Ok(p) => p,
            Err(e) => return row(category, file, &hero, &format!("error {}", clean_cell(&e)), ""),
        };
        let read = |p: &str| mod_files.read(p);
        let dressed = {
            let files = Files {
                game: &read,
                shaders: &|p| self.shader(p),
                material_system: &self.material_system,
            };
            dress(&plan, &near, &files, &[])
        };
        let drawn = match self.draw_dress(&read, &dressed) {
            Ok(d) => d,
            Err(e) => return row(category, file, &hero, &format!("error {}", clean_cell(&e)), ""),
        };
        if let Some(dir) = capture {
            save_stacked(&shot_path(dir, category, file, None), &drawn.f05, &drawn.f15);
        }
        let undrawn = format_undrawn(&drawn.undrawn);
        let verdict = if drawn.empty || drawn.draws == 0 {
            "empty".to_string()
        } else if drawn.draws <= 1 || is_flat(&drawn.f05) || is_flat(&drawn.f15) {
            "blank".to_string()
        } else if !drawn.missing.is_empty() {
            format!("missing {}", drawn.missing.join(" "))
        } else {
            match self.stock_frames(&hero) {
                Ok((s05, s15)) => {
                    let diff = changed_rgb(&s05, &drawn.f05).max(changed_rgb(&s15, &drawn.f15));
                    if diff < 0.02 { "same".to_string() } else { "ok".to_string() }
                }
                Err(e) => format!("error stock {}", clean_cell(&e)),
            }
        };
        row(category, file, &hero, &verdict, &undrawn)
    }

    fn run_prop_mod(&mut self, category: &str, file: &str, mod_files: &ModFiles, capture: Option<&Path>) -> Vec<String> {
        let first = match stage_prop(mod_files, category, 0) {
            Ok(p) => p,
            Err(e) => return vec![row(category, file, "", &format!("error {}", clean_cell(&e)), "")],
        };
        let total = first.groups.len().max(1);
        let mut rows = Vec::with_capacity(total);
        for index in 0..total {
            let staged = if index == 0 {
                Ok(Group::from(&first))
            } else {
                stage_prop(mod_files, category, index).map(|p| Group::from(&p))
            };
            let group = match staged {
                Ok(s) => s,
                Err(e) => {
                    rows.push(row(category, file, &format!("group-{index}"), &format!("error {}", clean_cell(&e)), ""));
                    continue;
                }
            };
            let read = |p: &str| mod_files.read(p);
            let dressed = {
                let files = Files {
                    game: &read,
                    shaders: &|p| self.shader(p),
                    material_system: &self.material_system,
                };
                prop::dress(&group.models, &group.particles, &files)
            };
            let drawn = match self.draw_dress(&read, &dressed) {
                Ok(d) => d,
                Err(e) => {
                    rows.push(row(category, file, &group.name, &format!("error {}", clean_cell(&e)), ""));
                    continue;
                }
            };
            if let Some(dir) = capture {
                save_stacked(&shot_path(dir, category, file, Some(index)), &drawn.f05, &drawn.f15);
            }
            let undrawn = format_undrawn(&drawn.undrawn);
            let blank = drawn.draws <= 1
                || is_flat(&drawn.f05)
                || is_flat(&drawn.f15)
                || changed_rgb(&drawn.f05, &self.bare_prop) < 0.02
                || changed_rgb(&drawn.f15, &self.bare_prop) < 0.02;
            let verdict = if drawn.empty {
                "empty".to_string()
            } else if blank {
                "blank".to_string()
            } else if !drawn.missing.is_empty() {
                format!("missing {}", drawn.missing.join(" "))
            } else {
                "ok".to_string()
            };
            rows.push(row(category, file, &group.name, &verdict, &undrawn));
        }
        rows
    }
}

/// Renders the bare default prop backdrop once so blank prop draws can be detected accurately.
fn render_bare_prop(gpu: Arc<Gpu>, shaders: &[Index], material_system: &[u8], library: &mut Library) -> Vec<u8> {
    let files = Files {
        game: &|_| None,
        shaders: &|p| shaders.iter().find_map(|pak| pak.read(p).ok().flatten()),
        material_system,
    };
    let bare = Dress {
        backdrop: Some(Backdrop::read(&Value::Null, &|_| None, false)),
        effects: vec![],
        turns: Default::default(),
        motions: vec![],
        swaps: Default::default(),
        gems: vec![],
        creature: false,
        others: vec![],
        hero: Worn::default(),
        items: vec![],
        pedestal: None,
        ground: vec![],
        scale: 1.0,
        place: None,
        fit: false,
        stage: Stage::read(&HashMap::new()),
    };
    let mut viewer = Viewer::open(gpu, &files, library, &bare).unwrap();
    let shot = Shot {
        clip: None,
        seconds: 0.0,
        turn: 0.0,
        passed: 0.0,
        camera: viewer.camera().clone(),
        width: SIZE.0,
        height: SIZE.1,
    };
    viewer.frame(&shot).unwrap()
}

fn read_material_system(game: &Path) -> Vec<u8> {
    let candidates = [
        "bin/win64/materialsystem2.dll",
        "bin/linuxsteamrt64/libmaterialsystem2.so",
        "bin/osx64/libmaterialsystem2.dylib",
    ];
    let path = candidates.iter().map(|p| game.join(p)).find(|p| p.is_file()).expect("materialsystem2 not found");
    std::fs::read(path).unwrap()
}

fn build_stock_slots(vanilla: &[u8]) -> HashMap<String, Vec<Value>> {
    let mut by_hero: HashMap<String, Vec<Value>> = HashMap::new();
    let Ok(all) = stock_item_slots(vanilla) else {
        return by_hero;
    };
    for s in all {
        if s.ability_fx.is_some() || s.target_id.is_empty() {
            continue;
        }
        let val = json!({ "slot": s.slot, "stock": s.target_id });
        for h in s.hero_ids {
            let short = h.trim_start_matches("npc_dota_hero_").to_string();
            by_hero.entry(short).or_default().push(val.clone());
        }
    }
    by_hero
}

fn hint_of_file(file: &str) -> String {
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(file);
    stem.replace(['_', '-'], " ")
}

fn clean_cell(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

fn row(category: &str, file: &str, subject: &str, verdict: &str, undrawn: &str) -> String {
    format!("{category}\t{file}\t{}\t{}\t{}", clean_cell(subject), clean_cell(verdict), clean_cell(undrawn))
}

fn format_undrawn(map: &BTreeMap<String, usize>) -> String {
    map.iter().map(|(why, n)| format!("{}={n}", clean_cell(why))).collect::<Vec<_>>().join(", ")
}

/// True when the whole image is essentially a single flat colour (e.g. solid black).
fn is_flat(pixels: &[u8]) -> bool {
    let mut chunks = pixels.as_chunks::<4>().0.iter();
    let Some(first) = chunks.next() else {
        return true;
    };
    let (mut min, mut max) = ([first[0], first[1], first[2]], [first[0], first[1], first[2]]);
    for p in chunks {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (0..3).all(|i| max[i] - min[i] <= 8)
}

/// Share of RGB pixels that differ visibly (> 12 out of 255 in any channel), in percent.
fn changed_rgb(a: &[u8], b: &[u8]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let differ = |(x, y): (&[u8; 4], &[u8; 4])| (0..3).any(|i| x[i].abs_diff(y[i]) > 12);
    let n = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|pair| differ(*pair)).count();
    n as f32 * 400.0 / a.len() as f32
}

fn verdict_kind(verdict: &str) -> &str {
    verdict.split_whitespace().next().unwrap_or("error")
}

fn shot_path(dir: &Path, category: &str, file: &str, group: Option<usize>) -> PathBuf {
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(file);
    let safe: String =
        stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let name = match group {
        Some(i) => format!("{safe}-g{i}.png"),
        None => format!("{safe}.png"),
    };
    dir.join(category).join(name)
}

fn save_stacked(path: &Path, top: &[u8], bottom: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::File::create(path) else {
        return;
    };
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1 * 2);
    png.set_color(png::ColorType::Rgba);
    let opaque: Vec<u8> = top
        .as_chunks::<4>()
        .0
        .iter()
        .chain(bottom.as_chunks::<4>().0)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    if let Ok(mut writer) = png.write_header() {
        let _ = writer.write_image_data(&opaque);
    }
}

fn collect_mods(mods_dir: &Path, only: &[String], done: &HashSet<(String, String)>) -> Vec<(String, String, PathBuf)> {
    let mut cats: Vec<(String, PathBuf)> = std::fs::read_dir(mods_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .filter(|(cat, _)| only.is_empty() || only.iter().any(|o| o == cat))
        .collect();
    cats.sort_by(|a, b| a.0.cmp(&b.0));

    let mut jobs = Vec::new();
    for (cat, dir) in cats {
        let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
            .filter(|(name, _)| name.to_lowercase().ends_with(".zip"))
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in files {
            if !done.contains(&(cat.clone(), name.clone())) {
                jobs.push((cat.clone(), name, path));
            }
        }
    }
    jobs
}

fn capture_dir(out: Option<&Path>) -> Option<PathBuf> {
    let val = std::env::var_os("MM_TEST_CAPTURE")?;
    let s = val.to_string_lossy();
    if s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false") {
        None
    } else if s == "1" || s.eq_ignore_ascii_case("true") {
        Some(out.map(|d| d.join("shots")).unwrap_or_else(|| PathBuf::from("mods-shots")))
    } else {
        Some(PathBuf::from(val))
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

#[test]
#[ignore = "needs a Dota 2 install in MM_TEST_GAME, downloaded mods in MM_TEST_MODS, and a GPU"]
fn every_mod_opens_and_draws() {
    let (Some(game), Some(mods_dir)) =
        (std::env::var_os("MM_TEST_GAME").map(PathBuf::from), std::env::var_os("MM_TEST_MODS").map(PathBuf::from))
    else {
        return;
    };
    let out = std::env::var_os("MM_MODS_OUT").map(PathBuf::from);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
    }
    let capture = capture_dir(out.as_deref());
    if let Some(dir) = &capture {
        std::fs::create_dir_all(dir).unwrap();
    }
    let only: Vec<String> = std::env::var("MM_MODS_ONLY")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    let threads = std::env::var("MM_MODS_THREADS").ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(3).max(1);

    let report_path = out.as_ref().map(|d| d.join("report.tsv"));
    let existing = report_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let done: HashSet<(String, String)> = existing
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\t');
            Some((cols.next()?.to_string(), cols.next()?.to_string()))
        })
        .collect();

    let jobs = collect_mods(&mods_dir, &only, &done);
    let all_rows = Mutex::new(Vec::<String>::new());
    let started = Instant::now();
    if !jobs.is_empty() {
        let pak = shared_index(&game.join("dota/pak01_dir.vpk")).unwrap();
        let vanilla = Arc::new(pak.read("scripts/items/items_game.txt").unwrap().unwrap());
        let stock_slots = Arc::new(build_stock_slots(&vanilla));
        let material_system = Arc::new(read_material_system(&game));

        let temp_root = TempDir(std::env::temp_dir().join(format!("mm-render-mods-{}", std::process::id())));
        std::fs::create_dir_all(&temp_root.0).unwrap();

        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads.min(jobs.len()) {
                let game = game.clone();
                let vanilla = vanilla.clone();
                let stock_slots = stock_slots.clone();
                let pak = pak.clone();
                let material_system = material_system.clone();
                let jobs = &jobs;
                let next = &next;
                let all_rows = &all_rows;
                let report_path = report_path.as_deref();
                let capture = capture.as_deref();
                let temp_root = &temp_root.0;

                s.spawn(move || {
                    let mut worker = Worker::open(game, vanilla, stock_slots, pak, material_system);
                    loop {
                        let idx = next.fetch_add(1, Ordering::Relaxed);
                        let Some((cat, file, zip)) = jobs.get(idx) else { break };
                        let unpack_dir = temp_root.join(format!("m{idx}"));
                        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            worker.run_mod(cat, file, zip, &unpack_dir, capture)
                        }));
                        let lines = match res {
                            Ok(lines) => lines,
                            Err(payload) => {
                                let msg = panic_message(payload);
                                vec![row(cat, file, "", &format!("error panic: {}", clean_cell(&msg)), "")]
                            }
                        };
                        let mut guard = all_rows.lock().unwrap();
                        if let Some(path) = report_path {
                            let mut f = std::fs::File::options().create(true).append(true).open(path).unwrap();
                            for l in &lines {
                                writeln!(f, "{l}").unwrap();
                            }
                        }
                        guard.extend(lines);
                    }
                });
            }
        });
    }

    let rows = all_rows.into_inner().unwrap();
    let mut counts: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for line in existing.lines().chain(rows.iter().map(String::as_str)) {
        let mut cols = line.split('\t');
        let (Some(cat), Some(_file), Some(_subj), Some(verdict)) = (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        if !only.is_empty() && !only.iter().any(|o| o == cat) {
            continue;
        }
        *counts.entry(cat.to_string()).or_default().entry(verdict_kind(verdict).to_string()).or_default() += 1;
    }

    println!("{} new mods ({} new rows) in {} s", jobs.len(), rows.len(), started.elapsed().as_secs());
    for (cat, by_verdict) in &counts {
        let summary: Vec<String> = by_verdict.iter().map(|(v, n)| format!("{v}={n}")).collect();
        println!("{cat}: {}", summary.join(" "));
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn flat_and_changed_detect_blank_and_same_pictures() {
        let flat = [20u8, 22, 24, 255].repeat(16);
        assert!(is_flat(&flat));
        assert!(changed_rgb(&flat, &flat) < 0.01);

        let mut drawn = flat.clone();
        drawn[0] = 200;
        drawn[1] = 180;
        drawn[2] = 40;
        assert!(!is_flat(&drawn));
        assert!(changed_rgb(&flat, &drawn) > 5.0);
    }

    #[test]
    fn filename_hint_and_verdict_formatting() {
        assert_eq!(hint_of_file("shadow_shaman-purple.zip"), "shadow shaman purple");
        assert_eq!(verdict_kind("missing models/a.vmdl"), "missing");
        assert_eq!(verdict_kind("error no models"), "error");
        assert_eq!(verdict_kind("ok"), "ok");

        let mut u = BTreeMap::new();
        u.insert("bloom only".into(), 2);
        u.insert("projected".into(), 1);
        assert_eq!(format_undrawn(&u), "bloom only=2, projected=1");
    }
}
