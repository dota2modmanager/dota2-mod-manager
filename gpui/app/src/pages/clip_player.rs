//! The preview player (renderer/ui/player.ts): a catalog clip or sound heard and seen in a window of
//! its own over whatever is open. The picture comes from video.rs, the sound from sound.rs's `Track`,
//! which keeps the time: the picture is moved to it when the two drift apart. The file is fetched
//! whole first, from the mirror when GitHub is blocked, and goes with the window.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    canvas, div, img, linear_color_stop, linear_gradient, prelude::*, px, rgba, AnyElement, Bounds, Context, FocusHandle, FontWeight, MouseButton,
    ObjectFit, Pixels, RenderImage, Window,
};
use mm_core::net_fetch::FetchOptions;

use super::mod_movie::{let_go, to_image, ClipFile};
use crate::feel::Lit;
use crate::icons::icon;
use crate::sound::Track;
use crate::theme::*;
use crate::{Shell, L};

/// How far apart the sound and the picture may be, in seconds, and how often they are compared.
const DRIFT: f64 = 0.2;
const COMPARED: Duration = Duration::from_millis(1500);
/// How often the bar moves on.
const DRAWN: Duration = Duration::from_millis(100);

static RUNS: AtomicU64 = AtomicU64::new(1);

enum State {
    Loading,
    Ready,
    Failed(String),
}

pub struct Clip {
    title: String,
    audio: bool,
    state: State,
    /// what the player asked for, not what the clip does: a pause pressed while it is still being
    /// fetched is a pause
    playing: bool,
    muted: bool,
    /// the window was made full screen from here
    full: bool,
    video: Option<crate::video::Player>,
    track: Option<Track>,
    file: Option<ClipFile>,
    image: Option<Arc<RenderImage>>,
    stale: Vec<Arc<RenderImage>>,
    /// tells a ticker that the clip it belongs to is still the one open
    run: u64,
    compared: Instant,
    drawn: Instant,
    focus: FocusHandle,
    /// where the bar is, for a press on it
    bar: Rc<Cell<Bounds<Pixels>>>,
    seeking: bool,
    /// paused by the window going behind another, not by the player
    rested: bool,
}

impl Drop for Clip {
    fn drop(&mut self) {
        // both hold the file open until they are gone
        self.video = None;
        self.track = None;
        self.file = None;
        self.stale.extend(self.image.take());
        let_go(&mut self.stale);
    }
}

impl Clip {
    fn at(&self) -> f64 {
        self.track.as_ref().and_then(Track::at).or(self.video.as_ref().map(|v| v.at())).unwrap_or(0.)
    }

    fn length(&self) -> f64 {
        let of_sound = self.track.as_ref().and_then(Track::length);
        of_sound.or(self.video.as_ref().map(|v| v.length())).filter(|l| l.is_finite() && *l > 0.).unwrap_or(0.)
    }

    fn play(&mut self, on: bool) {
        self.playing = on;
        if let Some(v) = &self.video {
            v.pause(!on);
        }
        if let Some(t) = &self.track {
            t.play(on);
        }
    }

    fn seek(&mut self, to: f64) {
        if let Some(v) = &self.video {
            v.seek(to);
        }
        if let Some(t) = &self.track {
            t.seek(to);
        }
        self.compared = Instant::now();
    }
}

/// `m:ss`
fn clock(s: f64) -> String {
    let s = if s.is_finite() { s.max(0.) as u64 } else { 0 };
    format!("{}:{:02}", s / 60, s % 60)
}

fn extension(url: &str) -> Option<String> {
    url.rsplit_once('.').map(|(_, e)| e.to_lowercase())
}

/// ui/media.ts isAudio
fn is_audio(url: &str) -> bool {
    extension(url).is_some_and(|e| ["mp3", "wav", "ogg"].contains(&e.as_str()))
}

/// ui/media.ts isMedia: what this window plays; any other preview link opens in the browser.
pub fn is_clip(url: &str) -> bool {
    is_audio(url) || extension(url).is_some_and(|e| ["mp4", "webm"].contains(&e.as_str()))
}

/// Where the picture should move to, or None while it keeps with the sound. Around the end one of
/// them has gone round and the other has not yet: that is no drift.
fn drift(sound: f64, picture: f64, length: f64) -> Option<f64> {
    let apart = (sound - picture).abs();
    (apart > DRIFT && (length <= 0. || apart < length / 2.)).then_some(sound)
}

impl Shell {
    pub fn open_clip(&mut self, url: String, title: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.off("movies") {
            self.toast(note, crate::chrome::ToastKind::Info, cx);
            return;
        }
        crate::sound::stop();
        self.close_clip(window, cx);
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        let clip = Clip {
            title,
            audio: is_audio(&url),
            state: State::Loading,
            playing: true,
            muted: false,
            full: false,
            video: None,
            track: None,
            file: None,
            image: None,
            stale: vec![],
            run,
            rested: false,
            compared: now,
            drawn: now,
            focus: cx.focus_handle(),
            bar: Default::default(),
            seeking: false,
        };
        clip.focus.focus(window, cx);
        self.clip = Some(clip);
        let max_w = (f32::from(window.viewport_size().width) * window.scale_factor()).clamp(480., crate::video::MAX_WIDTH as f32) as u32;
        let net = self.previews.net.clone();
        cx.spawn(async move |this, cx| {
            let got = cx.background_executor().spawn(async move { fetch(&net, &url, run) }).await;
            let _ = this.update(cx, |this, cx| match got {
                Ok(file) if this.clip.as_ref().is_some_and(|c| c.run == run) => {
                    this.clip_start(file, max_w, cx);
                    cx.notify();
                }
                // closed meanwhile: the file goes with this
                Ok(file) => drop(ClipFile(file)),
                Err(e) => {
                    log::warn!("preview: {e}");
                    if let Some(c) = this.clip.as_mut().filter(|c| c.run == run) {
                        c.state = State::Failed(e);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn clip_start(&mut self, file: PathBuf, max_w: u32, cx: &mut Context<Self>) {
        let dota = self.dota_path.clone();
        let Some(c) = &mut self.clip else { return };
        // a clip without sound, or on a system that cannot play it, still has its picture
        c.track = Track::open(&file).map_err(|e| log::warn!("preview sound: {e}")).ok();
        if !c.audio {
            let lib = crate::video::libav(dota.as_deref()).map_err(|e| log::warn!("video: {e}")).ok();
            c.video = Some(crate::video::Player::start(lib, &file, max_w));
        }
        c.file = Some(ClipFile(file));
        if c.audio && c.track.is_none() {
            c.state = State::Failed(L!("Видео недоступно"));
            return;
        }
        c.state = State::Ready;
        if let Some(t) = &c.track {
            t.mute(c.muted);
        }
        c.play(c.playing);
        let run = c.run;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::rest::tick(12)).await;
                if !matches!(this.update(cx, |this, cx| this.clip_tick(run, cx)), Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// A movie waits with the window; a sound alone goes on.
    pub(crate) fn clip_rest(&mut self, on: bool) {
        let Some(c) = self.clip.as_mut().filter(|c| c.video.is_some()) else { return };
        if on && c.playing {
            c.play(false);
            c.rested = true;
        } else if !on && std::mem::take(&mut c.rested) {
            c.play(true);
        }
    }

    /// The next picture, and the bar's place; false once the clip is closed or has failed.
    fn clip_tick(&mut self, run: u64, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.clip.as_mut().filter(|c| c.run == run) else { return false };
        if let Some(v) = &mut c.video {
            if let Some(e) = v.failure().filter(|_| !v.running()) {
                log::warn!("video: {e}");
                c.track = None;
                c.state = State::Failed(L!("Видео недоступно"));
                cx.notify();
                return false;
            }
            if let Some(pic) = v.take().and_then(to_image) {
                let old = c.image.replace(pic);
                c.stale.extend(old);
                cx.notify();
            }
        }
        if c.playing && c.drawn.elapsed() >= DRAWN {
            c.drawn = Instant::now();
            cx.notify();
        }
        if c.playing && !c.seeking && c.compared.elapsed() >= COMPARED {
            c.compared = Instant::now();
            if let (Some(v), Some(sound)) = (&c.video, c.track.as_ref().and_then(Track::at))
                && let Some(to) = drift(sound, v.at(), c.length())
            {
                v.seek(to);
            }
        }
        true
    }

    /// Escape, the way back, the cross and a press beside it; whether there was one to close.
    pub fn close_clip(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.clip.take() else { return false };
        if c.full && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.notify();
        true
    }

    fn clip_seek_to(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(c) = &mut self.clip else { return };
        let (bar, length) = (c.bar.get(), c.length());
        if length > 0. && bar.size.width > px(0.) {
            c.seek(f64::from((x - bar.left()) / bar.size.width).clamp(0., 1.) * length);
            cx.notify();
        }
    }

    fn clip_toggle(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.clip {
            c.play(!c.playing);
            cx.notify();
        }
    }

    /// modal.css `.player-overlay`
    pub fn clip_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        for old in std::mem::take(&mut self.clip.as_mut()?.stale) {
            let _ = window.drop_image(old);
        }
        let c = self.clip.as_ref()?;
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let w = (vw * 0.9).min(960.);
        let round = |id: &'static str, glyph: &'static str| {
            div()
                .id(id)
                .size(px(38.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgba(0xffffff1a))
                .text_color(rgba(0xffffffff))
                .cursor_pointer()
                .lit(alpha(primary(), 0.45), None)
                .child(icon(glyph, 20.))
        };
        let (at, length) = (c.at(), c.length());
        let part = if length > 0. { (at / length).clamp(0., 1.) as f32 } else { 0. };
        let bar_at = c.bar.clone();
        let bar = div()
            .id("clipBar")
            .relative()
            .flex_1()
            // a taller strip than the line drawn, so it is easy to hit
            .h(px(17.))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(canvas(move |b, _, _| bar_at.set(b), |_, _, _, _| {}).absolute().size_full())
            .child(
                div().w_full().h(px(5.)).rounded(px(3.)).bg(rgba(0xffffff2e)).child(
                    div().h_full().w(gpui::relative(part)).rounded(px(3.)).bg(linear_gradient(90., linear_color_stop(primary(), 0.), linear_color_stop(accent(), 1.))),
                ),
            )
            .child(div().absolute().left(gpui::relative(part)).ml(px(-6.5)).size(px(13.)).rounded_full().bg(rgba(0xffffffff)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    if let Some(c) = &mut this.clip {
                        c.seeking = true;
                    }
                    this.clip_seek_to(e.position.x, cx);
                }),
            );
        let ready = matches!(c.state, State::Ready);
        let controls = div()
            // they lie over the picture, and a press on them is not one on it
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .items_center()
            .gap(px(12.))
            .pt(px(14.))
            .px(px(16.))
            .pb(px(12.))
            .when(!c.audio, |d| {
                d.absolute().left_0().right_0().bottom_0().bg(linear_gradient(180., linear_color_stop(rgba(0x05040a00), 0.), linear_color_stop(rgba(0x05040ad9), 1.)))
            })
            .child(round("clipPlay", if c.playing { "pause" } else { "play_arrow" }).on_click(cx.listener(|this, _, _, cx| this.clip_toggle(cx))))
            .child(bar)
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgba(0xffffffd9))
                    .child(format!("{} / {}", clock(at), clock(length))),
            )
            .when(!ready || c.track.is_some(), |d| {
                d.child(round("clipMute", if c.muted { "volume_off" } else { "volume_up" }).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(c) = &mut this.clip {
                        c.muted = !c.muted;
                        if let Some(t) = &c.track {
                            t.mute(c.muted);
                        }
                        cx.notify();
                    }
                })))
            })
            .when(!c.audio, |d| {
                d.child(round("clipFull", if c.full { "fullscreen_exit" } else { "fullscreen" }).on_click(cx.listener(|this, _, window, cx| {
                    if let Some(c) = &mut this.clip {
                        c.full = !c.full;
                        if c.full != window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                        cx.notify();
                    }
                })))
            });
        let note = |ic: &'static str, words: String| {
            div().size_full().flex().flex_col().items_center().justify_center().gap_2().text_color(muted()).child(icon(ic, 34.)).child(words)
        };
        let shape = c.image.as_ref().map(|i| i.size(0)).filter(|s| s.width.0 > 0 && s.height.0 > 0);
        let ratio = shape.map_or(16. / 9., |s| s.width.0 as f32 / s.height.0 as f32);
        let picture: AnyElement = match (&c.state, &c.image) {
            (State::Failed(e), _) => note("error", e.clone()).into_any_element(),
            (_, Some(i)) => img(i.clone()).size_full().object_fit(ObjectFit::Contain).into_any_element(),
            _ if c.audio => div().size_full().flex().items_center().justify_center().child(icon("graphic_eq", 84.).text_color(primary())).into_any_element(),
            (State::Loading, _) => note("hourglass_top", L!("Загрузка…")).into_any_element(),
            _ => div().into_any_element(),
        };
        let full = c.full;
        let stage = div()
            .id("clipStage")
            .w_full()
            .when(full, |d| d.flex_1().min_h_0())
            .when(!full, |d| d.h(px(if c.audio { 260. } else { (w / ratio).min(vh * 0.78) })))
            .child(picture)
            .when(!c.audio && ready, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.clip_toggle(cx))));
        let boxed = div()
            .id("clipBox")
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(full, |d| d.size_full())
            .when(!full, |d| d.w(px(w)).rounded(px(RADIUS_MD)).border_1().border_color(alpha(primary(), 0.22)))
            .when(c.audio, |d| d.bg(linear_gradient(160., linear_color_stop(surface_solid(), 0.), linear_color_stop(bg_deep(), 1.))))
            .when(!c.audio, |d| d.bg(rgba(0x000000ff)))
            .shadow(vec![light_of(alpha(primary(), 0.22), 0., 0., 80.)])
            // a press in the box is not a click on what is behind it
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(stage)
            .child(
                div()
                    .absolute()
                    .top(px(14.))
                    .left(px(18.))
                    .right(px(60.))
                    .truncate()
                    .font_family(HEAD)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.))
                    .text_color(rgba(0xffffffff))
                    .child(c.title.clone()),
            )
            .child(
                div()
                    .id("clipClose")
                    .absolute()
                    .top(px(12.))
                    .right(px(12.))
                    .size(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgba(0x0e0c1499))
                    .border_1()
                    .border_color(border())
                    .text_color(muted())
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgba(0xffffffff))).lit(rgba(0xe81123d9), None)
                    .child(icon("close", 18.))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_clip(window, cx);
                    })),
            )
            .when(!matches!(c.state, State::Failed(_)), |d| d.child(controls));
        Some(
            crate::toast_tray::covering()
                .id("clipOverlay")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x08060ee6))
                .track_focus(&c.focus)
                .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, _, cx| {
                    if e.keystroke.key == "space" {
                        cx.stop_propagation();
                        this.clip_toggle(cx);
                    }
                }))
                .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                    let Some(c) = this.clip.as_mut().filter(|c| c.seeking) else { return };
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.clip_seek_to(e.position.x, cx);
                    } else {
                        c.seeking = false;
                    }
                }))
                // the space that pauses is a click as well to an element that holds the focus
                .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                    if !e.is_keyboard() {
                        this.close_clip(window, cx);
                    }
                }))
                .child(boxed)
                .into_any_element(),
        )
    }
}

/// The clip's file, fetched into the temp folder: the player and the system's sound both read a file.
fn fetch(net: &mm_core::net_fetch::Net, url: &str, run: u64) -> Result<PathBuf, String> {
    let options = FetchOptions { small: false, trusted_only: false, headers: vec![], exclude: vec![], log: None };
    let bytes = net.fetch_mirrored(url, options).and_then(|a| a.bytes()).map_err(|e| e.to_string())?;
    let path = std::env::temp_dir().join(format!("d2mm-preview-{}-{run}.{}", std::process::id(), extension(url).unwrap_or_default()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clips_and_sounds_play_here() {
        assert!(is_clip("https://x/a.MP4") && is_clip("https://x/a.webm") && is_clip("https://x/a.ogg"));
        assert!(!is_clip("https://youtu.be/PDd8yksMr80") && !is_clip("https://x/a.png"));
        assert!(is_audio("https://x/a.mp3") && !is_audio("https://x/a.mp4"));
    }

    #[test]
    fn the_picture_follows_the_sound_but_not_across_the_end() {
        assert_eq!(drift(5., 4.9, 10.), None);
        assert_eq!(drift(5., 4., 10.), Some(5.));
        assert_eq!(drift(0.1, 9.9, 10.), None, "one went round first");
    }

    #[test]
    fn the_time_is_minutes_and_two_digits() {
        assert_eq!((clock(0.), clock(65.9), clock(f64::NAN)), ("0:00".into(), "1:05".into(), "0:00".into()));
    }
}
