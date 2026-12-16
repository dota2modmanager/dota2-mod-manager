//! The hero's live 3D view on the Items screen (renderer/catalog/preview3d/GamePreview.tsx,
//! game-view.ts, stage-tools.tsx). The renderer is mm-render, which draws with the shaders of the
//! player's own Dota 2 through Vulkan. A thread of its own holds the Vulkan device and the dressed
//! hero and answers one request at a time, so the window never waits on a frame: the next frame is
//! asked for only after the last has come, at 60 a second at most, and only while the stage is on
//! screen. The frame is made into a GPUI image on that thread too.

use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::{mpsc::channel as channel_of_beats, oneshot};
use futures::StreamExt;
use gpui::{canvas, div, img, prelude::*, px, AnyElement, Context, MouseButton, ObjectFit, RenderImage, SharedString, Window};
use serde_json::{json, Value};

use super::hero3d_model::{
    activity_word, coast, frame_size, motion_labels, next_wake, GameCamera, Named, Orbit, TILT_PER_PX, TURN_PER_PX,
};
use super::widgets::{btn, Btn, Size};
use crate::theme::*;
use crate::{Shell, L};

/// How long a stage may go undrawn before its session is closed (the page was left).
const GONE_AFTER: Duration = Duration::from_millis(400);

pub struct Motion {
    pub name: String,
    pub label: String,
    pub length: f32,
}

struct Opened {
    camera: GameCamera,
    motions: Vec<Motion>,
    missing: usize,
}

struct Shot {
    clip: String,
    seconds: f32,
    turn: f32,
    size: (u32, u32),
    position: [f32; 3],
    angles: [f32; 3],
}

enum Job {
    Open { hero: String, slots: Vec<Value>, reply: oneshot::Sender<Result<Opened, String>> },
    Frame { shot: Shot, reply: oneshot::Sender<Result<Arc<RenderImage>, String>> },
    Close,
}

#[derive(Default, PartialEq)]
enum Status {
    #[default]
    Idle,
    Opening,
    Shown,
    Failed(String),
}

#[derive(Default)]
pub struct Hero3d {
    jobs: Option<Sender<Job>>,
    status: Status,
    /// the hero and the look (the slots' signature) that is open or opening
    want: Option<(String, String)>,
    generation: u64,
    orbit: Option<Orbit>,
    motions: Vec<Motion>,
    motion: String,
    motion_from: Option<Instant>,
    menu_open: bool,
    missing: usize,
    frame: Option<Arc<RenderImage>>,
    /// frames the window no longer shows, to be given back to the window's atlas
    stale: Vec<Arc<RenderImage>>,
    waiting: bool,
    touched: Option<Instant>,
    ticking: bool,
    yaw: f32,
    speed: f32,
    /// the button held on the stage and where the pointer was
    held: Option<(MouseButton, f32, f32)>,
    size: (f32, f32),
    scale: f32,
}

/// The slots of the hero as render3d:open takes them: each with its stock item, and what is
/// being tried on (views/item-drafts.ts).
fn slots_of(sh: &Shell, hero: &str) -> Vec<Value> {
    let Some(data) = sh.items.as_ref() else { return vec![] };
    let Some(h) = data.hero(hero) else { return vec![] };
    let waiting = sh.items_ui.drafts.waiting(data, &h.slots);
    h.slots
        .iter()
        .filter_map(|&i| {
            let s = data.slots.get(i)?;
            if s.persona.is_some() || s.ability_fx {
                return None;
            }
            let stock = s.target_id.clone()?;
            let mut v = json!({ "slot": s.slot, "stock": stock });
            if let Some(p) = waiting.iter().find(|p| p["slot"] == s.slot.as_str()) {
                let mut try_on = json!({ "itemId": p["itemId"], "effectId": p["effectId"].as_str().unwrap_or("") });
                if let Some(t) = p.get("targetItemId") {
                    try_on["targetItemId"] = t.clone();
                }
                v["tryOn"] = try_on;
            }
            Some(v)
        })
        .collect()
}

/// RGBA premultiplied rows into the BGRA a GPUI image takes.
fn to_image(w: u32, h: u32, mut px: Vec<u8>) -> Result<Arc<RenderImage>, String> {
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(w, h, px).ok_or("the frame has the wrong size")?;
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

/// The thread that owns Vulkan and the hero.
fn worker(backend: crate::backend::Backend, jobs: std::sync::mpsc::Receiver<Job>) {
    use mm_render::assembly::Files;
    use mm_render::library::Library;
    use mm_render::loadout::dress;
    use mm_render::viewer::{Shot as Look, Viewer};
    let owner = backend.owner();
    let mut gpu: Option<Arc<mm_render::Gpu>> = None;
    let mut library = Library::default();
    let mut viewer: Option<Viewer> = None;
    while let Ok(job) = jobs.recv() {
        match job {
            Job::Close => viewer = None,
            Job::Open { hero, slots, reply } => {
                viewer = None;
                let mut open = || -> Result<(Viewer, Opened), String> {
                    let game = owner.core().game().ok_or_else(|| "Dota 2 not found".to_string())?;
                    let (plan, ix) = mm_core::owner::owner_preview3d::staged_for(&owner, &hero, &slots)?;
                    let shaders = mm_core::vpk::Index::open(&game.join("dota/shaders_vulkan_dir.vpk"))
                        .map_err(|_| "the game's Vulkan shaders are not installed (a free add-on of Dota 2 on Steam)".to_string())?;
                    let dll = std::fs::read(game.join("bin/win64/materialsystem2.dll")).map_err(|e| e.to_string())?;
                    let files = Files {
                        game: &|p| ix.read(p).ok().flatten(),
                        shaders: &|p| shaders.read(p).ok().flatten(),
                        material_system: &dll,
                    };
                    if gpu.is_none() {
                        gpu = Some(Arc::new(mm_render::Gpu::open().map_err(|e| e.to_string())?));
                    }
                    library.prepare(&files);
                    let dressed = dress(&plan, &files);
                    let body = (files.game)(&format!("{}_c", dressed.hero.model));
                    let seqs = mm_core::model_loadout::all_sequences(files.game, body.as_deref());
                    let v = Viewer::open(gpu.clone().unwrap(), &files, &mut library, &dressed).map_err(|e| e.to_string())?;
                    let named: Vec<Named> = seqs
                        .iter()
                        .map(|s| Named {
                            name: s.name.clone(),
                            act: s.acts.iter().find(|a| a.starts_with("ACT_")).cloned().unwrap_or_default(),
                            mods: s.acts.iter().filter(|a| !a.starts_with("ACT_")).cloned().collect(),
                        })
                        .collect();
                    let labels = motion_labels(&named, &activity_word);
                    let motions = seqs
                        .iter()
                        .zip(labels)
                        .filter_map(|(s, label)| Some(Motion { name: s.name.clone(), label, length: v.length(&s.name)? }))
                        .collect();
                    let c = v.camera();
                    let camera = GameCamera { position: c.position, angles: c.angles, fov: c.fov };
                    let missing = v.missing().len();
                    Ok((v, Opened { camera, motions, missing }))
                };
                let _ = reply.send(open().map(|(v, o)| {
                    viewer = Some(v);
                    o
                }));
            }
            Job::Frame { shot, reply } => {
                let done = match viewer.as_mut() {
                    None => Err("closed".to_string()),
                    Some(v) => {
                        let mut camera = v.camera().clone();
                        camera.position = shot.position;
                        camera.angles = shot.angles;
                        let look = Look {
                            clip: (!shot.clip.is_empty()).then(|| shot.clip.clone()),
                            seconds: shot.seconds,
                            turn: shot.turn,
                            camera,
                            width: shot.size.0,
                            height: shot.size.1,
                        };
                        v.frame(&look).map_err(|e| e.to_string()).and_then(|px| to_image(shot.size.0, shot.size.1, px))
                    }
                };
                let _ = reply.send(done);
            }
        }
    }
}

impl Shell {
    fn hero3d_send(&mut self, job: Job) {
        let jobs = self.hero3d.jobs.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let backend = self.backend.clone();
            let _ = std::thread::Builder::new().name("hero3d".into()).spawn(move || worker(backend, rx));
            tx
        });
        let _ = jobs.send(job);
    }

    /// Opens the hero for the stage, or keeps the open one; a new look on the same hero keeps the view.
    fn hero3d_ensure(&mut self, hero: &str, cx: &mut Context<Self>) {
        let slots = slots_of(self, hero);
        let sig = serde_json::to_string(&slots).unwrap_or_default();
        let want = (hero.to_string(), sig);
        if self.hero3d.want.as_ref() == Some(&want) && self.hero3d.status != Status::Idle {
            return;
        }
        if matches!(self.hero3d.status, Status::Failed(_)) && self.hero3d.want.as_ref() == Some(&want) {
            return;
        }
        let same_hero = self.hero3d.want.as_ref().is_some_and(|w| w.0 == hero);
        let keep = same_hero.then(|| self.hero3d.orbit.as_ref().map(|o| o.state())).flatten();
        self.hero3d.want = Some(want);
        self.hero3d.generation += 1;
        self.hero3d.status = Status::Opening;
        let generation = self.hero3d.generation;
        let (tx, rx) = oneshot::channel();
        self.hero3d_send(Job::Open { hero: hero.to_string(), slots, reply: tx });
        let touched_at = Instant::now();
        self.hero3d.touched.get_or_insert(touched_at);
        cx.spawn(async move |this, cx| {
            let r = rx.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| {
                if this.hero3d.generation != generation {
                    return;
                }
                match r {
                    Ok(o) => {
                        let mut orbit = Orbit::new(o.camera);
                        if let Some(k) = keep {
                            orbit.restore(k);
                        }
                        this.hero3d.orbit = Some(orbit);
                        // an item that swaps the body takes the clips of the old one with it
                        if !o.motions.iter().any(|m| m.name == this.hero3d.motion) {
                            this.hero3d.motion.clear();
                        }
                        this.hero3d.motions = o.motions;
                        this.hero3d.missing = o.missing;
                        this.hero3d.status = Status::Shown;
                        this.hero3d.motion_from.get_or_insert_with(Instant::now);
                        this.hero3d.waiting = false;
                        this.hero3d_tick(cx);
                    }
                    Err(e) => {
                        log::warn!("render3d:open: {e}");
                        this.hero3d.status = Status::Failed(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The frame loop: wakes 60 times a second, and ends (closing the hero) when the stage was not
    /// drawn. The beat comes from a thread that sleeps: the executor's timers are as coarse as the
    /// system's clock, which made 17 frames a second out of 30 on Windows.
    fn hero3d_tick(&mut self, cx: &mut Context<Self>) {
        if self.hero3d.ticking {
            return;
        }
        self.hero3d.ticking = true;
        let (mut beat, mut beats) = channel_of_beats(0);
        let _ = std::thread::Builder::new().name("hero3d-beat".into()).spawn(move || {
            let mut due = Instant::now();
            // a beat the window has not taken yet is enough; the loop's end drops the other side
            while !beat.try_send(()).is_err_and(|e| e.is_disconnected()) {
                due = next_wake(due, Instant::now());
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        });
        cx.spawn(async move |this, cx| {
            while beats.next().await.is_some() {
                let go = this.update(cx, |this, cx| this.hero3d_step(cx)).unwrap_or(false);
                if !go {
                    break;
                }
            }
        })
        .detach();
    }

    /// One wake of the loop; false ends it.
    fn hero3d_step(&mut self, cx: &mut Context<Self>) -> bool {
        let on_screen = self.hero3d.touched.is_some_and(|t| t.elapsed() < GONE_AFTER);
        if !on_screen || self.hero3d.status != Status::Shown {
            if on_screen {
                return true;
            }
            self.hero3d.ticking = false;
            if self.hero3d.status != Status::Idle {
                self.hero3d_send(Job::Close);
                self.hero3d.status = Status::Idle;
                self.hero3d.want = None;
                self.hero3d.generation += 1;
            }
            return false;
        }
        let h = &mut self.hero3d;
        let (yaw, speed) = coast(h.yaw, h.speed, h.held.is_some());
        h.yaw = yaw;
        h.speed = speed;
        if h.waiting || h.size.0 < 1. || h.size.1 < 1. {
            return true;
        }
        let Some(orbit) = h.orbit.as_ref() else { return true };
        let (position, angles) = orbit.at();
        let seconds = h.motion_from.map_or(0., |t| t.elapsed().as_secs_f32());
        let shot = Shot {
            clip: h.motion.clone(),
            seconds,
            turn: h.yaw,
            size: frame_size(h.size.0, h.size.1, h.scale.max(1.)),
            position,
            angles,
        };
        h.waiting = true;
        let generation = h.generation;
        let (tx, rx) = oneshot::channel();
        self.hero3d_send(Job::Frame { shot, reply: tx });
        cx.spawn(async move |this, cx| {
            let r = rx.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| {
                if this.hero3d.generation != generation {
                    return;
                }
                this.hero3d.waiting = false;
                match r {
                    Ok(image) => {
                        if let Some(old) = this.hero3d.frame.replace(image) {
                            this.hero3d.stale.push(old);
                        }
                    }
                    Err(e) => {
                        log::warn!("render3d:frame: {e}");
                        this.hero3d.status = Status::Failed(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// The stage's picture in place of the portrait; the portrait stays while the view is not ready.
    pub(super) fn hero3d_stage(&mut self, hero: &str, fallback: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.hero3d.touched = Some(Instant::now());
        self.hero3d.scale = window.scale_factor();
        for old in std::mem::take(&mut self.hero3d.stale) {
            let _ = window.drop_image(old);
        }
        self.hero3d_ensure(hero, cx);
        let body: AnyElement = match (&self.hero3d.status, self.hero3d.frame.clone()) {
            // the reason is in the log (hero3d_ensure)
            (Status::Failed(_), _) => div()
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .text_size(px(12.))
                .text_color(muted())
                .child(fallback)
                .child(L!("Не удалось открыть 3D"))
                .into_any_element(),
            (Status::Shown, Some(frame)) => div()
                .id("hero3dStage")
                .size_full()
                .cursor_grab()
                .child(img(frame).size_full().rounded(px(RADIUS_MD)).object_fit(ObjectFit::Cover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        if ev.click_count >= 2 {
                            this.hero3d.yaw = 0.;
                            this.hero3d.speed = 0.;
                            if let Some(o) = this.hero3d.orbit.as_mut() {
                                o.reset();
                            }
                        } else {
                            this.hero3d.held = Some((MouseButton::Left, f32::from(ev.position.x), f32::from(ev.position.y)));
                            this.hero3d.speed = 0.;
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                        this.hero3d.held = Some((MouseButton::Right, f32::from(ev.position.x), f32::from(ev.position.y)));
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, _| {
                    let Some((button, x0, y0)) = this.hero3d.held else { return };
                    let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                    let (dx, dy) = (x - x0, y - y0);
                    this.hero3d.held = Some((button, x, y));
                    let height = this.hero3d.size.1;
                    let Some(o) = this.hero3d.orbit.as_mut() else { return };
                    if button == MouseButton::Left {
                        // camera.ts viewControls: sideways turns the hero, up and down tilts the camera
                        this.hero3d.speed = dx * TURN_PER_PX;
                        this.hero3d.yaw += this.hero3d.speed;
                        o.tilt(dy * TILT_PER_PX);
                    } else {
                        o.pan(dx, dy, height);
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.hero3d.held = None))
                .on_mouse_up(MouseButton::Right, cx.listener(|this, _, _, _| this.hero3d.held = None))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.hero3d.held = None))
                .on_mouse_up_out(MouseButton::Right, cx.listener(|this, _, _, _| this.hero3d.held = None))
                .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
                    let dy: f32 = ev.delta.pixel_delta(px(16.)).y.into();
                    if let Some(o) = this.hero3d.orbit.as_mut() {
                        // wheel down moves away, as the web view does
                        o.zoom(-dy);
                    }
                    cx.notify();
                }))
                .into_any_element(),
            _ => div()
                .flex()
                .flex_col()
                .gap_2()
                .items_center()
                .child(fallback)
                .child(div().text_size(px(12.)).text_color(faint()).child(L!("Читаю героя и шейдеры из игры…")))
                .into_any_element(),
        };
        let motion_label: SharedString = self
            .hero3d
            .motions
            .iter()
            .find(|m| m.name == self.hero3d.motion)
            .map_or_else(|| L!("Как в игре"), |m| m.label.clone())
            .into();
        let picker = (self.hero3d.status == Status::Shown && !self.hero3d.motions.is_empty()).then(|| self.hero3d_picker(motion_label, cx));
        // the frames are made as large as the stage turns out to be
        let shell = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                shell.update(cx, |this, _| this.hero3d.size = size);
            },
            |_, _, _, _| {},
        );
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(measure.absolute().inset_0())
            .child(div().size_full().flex().items_center().justify_center().overflow_hidden().child(body))
            .children(picker)
            .into_any_element()
    }

    /// stage-tools.tsx MotionPicker: the clip the hero plays, "as in the game" for none.
    fn hero3d_picker(&mut self, label: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let open = self.hero3d.menu_open;
        let mut col = div().absolute().bottom(px(34.)).left_2().right_2().max_h(px(220.)).overflow_hidden().flex().flex_col().p_1().rounded(px(RADIUS_SM)).bg(bg_deep()).occlude();
        if open {
            let mut rows = vec![(String::new(), L!("Как в игре"))];
            rows.extend(self.hero3d.motions.iter().map(|m| (m.name.clone(), m.label.clone())));
            for (ix, (name, text)) in rows.into_iter().enumerate().take(40) {
                let on = self.hero3d.motion == name;
                col = col.child(
                    div()
                        .id(("hero3dMotion", ix))
                        .px_2()
                        .py_1()
                        .text_size(px(12.))
                        .cursor_pointer()
                        .when(on, |d| d.text_color(accent()))
                        .hover(|s| s.bg(surface_hover()))
                        .child(text)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.hero3d.motion = name.clone();
                            this.hero3d.motion_from = Some(Instant::now());
                            this.hero3d.menu_open = false;
                            cx.notify();
                        })),
                );
            }
        }
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .child(btn("hero3dMotion", Btn::Ghost, Size::Sm, Some("animation"), format!("{}: {label}", L!("Анимация"))).w_full().on_click(
                cx.listener(|this, _, _, cx| {
                    this.hero3d.menu_open = !this.hero3d.menu_open;
                    cx.notify();
                }),
            ))
            .when(open, |d| d.child(col))
            .into_any_element()
    }
}

impl Shell {
    /// A background mod's WebM: the window shows no video, so the clip goes to a file and the
    /// system opens it (catalog/modal, catalog:modMovie).
    pub fn open_mod_movie(&mut self, file: String, cx: &mut Context<Self>) {
        self.call("catalog:modMovie", vec![json!(file)], cx, |this, r, cx| match r {
            Ok(v) => {
                use base64::Engine;
                let bytes = v["bytes"]["$b64"].as_str().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
                let Some(bytes) = bytes else {
                    this.toast(L!("Это видео окно открыть не смогло"), crate::chrome::ToastKind::Error, cx);
                    return;
                };
                let path = std::env::temp_dir().join(format!("d2mm-movie-{}.webm", std::process::id()));
                let done = std::fs::write(&path, bytes).map_err(|e| e.to_string()).and_then(|_| crate::backend::open_with_system(&path.to_string_lossy()));
                if let Err(e) = done {
                    this.toast(e, crate::chrome::ToastKind::Error, cx);
                }
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }
}
