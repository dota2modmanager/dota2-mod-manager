//! The movie half of the hero portraits window (5.x's PortraitPanel.tsx and cut.ts): what the
//! hero picker plays while the pointer is on the hero. A video or a GIF of the user's goes through
//! ffmpeg (media:portrait) to the size and length of the game's own, and plays here on the big card
//! under the pointer, as it will in the picker.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use base64::Engine;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, RenderImage, Window};
use serde_json::{json, Value};

use super::mod_movie::{let_go, to_image, ClipFile};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::theme::*;
use crate::{L, Shell};

/// What the file dialog offers: the ones ffmpeg.rs reads that move.
const PICK_EXTS: &[&str] = &["gif", "mp4", "webm", "mov", "mkv", "m4v", "avi", "wmv", "flv", "mpg", "mpeg", "ogv"];

static RUNS: AtomicU64 = AtomicU64::new(1);

/// A movie the user picked, made ready for the game.
struct Fresh {
    name: String,
    /// as portraits:set takes it
    b64: String,
    file: ClipFile,
}

#[derive(Default)]
pub struct PortraitMovie {
    /// the game's movie of the hero open, and the user's that is on now
    game: Option<ClipFile>,
    have: Option<ClipFile>,
    fresh: Option<Fresh>,
    /// the user's comes off with the next build
    drop: bool,
    /// ffmpeg at work: how far, in percent
    encoding: Option<u32>,
    /// tells an encode that its hero is still the one open
    epoch: u64,
    /// the pointer is on the card: a movie that comes while it is there plays at once
    hovered: bool,
    player: Option<crate::video::Player>,
    image: Option<Arc<RenderImage>>,
    stale: Vec<Arc<RenderImage>>,
    /// tells a ticker that it belongs to the player now running
    run: u64,
}

impl Drop for PortraitMovie {
    fn drop(&mut self) {
        self.stop();
        let_go(&mut self.stale);
    }
}

/// A movie written out for the player, which reads files.
fn keep(bytes: &[u8]) -> Option<ClipFile> {
    static N: AtomicU64 = AtomicU64::new(0);
    let name = format!("d2mm-portrait-{}-{}.webm", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, bytes).ok()?;
    Some(ClipFile(path))
}

fn of_uri(v: &Value) -> Option<ClipFile> {
    let (_, b64) = v.as_str()?.split_once(";base64,")?;
    keep(&base64::engine::general_purpose::STANDARD.decode(b64).ok()?)
}

impl PortraitMovie {
    pub(crate) fn stop(&mut self) {
        self.player = None;
        self.run = 0;
        let old = self.image.take();
        self.stale.extend(old);
    }

    /// Another hero, or none: nothing of the last one stays, an encode still running included.
    pub fn forget(&mut self) {
        self.stop();
        self.epoch += 1;
        (self.game, self.have, self.fresh, self.encoding) = (None, None, None, None);
        (self.drop, self.hovered) = (false, false);
    }

    /// portraits:hero's answer. `built`: the build with what was picked is done.
    pub fn read(&mut self, v: &Value, built: bool) {
        self.stop();
        self.game = of_uri(&v["gameMovie"]);
        self.have = of_uri(&v["ownMovie"]);
        if built {
            self.fresh = None;
            self.drop = false;
        }
    }

    /// The user's movie as it will be after the build.
    pub fn is_own(&self) -> bool {
        self.fresh.is_some() || (self.have.is_some() && !self.drop)
    }

    pub fn is_dirty(&self) -> bool {
        self.fresh.is_some() || self.drop
    }

    pub fn is_encoding(&self) -> bool {
        self.encoding.is_some()
    }

    /// The movie, its name and the parts taken off, for portraits:set.
    pub fn to_send(&self) -> (Value, Option<String>, bool) {
        match &self.fresh {
            Some(f) => (json!({ "$b64": f.b64 }), Some(f.name.clone()), false),
            None => (Value::Null, None, self.drop),
        }
    }

    pub fn heard(&mut self, percent: u32) {
        if self.encoding.is_some() {
            self.encoding = Some(percent);
        }
    }

    /// What plays on the card: the user's in "as it will be", the game's otherwise.
    fn shown(&self, mine: bool) -> Option<PathBuf> {
        let own = self.fresh.as_ref().map(|f| &f.file).or(self.have.as_ref().filter(|_| !self.drop));
        own.filter(|_| mine).or(self.game.as_ref()).map(|f| f.0.clone())
    }
}

impl Shell {
    /// The pointer came onto the big card or left it.
    pub(super) fn portrait_hovered(&mut self, on: bool, cx: &mut Context<Self>) {
        self.studio.portraits.movie.hovered = on;
        self.portrait_play(cx);
    }

    pub(crate) fn portrait_rest(&mut self, on: bool) {
        if let Some(p) = &self.studio.portraits.movie.player {
            p.pause(on);
        }
    }

    /// The movie the card has now, from its beginning, while the pointer is on it.
    pub(super) fn portrait_play(&mut self, cx: &mut Context<Self>) {
        if self.off("movies").is_some() {
            self.studio.portraits.movie.stop();
            return;
        }
        let on = self.studio.portraits.movie.hovered;
        let mine = self.studio.portraits.mine_view;
        let path = self.studio.portraits.movie.shown(mine).filter(|_| on);
        self.studio.portraits.movie.stop();
        cx.notify();
        let Some(path) = path else { return };
        let lib = match crate::video::libav(self.dota_path.as_deref()) {
            Ok(l) => l,
            // the card keeps its picture; the movie itself is not worse for it
            Err(e) => return log::warn!("video: {e}"),
        };
        let m = &mut self.studio.portraits.movie;
        m.player = Some(crate::video::Player::start(Some(lib), &path, 256));
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        m.run = run;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::rest::tick(8)).await;
                let go = this.update(cx, |this, cx| {
                    let open = this.studio.tool == Some(super::studio::StudioTool::Portraits);
                    let m = &mut this.studio.portraits.movie;
                    if m.run != run {
                        return false;
                    }
                    let Some(p) = m.player.as_mut().filter(|_| open) else {
                        m.stop();
                        return false;
                    };
                    if let Some(e) = p.failure().filter(|_| !p.running()) {
                        log::warn!("video: {e}");
                        m.stop();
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

    /// The movie's newest picture, once it plays.
    pub(super) fn portrait_frame(&mut self, window: &mut Window) -> Option<Arc<RenderImage>> {
        let m = &mut self.studio.portraits.movie;
        for old in std::mem::take(&mut m.stale) {
            let _ = window.drop_image(old);
        }
        m.image.clone()
    }

    fn portrait_movie_choose(&mut self, cx: &mut Context<Self>) {
        if self.studio.portraits.movie.is_encoding() {
            return;
        }
        let epoch = self.studio.portraits.movie.epoch;
        cx.spawn(async move |this, cx| {
            let pick = || rfd::FileDialog::new().set_title(L!("Своё видео или GIF…")).add_filter(L!("Видео или GIF"), PICK_EXTS).pick_file();
            let Some(path) = cx.background_executor().spawn(async move { pick() }).await else { return };
            let _ = this.update(cx, |this, cx| {
                this.with_ffmpeg(cx, Box::new(move |this, cx| {
                    if this.studio.portraits.movie.epoch == epoch {
                        this.portrait_movie_encode(path, cx);
                    }
                }));
            });
        })
        .detach();
    }

    fn portrait_movie_encode(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let m = &mut self.studio.portraits.movie;
        let epoch = m.epoch;
        m.encoding = Some(0);
        self.call("media:portrait", vec![json!(path.to_string_lossy())], cx, move |this, r, cx| {
            let p = &mut this.studio.portraits;
            if p.movie.epoch != epoch {
                return;
            }
            p.movie.encoding = None;
            match r {
                Ok(v) => {
                    let b64 = v["webm"]["$b64"].as_str().unwrap_or("").to_string();
                    let file = base64::engine::general_purpose::STANDARD.decode(&b64).ok().and_then(|b| keep(&b));
                    match file {
                        Some(file) => {
                            p.movie.stop();
                            p.movie.fresh = Some(Fresh { name: v["name"].as_str().unwrap_or("").into(), b64, file });
                            p.movie.drop = false;
                            p.mine_view = true;
                            this.portrait_play(cx);
                        }
                        None => this.toast(L!("Это видео окно открыть не смогло"), ToastKind::Error, cx),
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The panel's second part: the movie as it will be, a file to change it, and the way back.
    pub(super) fn portrait_movie_part(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(note) = self.off("movies") {
            return crate::switches::off_inline(note);
        }
        let m = &self.studio.portraits.movie;
        let own = m.is_own();
        let said = match (&m.fresh, own) {
            (Some(f), _) => f.name.clone(),
            (None, true) => L!("Свой ролик стоит"),
            (None, false) => L!("как в игре"),
        };
        let pick = match m.encoding {
            Some(p) => btn("portraitMovieBtn", Btn::Plain, Size::Md, Some("progress_activity"), L!("Готовлю ролик… {0}%", p)).opacity(0.6),
            None => btn("portraitMovieBtn", Btn::Plain, Size::Md, Some("movie"), if own { L!("Другой ролик…") } else { L!("Своё видео или GIF…") })
                .on_click(cx.listener(|this, _, _, cx| this.portrait_movie_choose(cx))),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(div().flex_none().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Видео при наведении")))
                    .child(div().min_w_0().truncate().text_size(px(TEXT_XS)).text_color(if own { primary() } else { faint() }).child(said)),
            )
            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Наведи на карточку: так ролик играет в выборе героя")))
            .child(
                div().flex().flex_wrap().gap(px(8.)).child(pick).when(own && !m.is_encoding(), |d| {
                    d.child(btn("portraitMovieDrop", Btn::Ghost, Size::Md, None, L!("Как в игре")).on_click(cx.listener(|this, _, _, cx| {
                        let m = &mut this.studio.portraits.movie;
                        m.stop();
                        m.fresh = None;
                        m.drop = m.have.is_some();
                        cx.notify();
                    })))
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(b: &[u8]) -> Value {
        json!(format!("data:video/webm;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
    }

    #[test]
    fn the_card_plays_the_users_movie_and_the_games_in_its_place() {
        let mut m = PortraitMovie::default();
        m.read(&json!({ "gameMovie": uri(b"game"), "ownMovie": uri(b"own") }), false);
        let plays = |m: &PortraitMovie, mine| m.shown(mine).map(|p| std::fs::read(p).unwrap());
        assert_eq!(plays(&m, true).unwrap(), b"own");
        assert_eq!(plays(&m, false).unwrap(), b"game");
        assert!(m.is_own() && !m.is_dirty());

        m.drop = true;
        assert_eq!(plays(&m, true).unwrap(), b"game", "taken off: the game's again");
        assert_eq!(m.to_send(), (Value::Null, None, true));

        m.fresh = Some(Fresh { name: "cat.gif".into(), b64: "bmV3".into(), file: keep(b"new").unwrap() });
        assert_eq!(plays(&m, true).unwrap(), b"new");
        assert_eq!(m.to_send(), (json!({ "$b64": "bmV3" }), Some("cat.gif".into()), false));

        let files: Vec<_> = [m.shown(true), m.shown(false)].into_iter().flatten().collect();
        m.forget();
        assert!(!m.is_own() && !m.is_dirty() && m.shown(false).is_none());
        assert!(files.iter().all(|f| !f.exists()), "the temporary files go with the hero");
    }
}
