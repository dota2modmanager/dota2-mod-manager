//! What the app has said: every toast is kept here when it leaves, up to KEPT of them and across
//! starts (toasts.json in the user's data). A press on a toast opens the list, as does the bell at
//! the left end of the status bar; an error that was not read puts a dot on it.

use std::path::{Path, PathBuf};

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::{json, Value};

use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::pages::widgets::{btn, headed, tile, Btn, Size};
use crate::theme::*;
use crate::{toast_help, Shell, L};

/// The oldest go first.
const KEPT: usize = 200;
/// A run of messages is written to the disk once.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(700);
/// Element ids of the list's links, clear of those of the toasts on show.
const IDS: usize = 1 << 40;

#[derive(Clone, Debug, PartialEq)]
struct Said {
    /// ms since 1970
    at: i64,
    kind: ToastKind,
    text: String,
    /// how many times in a row
    times: u64,
}

#[derive(Default)]
pub struct Ui {
    /// the newest last
    list: Vec<Said>,
    pub open: bool,
    /// an error came since the list was last open
    unread: bool,
    saving: bool,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn file() -> PathBuf {
    crate::data::real_user_data().join("toasts.json")
}

fn name(kind: ToastKind) -> &'static str {
    match kind {
        ToastKind::Ok => "ok",
        ToastKind::Info => "info",
        ToastKind::Error => "error",
    }
}

fn write(file: &Path, list: &[Said]) -> std::io::Result<()> {
    let rows: Vec<Value> = list.iter().map(|s| json!({ "at": s.at, "kind": name(s.kind), "text": s.text, "times": s.times })).collect();
    std::fs::write(file, Value::Array(rows).to_string())
}

/// A file that is missing or broken is an empty list.
fn read(file: &Path) -> Vec<Said> {
    let rows: Vec<Value> = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    rows.iter()
        .filter_map(|r| {
            let kind = [ToastKind::Ok, ToastKind::Info, ToastKind::Error].into_iter().find(|k| r["kind"] == name(*k))?;
            Some(Said { at: r["at"].as_i64()?, kind, text: r["text"].as_str()?.to_string(), times: r["times"].as_u64().unwrap_or(1) })
        })
        .collect()
}

impl Ui {
    pub fn load() -> Ui {
        Ui { list: read(&file()), ..Default::default() }
    }

    fn add(&mut self, at: i64, kind: ToastKind, text: &str) {
        self.unread |= kind == ToastKind::Error && !self.open;
        match self.list.last_mut().filter(|s| s.kind == kind && s.text == text) {
            Some(same) => {
                same.at = at;
                same.times += 1;
            }
            None => self.list.push(Said { at, kind, text: text.to_string(), times: 1 }),
        }
        let over = self.list.len().saturating_sub(KEPT);
        self.list.drain(..over);
    }
}

/// The sign and the colour of a message.
pub fn look(kind: ToastKind) -> (&'static str, gpui::Rgba) {
    match kind {
        ToastKind::Ok => ("check_circle", success()),
        ToastKind::Info => ("info", warning()),
        ToastKind::Error => ("error", danger()),
    }
}

impl Shell {
    pub fn toast_kept(&mut self, kind: ToastKind, text: &str, cx: &mut Context<Self>) {
        self.toast_log.add(now(), kind, text);
        self.toast_log_save(cx);
    }

    fn toast_log_save(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.toast_log.saving, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let Ok(list) = this.update(cx, |this, _| {
                this.toast_log.saving = false;
                this.toast_log.list.clone()
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = write(&file(), &list) {
                        log::warn!("toasts.json: {e}");
                    }
                })
                .await;
        })
        .detach();
    }

    /// The list in place of the toasts on show: they are at the top of it.
    pub fn open_toast_log(&mut self, cx: &mut Context<Self>) {
        self.toasts.clear();
        self.toast_log.open = true;
        self.toast_log.unread = false;
        cx.notify();
    }

    /// Escape, a press outside and the button; whether there was one to close.
    pub fn close_toast_log(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        std::mem::take(&mut self.toast_log.open)
    }

    /// The bell of the status bar.
    pub fn toast_bell(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bell_at = self.bell_at.clone();
        div()
            .id("toastBell")
            .relative()
            .flex_none()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.text_color(text())).lit(surface_hover(), None)
            .tooltip(crate::pages::tip(L!("Уведомления")))
            .child(gpui::canvas(move |b, _, _| bell_at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .child(icon("notifications", 18.))
            .when(self.toast_log.unread, |d| {
                d.child(div().absolute().top(px(5.)).right(px(6.)).size(px(7.)).rounded_full().bg(danger()))
            })
            .on_click(cx.listener(|this, _, _, cx| this.open_toast_log(cx)))
    }

    pub fn toast_log_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.toast_log.open {
            return None;
        }
        let at = now();
        let rows = self.toast_log.list.iter().rev().enumerate().map(|(i, s)| {
            let (ic, colour) = look(s.kind);
            let acts = if s.kind == ToastKind::Error { toast_help::for_error(&s.text, 0).0 } else { vec![] };
            let links = self.act_links(IDS + i, &acts, cx);
            div()
                .flex()
                .items_start()
                .gap(px(12.))
                .py(px(11.))
                .when(i > 0, |d| d.border_t_1().border_color(border()))
                .child(tile(ic, 30., colour))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pt(px(4.))
                        .text_size(px(14.))
                        .line_height(gpui::relative(1.45))
                        .child(s.text.clone())
                        .when(!links.is_empty(), |d| d.child(div().flex().flex_wrap().gap_x(px(16.)).text_size(px(TEXT_SM)).children(links))),
                )
                .child(
                    div()
                        .flex_none()
                        .pt(px(5.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(TEXT_XS))
                        .text_color(faint())
                        .when(s.times > 1, |d| d.child(div().font_weight(FontWeight::BOLD).text_color(muted()).child(format!("×{}", s.times))))
                        .child(crate::pages::ago(s.at, at)),
                )
        });
        let rows: Vec<_> = rows.collect();
        let empty = rows.is_empty();
        let body = if empty {
            div().py(px(26.)).text_center().text_color(muted()).child(L!("Пока пусто")).into_any_element()
        } else {
            div().flex().flex_col().children(rows).into_any_element()
        };
        let mut buttons = vec![btn("toastLogClose", Btn::Primary, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| {
            this.close_toast_log(cx);
        })).into_any_element()];
        if !empty {
            let clear = btn("toastLogClear", Btn::Plain, Size::Md, None, L!("Очистить")).on_click(cx.listener(|this, _, _, cx| {
                this.toast_log.list.clear();
                this.toast_log_save(cx);
                cx.notify();
            }));
            buttons.insert(0, clear.into_any_element());
        }
        Some(
            crate::toast_tray::covering()
                .id("toastLogOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306db))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_toast_log(cx);
                }))
                .child(headed("toastLogBox", 640., "notifications", L!("Уведомления"), String::new(), vec![body], buttons).max_h(px(620.)))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_is_kept_in_order_and_within_bounds_across_a_start() {
        let mut ui = Ui::default();
        ui.add(1, ToastKind::Ok, "a");
        assert!(!ui.unread, "only an error asks to be read");
        ui.add(2, ToastKind::Error, "no room");
        ui.add(3, ToastKind::Error, "no room");
        assert!(ui.unread);
        assert_eq!(ui.list.len(), 2);
        assert_eq!((ui.list[1].times, ui.list[1].at), (2, 3));
        for i in 0..KEPT as i64 {
            ui.add(10 + i, ToastKind::Info, &format!("m{i}"));
        }
        assert_eq!((ui.list.len(), ui.list[0].text.as_str()), (KEPT, "m0"));
        let file = std::env::temp_dir().join(format!("mm-toasts-{}.json", std::process::id()));
        write(&file, &ui.list).unwrap();
        assert_eq!(read(&file), ui.list);
        std::fs::write(&file, "[{\"kind\":").unwrap();
        assert!(read(&file).is_empty());
        let _ = std::fs::remove_file(&file);
    }
}
