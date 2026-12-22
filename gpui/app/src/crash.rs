//! After a start that followed a crash of the app itself (renderer/ui/crash.ts): with "Crash
//! reports without asking" on (the default) the short report goes on its own, and a toast names
//! its number. The window that asks first, for the setting off, is not ported yet.

use gpui::Context;
use serde_json::Value;

use crate::chrome::ToastKind;
use crate::{L, Shell};

impl Shell {
    /// At start: unseen crashes and `crashAutoSend` not off send their report, off the window's thread.
    pub fn offer_crash_report(&mut self, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, |this, r, cx| {
            if !auto_send(&r.unwrap_or(Value::Null)) {
                return;
            }
            this.call("crash:unseen", vec![], cx, |this, r, cx| {
                if r.ok().and_then(|v| v.as_array().map(|a| !a.is_empty())) != Some(true) {
                    return;
                }
                // not awaited by the start: a slow network must not hold it
                this.call("crash:send", vec![], cx, |this, r, cx| {
                    if let Some(id) = r.ok().as_ref().and_then(sent_id) {
                        this.toast(L!("Приложение упало в прошлый раз, отчёт #{0} отправлен сам", id), ToastKind::Ok, cx);
                    }
                });
            });
        });
    }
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
    fn a_refusal_names_no_report() {
        assert_eq!(sent_id(&json!({ "ok": true, "id": "A7" })).as_deref(), Some("A7"));
        assert_eq!(sent_id(&json!({ "error": "off" })), None);
        assert_eq!(sent_id(&json!({ "ok": false })), None);
    }
}
