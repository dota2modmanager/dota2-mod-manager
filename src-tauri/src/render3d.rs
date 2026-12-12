//! The hero preview drawn by Dota's own shaders (crates/mm-render): the page asks for a hero, then for
//! one frame after another, and gets each as raw pixels. Nothing is loaded until the list
//! of heroes asks to prepare, or the first hero opens.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager;

use mm_core::owner::{core_watch, Owner};
use mm_core::owner_preview3d::staged_for;
use mm_core::vpk::Index;
use mm_render::assembly::Files;
use mm_render::library::Library;
use mm_render::loadout::dress;
use mm_render::stage::Camera;
use mm_render::viewer::{Shot, Viewer};
use mm_render::Gpu;

use crate::backend::Answer;

/// How long the shaders stay read with no hero open: they hold some hundred megabytes.
const KEPT: Duration = Duration::from_secs(60);
/// A page that went away without closing its heroes leaves them here; the oldest go first.
const MOST_OPEN: usize = 3;

#[derive(Default)]
pub struct Render3d {
    workshop: Mutex<Option<Workshop>>,
    last: AtomicU64,
}

/// One lock for all of it: the GPU takes one caller at a time.
struct Workshop {
    game: PathBuf,
    gpu: Arc<Gpu>,
    shaders: Index,
    material_system: Vec<u8>,
    library: Library,
    open: Vec<(u64, Viewer)>,
}

/// The game's shaders for Vulkan (a free add-on of Dota's on Steam) and the library with the
/// dictionary they are packed with.
fn parts(game: &Path) -> Option<(PathBuf, PathBuf)> {
    let shaders = game.join("dota").join("shaders_vulkan_dir.vpk");
    let library = ["bin/win64/materialsystem2.dll", "bin/linuxsteamrt64/libmaterialsystem2.so"]
        .iter()
        .map(|p| game.join(p))
        .find(|p| p.is_file())?;
    shaders.is_file().then_some((shaders, library))
}

impl Workshop {
    /// The one for this game, made anew when there is none, with the usual shaders read.
    fn at<'a>(held: &'a mut Option<Workshop>, game: &Path) -> Result<&'a mut Workshop, String> {
        if held.as_ref().is_none_or(|w| w.game != game) {
            *held = Some(Workshop::new(game)?);
        }
        let w = held.as_mut().ok_or("no workshop")?;
        w.library.prepare(&Files {
            game: &|_| None,
            shaders: &|p| w.shaders.read(p).ok().flatten(),
            material_system: &w.material_system,
        });
        Ok(w)
    }

    fn new(game: &Path) -> Result<Workshop, String> {
        let (shaders, library) = parts(game).ok_or("no Vulkan shaders")?;
        Ok(Workshop {
            game: game.to_path_buf(),
            gpu: Arc::new(Gpu::open().map_err(|e| e.to_string())?),
            shaders: Index::open(&shaders).map_err(|e| e.to_string())?,
            material_system: std::fs::read(library).map_err(|e| e.to_string())?,
            library: Library::default(),
            open: vec![],
        })
    }
}

/// The channels this file answers; None for any other.
pub fn answer(app: &tauri::AppHandle, owner: &Owner, channel: &str, args: &[Value]) -> Option<Result<Answer, String>> {
    let state = || app.state::<Render3d>();
    let id = || args.first().and_then(Value::as_u64).unwrap_or(0);
    Some(match channel {
        "render3d:ready" => Ok(Answer::Json(owner.core().game().is_some_and(|g| parts(&g).is_some()).to_string())),
        "render3d:prepare" => {
            match state().prepare(owner) {
                Ok(()) => rest_later(app),
                Err(e) => owner.diag(&format!("render 3d: prepare: {e}")),
            }
            Ok(Answer::Json("null".into()))
        }
        "render3d:open" => {
            let hero = args.first().and_then(Value::as_str).unwrap_or_default();
            let slots = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
            let opened = state().open(owner, hero, &slots).unwrap_or_else(|e| {
                owner.diag(&format!("render 3d: {hero}: {e}"));
                json!({ "ok": false, "error": e })
            });
            Ok(Answer::Json(opened.to_string()))
        }
        "render3d:frame" => state().frame(id(), args.get(1).unwrap_or(&Value::Null)).map(Answer::Raw),
        "render3d:close" => {
            if state().close(id()) {
                rest_later(app);
            }
            Ok(Answer::Json("null".into()))
        }
        _ => return None,
    })
}

/// Lets go of everything in a while, unless somebody needs it by then.
fn rest_later(app: &tauri::AppHandle) {
    let last = app.state::<Render3d>().last.load(Ordering::SeqCst);
    let app = app.clone();
    let _ = core_watch::spawn_named("render3d-rest", move || {
        std::thread::sleep(KEPT);
        app.state::<Render3d>().rest(last);
    });
}

impl Render3d {
    fn workshop(&self) -> MutexGuard<'_, Option<Workshop>> {
        self.workshop.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The GPU and the shaders most heroes need, ahead of the first hero.
    fn prepare(&self, owner: &Owner) -> Result<(), String> {
        let game = owner.core().game().filter(|g| parts(g).is_some()).ok_or("no Vulkan shaders")?;
        let started = std::time::Instant::now();
        let mut held = self.workshop();
        // a hero or a later list of them puts off the rest
        self.last.fetch_add(1, Ordering::SeqCst);
        Workshop::at(&mut held, &game)?;
        owner.diag(&format!("render 3d: prepared in {} ms", started.elapsed().as_millis()));
        Ok(())
    }

    fn open(&self, owner: &Owner, hero: &str, slots: &[Value]) -> Result<Value, String> {
        let started = std::time::Instant::now();
        let game = owner.core().game().ok_or("no game")?;
        let (plan, pak) = staged_for(owner, hero, slots)?;
        let planned = started.elapsed();
        let mut held = self.workshop();
        let w = Workshop::at(&mut held, &game)?;
        let read = |p: &str| pak.read(p).ok().flatten();
        let files =
            Files { game: &read, shaders: &|p| w.shaders.read(p).ok().flatten(), material_system: &w.material_system };
        let viewer =
            Viewer::open(w.gpu.clone(), &files, &mut w.library, &dress(&plan, &files)).map_err(|e| e.to_string())?;
        let camera = viewer.camera();
        // a name no file of the hero has a clip for is left out
        let motions: Vec<Value> = plan
            .motions
            .iter()
            .filter_map(|m| {
                let mut motion = serde_json::to_value(m).ok()?;
                motion["length"] = json!(viewer.length(&m.name)?);
                Some(motion)
            })
            .collect();
        let id = self.last.fetch_add(1, Ordering::SeqCst) + 1;
        let opened = json!({
            "ok": true,
            "id": id,
            "motions": motions,
            "missing": viewer.missing(),
            "camera": { "position": camera.position, "angles": camera.angles, "fov": camera.fov },
        });
        owner.diag(&format!(
            "render 3d: {hero} planned in {} ms, open in {} ms",
            planned.as_millis(),
            started.elapsed().as_millis()
        ));
        w.open.push((id, viewer));
        if w.open.len() > MOST_OPEN {
            w.open.remove(0);
        }
        Ok(opened)
    }

    fn frame(&self, id: u64, shot: &Value) -> Result<Vec<u8>, String> {
        let mut held = self.workshop();
        let viewer = held.as_mut().and_then(|w| w.open.iter_mut().find(|(n, _)| *n == id));
        let Some((_, viewer)) = viewer else { return Err("closed".into()) };
        let number = |k: &str| shot[k].as_f64().unwrap_or(0.0) as f32;
        let three = |k: &str| std::array::from_fn(|i| shot[k][i].as_f64().unwrap_or(0.0) as f32);
        let camera = Camera { position: three("position"), angles: three("angles"), ..viewer.camera().clone() };
        let shot = Shot {
            clip: shot["clip"].as_str().filter(|c| !c.is_empty()).map(String::from),
            seconds: number("seconds"),
            turn: number("turn"),
            camera,
            width: number("width") as u32,
            height: number("height") as u32,
        };
        let mut pixels = viewer.frame(&shot).map_err(|e| e.to_string())?;
        for_canvas(&mut pixels);
        Ok(pixels)
    }

    /// Answers whether it was the last one open.
    fn close(&self, id: u64) -> bool {
        let mut held = self.workshop();
        let Some(w) = held.as_mut() else { return false };
        let before = w.open.len();
        w.open.retain(|(n, _)| *n != id);
        before > 0 && w.open.is_empty()
    }

    /// Let go of the shaders and the GPU, unless a hero was opened after the one numbered `last`.
    fn rest(&self, last: u64) {
        let mut held = self.workshop();
        if self.last.load(Ordering::SeqCst) == last && held.as_ref().is_some_and(|w| w.open.is_empty()) {
            *held = None;
        }
    }
}

/// A canvas takes colour not yet multiplied by alpha. The renderer multiplied it in linear light, so
/// the sRGB value is divided by alpha's root. Only the edges are neither clear nor solid.
fn for_canvas(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        if !matches!(p[3], 0 | 255) {
            let by = (f32::from(p[3]) / 255.0).powf(-1.0 / 2.2);
            for c in &mut p[..3] {
                *c = (f32::from(*c) * by).min(255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_gets_its_colour_back() {
        let mut pixels = [10, 20, 30, 255, 0, 0, 0, 0, 146, 73, 0, 128, 255, 255, 255, 1];
        for_canvas(&mut pixels);
        assert_eq!(pixels[..8], [10, 20, 30, 255, 0, 0, 0, 0]);
        // half of linear white is 188 in sRGB; 146 under half an alpha was 200 before
        assert!(pixels[8].abs_diff(200) <= 1 && pixels[9].abs_diff(100) <= 1 && pixels[10] == 0);
        assert_eq!(pixels[12..], [255, 255, 255, 1]);
    }

    #[test]
    fn a_game_without_the_add_on_has_nothing_to_draw_with() {
        assert!(parts(Path::new("no/such/game")).is_none());
    }
}
