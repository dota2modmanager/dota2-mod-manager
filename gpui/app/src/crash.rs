//! After a start that followed a crash of the app itself (renderer/ui/crash.ts): with "Crash
//! reports without asking" on (the default) the short report goes on its own, and a toast names
//! its number. With it off, a box shows the error and asks, and its button sends the full report.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{prelude::*, Context};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::dialog::{Body, Dialog};
use crate::pages::pref3d::Prefs3d;
use crate::text_input::TextInput;
use crate::toast_help::Act;
use crate::{L, Shell};

impl Shell {
    /// At start: unseen crashes and `crashAutoSend` not off send their report, off the window's thread.
    pub fn offer_crash_report(&mut self, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, |this, r, cx| {
            let settings = r.unwrap_or(Value::Null);
            let auto = auto_send(&settings);
            let opens = Prefs3d::from_settings(&settings).by_itself();
            this.call("crash:unseen", vec![], cx, move |this, r, cx| {
                let crashes = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
                if crashes.is_empty() {
                    return;
                }
                if opens && crashes.iter().any(|c| c["again3d"] == true) {
                    let text = L!("Драйвер видеокарты снова уронил приложение на 3D. Обнови драйвер, а пока можно открывать 3D только по кнопке.");
                    this.toast_with(text, ToastKind::Info, 30_000, vec![Act::ButtonFor3d], cx);
                }
                if !auto {
                    return this.ask_crash_report(crashes, cx);
                }
                // not awaited by the start: a slow network must not hold it
                this.call("crash:send", vec![], cx, |this, r, cx| {
                    if let Some(id) = r.ok().as_ref().and_then(sent_id) {
                        let text = L!("Приложение упало в прошлый раз, отчёт #{0} отправлен сам", id);
                        this.toast_with(text, ToastKind::Ok, 12_000, vec![Act::CrashMore(id)], cx);
                    }
                });
            });
        });
    }

    /// What the player was doing, the error in small print, a choice to send the next ones without
    /// asking (taken only with a report sent), and the button that sends it all. Closed without sending, the crash is not asked about again.
    pub fn ask_crash_report(&mut self, crashes: Vec<Value>, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(L!("Например: открыл предметы Pudge и нажал «Надеть». Можно не писать."), cx).with_size(14.).with_rows(3));
        let last = crashes.last().map(|c| c["text"].as_str().unwrap_or("")).unwrap_or("");
        // a backtrace is a page long; the report carries it whole
        let mut error: String = last.chars().take(SHOWN).collect();
        if crashes.len() > 1 {
            error = format!("{error}\n{}", L!("И ещё {0} до неё.", crashes.len() - 1));
        }
        let body = Body::Crash {
            title: L!("В прошлый раз приложение упало"),
            sub: L!("Отправь отчёт, и мы увидим, где именно. Журнал приложения и список модов приложатся сами."),
            question: L!("Что ты делал перед этим?"),
            error,
        };
        let sending = Rc::new(Cell::new(false));
        let (by_ok, closed) = (sending.clone(), sending);
        let always = Rc::new(Cell::new(false));
        let words = input.clone();
        let mut d = Dialog::check(body, L!("Отправить отчёт"))
            .with_tick(L!("Отправлять такие отчёты без вопроса"), L!("Если приложение снова упадёт, отчёт уйдёт сам. Выключается в настройках."), always.clone())
            .allow_empty();
        d.input = Some(input);
        d.cancel = Some(L!("Не отправлять"));
        self.dialog = Some(
            d.on_yes(move |this, cx| {
                by_ok.set(true);
                if always.get() {
                    this.call("settings:set", vec![json!("crashAutoSend"), json!(true)], cx, |this, _, cx| this.load_settings(cx));
                }
                let note = note_for(words.read(cx).text(), &crashes);
                this.send_crash_report(note, cx);
            })
            .on_closed(move |this, cx| {
                if !closed.get() {
                    this.call("crash:seen", vec![], cx, |_, _, _| {});
                }
            }),
        );
        cx.notify();
    }

    fn send_crash_report(&mut self, note: String, cx: &mut Context<Self>) {
        self.call("diag:send", vec![json!({ "note": note, "shots": [], "discord": false })], cx, |this, r, cx| {
            // not sent stays unseen: the next start asks again
            match r.map(|v| sent_id(&v)) {
                Ok(Some(id)) => {
                    this.call("crash:seen", vec![], cx, |_, _, _| {});
                    this.toast_for(L!("Отчёт #{0} отправлен. Этот номер можно назвать в Discord.", id), ToastKind::Ok, 9000, cx);
                }
                Ok(None) => this.toast(crate::pages::send_error(""), ToastKind::Error, cx),
                Err(e) => this.toast(crate::pages::send_error(&e), ToastKind::Error, cx),
            }
        });
    }
}

/// How much of the error the box shows, in characters.
const SHOWN: usize = 600;

/// The report's note: the player's words, if any, then the crashes.
fn note_for(words: &str, crashes: &[Value]) -> String {
    let text = |c: &Value, k: &str| c[k].as_str().unwrap_or("").to_string();
    let lines = crashes.iter().map(|c| format!("[app crash] {} {} {}\n{}", text(c, "version"), text(c, "thread"), text(c, "at"), text(c, "text")));
    let parts: Vec<String> = std::iter::once(words.trim().to_string()).chain(lines).filter(|p| !p.is_empty()).collect();
    parts.join("\n\n").chars().take(4000).collect()
}

/// `crashAutoSend` is on unless it was turned off.
fn auto_send(settings: &Value) -> bool {
    settings["crashAutoSend"].as_bool() != Some(false)
}

/// The number the service gave the report; none when nothing went (an error or no crash).
fn sent_id(answer: &Value) -> Option<String> {
    let id = &answer["id"];
    id.as_str().map(str::to_string).or_else(|| id.as_u64().map(|n| n.to_string())).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_report_goes_unless_the_switch_is_off() {
        assert!(auto_send(&json!({})));
        assert!(auto_send(&json!({ "crashAutoSend": true })));
        assert!(!auto_send(&json!({ "crashAutoSend": false })));
    }

    #[test]
    fn the_note_is_the_words_then_the_crashes_and_fits_the_service() {
        let crash = json!({ "version": "6.0.0", "thread": "main", "at": "2026-12-01", "text": "boom" });
        assert_eq!(note_for("", std::slice::from_ref(&crash)), "[app crash] 6.0.0 main 2026-12-01\nboom");
        assert!(note_for(" played ", &[crash]).starts_with("played\n\n[app crash]"));
        assert_eq!(note_for(&"я".repeat(9000), &[]).chars().count(), 4000);
    }

    #[test]
    fn a_refusal_names_no_report() {
        assert_eq!(sent_id(&json!({ "ok": true, "id": "A7" })).as_deref(), Some("A7"));
        assert_eq!(sent_id(&json!({ "error": "off" })), None);
        assert_eq!(sent_id(&json!({ "ok": false })), None);
    }
}
