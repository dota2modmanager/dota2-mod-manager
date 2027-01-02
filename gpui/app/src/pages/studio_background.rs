//! The own main menu background window of the Workshop (renderer/catalog/background/
//! BackgroundModal.tsx, views/catalog/background.ts): a file, how dark and how blurred it sits
//! behind the menu, then the build. The web turns any picture, GIF or video into a WebM with
//! WebCodecs (encode.ts); there is no encoder in this window, so it takes a WebM that is ready
//! and shows its name instead of a picture. With no new file, Update only changes the look.

use base64::Engine;
use gpui::{div, img, prelude::*, px, AnyElement, Context, ObjectFit};
use mm_core::wallpaper_engine;
use serde_json::{json, Value};

use super::widgets::{btn, Btn, Size};
use crate::text_input::TextInput;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// menu_background.rs MAX: what the menu plays, a bigger movie is a black screen.
const MAX_BYTES: usize = 20 * 1024 * 1024;

pub struct BackgroundUi {
    read: bool,
    /// bumped on each open so a late encode/install reply cannot land on a newer window
    epoch: u64,
    /// the file picked here: its name, size and the bytes ready to send
    file: Option<(String, usize, String)>,
    /// the source name of the background on now
    installed: Option<String>,
    /// from 0 to 0.9 in steps of 0.05
    pub dim: f32,
    /// from 0 to 20
    pub blur: u32,
    busy: bool,
    /// ffmpeg is making the clip; percent is how far it is
    encoding: bool,
    pub(super) percent: u32,
    /// the picked file when it is a picture the window can show
    preview: Option<std::path::PathBuf>,
    /// the picked file is a video: its glyph and name stand for it
    video: bool,
    /// the field a Wallpaper Engine link goes into
    link: Option<gpui::Entity<TextInput>>,
}

impl Default for BackgroundUi {
    fn default() -> Self {
        BackgroundUi { read: false, epoch: 0, file: None, installed: None, dim: 0.2, blur: 0, busy: false, encoding: false, percent: 0, preview: None, video: false, link: None }
    }
}

impl BackgroundUi {
    pub fn reset(&mut self) {
        let epoch = self.epoch.wrapping_add(1);
        *self = Self { epoch, ..Self::default() };
    }
}

/// Everything the file dialog offers: pictures, GIF and video, as the web's accept list.
const PICK_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "avif", "gif", "mp4", "m4v", "mov", "mkv", "avi", "wmv", "flv", "mpg", "mpeg", "ogv", "webm"];

/// What the file dialog gave: a WebM read here, or a path for ffmpeg.
enum Picked {
    Ready(String, usize, String, bool),
    Encode(std::path::PathBuf, String),
}

/// Why a link gave no wallpaper, and what to do about it.
fn no_wallpaper(why: &wallpaper_engine::Missing) -> String {
    match why {
        wallpaper_engine::Missing::Link => L!("Это не ссылка на обои: скопируй её со страницы обоев в Мастерской Steam"),
        wallpaper_engine::Missing::NotHere => L!("Этих обоев нет на компьютере. Подпишись на них в Steam, дождись загрузки и нажми ещё раз."),
        wallpaper_engine::Missing::Nothing => L!("В этих обоях нет ни ролика, ни картинки"),
    }
}

fn ext_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn is_webm_name(name: &str) -> bool {
    ext_of(name) == "webm"
}

/// A file the window can draw itself (the preview); the rest show a glyph and the name.
pub fn is_picture_name(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif")
}

/// The dim a slider at `x` (0 to 1) stands for: 0 to 90 per cent, step 5 (BackgroundModal.tsx).
pub fn dim_at(x: f32) -> f32 {
    ((x.clamp(0., 1.) * 18.).round() * 5.) / 100.
}

/// The blur a slider at `x` stands for: 0 to 20, whole.
pub fn blur_at(x: f32) -> u32 {
    (x.clamp(0., 1.) * 20.).round() as u32
}

/// The dim sent to background:install: exact 2-decimal f64 in 0..=0.9, matching BackgroundModal.tsx.
pub fn install_dim(dim: f32) -> f64 {
    ((dim as f64 * 100.).round() / 100.).clamp(0., 0.9)
}

/// Whether a WebM on disk can skip ffmpeg: valid VP8/VP9 WebM within MAX_BYTES (others go through ffmpeg).
pub fn webm_fits_raw(name: &str, size: u64) -> bool {
    is_webm_name(name) && size <= MAX_BYTES as u64
}

impl Shell {
    /// Opening the window: the background on now, if any (views/catalog/background.ts openBackground).
    fn studio_bg_read(&mut self, cx: &mut Context<Self>) {
        self.studio.bg.read = true;
        let epoch = self.studio.bg.epoch;
        self.call("background:state", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                if this.studio.bg.epoch == epoch {
                    let on = &v["installed"];
                    if on.is_object() {
                        this.studio.bg.installed = Some(on["source"].as_str().unwrap_or("").to_string());
                        this.studio.bg.dim = on["dim"].as_f64().unwrap_or(0.2) as f32;
                        this.studio.bg.blur = on["blur"].as_f64().unwrap_or(0.) as u32;
                    }
                }
                this.studio.bg_state = Some(v);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The native file dialog off the window's thread. A WebM within MAX_BYTES goes as it is (read
    /// there); anything else — including an oversized WebM — is encoded by ffmpeg from its path.
    fn studio_bg_pick(&mut self, cx: &mut Context<Self>) {
        if self.studio.bg.busy || self.studio.bg.encoding {
            return;
        }
        let epoch = self.studio.bg.epoch;
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let p = rfd::FileDialog::new()
                        .set_title(L!("Картинка, GIF или видео"))
                        .add_filter(L!("Картинка, GIF или видео"), PICK_EXTS)
                        .add_filter("WebM", &["webm"])
                        .pick_file()?;
                    let name = p.file_name()?.to_string_lossy().into_owned();
                    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(u64::MAX);
                    if !webm_fits_raw(&name, size) {
                        return Some(Ok(Picked::Encode(p, name)));
                    }
                    Some(std::fs::read(&p).map(|b| {
                        // a WebM with AV1 or another codec (or > MAX_BYTES) goes to ffmpeg for VP9
                        if mm_core::webm_problem(&b, MAX_BYTES).is_none() {
                            Picked::Ready(name, b.len(), base64::engine::general_purpose::STANDARD.encode(b), true)
                        } else if b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
                            Picked::Encode(p, name)
                        } else {
                            Picked::Ready(name, b.len(), String::new(), false)
                        }
                    }))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.studio.bg.epoch != epoch {
                    return;
                }
                match got {
                    Some(Ok(Picked::Ready(n, _, _, false))) => this.toast(L!("Этот файл окно прочитать не смогло: {0}", n), ToastKind::Error, cx),
                    Some(Ok(Picked::Ready(_, size, _, _))) if size > MAX_BYTES => {
                        this.toast(L!("Получилось больше 20 МБ: возьми ролик короче"), ToastKind::Error, cx);
                    }
                    Some(Ok(Picked::Ready(n, s, b, _))) => {
                        this.studio.bg.file = Some((n, s, b));
                        this.studio.bg.preview = None;
                        this.studio.bg.video = true;
                    }
                    Some(Ok(Picked::Encode(path, name))) => {
                        this.with_ffmpeg(cx, Box::new(move |this, cx| {
                            if this.studio.bg.epoch == epoch {
                                this.studio_bg_encode(path, name, cx);
                            }
                        }));
                    }
                    Some(Err(e)) => this.toast(e.to_string(), ToastKind::Error, cx),
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A wallpaper of Wallpaper Engine by its link, from what Steam keeps on this computer: a movie,
    /// or the preview picture of a wallpaper that is drawn and not filmed.
    fn studio_bg_wallpaper(&mut self, cx: &mut Context<Self>) {
        let ui = &self.studio.bg;
        let Some(link) = ui.link.as_ref().map(|i| i.read(cx).text().trim().to_string()) else { return };
        if ui.busy || ui.encoding || link.is_empty() {
            return;
        }
        let epoch = ui.epoch;
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { wallpaper_engine::find(&link) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.studio.bg.epoch != epoch {
                    return;
                }
                let paper = match found {
                    Ok(p) => p,
                    Err(why) => return this.toast(no_wallpaper(&why), ToastKind::Info, cx),
                };
                if paper.preview {
                    this.toast(L!("Эти обои рисует сам Wallpaper Engine, ролика в них нет. Взята картинка с их страницы."), ToastKind::Info, cx);
                }
                let ext = ext_of(&paper.file.to_string_lossy());
                let name = if paper.title.is_empty() { format!("Wallpaper Engine.{ext}") } else { format!("{}.{ext}", paper.title) };
                this.with_ffmpeg(cx, Box::new(move |this, cx| {
                    if this.studio.bg.epoch == epoch {
                        this.studio_bg_encode(paper.file, name, cx);
                    }
                }));
            });
        })
        .detach();
    }

    /// encode.ts encodeBackground, by ffmpeg: the clip comes back as a WebM to send to background:install.
    fn studio_bg_encode(&mut self, path: std::path::PathBuf, name: String, cx: &mut Context<Self>) {
        let ui = &mut self.studio.bg;
        let epoch = ui.epoch;
        ui.encoding = true;
        ui.percent = 0;
        self.call("media:background", vec![json!(path.to_string_lossy())], cx, move |this, r, cx| {
            let ui = &mut this.studio.bg;
            if ui.epoch != epoch {
                return;
            }
            ui.encoding = false;
            match r {
                Ok(v) => {
                    let b64 = v["webm"]["$b64"].as_str().unwrap_or("").to_string();
                    ui.file = Some((name.clone(), v["bytes"].as_u64().unwrap_or(0) as usize, b64));
                    ui.video = !is_picture_name(&name);
                    ui.preview = (!ui.video).then_some(path);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
        cx.notify();
    }

    /// background.ts install: the file (or none, to change the look) and the look, one call.
    fn studio_bg_install(&mut self, cx: &mut Context<Self>) {
        let ui = &mut self.studio.bg;
        if ui.busy || (ui.file.is_none() && ui.installed.is_none()) {
            return;
        }
        let epoch = ui.epoch;
        ui.busy = true;
        let (webm, source) = match &ui.file {
            Some((name, _, b64)) => (json!({ "$b64": b64 }), json!(mm_core::js::slice_utf16(name, 200))),
            None => (Value::Null, Value::Null),
        };
        let (dim, blur) = (install_dim(ui.dim), ui.blur);
        let name = ui.file.as_ref().map(|f| f.0.clone());
        self.call("background:install", vec![webm, source, json!(dim), json!(blur)], cx, move |this, r, cx| {
            if this.studio.bg.epoch == epoch {
                this.studio.bg.busy = false;
            }
            match r {
                Ok(_) => {
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    if this.studio.bg.epoch == epoch {
                        this.studio.bg.file = None;
                        this.studio.bg.preview = None;
                        if let Some(n) = name {
                            this.studio.bg.installed = Some(n);
                        }
                    }
                    this.load_library(cx);
                    this.call("background:state", vec![], cx, |this, r, cx| match r {
                        Ok(v) => this.studio.bg_state = Some(v),
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                    });
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
        cx.notify();
    }

    /// BackgroundModal: the preview, the file, the two sliders and the build.
    pub fn studio_bg_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.bg.read {
            self.studio_bg_read(cx);
        }
        let link = self.studio.bg.link.get_or_insert_with(|| cx.new(|cx| TextInput::new(L!("Ссылка на обои Wallpaper Engine"), cx).with_size(13.))).clone();
        let ui = &self.studio.bg;
        let (dim, blur, busy) = (ui.dim, ui.blur, ui.busy);
        let (encoding, percent, video, picture) = (ui.encoding, ui.percent, ui.video, ui.preview.clone());
        let name = ui.file.as_ref().map(|f| f.0.clone()).or(ui.installed.clone());
        let have_file = ui.file.is_some();
        let can = !busy && !encoding && (have_file || ui.installed.is_some());
        let update = ui.installed.is_some() && !have_file;
        let has_pic = picture.is_some();
        // catalog.css .background-preview: 448x252 (16:9), centered, bg-deep; empty placeholder hidden once a picture shows
        let preview = div()
            .relative()
            .w(px(448.))
            .max_w_full()
            .h(px(252.))
            .mx_auto()
            .rounded(px(RADIUS_MD))
            .overflow_hidden()
            .bg(bg_deep())
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .p(px(12.))
            .text_color(faint())
            .when_some(picture, |d, p| d.child(img(p).absolute().inset_0().size_full().object_fit(ObjectFit::Cover)))
            .when(!has_pic, |d| {
                d.child(icon(if video { "movie" } else { "wallpaper" }, 26.))
                    .child(div().text_size(px(TEXT_SM)).text_center().child(name.clone().unwrap_or_else(|| L!("Пока пусто"))))
            })
            .child(div().absolute().inset_0().bg(gpui::rgba(0x000000ff)).opacity(dim));
        let pick = btn("backgroundFileBtn", Btn::Plain, Size::Md, Some("add_photo_alternate"), if name.is_some() { L!("Другой файл…") } else { L!("Выбрать файл…") })
            .when(encoding || busy, |d| d.opacity(0.45))
            .on_click(cx.listener(|this, _, _, cx| this.studio_bg_pick(cx)));
        let file_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(12.))
            .child(pick)
            .when_some(name, |d, n| d.child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).text_color(muted()).child(n)));
        let link_row = div().flex().items_center().gap(px(12.)).child(
            div()
                .flex_1()
                .min_w_0()
                .h(px(37.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded_full()
                .bg(surface())
                .border_1()
                .border_color(border())
                .child(div().flex_1().min_w_0().child(link)),
        ).child(
            btn("backgroundLinkBtn", Btn::Plain, Size::Md, Some("link"), L!("Взять обои"))
                .when(encoding || busy, |d| d.opacity(0.45))
                .on_click(cx.listener(|this, _, _, cx| this.studio_bg_wallpaper(cx))),
        );
        let slide = |label: String, id: &'static str, part: f32, cx: &mut Context<Self>, on: fn(&mut Shell, f32)| {
            div().flex().flex_col().gap(px(4.)).child(div().text_size(px(TEXT_SM)).text_color(muted()).child(label)).child(self.slider(id, part, busy, cx, move |this, x, _, cx| {
                on(this, x);
                cx.notify();
            }))
        };
        let dim_row = slide(format!("{} {}%", L!("Затемнение"), (dim * 100.).round() as i32), "backgroundDim", dim / 0.9, cx, |this, x| this.studio.bg.dim = dim_at(x));
        let blur_row = slide(format!("{} {}", L!("Размытие"), blur), "backgroundBlur", blur as f32 / 20., cx, |this, x| this.studio.bg.blur = blur_at(x));
        let look_grid = div().grid().grid_cols(2).gap(px(16.)).child(dim_row).child(blur_row);
        let install = if encoding {
            Shell::studio_busy_btn("backgroundInstallBtn", L!("Готовлю ролик… {0}%", percent)).into_any_element()
        } else if busy {
            Shell::studio_busy_btn("backgroundInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("backgroundInstallBtn", Btn::Primary, Size::Md, Some("download"), if update { L!("Обновить") } else { L!("Поставить") })
                .when(!can, |d| d.opacity(0.45))
                .when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.studio_bg_install(cx))))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(preview)
            .child(file_row)
            .child(link_row)
            .child(look_grid)
            .child(Shell::studio_actions().child(install))
            .child(Shell::studio_note(L!("Картинка, GIF или видео до 30 секунд. Ролик повторяется по кругу. Видео готовится в реальном времени: ролик на 30 секунд займёт 30 секунд.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim_steps_by_five_up_to_ninety() {
        assert_eq!(dim_at(0.), 0.);
        assert_eq!(dim_at(1.), 0.9);
        assert!((dim_at(0.5) - 0.45).abs() < 1e-6);
        assert_eq!(dim_at(2.), 0.9);
    }

    #[test]
    fn blur_is_whole_up_to_twenty() {
        assert_eq!(blur_at(0.), 0);
        assert_eq!(blur_at(1.), 20);
        assert_eq!(blur_at(0.26), 5);
    }

    #[test]
    fn oversized_webm_goes_to_ffmpeg_and_dim_is_exact() {
        assert!(webm_fits_raw("clip.webm", MAX_BYTES as u64));
        assert!(!webm_fits_raw("clip.webm", MAX_BYTES as u64 + 1));
        assert!(!webm_fits_raw("clip.mp4", 1024));
        assert_eq!(install_dim(dim_at(1.)), 0.9);
        assert_eq!(install_dim(0.2), 0.2);
    }
}
