//! A background mod's clip, played in the window's picture (ModModal.tsx preview-toggle). The
//! frames come from video.rs; this keeps the clip's file and player with the window they belong to.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{div, img, prelude::*, AnyElement, Context, ObjectFit, RenderImage, Window};
use serde_json::json;

use crate::L;
use crate::Shell;

/// Pictures nobody holds any more whose textures the window still has: a state that went with its
/// window cannot reach the window to let them go, so they wait here for the next draw.
static ORPHANS: Mutex<Vec<Arc<RenderImage>>> = Mutex::new(Vec::new());
static RUNS: AtomicU64 = AtomicU64::new(1);

/// The clip's file out of its archive, in the temp folder; gone with this.
pub(super) struct ClipFile(pub(super) PathBuf);

impl Drop for ClipFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[derive(Default)]
pub enum Clip {
    #[default]
    Idle,
    Loading,
    Ready,
    /// what to say over the still picture
    Failed(String),
}

#[derive(Default)]
pub struct Movie {
    /// the pill is pressed: the clip is shown in place of the picture
    pub on: bool,
    pub clip: Clip,
    file: Option<ClipFile>,
    player: Option<crate::video::Player>,
    image: Option<Arc<RenderImage>>,
    stale: Vec<Arc<RenderImage>>,
    /// tells a ticker that it belongs to the player now running
    run: u64,
    max_w: u32,
}

impl Movie {
    /// Stops the player and puts its pictures out for the window to let go of.
    pub fn stop(&mut self) {
        self.player = None;
        self.run = 0;
        let old = self.image.take();
        self.stale.extend(old);
    }

    pub fn failed(&self) -> Option<&str> {
        match &self.clip {
            Clip::Failed(e) => Some(e),
            _ => None,
        }
    }
}

impl Drop for Movie {
    fn drop(&mut self) {
        self.stop();
        let_go(&mut self.stale);
    }
}

/// Leaves pictures for the next draw to take off the window.
pub(super) fn let_go(pictures: &mut Vec<Arc<RenderImage>>) {
    ORPHANS.lock().unwrap_or_else(|e| e.into_inner()).append(pictures);
}

/// Takes them off it.
pub fn drop_let_go(window: &mut Window) {
    for old in std::mem::take(&mut *ORPHANS.lock().unwrap_or_else(|e| e.into_inner())) {
        let _ = window.drop_image(old);
    }
}

pub(super) fn to_image(p: crate::video::Picture) -> Option<Arc<RenderImage>> {
    // GPUI takes BGRA in the place where `image` has RGBA, as the 3D picture does (hero3d.rs)
    let buf = image::RgbaImage::from_raw(p.w, p.h, p.bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

impl Shell {
    /// The pill: the clip in place of the picture, and back. The clip is asked for the first time
    /// it is wanted, and the player runs only while it is on show.
    pub fn toggle_movie(&mut self, file: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.off("movies") {
            let m = &mut self.mod_info.movie;
            m.on = false;
            m.stop();
            m.clip = Clip::Failed(note);
            cx.notify();
            return;
        }
        let m = &mut self.mod_info.movie;
        // a failed clip is asked for again by this press, and by nothing else
        if m.on && !matches!(m.clip, Clip::Failed(_)) {
            m.on = false;
            m.stop();
            cx.notify();
            return;
        }
        m.on = true;
        m.max_w = (f32::from(window.viewport_size().width) * window.scale_factor() * 0.6).clamp(480., crate::video::MAX_WIDTH as f32) as u32;
        match m.clip {
            Clip::Ready => self.movie_play(cx),
            Clip::Loading => {}
            Clip::Idle | Clip::Failed(_) => {
                m.clip = Clip::Loading;
                let key = self.mod_info.key.clone();
                self.call("catalog:modMovie", vec![json!(file)], cx, move |this, r, cx| {
                    if !this.mod_info.current(&key) {
                        return;
                    }
                    let fail = |this: &mut Shell, e: String| this.mod_info.movie.clip = Clip::Failed(e);
                    match r {
                        Ok(v) => {
                            use base64::Engine;
                            let bytes = v["bytes"]["$b64"].as_str().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
                            let Some(bytes) = bytes else { return fail(this, L!("Это видео окно открыть не смогло")) };
                            static N: AtomicU64 = AtomicU64::new(0);
                            let path = std::env::temp_dir().join(format!("d2mm-movie-{}-{}.webm", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
                            match std::fs::write(&path, bytes) {
                                Ok(()) => {
                                    this.mod_info.movie.file = Some(ClipFile(path));
                                    this.mod_info.movie.clip = Clip::Ready;
                                    if this.mod_info.movie.on {
                                        this.movie_play(cx);
                                    }
                                }
                                Err(e) => fail(this, e.to_string()),
                            }
                        }
                        Err(e) => fail(this, e),
                    }
                    cx.notify();
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn movie_rest(&mut self, on: bool) {
        if let Some(p) = &self.mod_info.movie.player {
            p.pause(on);
        }
    }

    /// Starts the player on the clip's file, and the ticker that carries its pictures to the window.
    fn movie_play(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.mod_info.movie.file.as_ref().map(|f| f.0.clone()) else { return };
        let lib = match crate::video::libav(self.dota_path.as_deref()) {
            Ok(l) => l,
            Err(e) => {
                log::warn!("video: {e}");
                self.mod_info.movie.clip = Clip::Failed(L!("Видео недоступно"));
                return;
            }
        };
        let m = &mut self.mod_info.movie;
        m.stop();
        m.player = Some(crate::video::Player::start(Some(lib), &path, m.max_w));
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        m.run = run;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::rest::tick(8)).await;
                let go = this.update(cx, |this, cx| {
                    let open = this.modal.is_some();
                    let m = &mut this.mod_info.movie;
                    if m.run != run {
                        return false;
                    }
                    if !open {
                        m.stop();
                        return false;
                    }
                    let Some(p) = m.player.as_mut() else { return false };
                    if let Some(e) = p.failure().filter(|_| !p.running()) {
                        log::warn!("video: {e}");
                        m.stop();
                        m.clip = Clip::Failed(L!("Видео недоступно"));
                        cx.notify();
                        return false;
                    }
                    if let Some(pic) = p.take().and_then(to_image) {
                        let old = m.image.replace(pic);
                        m.stale.extend(old);
                        cx.notify();
                    }
                    true
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// The clip's newest picture where the mod's picture is, when it is on show and has begun.
    pub fn movie_picture(&mut self, window: &mut Window, radius: gpui::Pixels) -> Option<AnyElement> {
        for old in std::mem::take(&mut self.mod_info.movie.stale) {
            let _ = window.drop_image(old);
        }
        if self.off("movies").is_some() {
            return None;
        }
        let m = &self.mod_info.movie;
        let frame = m.image.clone().filter(|_| m.on)?;
        Some(img(frame).size_full().aspect_ratio(crate::PICTURE).object_fit(ObjectFit::Contain).rounded(radius).into_any_element())
    }

    /// What the pill's corner says while the clip is not on the screen yet.
    pub fn movie_note(&self) -> Option<AnyElement> {
        let m = &self.mod_info.movie;
        let text = match (&m.clip, m.on) {
            (Clip::Failed(e), _) => e.clone(),
            (Clip::Loading, true) => L!("Скачиваю мод…"),
            _ => return None,
        };
        Some(div().child(text).into_any_element())
    }
}
