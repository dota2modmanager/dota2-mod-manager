//! "Report a problem" (renderer/ui/report.ts): what went wrong in the user's words, up to three
//! pictures pasted or picked, and the support report the core builds itself, sent with one button
//! (mm-core owner/owner_report.rs). What comes back is a short number to say in Discord. The
//! reports sent from here are listed under the form, with what became of each.

use std::sync::Arc;

use base64::Engine;
use gpui::{div, img, prelude::*, px, AnyElement, ClipboardEntry, ClipboardItem, Context, Entity, FontWeight, Image, ImageFormat, ObjectFit, Window};
use serde_json::{json, Value};

use super::widgets::{btn, check_box, Btn, Size, headed};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::toast_help::Act;
use crate::text_input::{Changed, Paste, TextInput};
use crate::theme::*;
use crate::{L, Shell};

const MAX_SHOTS: usize = 3;
/// a screenshot wider than this is scaled down: text stays readable, the upload stays small
const SHOT_MAX_SIDE: u32 = 1920;
const SHOT_QUALITY: u8 = 86;
/// Three pictures side by side fill the row under the field.
const SHOT_W: f32 = 192.;
const SHOT_H: f32 = 112.;
const MIN_NOTE: usize = 3;

/// One picture of the report: what is sent, and the same for the window.
struct Shot {
    jpeg: Arc<Vec<u8>>,
    view: Arc<Image>,
}

#[derive(Default)]
pub struct ReportUi {
    pub open: bool,
    note: Option<Entity<TextInput>>,
    shots: Vec<Shot>,
    discord: bool,
    busy: bool,
    /// the number the service gave: the form is done
    number: Option<String>,
    sent: Vec<Value>,
    sent_open: bool,
    /// the report being taken back
    forgetting: Option<String>,
    /// the words the window was opened with, not the user's own
    given: String,
    /// bumped by every new report, so a late picture cannot land in the next one
    turn: u64,
}

/// The service's refusals (owner_report.rs `refused`) in the user's language.
pub fn send_error(code: &str) -> String {
    match code {
        "off" => L!("Отправка отчётов сейчас выключена. Сохрани отчёт файлом и пришли его в Discord."),
        "note" => L!("Напиши хотя бы пару слов о том, что случилось."),
        "offline" => L!("Не получилось связаться с сервером. Проверь интернет или сохрани отчёт файлом."),
        "enough" => L!("На сегодня с этого адреса отчётов хватит. Попробуй завтра или напиши в Discord."),
        "busy" => L!("Сегодня пришло слишком много отчётов. Попробуй завтра или напиши в Discord."),
        "big" => L!("Отчёт слишком большой: убери один из скриншотов."),
        _ => L!("Не отправилось: {0}", code),
    }
}

fn status_text(r: &Value) -> String {
    match r["status"].as_str().unwrap_or("") {
        "seen" => L!("посмотрели"),
        "fixed" => match r["fixedIn"].as_str().filter(|v| !v.is_empty()) {
            Some(v) => L!("исправлено в {0}", v),
            None => L!("исправлено"),
        },
        "wontfix" => L!("менять не будем"),
        "dup" => L!("уже известно"),
        _ => L!("получен"),
    }
}

/// What stands in the field when the window opens with `note`: the user's own unsent words stay,
/// `given` ones of an earlier error give way.
fn draft(kept: &str, given: &str, note: &str) -> String {
    let own = kept.trim() != given.trim() && !kept.trim().is_empty();
    match (own, note.is_empty()) {
        (false, false) => note.to_string(),
        (true, false) if !kept.contains(note.trim()) => format!("{}\n\n{note}", kept.trim_end()),
        (true, _) => kept.to_string(),
        (false, true) => String::new(),
    }
}

/// A picture as a JPEG no wider or taller than SHOT_MAX_SIDE.
fn shrink(bytes: &[u8]) -> Option<Vec<u8>> {
    let im = image::load_from_memory(bytes).ok()?;
    let im = if im.width().max(im.height()) > SHOT_MAX_SIDE {
        im.resize(SHOT_MAX_SIDE, SHOT_MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        im
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, SHOT_QUALITY).encode_image(&im.to_rgb8()).ok()?;
    Some(out)
}

/// Where a picture of the report comes from.
enum Source {
    Bytes(Vec<u8>),
    File(std::path::PathBuf),
}

impl Shell {
    /// reportDialog: `note` starts the description, for a window that already knows what went wrong.
    pub fn open_report(&mut self, note: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = match &self.report.note {
            Some(input) => input.clone(),
            None => {
                let example = L!("Что ты делал и что пошло не так. Например: включил мод на Spectre, зашёл в игру, а предметы остались старые.");
                let input = cx.new(|cx| TextInput::new(example, cx).with_size(13.).with_rows(5));
                cx.subscribe(&input, |_, _, _: &Changed, cx| cx.notify()).detach();
                input
            }
        };
        // what was typed and not sent is still there, with its pictures
        let fresh = self.report.number.is_some() || self.report.note.is_none();
        let kept = if fresh { String::new() } else { input.read(cx).text().to_string() };
        let words = draft(&kept, &self.report.given, note);
        if words != input.read(cx).text() {
            input.update(cx, |i, cx| i.set_text(&words, cx));
        }
        let focus = input.read(cx).focus_handle.clone();
        focus.focus(window, cx);
        if fresh {
            let turn = self.report.turn.wrapping_add(1);
            self.report = ReportUi { note: Some(input), discord: true, turn, ..Default::default() };
        }
        if !note.is_empty() {
            self.report.given = note.to_string();
        }
        self.report.open = true;
        self.report_sent(cx);
        cx.notify();
    }

    /// Escape, the dark around the box and the button: not while a report is on its way.
    pub fn report_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.report.open {
            return false;
        }
        if !self.report.busy {
            self.report.open = false;
            cx.notify();
        }
        true
    }

    /// The list asks the service what became of the newest reports: drawn when it answers.
    fn report_sent(&mut self, cx: &mut Context<Self>) {
        self.call("diag:sent", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.report.sent = list;
            }
        });
    }

    fn report_add(&mut self, from: Vec<Source>, cx: &mut Context<Self>) {
        let (turn, more) = (self.report.turn, from.len() > MAX_SHOTS);
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_executor()
                .spawn(async move {
                    let read = |f: Source| match f {
                        Source::Bytes(b) => Some(b),
                        Source::File(p) => std::fs::read(p).ok(),
                    };
                    from.into_iter().take(MAX_SHOTS).map(|f| read(f).and_then(|b| shrink(&b))).collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.report.number.is_some() || this.report.turn != turn {
                    return;
                }
                let mut over = more;
                for jpeg in made {
                    match jpeg {
                        None => this.toast(L!("Не получилось прочитать картинку"), ToastKind::Error, cx),
                        Some(_) if this.report.shots.len() >= MAX_SHOTS => over = true,
                        Some(j) => this.report.shots.push(Shot { view: Arc::new(Image::from_bytes(ImageFormat::Jpeg, j.clone())), jpeg: Arc::new(j) }),
                    }
                }
                if over {
                    this.toast(L!("К отчёту можно приложить не больше трёх скриншотов"), ToastKind::Info, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ctrl+V with a picture, or copied picture files, in the clipboard.
    fn report_paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        let mut from = vec![];
        for e in item.into_entries() {
            match e {
                ClipboardEntry::Image(i) => from.push(Source::Bytes(i.bytes)),
                ClipboardEntry::ExternalPaths(p) => from.extend(p.paths().iter().map(|p| Source::File(p.clone()))),
                ClipboardEntry::String(_) => {}
            }
        }
        if !from.is_empty() {
            self.report_add(from, cx);
        }
    }

    pub fn report_files(&mut self, files: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        self.report_add(files.into_iter().map(Source::File).collect(), cx);
    }

    fn report_pick(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let pick = async { rfd::FileDialog::new().add_filter("PNG, JPG", &["png", "jpg", "jpeg"]).pick_files() };
            if let Some(files) = cx.background_executor().spawn(pick).await {
                let _ = this.update(cx, |this, cx| this.report_files(files, cx));
            }
        })
        .detach();
    }

    /// Told without the usual "send a report" under it: that is what did not work.
    fn report_failed(&mut self, code: &str, cx: &mut Context<Self>) {
        self.toast_with(send_error(code), ToastKind::Error, 7000, vec![Act::Discord], cx);
    }

    fn report_shots(&self) -> Vec<String> {
        self.report.shots.iter().map(|s| base64::engine::general_purpose::STANDARD.encode(&*s.jpeg)).collect()
    }

    /// What is written and attached here goes into the saved file as well.
    pub fn report_written(&self, cx: &gpui::App) -> Vec<Value> {
        if !self.report.open || self.report.number.is_some() {
            return vec![];
        }
        let note = self.report.note.as_ref().map(|i| i.read(cx).text().to_string()).unwrap_or_default();
        vec![json!({ "note": note, "shots": self.report_shots() })]
    }

    fn report_send(&mut self, cx: &mut Context<Self>) {
        let note = self.report.note.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        if self.report.busy || note.chars().count() < MIN_NOTE {
            return;
        }
        self.report.busy = true;
        cx.notify();
        let shots = self.report_shots();
        let discord = self.report.discord && self.account.as_ref().is_some_and(|a| a.name.is_some());
        self.call("diag:send", vec![json!({ "note": note, "shots": shots, "discord": discord })], cx, |this, r, cx| {
            this.report.busy = false;
            match r.map(|v| v["id"].as_str().map(str::to_string)) {
                Ok(Some(id)) => {
                    this.report.number = Some(id);
                    this.report_sent(cx);
                }
                Ok(None) => this.report_failed("", cx),
                Err(e) => this.report_failed(&e, cx),
            }
        });
    }

    fn report_forget(&mut self, id: String, cx: &mut Context<Self>) {
        if self.report.forgetting.is_some() {
            return;
        }
        self.report.forgetting = Some(id.clone());
        cx.notify();
        self.call("diag:forget", vec![json!(id)], cx, move |this, r, cx| {
            this.report.forgetting = None;
            match r {
                Ok(_) => {
                    this.report.sent.retain(|x| x["id"] != id.as_str());
                    this.toast(L!("Отчёт #{0} удалён", id), ToastKind::Ok, cx);
                }
                Err(e) => this.report_failed(&e, cx),
            }
        });
    }

    pub fn report_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.report.open {
            return None;
        }
        let (busy, number) = (self.report.busy, self.report.number.clone());
        let ready = !busy && self.report.note.as_ref().is_some_and(|i| i.read(cx).text().trim().chars().count() >= MIN_NOTE);
        let body = match &number {
            Some(n) => self.report_done(n.clone(), cx),
            None => self.report_form(cx),
        };
        let send = if busy {
            btn("reportSend", Btn::Primary, Size::Md, Some("progress_activity"), L!("Отправляю…")).opacity(0.45)
        } else {
            btn("reportSend", Btn::Primary, Size::Md, Some("send"), L!("Отправить"))
                .when(!ready, |b| b.opacity(0.45))
                .when(ready, |b| b.on_click(cx.listener(|this, _, _, cx| this.report_send(cx))))
        };
        let close = btn("reportClose", Btn::Plain, Size::Md, None, if number.is_some() { L!("Готово") } else { L!("Закрыть") })
            .when(busy, |b| b.opacity(0.45))
            .on_click(cx.listener(|this, _, _, cx| {
                this.report_close(cx);
            }));
        let mut buttons = vec![close.into_any_element()];
        if number.is_none() {
            let save = btn("reportSave", Btn::Ghost, Size::Md, Some("save"), L!("Сохранить файлом")).on_click(cx.listener(|this, _, _, cx| this.export_report(cx)));
            buttons.insert(0, div().mr_auto().child(save).into_any_element());
            buttons.push(send.into_any_element());
        }
        let mut parts = vec![body];
        parts.extend(self.report_list(cx));
        let (title, sub) = match number {
            Some(_) => (L!("Отчёт отправлен"), L!("Спасибо, что рассказал")),
            None => (L!("Сообщить о проблеме"), L!("Опиши, что случилось")),
        };
        Some(
            crate::toast_tray::covering()
                .id("reportOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                .on_action(cx.listener(|this, _: &Paste, _, cx| this.report_paste(cx)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.report_close(cx);
                }))
                .child(headed("reportBox", 660., "bug_report", title, sub, parts, buttons))
                .into_any_element(),
        )
    }

    fn report_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let thumbs: Vec<_> = self
            .report
            .shots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let drop = div()
                    .id(("reportThumbX", i))
                    .absolute()
                    .top(px(6.))
                    .right(px(6.))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(gpui::rgba(0x000000b3))
                    .cursor_pointer()
                    .child(icon("close", 16.).text_color(white()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.report.busy && i < this.report.shots.len() {
                            this.report.shots.remove(i);
                            cx.notify();
                        }
                    }));
                div()
                    .relative()
                    .w(px(SHOT_W))
                    .h(px(SHOT_H))
                    .flex_none()
                    .rounded(px(RADIUS_SM))
                    .overflow_hidden()
                    .border_1()
                    .border_color(border())
                    .child(img(s.view.clone()).size_full().object_fit(ObjectFit::Cover))
                    .child(drop)
            })
            .collect();
        // the place of the next picture: the whole row while there is none
        let first = self.report.shots.is_empty();
        let add = (self.report.shots.len() < MAX_SHOTS).then(|| {
            div()
                .id("reportPaste")
                .named(|| Mark::new("button").text(L!("Добавить скриншот")))
                .map(|d| if first { d.flex_1().h(px(52.)).gap(px(9.)) } else { d.w(px(SHOT_W)).flex_none().h(px(SHOT_H)).flex_col().gap(px(6.)) })
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_dashed()
                .border_color(border_strong())
                .cursor_pointer()
                .lit(surface_hover(), None)
                .text_size(px(TEXT_SM))
                .child(icon("add_photo_alternate", if first { 19. } else { 24. }).text_color(primary()))
                .child(div().font_weight(FontWeight::BOLD).child(if first { L!("Добавить скриншот") } else { L!("Ещё скриншот") }))
                .when(first, |d| d.child(div().text_color(muted()).child(L!("или вставь через Ctrl+V"))))
                .on_click(cx.listener(|this, _, _, cx| this.report_pick(cx)))
        });
        let name = self.account.as_ref().and_then(|a| a.name.clone());
        let on = self.report.discord;
        let field = div().p(px(10.)).flex().rounded(px(RADIUS_SM)).bg(surface()).border_1().border_color(border_strong()).children(self.report.note.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(field)
            .child(div().flex().gap(px(10.)).children(thumbs).children(add))
            .when_some(name, |d, name| {
                d.child(
                    div()
                        .id("reportDiscord")
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .cursor_pointer()
                        .text_size(px(TEXT_SM))
                        .child(check_box(on, false))
                        .child(div().flex_1().min_w_0().child(L!("Приложить мой Discord ({0}), чтобы мне ответили", name)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.report.discord = !this.report.discord;
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .id("reportWhat")
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .tooltip(super::tip(L!("Вместе с описанием уйдут: путь к игре, список модов, настройки, журналы приложения и Доты, файлы настроек игры и списки файлов в папках игры и приложения. Имя пользователя Windows из путей убирается.")))
                    .child(icon("info", 16.).flex_none())
                    .child(L!("Приложим список модов, настройки и журналы. Имя пользователя Windows уберём.")),
            )
            .into_any_element()
    }

    fn report_done(&self, number: String, cx: &mut Context<Self>) -> AnyElement {
        let copied = format!("#{number}");
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .py(px(10.))
            .child(div().font_family(HEAD).text_size(px(30.)).font_weight(FontWeight::BOLD).text_color(primary()).child(copied.clone()))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .line_height(gpui::relative(1.5))
                    .child(L!("Это номер отчёта. Если захочешь что-то добавить, напиши его в Discord: по нему найдут всё, что ты прислал.")),
            )
            .child(btn("reportCopy", Btn::Plain, Size::Sm, Some("content_copy"), L!("Скопировать номер")).on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                this.toast(L!("Номер скопирован"), ToastKind::Ok, cx);
            })))
            .into_any_element()
    }

    /// `.report-sent`: what was sent from here, folded until asked for.
    fn report_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.report.sent.is_empty() {
            return None;
        }
        let open = self.report.sent_open;
        let rows: Vec<_> = self
            .report
            .sent
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let id = r["id"].as_str().unwrap_or("").to_string();
                let going = self.report.forgetting.as_deref() == Some(id.as_str());
                let number = format!("#{id}");
                let forget = div()
                    .id(("reportForget", i))
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(faint())
                    .cursor_pointer()
                    .hover(|s| s.text_color(danger())).lit(surface_hover(), None)
                    .tooltip(super::tip(L!("Удалить отчёт")))
                    .when(going, |d| d.opacity(0.45))
                    .child(icon("delete", 17.))
                    .on_click(cx.listener(move |this, _, _, cx| this.report_forget(id.clone(), cx)));
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .py(px(1.))
                    .text_size(px(TEXT_SM))
                    .child(div().font_weight(FontWeight::BOLD).child(number))
                    .child(div().flex_1().min_w_0().truncate().text_color(muted()).child(r["note"].as_str().unwrap_or("").to_string()))
                    .child(div().text_color(if r["status"] == "fixed" { success() } else { faint() }).child(status_text(r)))
                    .child(forget)
            })
            .collect();
        let head = div()
            .id("reportSent")
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::SEMIBOLD)
            .child(super::widgets::chevron(open, 0., 2., 18., text()))
            .child(L!("Мои отчёты"))
            .child(div().text_color(faint()).child(self.report.sent.len().to_string()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.report.sent_open = !this.report.sent_open;
                cx.notify();
            }));
        Some(
            div()
                .mt(px(14.))
                .pt(px(10.))
                .border_t_1()
                .border_color(border())
                .child(head)
                .when(open, |d| d.child(div().flex().flex_col().children(rows)))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_is_sent_as_a_jpeg_of_a_bearable_size() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(3840, 1080, image::Rgba([9, 20, 200, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let jpeg = shrink(&png).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff]), "the core takes PNG and JPEG only");
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (1920, 540));
        assert!(shrink(b"not a picture").is_none());
    }
}

#[cfg(test)]
mod draft_tests {
    use super::draft;

    #[test]
    fn unsent_words_stay_and_a_new_error_is_added_to_them() {
        assert_eq!(draft("", "", "no network"), "no network");
        assert_eq!(draft("my words", "", ""), "my words");
        assert_eq!(draft("my words", "", "no network"), "my words\n\nno network");
        // the words of an error nobody touched are not the user's
        assert_eq!(draft("no network", "no network", "no room"), "no room");
        assert_eq!(draft("no network", "no network", ""), "");
        assert_eq!(draft("no network, twice", "no network", "no network"), "no network, twice");
    }
}
