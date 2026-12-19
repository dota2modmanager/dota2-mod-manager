//! Models out of the installed game as glTF, for a 3D preview of a hero in the chosen items
//! (issue #417).
//!
//! The Source 2 toolchain (toolchain.rs) turns a compiled model straight out of pak01 into a GLB
//! with its textures as PNG files beside it, and with the clips asked for. Most of an export is
//! the program starting, so the models a preview asks for go out in one call.
//!
//! The export runs as a child process; a caller waits on it off the main thread. The cache lives
//! in userData under the game's build: a new build can change any model, so the old cache goes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use indexmap::{IndexMap, IndexSet};
use sha1::{Digest, Sha1};

/// A model path as the game names it, compiled or not, or None for one that is not a model. Any
/// first folder: a mod's effect draws its model where its author put it
/// ("kisilev_ind/models/ancient/dragon.vmdl").
pub fn model_file(model: &str) -> Option<String> {
    let m = model.replace('\\', "/");
    let m = m.trim();
    let low = m.to_lowercase();
    let stem = low.strip_suffix(".vmdl_c").or_else(|| low.strip_suffix(".vmdl"))?;
    let ok = stem.split_once('/').is_some_and(|(first, rest)| !first.is_empty() && !rest.is_empty())
        && stem.bytes().all(|c| c.is_ascii_alphanumeric() || b"_/.-".contains(&c));
    // the lazy ([\w/.-]+?) before .vmdl(_c)$ takes the shortest stem, which is this one
    (ok && !stem.contains("..")).then(|| format!("{stem}.vmdl_c"))
}

/// Where the toolchain puts a model's GLB under its output folder: the archive's layout, .glb for .vmdl_c.
pub fn glb_at(root: &Path, file: &str) -> PathBuf {
    let rel = file.strip_suffix(".vmdl_c").map_or(file.to_string(), |s| format!("{s}.glb"));
    rel.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
}

/// The GLB a model's export left, or None. Asked for one model the toolchain names the file after
/// -o; but a body that brings its physics along is two files, and then -o is a folder holding the
/// archive's layout: abaddon.glb/models/heroes/abaddon/abaddon.glb.
pub fn found_glb(root: &Path, file: &str) -> Option<PathBuf> {
    let at = glb_at(root, file);
    let meta = std::fs::metadata(&at).ok()?;
    if meta.is_file() {
        return Some(at);
    }
    let inside = glb_at(&at, file);
    (meta.is_dir() && inside.is_file()).then_some(inside)
}

/// A gameinfo.gi that sends the toolchain to this game folder for what a lone file refers to.
pub fn game_info(dota: &str) -> String {
    format!(
        "\"GameInfo\"\n{{\n\tFileSystem\n\t{{\n\t\tSearchPaths\n\t\t{{\n\t\t\tGame\t\"{}\"\n\t\t}}\n\t}}\n}}\n",
        dota.replace('\\', "/")
    )
}

/// A folder of files just written, removed: a scanner reading a fresh file holds it a moment, and
/// a folder still holding it is not removed, so this tries a few times before it leaves it.
pub fn remove_soon(dir: &Path) {
    for wait in [0u64, 100, 300, 800] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
    }
}

/// The folders of earlier runs under a mod's root that a held file kept from going (remove_soon):
/// any a minute old, so none of a run still going is touched.
fn sweep(root: &Path) {
    let old = |e: &std::fs::DirEntry| {
        e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 60)
    };
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if (name.starts_with("pending-") || name == "vpk") && old(&e) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// A clip name no model has: the bones without any animation.
const NO_CLIP: &str = "mm-no-clip";

/// Which clips an export keeps: every one, or these (none is the bones alone).
#[derive(Debug, Clone, PartialEq)]
pub enum Clips {
    All,
    Some(Vec<String>),
}

/// The toolchain's arguments for these models out of this archive into this folder.
pub fn export_args(pak_file: &str, out: &str, files: &[String], clips: &Clips, materials: bool) -> Vec<String> {
    let s = |x: &str| x.to_string();
    let mut args = vec![s("-i"), s(pak_file), s("-o"), s(out), s("-d")];
    match clips {
        // a body for its clips alone: the window has its pictures already
        Clips::All => {
            args.extend([s("-f"), files.join(","), s("--gltf_export_format"), s("glb"), s("--gltf_export_animations")]);
            if materials {
                args.push(s("--gltf_export_materials"));
            }
        }
        Clips::Some(list) => {
            if !files.is_empty() {
                args.extend([s("-f"), files.join(",")]);
            }
            args.extend([s("--gltf_export_format"), s("glb"), s("--gltf_export_materials")]);
            // the toolchain writes a model's bones only with its clips; a wearable gets a list
            // that names no clip, so it follows the body's bones without its own animations
            args.extend([
                s("--gltf_export_animations"),
                s("--gltf_animation_list"),
                if list.is_empty() { s(NO_CLIP) } else { list.join(",") },
            ]);
        }
    }
    args
}

fn base_of(root: &Path, texture: &str) -> PathBuf {
    let t = texture.strip_suffix(".vtex").unwrap_or(texture);
    // path.join takes either slash
    t.split(['/', '\\']).fold(root.to_path_buf(), |p, part| p.join(part))
}

/// A texture path the toolchain may be asked for: in a folder, any folder (Vengeful Spirit's arcana
/// wings reflect a cube map kept under models/, which a materials/-only rule left out, and the wings
/// drew black), and never above it.
fn sprite_path(t: &str) -> bool {
    t.strip_suffix(".vtex").is_some_and(|r| {
        r.split_once('/').is_some_and(|(top, rest)| !top.is_empty() && !rest.is_empty())
            && r.bytes().all(|c| c.is_ascii_alphanumeric() || b"_/.-".contains(&c))
    }) && !t.contains("..")
}

fn names_in(dir: &Path) -> Option<Vec<String>> {
    Some(std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// `rest` as /_seq(0_\d+|\d+)\.png$/i: some "_seq" whose tail is digits, or 0_ and digits.
fn sheet_frame_suffix(rest: &str) -> bool {
    let l = rest.to_lowercase();
    let Some(body) = l.strip_suffix(".png") else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    body.match_indices("_seq").any(|(i, _)| {
        let t = &body[i + 4..];
        digits(t) || t.strip_prefix("0_").is_some_and(digits)
    })
}

/// Where a texture's picture landed: the file itself, or the largest frame of its sheet.
pub fn sprite_at(root: &Path, texture: &str) -> Option<PathBuf> {
    let base = base_of(root, texture);
    let png = PathBuf::from(format!("{}.png", base.to_string_lossy()));
    if png.exists() {
        return Some(png);
    }
    let dir = base.parent()?;
    let names = names_in(dir)?;
    // a sheet comes out as frames of its first sequence (name_seq0_3.png), or a picture per
    // sequence (name_seq12.png: Crystal Maiden's fleks3); missed, its systems drew solid dots
    let stem = base.file_name()?.to_string_lossy().to_lowercase();
    let mut frames: Vec<PathBuf> = names
        .iter()
        .filter(|n| {
            let l = n.to_lowercase();
            l.starts_with(&format!("{stem}_seq")) && n.get(stem.len()..).is_some_and(sheet_frame_suffix)
        })
        .map(|n| dir.join(n))
        .collect();
    // a stable sort by size, largest first, after the directory's own order
    frames.sort_by_key(|p| std::cmp::Reverse(size(p)));
    frames.into_iter().next()
}

/// A cube texture's picture: its six faces as one strip, made once and kept beside them as name.png.
pub fn cube_at(root: &Path, texture: &str) -> Option<PathBuf> {
    let base = base_of(root, texture).to_string_lossy().into_owned();
    let faces: Vec<PathBuf> =
        crate::png_strip::CUBE_FACES.iter().map(|f| PathBuf::from(format!("{base}_{f}.png"))).collect();
    if !faces.iter().all(|f| f.exists()) {
        return None;
    }
    let bytes: Vec<Vec<u8>> = faces.iter().map(|f| std::fs::read(f).unwrap_or_default()).collect();
    let strip = crate::png_strip::cube_strip(&bytes)?;
    let at = PathBuf::from(format!("{base}.png"));
    std::fs::write(&at, strip).ok()?;
    Some(at)
}

/// A sheet's frames as the toolchain writes them (name_seqN_frame.png or name_seqN.png), by
/// sequence then frame, keyed `texture#seq=N&frame=F`; 128 MB at most.
pub fn sprite_frames(root: &Path, texture: &str) -> Vec<(String, PathBuf)> {
    let base = base_of(root, texture);
    let (Some(dir), Some(stem)) = (base.parent(), base.file_name()) else { return vec![] };
    let stem = stem.to_string_lossy().to_lowercase();
    let Some(names) = names_in(dir) else { return vec![] };
    let mut found: Vec<(f64, f64, PathBuf)> = names
        .iter()
        .filter_map(|file| {
            if !file.to_lowercase().starts_with(&format!("{stem}_seq")) {
                return None;
            }
            let rest = file.get(stem.len()..)?.to_lowercase();
            let body = rest.strip_prefix("_seq")?.strip_suffix(".png")?;
            let (seq, frame) = body.split_once('_').map_or((body, None), |(a, b)| (a, Some(b)));
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
            if !digits(seq) || frame.is_some_and(|f| !digits(f)) {
                return None;
            }
            let n = |s: &str| s.parse::<f64>().unwrap_or(f64::INFINITY);
            Some((n(seq), frame.map_or(0.0, n), dir.join(file)))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut bytes = 0u64;
    found
        .into_iter()
        .take(4096)
        .filter_map(|(seq, frame, file)| {
            bytes += size(&file);
            (bytes <= 128 * 1024 * 1024)
                .then(|| (format!("{texture}#seq={}&frame={}", crate::js::number(seq), crate::js::number(frame)), file))
        })
        .collect()
}

/// How many exports run at once: half the machine's cores, two to six. Most of an export is the
/// program opening the game's archive, which is work for a core, not the disk.
fn max_exports() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    (cores / 2).clamp(2, 6)
}

/// Runs the toolchain: its exe and arguments.
pub type Run = Box<dyn Fn(&Path, &[String]) -> Result<(), String> + Send + Sync>;

struct Slots {
    running: usize,
    busy: HashSet<String>,
}

/// GLB files of the game's models, made on demand and kept per game build.
pub struct ModelGlb {
    base: PathBuf,
    vrf: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    game: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    run: Run,
    log: Box<dyn Fn(&str) + Send + Sync>,
    slots: Mutex<Slots>,
    changed: Condvar,
    max: usize,
}

impl ModelGlb {
    pub fn new(
        user_data: &Path,
        vrf: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
        game: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
        run: Run,
        log: Box<dyn Fn(&str) + Send + Sync>,
    ) -> ModelGlb {
        ModelGlb {
            base: user_data.join("models3d"),
            vrf,
            game,
            run,
            log,
            slots: Mutex::new(Slots { running: 0, busy: HashSet::new() }),
            changed: Condvar::new(),
            max: max_exports(),
        }
    }

    /// A file on its way is waited for, not exported a second time over itself; a few exports
    /// at once, the rest wait their turn.
    fn export_once(&self, root: &Path, files: &[String], work: impl FnOnce(&[String])) {
        let key = |f: &String| format!("{}|{f}", root.to_string_lossy());
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let busy: Vec<String> = files.iter().map(key).filter(|k| slots.busy.contains(k)).collect();
        let fresh: Vec<String> = files.iter().filter(|f| !slots.busy.contains(&key(f))).cloned().collect();
        if !fresh.is_empty() {
            for f in &fresh {
                slots.busy.insert(key(f));
            }
            while slots.running >= self.max {
                slots = self.changed.wait(slots).unwrap_or_else(|e| e.into_inner());
            }
            slots.running += 1;
            drop(slots);
            work(&fresh);
            slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.running -= 1;
            for f in &fresh {
                slots.busy.remove(&key(f));
            }
            self.changed.notify_all();
        }
        while busy.iter().any(|k| slots.busy.contains(k)) {
            slots = self.changed.wait(slots).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// This build's folder, made empty the first time a build is seen.
    fn build_root(&self, game: &Path) -> PathBuf {
        let stamp = crate::pak_stamp::game_schema_stamp(game).unwrap_or_else(|_| "unknown".into());
        let hash = hex::encode(Sha1::digest(stamp.as_bytes()));
        let dir = self.base.join(&hash[..12]);
        if !dir.exists() {
            let _ = std::fs::remove_dir_all(&self.base);
            let _ = std::fs::create_dir_all(&dir);
        }
        dir
    }

    fn error(&self, what: &str, e: &str) {
        (self.log)(&format!("{what} failed ({e})"));
    }

    /// The GLB of each model, exported if it is not in the cache yet; a model the game lacks, or
    /// any model when the toolchain is not downloaded, is None. `models` as items_game names them;
    /// `clips` the animation clips to keep, for the hero's body (wearables follow its bones).
    pub fn glbs(&self, models: &[String], clips: &Clips, materials: bool) -> IndexMap<String, Option<PathBuf>> {
        let mut out: IndexMap<String, Option<PathBuf>> = models.iter().map(|m| (m.clone(), None)).collect();
        let (Some(game), Some(exe)) = ((self.game)(), (self.vrf)()) else { return out };
        let pak = game.join("dota").join("pak01_dir.vpk");
        // the clips are part of the file: a body with its idle is another cache entry than one without
        let folder = match clips {
            Clips::All if materials => "full".to_string(),
            Clips::All => "motions".to_string(),
            Clips::Some(c) if !c.is_empty() => {
                let joined: String =
                    c.join("-").chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-').collect();
                format!("clips-{joined}")
            }
            Clips::Some(_) => "bones".to_string(),
        };
        let root = self.build_root(&game).join(folder);
        let files: Vec<(String, Option<String>)> = models.iter().map(|m| (m.clone(), model_file(m))).collect();
        let missing = || -> Vec<String> {
            let mut seen = Vec::new();
            for f in files.iter().filter_map(|(_, f)| f.clone()) {
                if found_glb(&root, &f).is_none() && !seen.contains(&f) {
                    seen.push(f);
                }
            }
            seen
        };
        let wanted = missing();
        if !wanted.is_empty() {
            self.export_once(&root, &wanted, |wanted| {
                let started = Instant::now();
                // one model alone, the toolchain takes -o for the file itself, not a folder
                let to = if wanted.len() == 1 { glb_at(&root, &wanted[0]) } else { root.clone() };
                let made = if wanted.len() == 1 {
                    to.parent().map(Path::to_path_buf).unwrap_or(root.clone())
                } else {
                    root.clone()
                };
                let r = std::fs::create_dir_all(&made).map_err(|e| e.to_string()).and_then(|()| {
                    (self.run)(
                        &exe,
                        &export_args(&pak.to_string_lossy(), &to.to_string_lossy(), wanted, clips, materials),
                    )
                });
                match r {
                    Ok(()) => (self.log)(&format!(
                        "models 3d: {} exported in {} ms",
                        wanted.len(),
                        started.elapsed().as_millis()
                    )),
                    Err(e) => self.error("models 3d: export", &e),
                }
            });
        }
        for (m, f) in &files {
            if let Some(f) = f {
                out.insert(m.clone(), found_glb(&root, f));
            }
        }
        out
    }

    /// The game's own map whole, light enough for the Optimization window (map_scene.rs): exported
    /// once per game build, made light, and the toolchain's heavy export removed. None without
    /// the game or the toolchain, or when the export failed (said in the log).
    pub fn map_world(&self, word: Option<&str>) -> Option<PathBuf> {
        let game = (self.game)()?;
        // another of the game's maps (a terrain: "winter" for dota_winter.vpk), each in a cache of its own
        let word = word.filter(|w| !w.is_empty() && w.len() <= 16 && w.bytes().all(|b| b.is_ascii_alphanumeric()));
        let map = game.join("dota").join("maps").join(word.map_or("dota.vpk".to_string(), |w| format!("dota_{w}.vpk")));
        self.map_world_at(&map, &word.map_or("map".to_string(), |w| format!("map-{w}")))
    }

    /// The same for any map archive (a catalog terrain's maps/dota.vpk), cached under `key`.
    pub fn map_world_at(&self, map: &Path, key: &str) -> Option<PathBuf> {
        let game = (self.game)()?;
        let exe = (self.vrf)()?;
        let root = self.build_root(&game).join(key);
        let light = root.join(crate::map_scene::LIGHT_FILE);
        if light.is_file() {
            return Some(light);
        }
        let map = map.to_path_buf();
        if !map.is_file() {
            return None;
        }
        self.export_once(&root, &["maps/dota/world".to_string()], |_| {
            if light.is_file() {
                return;
            }
            let started = Instant::now();
            let raw = root.join("export");
            let made = (|| -> Result<(), String> {
                std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;
                let world = raw.join("world.glb");
                (self.run)(&exe, &crate::map_scene::export_args(&map.to_string_lossy(), &world.to_string_lossy()))?;
                // each copy's tint, from the map's world node beside the world
                let node =
                    crate::vpk::read_entry_file(&map, crate::map_scene::WORLD_NODE).ok().flatten().map(|(b, _)| b);
                // the map's entity lumps
                let lumps: Vec<Vec<u8>> = crate::vpk::Index::open(&map)
                    .map(|ix| {
                        ix.paths()
                            .filter(|p| p.ends_with(".vents_c"))
                            .filter_map(|p| ix.read(p).ok().flatten())
                            .collect()
                    })
                    .unwrap_or_default();
                // and the pictures of the map's light, from the game's files: the clouds the global
                // light casts, the way the water runs
                let mut own: Vec<(&str, Vec<u8>)> = Vec::new();
                let clouds = crate::map_build::global_light(&lumps)
                    .get("cloud_texture")
                    .and_then(serde_json::Value::as_str)
                    .map(String::from);
                for (texture, name) in [(clouds, "clouds"), (crate::map_build::water_flow_map(&lumps), "waterFlow")] {
                    let Some(texture) = texture else { continue };
                    match light_picture(&self.run, &exe, &game, &map, &texture, &raw.join(name)) {
                        Ok(png) => own.push((name, png)),
                        Err(e) => self.error(&format!("map 3d: the {name} picture"), &e),
                    }
                }
                let own: Vec<(&str, &[u8])> = own.iter().map(|(n, b)| (*n, b.as_slice())).collect();
                // and the world layers the map starts with off
                let hidden = crate::map_build::hidden_layers(&lumps);
                // and the materials its world node swaps in, their pictures beside the export
                // and the outposts in the material sets of the sides that hold them as the game starts
                let mut sets = outpost_sets(&game, &map, &lumps);
                // and the layers' trees in a set no other tree wears
                sets.extend(layer_sets(&game, &map, &lumps, &hidden));
                let mut wanted: Vec<String> =
                    node.as_deref().map(crate::map_swaps::material_swaps).unwrap_or_default().into_iter().map(|s| s.material).collect();
                wanted.extend(sets.iter().flat_map(|s| s.swap.values().cloned()));
                let swaps = swap_materials(&self.run, &exe, &game, &map, &wanted, &raw);
                // and the skinned props (the shopkeepers) in their idle's first frame, not their bind pose
                let pak = game.join("dota").join("pak01_dir.vpk");
                let paks = crate::vpk::Index::open(&pak).ok();
                let pose_of = |stem: &str| idle_pose(&self.run, &exe, &pak, paks.as_ref()?, stem, &raw.join("poses"));
                let bytes = crate::map_scene::slim(&world, node.as_deref(), &lumps, &hidden, &swaps, &sets, &pose_of, &own, 256)?;
                // and the grass that stands on the ground; a map without any goes as it is
                let bytes = match with_grass(&self.run, &exe, &game, &map, &hidden, &raw, &bytes) {
                    Ok(b) => b.unwrap_or(bytes),
                    Err(e) => {
                        self.error("map 3d: the grass", &e);
                        bytes
                    }
                };
                let part = root.join(format!("{}.part", crate::map_scene::LIGHT_FILE));
                std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
                std::fs::rename(&part, &light).map_err(|e| e.to_string())
            })();
            // the heavy export is a few hundred megabytes the light copy no longer needs, and so is
            // a light copy made the old way
            let _ = std::fs::remove_dir_all(&raw);
            for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".glb") && name != crate::map_scene::LIGHT_FILE {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            match made {
                Ok(()) => (self.log)(&format!("map 3d: made in {} ms", started.elapsed().as_millis())),
                Err(e) => self.error("map 3d: export", &e),
            }
        });
        light.is_file().then_some(light)
    }

    /// A folder of this build's cache for loose game files of one source (a catalog mod's
    /// models, map_mod_trees.rs), by a key of the caller's; None without the game.
    pub fn loose_root(&self, key: &str) -> Option<PathBuf> {
        let game = (self.game)()?;
        let hash = hex::encode(Sha1::digest(key.as_bytes()));
        Some(self.build_root(&game).join("mods").join(&hash[..12]))
    }

    /// The GLB of a model among the loose files under `root` (map_mod_trees::source_of), exported
    /// once; None when it is not there or the export failed.
    pub fn loose(&self, root: &Path, model: &str) -> Option<PathBuf> {
        self.loose_with(root, model, &[])
    }

    /// The same under these clips (a catalog hero mod's body keeps its loadout and idle, mod_look.rs);
    /// each list of clips is a file of its own.
    pub fn loose_with(&self, root: &Path, model: &str, clips: &[String]) -> Option<PathBuf> {
        self.loose_clips(root, model, Some(clips))
    }

    /// The same with every clip the model has and its materials: a model an effect draws plays its
    /// own (a mod's dragon flying round its ancient).
    pub fn loose_all(&self, root: &Path, model: &str) -> Option<PathBuf> {
        self.loose_clips(root, model, None)
    }

    /// `clips`: None for all of them.
    fn loose_clips(&self, root: &Path, model: &str, clips: Option<&[String]>) -> Option<PathBuf> {
        let exe = (self.vrf)()?;
        let file = model_file(model)?;
        let out = if clips.is_none() {
            root.join("glb-all")
        } else if let Some(clips) = clips.filter(|c| !c.is_empty()) {
            let joined: String =
                clips.join("-").chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-').collect();
            root.join(format!("glb-{joined}"))
        } else {
            root.join("glb")
        };
        if let Some(found) = found_glb(&out, &file) {
            return Some(found);
        }
        let at = file.split('/').fold(crate::map_mod_trees::source_of(root), |p, part| p.join(part));
        if !at.is_file() {
            return None;
        }
        self.export_once(&out, std::slice::from_ref(&file), |_| {
            let to = glb_at(&out, &file);
            let (from, into) = (at.to_string_lossy().to_string(), to.to_string_lossy().to_string());
            let args = match clips {
                Some(c) => export_args(&from, &into, &[], &Clips::Some(c.to_vec()), false),
                // one file in, so no list of files to pick from it
                None => [
                    "-i",
                    &from,
                    "-o",
                    &into,
                    "-d",
                    "--gltf_export_format",
                    "glb",
                    "--gltf_export_animations",
                    "--gltf_export_materials",
                ]
                .map(String::from)
                .to_vec(),
            };
            let r = std::fs::create_dir_all(to.parent().unwrap_or(&out))
                .map_err(|e| e.to_string())
                .and_then(|()| (self.run)(&exe, &args));
            if let Err(e) = r {
                self.error("models 3d: mod export", &e);
            }
        });
        found_glb(&out, &file)
    }

    /// The GLB of a model in another material set, or None where it has no such set. The model
    /// is exported with the set made its own (model_skin.rs), alone in a little game folder whose
    /// gameinfo.gi points at the real game. `bytes`: the model's file out of the archive; `clips`:
    /// a wearable's own clips to keep.
    pub fn skinned(&self, model: &str, skin: usize, bytes: Option<&[u8]>, clips: &[String]) -> Option<PathBuf> {
        let game = (self.game)()?;
        let exe = (self.vrf)()?;
        let file = model_file(model)?;
        let bytes = bytes?;
        let key = crate::js::stringify(&serde_json::json!([skin, clips]), "");
        let hash = hex::encode(Sha1::digest(key.as_bytes()));
        let root = self.build_root(&game).join("skins").join(&hash[..12]);
        if let Some(found) = found_glb(&root, &file) {
            return Some(found);
        }
        let worn = crate::model_skin::with_skin(bytes, skin).filter(|w| w.as_slice() != bytes)?;
        self.export_once(&root, std::slice::from_ref(&file), |_| {
            let r = (|| -> Result<(), String> {
                let folder = root.join("source").join("game").join("mm");
                let at = file.split('/').fold(folder.clone(), |p, part| p.join(part));
                std::fs::create_dir_all(at.parent().unwrap_or(&folder)).map_err(|e| e.to_string())?;
                std::fs::write(&at, &worn).map_err(|e| e.to_string())?;
                std::fs::write(folder.join("gameinfo.gi"), game_info(&game.join("dota").to_string_lossy()))
                    .map_err(|e| e.to_string())?;
                let to = glb_at(&root, &file);
                std::fs::create_dir_all(to.parent().unwrap_or(&root)).map_err(|e| e.to_string())?;
                (self.run)(
                    &exe,
                    &export_args(
                        &at.to_string_lossy(),
                        &to.to_string_lossy(),
                        &[],
                        &Clips::Some(clips.to_vec()),
                        false,
                    ),
                )
            })();
            if let Err(e) = r {
                self.error("models 3d: skin export", &e);
            }
        });
        found_glb(&root, &file)
    }

    /// PNG textures plus every exported sheet frame, keyed by sequence and frame number; None for
    /// one the game lacks. `textures` as a particle names them, "materials/particle/smoke/wispy.vtex",
    /// or in any folder (`sprite_path`).
    pub fn sprites(&self, textures: &[String]) -> IndexMap<String, Option<Vec<u8>>> {
        let mut out: IndexMap<String, Option<Vec<u8>>> = textures.iter().map(|t| (t.clone(), None)).collect();
        let valid: Vec<&String> = textures.iter().filter(|t| sprite_path(t)).collect();
        let (Some(game), Some(exe)) = ((self.game)(), (self.vrf)()) else { return out };
        if valid.is_empty() {
            return out;
        }
        let root = self.build_root(&game).join("sprites");
        let mut wanted: Vec<String> = Vec::new();
        for t in &valid {
            if sprite_at(&root, t).is_none() && !wanted.contains(t) {
                wanted.push((*t).clone());
            }
        }
        if !wanted.is_empty() {
            self.export_once(&root, &wanted, |wanted| {
                let started = Instant::now();
                let pak = game.join("dota").join("pak01_dir.vpk");
                let list = wanted.iter().map(|t| format!("{t}_c")).collect::<Vec<_>>().join(",");
                let args: Vec<String> =
                    ["-i", &pak.to_string_lossy(), "-o", &root.to_string_lossy(), "-d", "-f", &list]
                        .iter()
                        .map(|s| s.to_string())
                        .collect();
                let r =
                    std::fs::create_dir_all(&root).map_err(|e| e.to_string()).and_then(|()| (self.run)(&exe, &args));
                match r {
                    Ok(()) => (self.log)(&format!(
                        "sprites: {} exported in {} ms",
                        wanted.len(),
                        started.elapsed().as_millis()
                    )),
                    Err(e) => self.error("sprites: export", &e),
                }
            });
        }
        for t in valid {
            let at = sprite_at(&root, t).or_else(|| cube_at(&root, t));
            out.insert(t.clone(), at.and_then(|a| std::fs::read(a).ok()));
            for (key, file) in sprite_frames(&root, t) {
                out.insert(key, std::fs::read(file).ok());
            }
        }
        out
    }

    /// The pictures of textures out of any archive (a catalog terrain's pak), as PNG, cached under
    /// `key`; the list is cut into pieces exported side by side, one toolchain run each, since a run
    /// is mostly one core reading the archive. None for a texture the archive has not got.
    pub fn sprites_in(&self, vpk: &Path, key: &str, textures: &[String]) -> IndexMap<String, Option<Vec<u8>>> {
        let mut out: IndexMap<String, Option<Vec<u8>>> = textures.iter().map(|t| (t.clone(), None)).collect();
        let ok = |t: &str| {
            t.ends_with(".vtex")
                && !t.contains("..")
                && t.bytes().all(|c| c.is_ascii_alphanumeric() || b"_/.-".contains(&c))
        };
        let (Some(game), Some(exe)) = ((self.game)(), (self.vrf)()) else { return out };
        let root = self.build_root(&game).join(format!("sprites-{key}"));
        let wanted: Vec<String> = textures
            .iter()
            .filter(|t| ok(t) && sprite_at(&root, t).is_none())
            .cloned()
            .collect::<IndexSet<_>>()
            .into_iter()
            .collect();
        if !wanted.is_empty() && std::fs::create_dir_all(&root).is_ok() {
            let started = Instant::now();
            let pieces = self.max.min(wanted.len()).max(1);
            let size = wanted.len().div_ceil(pieces);
            std::thread::scope(|scope| {
                for chunk in wanted.chunks(size) {
                    let (exe, root) = (&exe, &root);
                    scope.spawn(move || {
                        let list = chunk.iter().map(|t| format!("{t}_c")).collect::<Vec<_>>().join(",");
                        let args: Vec<String> =
                            ["-i", &vpk.to_string_lossy(), "-o", &root.to_string_lossy(), "-d", "-f", &list]
                                .iter()
                                .map(|s| s.to_string())
                                .collect();
                        if let Err(e) = (self.run)(exe, &args) {
                            self.error("sprites: export", &e);
                        }
                    });
                }
            });
            (self.log)(&format!(
                "sprites: {} of {key} in {pieces} runs, {} ms",
                wanted.len(),
                started.elapsed().as_millis()
            ));
        }
        for t in textures.iter().filter(|t| ok(t)) {
            out.insert(t.clone(), sprite_at(&root, t).and_then(|a| std::fs::read(a).ok()));
        }
        out
    }

    /// The pictures of textures among the loose files under `root` (map_mod_trees::source_of), as
    /// PNG plus their sheets' frames, decoded once into root/sprites. The ones not decoded yet are
    /// copied into a folder of their own and that folder decoded in one run, so a mod's textures
    /// the preview never asks for are not decoded at all. None for a texture the folder lacks.
    pub fn loose_sprites(&self, root: &Path, textures: &[String]) -> IndexMap<String, Option<Vec<u8>>> {
        let mut out: IndexMap<String, Option<Vec<u8>>> = textures.iter().map(|t| (t.clone(), None)).collect();
        // a mod's own pictures sit where its author put them, under names its author gave them
        // ("qizlik/material/body_color_psd(2)_png.vtex"): anything but a way out of the folder
        let ok = |t: &str| {
            t.ends_with(".vtex")
                && !t.starts_with('/')
                && !t.split('/').any(|part| part.is_empty() || part == "." || part == "..")
                && t.chars().all(|c| !c.is_control() && !"\\:*?\"<>|".contains(c))
        };
        let Some(exe) = (self.vrf)() else { return out };
        sweep(root);
        let source = crate::map_mod_trees::source_of(root);
        let decoded = root.join("sprites");
        let at = |t: &str| t.split('/').fold(source.clone(), |p, part| p.join(part)).with_extension("vtex_c");
        let wanted: Vec<String> = textures
            .iter()
            .filter(|t| ok(t) && sprite_at(&decoded, t).is_none() && at(t).is_file())
            .cloned()
            .collect::<IndexSet<_>>()
            .into_iter()
            .collect();
        if !wanted.is_empty() {
            self.export_once(&decoded, &wanted, |wanted| {
                let started = Instant::now();
                // a folder per run: two of a mod's lists decode side by side (the body's and the particles')
                static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let n = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let pending = root.join(format!("pending-{}-{n}", std::process::id()));
                let r = (|| -> Result<(), String> {
                    for t in wanted {
                        let to = t.split('/').fold(pending.clone(), |p, part| p.join(part)).with_extension("vtex_c");
                        std::fs::create_dir_all(to.parent().unwrap_or(&pending)).map_err(|e| e.to_string())?;
                        std::fs::copy(at(t), &to).map_err(|e| e.to_string())?;
                    }
                    std::fs::create_dir_all(&decoded).map_err(|e| e.to_string())?;
                    let threads = self.max.to_string();
                    let args: Vec<String> = [
                        "-i",
                        &pending.to_string_lossy(),
                        "--recursive",
                        "-e",
                        "vtex_c",
                        "-o",
                        &decoded.to_string_lossy(),
                        "-d",
                        "--threads",
                        &threads,
                    ]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                    (self.run)(&exe, &args)
                })();
                remove_soon(&pending);
                match r {
                    Ok(()) => (self.log)(&format!(
                        "sprites: {} of a mod in {} ms",
                        wanted.len(),
                        started.elapsed().as_millis()
                    )),
                    Err(e) => self.error("sprites: mod export", &e),
                }
            });
        }
        for t in textures.iter().filter(|t| ok(t)) {
            let found = sprite_at(&decoded, t).or_else(|| cube_at(&decoded, t));
            out.insert(t.clone(), found.and_then(|a| std::fs::read(a).ok()));
            for (key, file) in sprite_frames(&decoded, t) {
                out.insert(key, std::fs::read(file).ok());
            }
        }
        out
    }

    /// Everything exported so far, gone.
    pub fn clear(&self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// A picture of the map's light, the `name` an entity gives it (the clouds the global light casts,
/// the water's flow map), as a PNG: the toolchain writes it out of the game's files into `dir` (the
/// texture has mips and a format of its own the core does not read), from the map's own file when
/// it is there (the flow map), else from pak01 (the clouds).
fn light_picture(run: &Run, exe: &Path, game: &Path, map: &Path, name: &str, dir: &Path) -> Result<Vec<u8>, String> {
    let png = dir.join(texture_png(run, exe, game, map, name, dir)?);
    let bytes = std::fs::read(&png).map_err(|e| format!("{}: {e}", png.display()))?;
    crate::map_scene::cloud_png(&bytes).ok_or_else(|| format!("{} will not read", png.display()))
}

/// The materials the map swaps in (map_swaps.rs: its world node's and the outposts' sets), each by
/// its vmat path: its vmat as the export carries it and the uris of its colour picture and, for a
/// glow, its scroll picture, which the toolchain writes into `dir` (the export's folder) out of
/// pak01. One that will not read is left out.
fn swap_materials(run: &Run, exe: &Path, game: &Path, map: &Path, wanted: &[String], dir: &Path) -> MaterialsByPath {
    let pak = game.join("dota").join("pak01_dir.vpk");
    let mut out = MaterialsByPath::new();
    for material in wanted {
        if out.contains_key(material) {
            continue;
        }
        let file = format!("{}_c", material.to_lowercase());
        let read = crate::vpk::read_entry_file(map, &file)
            .ok()
            .flatten()
            .or_else(|| crate::vpk::read_entry_file(&pak, &file).ok().flatten());
        let Some(m) = read.and_then(|(b, _)| crate::loadout_material::read_loadout_material(Some(&b))) else {
            continue;
        };
        let Some(colour) = m.textures.get("g_tColor") else { continue };
        let Ok(png) = texture_png(run, exe, game, map, colour, dir) else { continue };
        let scroll = m.textures.get("g_tScrollSpeed").and_then(|t| texture_png(run, exe, game, map, t, dir).ok());
        let vmat = crate::map_swaps::vmat_json(material, &m);
        out.insert(material.clone(), crate::map_swaps::Swapped { vmat, colour: png, scroll });
    }
    out
}

/// Each outpost of the map's entity `lumps` with its model's material set for the side that holds
/// it as the game starts (map_swaps.rs outposts): the set whose materials name the side. An outpost
/// whose model will not read, or that has no such set, is left as the export draws it.
fn outpost_sets(game: &Path, map: &Path, lumps: &[Vec<u8>]) -> Vec<crate::map_swaps::SetSwap> {
    let pak = game.join("dota").join("pak01_dir.vpk");
    let mut out = Vec::new();
    for (model, at, radiant) in crate::map_swaps::outposts(lumps) {
        let Some(bytes) = file_of_model(map, &pak, &model) else { continue };
        let side = if radiant { "radiant" } else { "dire" };
        let swap = (1..8)
            .map(|skin| crate::model_skin::model_skin_materials(Some(&bytes), skin))
            .find(|s| s.values().any(|m| m.to_lowercase().contains(side)));
        let Some(swap) = swap else { continue };
        let stem = model.rsplit('/').next().unwrap_or(&model);
        let stem = stem.strip_suffix(".vmdl").unwrap_or(stem).to_string();
        out.push(crate::map_swaps::SetSwap { model: stem, at, swap });
    }
    out
}

/// Each tree and prop of the map's shown layers that stands in a material set the export has no copy
/// of (map_layers.rs undressed), with that set.
fn layer_sets(
    game: &Path,
    map: &Path,
    lumps: &[Vec<u8>],
    hidden: &std::collections::BTreeSet<String>,
) -> Vec<crate::map_swaps::SetSwap> {
    let pak = game.join("dota").join("pak01_dir.vpk");
    let mut swaps = std::collections::HashMap::new();
    let mut out = Vec::new();
    for p in crate::map_layers::undressed(lumps, hidden) {
        let swap = swaps
            .entry((p.model.clone(), p.skin))
            .or_insert_with(|| crate::model_skin::model_skin_materials(file_of_model(map, &pak, &p.model).as_deref(), p.skin as usize));
        if !swap.is_empty() {
            out.push(crate::map_swaps::SetSwap { model: p.stem, at: p.at, swap: swap.clone() });
        }
    }
    out
}

/// The light copy `glb` with the map's grass on it (map_grass.rs), its materials' pictures read into
/// `dir`; None for a map without grass.
fn with_grass(
    run: &Run,
    exe: &Path,
    game: &Path,
    map: &Path,
    hidden: &std::collections::BTreeSet<String>,
    dir: &Path,
    glb: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    use crate::map_grass::{Kind, Rgba};
    let file = crate::vpk::read_entry_file(map, crate::map_grass::GRASS_FILE).ok().flatten();
    let Some(grass) = file.and_then(|(b, _)| crate::map_grass::read(&b)) else { return Ok(None) };
    let pak = game.join("dota").join("pak01_dir.vpk");
    let mut looks = Vec::new();
    for material in &grass.materials {
        let m = file_of_model(map, &pak, material)
            .and_then(|b| crate::loadout_material::read_loadout_material(Some(&b)))
            .ok_or_else(|| format!("no {material}"))?;
        let picture = |slot: &str| -> Result<Rgba, String> {
            let texture = m.textures.get(slot).ok_or_else(|| format!("{material} has no {slot}"))?;
            let png = std::fs::read(dir.join(texture_png(run, exe, game, map, texture, dir)?)).map_err(|e| e.to_string())?;
            let (data, width, height) = crate::png_paint::decode_rgba(&png)?;
            Ok(Rgba { data, width, height })
        };
        // without F_TINT_MASK the first tint goes over the whole card
        let mask = picture("g_tTintMask").unwrap_or(Rgba { data: vec![255; 4], width: 1, height: 1 });
        looks.push((Kind::of(&m), picture("g_tColor")?, mask));
    }
    let kinds: Vec<Kind> = looks.iter().map(|(k, _, _)| k.clone()).collect();
    let cards = crate::map_grass::cards(&grass, &kinds, hidden);
    let name = grass.materials.first().map_or("", String::as_str);
    crate::map_grass::add(glb, &cards, name, &crate::map_grass::picture(&looks)?).map(Some)
}

/// A compiled file of the map's own, else the game's: a model or a material by its path.
fn file_of_model(map: &Path, pak: &Path, model: &str) -> Option<Vec<u8>> {
    let file = format!("{}_c", model.strip_suffix("_c").unwrap_or(model));
    let read = |p: &Path| crate::vpk::read_entry_file(p, &file).ok().flatten();
    read(map).or_else(|| read(pak)).map(|(b, _)| b)
}

type MaterialsByPath = std::collections::BTreeMap<String, crate::map_swaps::Swapped>;

/// The frame a skinned prop of the map stands in (map_pose.rs): its model, found in pak01 by its
/// file name `stem`, written by the toolchain into `dir` with its animations, and the first frame
/// of its `idle` (the `DefaultAnim` the map's shopkeepers name). None when no model has that name
/// or it will not export.
fn idle_pose(run: &Run, exe: &Path, pak: &Path, ix: &crate::vpk::Index, stem: &str, dir: &Path) -> Option<crate::map_pose::Pose> {
    let end = format!("/{stem}.vmdl_c");
    let file = ix.paths().find(|p| p.to_lowercase().ends_with(&end))?.to_string();
    if file.contains("..") || file.contains(':') {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    let args: Vec<String> = [
        "-i",
        &pak.to_string_lossy(),
        "-f",
        &file,
        "-o",
        &dir.to_string_lossy(),
        "-d",
        "--gltf_export_format",
        "glb",
        "--gltf_export_animations",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    run(exe, &args).ok()?;
    let glb = std::fs::read(dir.join(file.strip_suffix(".vmdl_c")?).with_extension("glb")).ok()?;
    crate::map_pose::idle_pose(&glb, "idle")
}

/// The game's texture `name` written as a PNG into `dir` by the toolchain, from the map's own file
/// when it is there, else from pak01; the PNG's path inside `dir`.
fn texture_png(run: &Run, exe: &Path, game: &Path, map: &Path, name: &str, dir: &Path) -> Result<String, String> {
    let ix = crate::vpk::Index::open(map).map_err(|e| e.to_string())?;
    let name = name.replace('\\', "/").to_lowercase();
    let stem = name.strip_suffix("_c").unwrap_or(&name);
    let stem = stem.strip_suffix(".vtex").ok_or_else(|| format!("not a texture: {name}"))?;
    if stem.contains("..") || stem.contains(':') {
        return Err(format!("not a texture: {name}"));
    }
    let file = format!("{stem}.vtex_c");
    let pak = if ix.paths().any(|p| p.eq_ignore_ascii_case(&file)) {
        map.to_path_buf()
    } else {
        game.join("dota").join("pak01_dir.vpk")
    };
    let args: Vec<String> = ["-i", &pak.to_string_lossy(), "-f", &file, "-o", &dir.to_string_lossy(), "-d"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    // the toolchain writes into a folder that is there, not one it would have to make
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    run(exe, &args)?;
    Ok(format!("{stem}.png"))
}

#[cfg(test)]
mod tests {
    use super::{model_file, sprite_path};

    #[test]
    fn a_texture_may_lie_in_any_folder_but_never_above() {
        assert!(sprite_path("materials/particle/smoke/wispy.vtex"));
        assert!(sprite_path("models/items/mirana/ti8_wyvernmount/ti8_wyvernmoung_cube_psd_fb6383cc.vtex"));
        assert!(!sprite_path("wispy.vtex"));
        assert!(!sprite_path("materials/../x.vtex"));
        assert!(!sprite_path("materials/a b.vtex"));
        assert!(!sprite_path("materials/a.png"));
    }

    #[test]
    fn a_model_may_lie_in_any_folder_but_never_above() {
        assert_eq!(model_file("models/creeps/a.vmdl").as_deref(), Some("models/creeps/a.vmdl_c"));
        assert_eq!(
            model_file("Kisilev_Ind/models/ancient/dragon.vmdl_c").as_deref(),
            Some("kisilev_ind/models/ancient/dragon.vmdl_c")
        );
        assert_eq!(model_file("dragon.vmdl"), None);
        assert_eq!(model_file("models/../x.vmdl"), None);
        assert_eq!(model_file("models/a b.vmdl"), None);
    }
}

#[cfg(test)]
mod export {
    use super::*;

    /// The map's light copy made the way the window makes it, into a folder of its own, so a change
    /// of the export can be looked at without the window. MM_TEST_GAME is the folder `game`,
    /// MM_TEST_VRF the Source2Viewer-CLI.exe, MM_TEST_OUT the folder it goes into.
    #[test]
    #[ignore = "exports the whole map, run by hand"]
    fn the_map_is_exported() {
        let at = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let (Some(game), Some(viewer), Some(out)) = (at("MM_TEST_GAME"), at("MM_TEST_VRF"), at("MM_TEST_OUT")) else { return };
        let glb = ModelGlb::new(
            &out,
            Box::new(move || Some(viewer.clone())),
            Box::new(move || Some(game.clone())),
            Box::new(|exe, args| crate::vrf::run(&exe.to_string_lossy(), args)),
            Box::new(|m| println!("{m}")),
        );
        println!("{}", glb.map_world(None).expect("no map was made").display());
    }

    /// The grass alone laid on a light copy made before (MM_TEST_WORLD), in seconds: the result goes
    /// to MM_TEST_WORLD_OUT, its pictures to MM_TEST_OUT.
    #[test]
    #[ignore = "reads the real map, run by hand"]
    fn the_grass_is_laid() {
        let at = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let (Some(game), Some(viewer), Some(out)) = (at("MM_TEST_GAME"), at("MM_TEST_VRF"), at("MM_TEST_OUT")) else { return };
        let (Some(world), Some(to)) = (at("MM_TEST_WORLD"), at("MM_TEST_WORLD_OUT")) else { return };
        let run: Run = Box::new(|exe, args| crate::vrf::run(&exe.to_string_lossy(), args));
        let map = game.join("dota").join("maps").join("dota.vpk");
        let hidden = std::env::var("MM_TEST_HIDDEN").unwrap_or_default().split(',').map(String::from).collect();
        let before = std::fs::read(world).expect("world");
        let made = with_grass(&run, &viewer, &game, &map, &hidden, &out.join("grass"), &before).expect("grass").expect("no grass");
        println!("{} bytes more", made.len() - before.len());
        std::fs::write(to, made).expect("write");
    }
}
