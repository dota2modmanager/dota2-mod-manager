//! Models out of the installed game as glTF, for a 3D preview of a hero in the chosen items
//! (issue #417).
//!
//! A model out of pak01 becomes a GLB with its textures as PNG files beside it, and with the clips
//! asked for (model_glb_native.rs writes it; no program is started). The pictures of particles and
//! the map are decoded here too (formats/vtex_decode.rs). Only the map's world still wants the toolchain.
//!
//! A caller waits on an export off the main thread. The cache lives in userData under the game's
//! build, in a folder named for the writer's version: a new build can change any model, and a new
//! version of the writer another file, so the old cache goes.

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

/// Which clips an export keeps: every one, or these (none is the bones alone).
#[derive(Debug, Clone, PartialEq)]
pub enum Clips {
    All,
    Some(Vec<String>),
}

/// A model's GLB written at `to` with its pictures beside it, the GLB last so that a file there is whole.
fn write_native(
    bytes: &[u8],
    file: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    clips: &Clips,
    pictures: bool,
    to: &Path,
) -> Result<(), String> {
    let made = crate::model_glb_native::export(bytes, file, read, clips, pictures)?;
    let dir = to.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (name, png) in &made.pictures {
        std::fs::write(dir.join(name), png).map_err(|e| e.to_string())?;
    }
    let part = to.with_extension("glb.part");
    std::fs::write(&part, &made.glb).map_err(|e| e.to_string())?;
    std::fs::rename(&part, to).map_err(|e| e.to_string())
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

/// A sheet's pictures in a texture's extra data (type 2, version 8): each sequence's number, and
/// per frame the pixel box of its picture as a texture holds it (left, top, right, bottom, edges
/// included, the first of the frame's two boxes: the one cut to the drawn part). The frames of a
/// sequence follow each other, 12 bytes each; the boxes are kept apart from them.
fn sheet_boxes(file: &[u8], width: u32, height: u32) -> Option<Vec<(u32, Vec<[u32; 4]>)>> {
    const SHEET: u32 = 2;
    let head = crate::resource::data_block(file).ok()?;
    let word = |at: usize| head.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let float = |at: usize| word(at).map(f32::from_bits);
    let list = 32 + word(32)? as usize;
    for i in 0..word(36)?.min(16) as usize {
        let entry = list + i * 12;
        if word(entry)? != SHEET {
            continue;
        }
        let at = entry + 4 + word(entry + 4)? as usize;
        if word(at)? != 8 {
            return None;
        }
        let mut out = Vec::new();
        for s in 0..word(at + 4)?.min(4096) as usize {
            let rec = at + 8 + s * 32;
            let (id, frames) = (word(rec)?, word(rec + 12)? as usize);
            let mut p = rec + 8 + word(rec + 8)? as usize;
            let mut boxes = Vec::new();
            for _ in 0..frames.min(4096) {
                // a frame is its display time, then where its pictures lie (counted from that
                // word) and how many; the first picture is the one cut to the drawn part
                let at = p + 4 + word(p + 4)? as usize;
                let edge = |k: usize, size: u32| {
                    let v = (float(at + k * 4)? * size as f32).floor();
                    (v >= 0.0).then_some((v as u32).min(size.saturating_sub(1)))
                };
                boxes.push([edge(0, width)?, edge(1, height)?, edge(2, width)?, edge(3, height)?]);
                p += 12;
            }
            out.push((id, boxes));
        }
        return Some(out);
    }
    None
}

/// The pictures of textures written under `root` the way the toolchain wrote them (what sprite_at,
/// cube_at and sprite_frames look for): `name.png`, or for a sheet a picture per frame,
/// `name_seqN.png` or `name_seqN_F.png`. `read` answers a file of the archive by its path. How many
/// were written; the ones that would not decode are told to `fail`.
fn keep_sprites(
    root: &Path,
    textures: &[String],
    read: &(dyn Fn(&str) -> Option<Vec<u8>> + Sync),
    fail: impl Fn(&str, &str) + Sync,
) -> usize {
    let mut made = 0;
    for t in textures {
        let Some(file) = read(&format!("{}_c", t.to_lowercase())).or_else(|| read(&format!("{t}_c"))) else { continue };
        let base = base_of(root, t);
        let one = (|| -> Result<(), String> {
            std::fs::create_dir_all(base.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            let name = base.file_name().ok_or("no name")?.to_string_lossy().into_owned();
            // a cube map is six pictures, one per face, as cube_at joins them
            if let Ok(faces) = crate::vtex_decode::cube_faces(&file) {
                for (face, pic) in crate::png_strip::CUBE_FACES.iter().zip(&faces) {
                    let png = crate::png_strip::encode_png(pic.width, pic.height, &pic.pixels);
                    std::fs::write(base.with_file_name(format!("{name}_{face}.png")), png).map_err(|e| e.to_string())?;
                }
                return Ok(());
            }
            let pic = crate::vtex_decode::rgba_of(&file)?;
            let mut frames = 0;
            for (id, boxes) in sheet_boxes(&file, pic.width, pic.height).unwrap_or_default() {
                for (n, [l, t, r, b]) in boxes.iter().copied().enumerate() {
                    // a frame drawn from the same box as the one before it is not written again
                    if r < l || b < t || (n > 0 && boxes[n - 1] == [l, t, r, b]) {
                        continue;
                    }
                    let (w, h) = ((r - l + 1) as usize, (b - t + 1) as usize);
                    let mut cut = Vec::with_capacity(w * h * 4);
                    for y in t as usize..=b as usize {
                        let from = (y * pic.width as usize + l as usize) * 4;
                        cut.extend_from_slice(&pic.pixels[from..from + w * 4]);
                    }
                    let tail = if boxes.len() > 1 { format!("_{n}") } else { String::new() };
                    let to = base.with_file_name(format!("{name}_seq{id}{tail}.png"));
                    std::fs::write(to, crate::png_strip::encode_png(w as u32, h as u32, &cut)).map_err(|e| e.to_string())?;
                    frames += 1;
                }
            }
            if frames == 0 {
                let png = crate::vtex_decode::png_of(&file)?;
                std::fs::write(base.with_file_name(format!("{name}.png")), png).map_err(|e| e.to_string())?;
            }
            Ok(())
        })();
        match one {
            Ok(()) => made += 1,
            Err(e) => fail(&format!("sprites: {t}"), &e),
        }
    }
    made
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

struct Slots {
    running: usize,
    busy: HashSet<String>,
}

/// GLB files of the game's models, made on demand and kept per game build.
pub struct ModelGlb {
    base: PathBuf,
    game: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    slots: Mutex<Slots>,
    changed: Condvar,
    max: usize,
}

impl ModelGlb {
    pub fn new(
        user_data: &Path,
        game: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
        log: Box<dyn Fn(&str) + Send + Sync>,
    ) -> ModelGlb {
        ModelGlb {
            base: user_data.join("models3d"),
            game,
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

    /// This build's folder, whether or not anything is in it yet; None when the game is not known.
    pub fn build_folder(&self) -> Option<PathBuf> {
        let stamp = crate::pak_stamp::game_schema_stamp(&(self.game)()?).ok()?;
        Some(self.base.join(&hex::encode(Sha1::digest(stamp.as_bytes()))[..12]))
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
        let Some(game) = (self.game)() else { return out };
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
        let root = self.build_root(&game).join(format!("n{}-{folder}", crate::model_glb_native::VERSION));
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
                let r = crate::vpk_shared::shared_index(&pak).map_err(|e| e.to_string()).map(|ix| {
                    let read = |p: &str| ix.read(p).ok().flatten();
                    let pictures = materials || !matches!(clips, Clips::All);
                    wanted
                        .iter()
                        .map(|f| {
                            let made = read(f)
                                .ok_or_else(|| "not in the game".to_string())
                                .and_then(|b| write_native(&b, f, &read, clips, pictures, &glb_at(&root, f)));
                            (f, made)
                        })
                        .collect::<Vec<_>>()
                });
                match r {
                    Ok(done) => {
                        for (f, made) in &done {
                            if let Err(e) = made {
                                self.error(&format!("models 3d: {f}"), e);
                            }
                        }
                        (self.log)(&format!(
                            "models 3d: {} exported in {} ms",
                            done.len(),
                            started.elapsed().as_millis()
                        ));
                    }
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
                // the world is written here, from the map's world node, its entity lumps and the models
                // and materials of the map and pak01 (map_world_native.rs); no program is started
                let pak = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
                let archive = crate::vpk::Index::open(&map).map_err(|e| e.to_string())?;
                let read = |p: &str| archive.read(p).ok().flatten().or_else(|| pak.read(p).ok().flatten());
                let node_bytes = read(crate::map_scene::WORLD_NODE).ok_or("map 3d: the map has no world node")?;
                let entity_lumps: Vec<Vec<u8>> = archive
                    .paths()
                    .filter(|p| p.ends_with(".vents_c"))
                    .filter_map(|p| archive.read(p).ok().flatten())
                    .collect();
                {
                    let made = crate::map_world_native::export(&node_bytes, &entity_lumps, &read)?;
                    std::fs::write(&world, &made.glb).map_err(|e| e.to_string())?;
                    for (name, png) in &made.pictures {
                        std::fs::write(raw.join(name), png).map_err(|e| e.to_string())?;
                    }
                }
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
                let clouds = crate::map_build::global_light(&crate::map_build::light_lumps(&lumps))
                    .get("cloud_texture")
                    .and_then(serde_json::Value::as_str)
                    .map(String::from);
                for (texture, name) in [(clouds, "clouds"), (crate::map_build::water_flow_map(&lumps), "waterFlow")] {
                    let Some(texture) = texture else { continue };
                    match light_picture(&game, &map, &texture, &raw.join(name)) {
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
                let swaps = swap_materials(&game, &map, &wanted, &raw);
                // and the skinned props (the shopkeepers) in their idle's first frame, not their bind pose
                let pak = game.join("dota").join("pak01_dir.vpk");
                let paks = crate::vpk::Index::open(&pak).ok();
                let pose_of = |stem: &str| idle_pose(paks.as_ref()?, stem);
                let bytes = crate::map_scene::slim(&world, node.as_deref(), &lumps, &hidden, &swaps, &sets, &pose_of, &own, 256)?;
                // and the grass that stands on the ground; a map without any goes as it is
                let bytes = match with_grass(&game, &map, &hidden, &raw, &bytes) {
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

    /// The light copy kept under `key`, if it is there.
    pub fn map_kept(&self, key: &str) -> Option<PathBuf> {
        let light = self.build_root(&(self.game)()?).join(key).join(crate::map_scene::LIGHT_FILE);
        light.is_file().then_some(light)
    }

    /// Lets go of the light copies whose key starts with `prefix`, but for the `keep` made last: each
    /// is about 90 MB.
    pub fn drop_old_maps(&self, prefix: &str, keep: usize) {
        let Some(game) = (self.game)() else { return };
        let mut made: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(self.build_root(&game))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .filter_map(|e| Some((e.path().join(crate::map_scene::LIGHT_FILE).metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        made.sort_by_key(|m| std::cmp::Reverse(m.0));
        for (_, dir) in made.into_iter().skip(keep) {
            remove_soon(&dir);
        }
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
        let file = model_file(model)?;
        let out = if clips.is_none() {
            root.join(format!("n{}-glb-all", crate::model_glb_native::VERSION))
        } else if let Some(clips) = clips.filter(|c| !c.is_empty()) {
            let joined: String =
                clips.join("-").chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-').collect();
            root.join(format!("n{}-glb-{joined}", crate::model_glb_native::VERSION))
        } else {
            root.join(format!("n{}-glb", crate::model_glb_native::VERSION))
        };
        if let Some(found) = found_glb(&out, &file) {
            return Some(found);
        }
        let at = file.split('/').fold(crate::map_mod_trees::source_of(root), |p, part| p.join(part));
        if !at.is_file() {
            return None;
        }
        let pak = (self.game)().and_then(|g| crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).ok());
        let source = crate::map_mod_trees::source_of(root);
        self.export_once(&out, std::slice::from_ref(&file), |_| {
            // the mod's own files first, then the game's
            let read = |p: &str| {
                let loose = p.split('/').fold(source.clone(), |q, part| q.join(part));
                std::fs::read(loose).ok().or_else(|| pak.as_ref()?.read(p).ok().flatten())
            };
            let all = Clips::All;
            let some;
            let kept = match clips {
                Some(c) => {
                    some = Clips::Some(c.to_vec());
                    &some
                }
                None => &all,
            };
            let r = std::fs::read(&at)
                .map_err(|e| e.to_string())
                .and_then(|b| write_native(&b, &file, &read, kept, true, &glb_at(&out, &file)));
            if let Err(e) = r {
                self.error("models 3d: mod export", &e);
            }
        });
        found_glb(&out, &file)
    }

    /// The GLB of a model in another material set, or None where it has no such set. The model
    /// is written with the set made its own (model_skin.rs), its other files the game's. `bytes`: the model's file out of the archive; `clips`:
    /// a wearable's own clips to keep.
    pub fn skinned(&self, model: &str, skin: usize, bytes: Option<&[u8]>, clips: &[String]) -> Option<PathBuf> {
        let game = (self.game)()?;
        let file = model_file(model)?;
        let bytes = bytes?;
        let key = crate::js::stringify(&serde_json::json!([skin, clips]), "");
        let hash = hex::encode(Sha1::digest(key.as_bytes()));
        let root = self.build_root(&game).join(format!("n{}-skins", crate::model_glb_native::VERSION)).join(&hash[..12]);
        if let Some(found) = found_glb(&root, &file) {
            return Some(found);
        }
        let worn = crate::model_skin::with_skin(bytes, skin).filter(|w| w.as_slice() != bytes)?;
        let pak = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok();
        self.export_once(&root, std::slice::from_ref(&file), |_| {
            let read = |p: &str| pak.as_ref()?.read(p).ok().flatten();
            let r = write_native(&worn, &file, &read, &Clips::Some(clips.to_vec()), true, &glb_at(&root, &file));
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
        let Some(game) = (self.game)() else { return out };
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
                let pak = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok();
                let read = |p: &str| pak.as_ref()?.read(p).ok().flatten();
                let made = keep_sprites(&root, wanted, &read, |what, e| self.error(what, e));
                (self.log)(&format!("sprites: {made} of {} written in {} ms", wanted.len(), started.elapsed().as_millis()));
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
        let Some(game) = (self.game)() else { return out };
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
            let archive = crate::vpk_shared::shared_index(vpk).ok();
            let read = |p: &str| archive.as_ref()?.read(p).ok().flatten();
            let pieces = self.max.min(wanted.len()).max(1);
            let size = wanted.len().div_ceil(pieces);
            let made: usize = std::thread::scope(|scope| {
                let jobs: Vec<_> = wanted
                    .chunks(size)
                    .map(|chunk| {
                        let (root, read) = (&root, &read);
                        scope.spawn(move || keep_sprites(root, chunk, read, |what, e| self.error(what, e)))
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().unwrap_or(0)).sum()
            });
            (self.log)(&format!(
                "sprites: {made} of {} of {key} in {pieces} pieces, {} ms",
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
                // a mod's file is read from where it lies, by the name it was asked for
                let read = |p: &str| {
                    let t = p.strip_suffix("_c")?;
                    std::fs::read(at(t)).ok()
                };
                let made = keep_sprites(&decoded, wanted, &read, |what, e| self.error(what, e));
                (self.log)(&format!("sprites: {made} of {} of a mod in {} ms", wanted.len(), started.elapsed().as_millis()));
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
fn light_picture(game: &Path, map: &Path, name: &str, dir: &Path) -> Result<Vec<u8>, String> {
    let png = dir.join(texture_png(game, map, name, dir)?);
    let bytes = std::fs::read(&png).map_err(|e| format!("{}: {e}", png.display()))?;
    crate::map_scene::cloud_png(&bytes).ok_or_else(|| format!("{} will not read", png.display()))
}

/// The materials the map swaps in (map_swaps.rs: its world node's and the outposts' sets), each by
/// its vmat path: its vmat as the export carries it and the uris of its colour picture and, for a
/// glow, its scroll picture, which the toolchain writes into `dir` (the export's folder) out of
/// pak01. One that will not read is left out.
fn swap_materials(game: &Path, map: &Path, wanted: &[String], dir: &Path) -> MaterialsByPath {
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
        let Ok(png) = texture_png(game, map, colour, dir) else { continue };
        let scroll = m.textures.get("g_tScrollSpeed").and_then(|t| texture_png(game, map, t, dir).ok());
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
            let png = std::fs::read(dir.join(texture_png(game, map, texture, dir)?)).map_err(|e| e.to_string())?;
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
fn idle_pose(ix: &crate::vpk::Index, stem: &str) -> Option<crate::map_pose::Pose> {
    let end = format!("/{stem}.vmdl_c");
    let file = ix.paths().find(|p| p.to_lowercase().ends_with(&end))?.to_string();
    if file.contains("..") || file.contains(':') {
        return None;
    }
    let read = |p: &str| ix.read(p).ok().flatten();
    let made = crate::model_glb_native::export(&read(&file)?, &file, &read, &Clips::Some(vec!["idle".into()]), false).ok()?;
    crate::map_pose::idle_pose(&made.glb, "idle")
}

/// The game's texture `name` written as a PNG into `dir`, from the map's own file when it is
/// there, else from pak01; the PNG's path inside `dir`.
fn texture_png(game: &Path, map: &Path, name: &str, dir: &Path) -> Result<String, String> {
    let ix = crate::vpk::Index::open(map).map_err(|e| e.to_string())?;
    let name = name.replace('\\', "/").to_lowercase();
    let stem = name.strip_suffix("_c").unwrap_or(&name);
    let stem = stem.strip_suffix(".vtex").ok_or_else(|| format!("not a texture: {name}"))?;
    if stem.contains("..") || stem.contains(':') {
        return Err(format!("not a texture: {name}"));
    }
    let file = format!("{stem}.vtex_c");
    let bytes = match ix.read(&file) {
        Ok(Some(b)) => b,
        _ => {
            let pak = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            pak.read(&file).map_err(|e| e.to_string())?.ok_or_else(|| format!("{file}: not in the game"))?
        }
    };
    let png = crate::vtex_decode::png_of(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let at = base_of(dir, stem).with_extension("png");
    std::fs::create_dir_all(at.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
    std::fs::write(&at, png).map_err(|e| e.to_string())?;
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
    fn game_pak() -> Option<(std::path::PathBuf, crate::vpk::Index)> {
        let game = std::path::Path::new(&std::env::var("MM_GAME_DIR").ok()?).join("dota").join("pak01_dir.vpk");
        let ix = crate::vpk::Index::open(&game).ok()?;
        Some((game, ix))
    }

    /// Picks textures of the kinds that need a look against the toolchain (cubes, sheets with
    /// several frames in a sequence, the rare formats), up to MM_CMP_PER (4) of each, one path a
    /// line into MM_CMP_LIST. With MM_GAME_DIR.
    #[test]
    #[ignore]
    fn find_textures_of_the_rare_kinds() {
        let (Some((_, ix)), Ok(list)) = (game_pak(), std::env::var("MM_CMP_LIST")) else { return };
        let per: usize = std::env::var("MM_CMP_PER").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
        let mut found: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let mut paths: Vec<String> = ix.paths().filter(|p| p.ends_with(".vtex_c")).map(String::from).collect();
        paths.sort();
        for p in paths.into_iter().filter(|p| {
            p.starts_with("materials/") && ["/particle", "cube", "skybox", "sheet"].iter().any(|k| p.contains(k))
        }) {
            let Ok(Some(buf)) = ix.read(&p) else { continue };
            let Ok(head) = crate::resource::data_block(&buf) else { continue };
            if head.len() < 40 {
                continue;
            }
            let (format, flags) = (head[26], u16::from_le_bytes([head[2], head[3]]));
            let mut kinds: Vec<String> = Vec::new();
            if flags & 0x10 != 0 {
                kinds.push(format!("cube-{format}"));
            }
            if matches!(format, 15 | 17 | 19 | 21 | 27) {
                kinds.push(format!("format-{format}"));
            }
            let w = u16::from_le_bytes([head[20], head[21]]) as u32;
            let h = u16::from_le_bytes([head[22], head[23]]) as u32;
            if let Some(seqs) = super::sheet_boxes(&buf, w, h) {
                if seqs.iter().any(|(_, b)| b.len() > 1) {
                    kinds.push("sheet-frames".into());
                } else if seqs.len() > 1 {
                    kinds.push("sheet-single".into());
                }
            }
            for k in kinds {
                let v = found.entry(k).or_default();
                if v.len() < per && w <= 2048 {
                    v.push(p.clone());
                }
            }
        }
        let text: Vec<String> =
            found.iter().flat_map(|(k, v)| v.iter().map(move |p| format!("{k} {}", p.strip_suffix("_c").unwrap_or(p)))).collect();
        std::fs::write(list, text.join("\n")).unwrap();
    }

    /// The textures listed in MM_CMP_LIST (kind and path a line) written by keep_sprites and by the
    /// toolchain: the file names each leaves, and the largest difference in a channel where both
    /// leave the same name. With MM_GAME_DIR and MM_VRF_EXE.
    #[test]
    #[ignore]
    fn sprites_match_what_the_toolchain_writes() {
        let (Some((pak, ix)), Ok(exe), Ok(list)) = (game_pak(), std::env::var("MM_VRF_EXE"), std::env::var("MM_CMP_LIST")) else { return };
        let lines: Vec<(String, String)> = std::fs::read_to_string(list)
            .unwrap()
            .lines()
            .filter_map(|l| l.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())))
            .collect();
        let base = std::env::temp_dir().join(format!("mm-sprites-cmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let theirs = base.join("vrf");
        let ours = base.join("own");
        std::fs::create_dir_all(&theirs).unwrap();
        for (kind, t) in &lines {
            let one = theirs.join(t.replace('/', "_"));
            std::fs::create_dir_all(&one).unwrap();
            // one picture is written to the path itself, several into a folder of that name
            let target = one.join("x");
            let args: Vec<String> = ["-i", &pak.to_string_lossy(), "-o", &target.to_string_lossy(), "-d", "-f", &format!("{t}_c")]
                .map(String::from)
                .to_vec();
            let r = crate::vrf::run(&exe, &args);
            if target.is_file() {
                let head = std::fs::read(&target).map(|b| b.get(..4).map(<[u8]>::to_vec).unwrap_or_default()).unwrap_or_default();
                let ext = match head.as_slice() {
                    [0xff, 0xd8, ..] => "jpg",
                    [0x89, b'P', ..] => "png",
                    _ => "exr",
                };
                let name = t.rsplit('/').next().unwrap_or(t).strip_suffix(".vtex").unwrap_or(t);
                std::fs::rename(&target, one.join(format!("{name}.{ext}"))).unwrap();
            }
            let read = |p: &str| ix.read(p).ok().flatten();
            let own = ours.join(t.replace('/', "_"));
            let made = super::keep_sprites(&own, std::slice::from_ref(t), &read, |w, e| eprintln!("  {w}: {e}"));
            let files = |dir: &std::path::Path| -> std::collections::BTreeMap<String, std::path::PathBuf> {
                let mut out = std::collections::BTreeMap::new();
                let mut stack = vec![dir.to_path_buf()];
                while let Some(d) = stack.pop() {
                    for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.extension().is_some_and(|x| x == "png" || x == "jpg") {
                            out.insert(p.file_name().unwrap().to_string_lossy().into_owned(), p);
                        }
                    }
                }
                out
            };
            let (a, b) = (files(&own), files(&one));
            let stem = |n: &String| n.rsplit_once('.').map_or(n.clone(), |(s, _)| s.to_string());
            let b_by_stem: std::collections::BTreeMap<String, &std::path::PathBuf> = b.iter().map(|(n, p)| (stem(n), p)).collect();
            let mut worst = 0u8;
            let mut sized = 0;
            let mut same = 0;
            for (n, p) in &a {
                let Some(q) = b_by_stem.get(&stem(n)) else { continue };
                let (x, y) = (image::open(p).unwrap().into_rgba8(), image::open(q).unwrap().into_rgba8());
                if x.dimensions() != y.dimensions() {
                    sized += 1;
                    eprintln!("    {n}: ours {:?} vrf {:?}", x.dimensions(), y.dimensions());
                    continue;
                }
                same += 1;
                worst = worst.max(x.as_raw().iter().zip(y.as_raw()).map(|(u, v)| u.abs_diff(*v)).max().unwrap_or(0));
            }
            let only_ours: Vec<&String> = a.keys().filter(|n| !b_by_stem.contains_key(&stem(n))).collect();
            let only_vrf: Vec<&String> = b.keys().filter(|n| !a.keys().any(|m| stem(m) == stem(n))).collect();
            eprintln!(
                "{kind} {t}: made {made}, vrf {:?}; files ours {} vrf {}; same size {same} (max diff {worst}), other size {sized}; only ours {:?}; only vrf {:?}",
                r.is_ok(),
                a.len(),
                b.len(),
                &only_ours[..only_ours.len().min(4)],
                &only_vrf[..only_vrf.len().min(4)]
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }

}

#[cfg(test)]
mod export {
    use super::*;

    /// The map's light copy made the way the window makes it, into a folder of its own, so a change
    /// of the export can be looked at without the window. MM_TEST_GAME is the folder `game`,
    /// MM_TEST_OUT the folder it goes into.
    #[test]
    #[ignore = "exports the whole map, run by hand"]
    fn the_map_is_exported() {
        let at = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let (Some(game), Some(out)) = (at("MM_TEST_GAME"), at("MM_TEST_OUT")) else { return };
        let glb = ModelGlb::new(
            &out,
            Box::new(move || Some(game.clone())),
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
        let (Some(game), Some(out)) = (at("MM_TEST_GAME"), at("MM_TEST_OUT")) else { return };
        let (Some(world), Some(to)) = (at("MM_TEST_WORLD"), at("MM_TEST_WORLD_OUT")) else { return };
        let map = game.join("dota").join("maps").join("dota.vpk");
        let hidden = std::env::var("MM_TEST_HIDDEN").unwrap_or_default().split(',').map(String::from).collect();
        let before = std::fs::read(world).expect("world");
        let made = with_grass(&game, &map, &hidden, &out.join("grass"), &before).expect("grass").expect("no grass");
        println!("{} bytes more", made.len() - before.len());
        std::fs::write(to, made).expect("write");
    }
}
