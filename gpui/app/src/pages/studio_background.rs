//! The own main menu background window of the Workshop (renderer/catalog/background/
//! BackgroundModal.tsx, views/catalog/background.ts): a file, how dark and how blurred it sits
//! behind the menu, then the build. The web turns any picture, GIF or video into a WebM with
//! WebCodecs (encode.ts); there is no encoder in this window, so it takes a WebM that is ready
//! and shows its name instead of a picture. With no new file, Update only changes the look.

use base64::Engine;
use gpui::{div, prelude::*, px, AnyElement, Context};
use serde_json::{json, Value};

use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// menu_background.rs MAX: what the menu plays, a bigger movie is a black screen.
const MAX_BYTES: usize = 20 * 1024 * 1024;

pub struct BackgroundUi {
    read: bool,
    /// the file picked here: its name, size and the bytes ready to send
    file: Option<(String, usize, String)>,
    /// the source name of the background on now
    installed: Option<String>,
    /// from 0 to 0.9 in steps of 0.05
    pub dim: f32,
    /// from 0 to 20
    pub blur: u32,
    busy: bool,
}

impl Default for BackgroundUi {
    fn default() -> Self {
        BackgroundUi { read: false, file: None, installed: None, dim: 0.2, blur: 0, busy: false }
    }
}

/// The dim a slider at `x` (0 to 1) stands for: 0 to 90 per cent, step 5 (BackgroundModal.tsx).
pub fn dim_at(x: f32) -> f32 {
    ((x.clamp(0., 1.) * 18.).round() * 5.) / 100.
}

/// The blur a slider at `x` stands for: 0 to 20, whole.
pub fn blur_at(x: f32) -> u32 {
    (x.clamp(0., 1.) * 20.).round() as u32
}

impl Shell {
    /// Opening the window: the background on now, if any (views/catalog/background.ts openBackground).
    fn studio_bg_read(&mut self, cx: &mut Context<Self>) {
        self.studio.bg.read = true;
        self.call("background:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let on = &v["installed"];
                if on.is_object() {
                    this.studio.bg.installed = Some(on["source"].as_str().unwrap_or("").to_string());
                    this.studio.bg.dim = on["dim"].as_f64().unwrap_or(0.2) as f32;
                    this.studio.bg.blur = on["blur"].as_f64().unwrap_or(0.) as u32;
                }
                this.studio.bg_state = Some(v);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The native file dialog off the window's thread; the file is read and encoded there too.
    fn studio_bg_pick(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let p = rfd::FileDialog::new().set_title("WebM").add_filter("WebM", &["webm"]).pick_file()?;
                    let name = p.file_name()?.to_string_lossy().into_owned();
                    Some(std::fs::read(&p).map(|b| {
                        let webm = b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]);
                        (name, b.len(), base64::engine::general_purpose::STANDARD.encode(b), webm)
                    }))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match got {
                    Some(Ok((n, _, _, false))) => this.toast(L!("Этот файл окно прочитать не смогло: {0}", n), ToastKind::Error, cx),
                    Some(Ok((_, size, _, _))) if size > MAX_BYTES => {
                        this.toast(L!("Получилось больше 20 МБ: возьми ролик короче"), ToastKind::Error, cx);
                    }
                    Some(Ok((n, s, b, _))) => this.studio.bg.file = Some((n, s, b)),
                    Some(Err(e)) => this.toast(e.to_string(), ToastKind::Error, cx),
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// background.ts install: the file (or none, to change the look) and the look, one call.
    fn studio_bg_install(&mut self, cx: &mut Context<Self>) {
        let ui = &mut self.studio.bg;
        if ui.busy || (ui.file.is_none() && ui.installed.is_none()) {
            return;
        }
        ui.busy = true;
        let (webm, source) = match &ui.file {
            Some((name, _, b64)) => (json!({ "$b64": b64 }), json!(name)),
            None => (Value::Null, Value::Null),
        };
        let (dim, blur) = (ui.dim as f64, ui.blur);
        let name = ui.file.as_ref().map(|f| f.0.clone());
        self.call("background:install", vec![webm, source, json!(dim), json!(blur)], cx, move |this, r, cx| {
            this.studio.bg.busy = false;
            match r {
                Ok(_) => {
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    this.studio.bg.file = None;
                    if let Some(n) = name {
                        this.studio.bg.installed = Some(n);
                    }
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
        let ui = &self.studio.bg;
        let (dim, blur, busy) = (ui.dim, ui.blur, ui.busy);
        let name = ui.file.as_ref().map(|f| f.0.clone()).or(ui.installed.clone());
        let have_file = ui.file.is_some();
        let can = !busy && (have_file || ui.installed.is_some());
        let update = ui.installed.is_some() && !have_file;
        let preview = div()
            .relative()
            .w_full()
            .h(px(220.))
            .rounded(px(RADIUS_MD))
            .overflow_hidden()
            .bg(bg_elev())
            .border_1()
            .border_color(border())
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_color(muted())
            .child(icon("wallpaper", 34.))
            .child(div().text_size(px(TEXT_SM)).child(name.clone().unwrap_or_else(|| L!("Пока пусто"))))
            .child(div().absolute().inset_0().bg(gpui::rgba(0x000000ff)).opacity(dim));
        let pick = btn("backgroundFileBtn", Btn::Plain, Size::Md, Some("add_photo_alternate"), if name.is_some() { L!("Другой файл…") } else { L!("Выбрать файл…") })
            .on_click(cx.listener(|this, _, _, cx| this.studio_bg_pick(cx)));
        let slide = |label: String, id: &'static str, part: f32, cx: &mut Context<Self>, on: fn(&mut Shell, f32)| {
            div().flex().flex_col().gap(px(6.)).child(div().text_size(px(TEXT_SM)).text_color(muted()).child(label)).child(self.slider(id, part, busy, cx, move |this, x, _, cx| {
                on(this, x);
                cx.notify();
            }))
        };
        let dim_row = slide(format!("{} {}%", L!("Затемнение"), (dim * 100.).round() as i32), "backgroundDim", dim / 0.9, cx, |this, x| this.studio.bg.dim = dim_at(x));
        let blur_row = slide(format!("{} {}", L!("Размытие"), blur), "backgroundBlur", blur as f32 / 20., cx, |this, x| this.studio.bg.blur = blur_at(x));
        let install = if busy {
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
            .gap(px(13.))
            .child(preview)
            .child(Shell::studio_actions().child(pick))
            .child(dim_row)
            .child(blur_row)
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
}
