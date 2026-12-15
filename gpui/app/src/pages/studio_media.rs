//! What the own background and own music windows share for ffmpeg (gpui/crates/mm-core/src/tools/
//! ffmpeg.rs): asking before the one-time download, and hearing the encode's progress. The web
//! encodes with the browser's codecs (encode.ts, song.ts) and has nothing to ask.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::Context;
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::{L, Shell};

/// What to do once ffmpeg is there.
pub type Then = Box<dyn FnOnce(&mut Shell, &mut Context<Shell>) + 'static>;

/// The ffmpeg row of tools:state: (ready to run, has a build for this system, download bytes).
pub fn ffmpeg_row(state: &Value) -> (bool, bool, f64) {
    let row = state["tools"].as_array().into_iter().flatten().find(|t| t["name"] == "ffmpeg");
    match row {
        Some(t) => (t["ready"] == true, t["available"] == true, t["downloadBytes"].as_f64().unwrap_or(0.)),
        None => (false, false, 0.),
    }
}

/// Whole megabytes for the question, as the Settings page counts them.
pub fn megabytes(bytes: f64) -> u64 {
    (bytes / 1024. / 1024.).round() as u64
}

/// A part from 0 to 1 as a whole percent.
pub fn percent(part: f64) -> u32 {
    (part.clamp(0., 1.) * 100.).round() as u32
}

impl Shell {
    /// Runs `then` once there is a program that can do this file: the browser the system has, or ffmpeg.
    pub fn with_codec(&mut self, path: String, cx: &mut Context<Self>, then: Then) {
        self.call("media:ready", vec![json!(path)], cx, move |this, r, cx| match r {
            Ok(v) if v["ready"] == true => then(this, cx),
            Ok(_) => this.with_ffmpeg(cx, then),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// Runs `then` once ffmpeg is installed, for a file the system's browser cannot read. If it is
    /// not, asks first, and only after a yes brings it down (tools:install, the bar at the bottom
    /// shows the download). A system with no build goes straight on, and the encode says what is missing.
    fn with_ffmpeg(&mut self, cx: &mut Context<Self>, then: Then) {
        self.call("tools:state", vec![], cx, move |this, r, cx| {
            let (ready, available, bytes) = match &r {
                Ok(v) => ffmpeg_row(v),
                Err(e) => return this.toast(e.clone(), ToastKind::Error, cx),
            };
            if ready || !available {
                return then(this, cx);
            }
            let then = Rc::new(RefCell::new(Some(then)));
            let text = L!("Для этого файла нужен ffmpeg: он весит около {0} МБ и скачивается один раз. Скачать?", megabytes(bytes));
            this.dialog = Some(Dialog::confirm(text, L!("Скачать"), false, move |this, cx| {
                let Some(then) = then.borrow_mut().take() else { return };
                this.toast(L!("Скачиваю инструмент — это разово"), ToastKind::Ok, cx);
                this.call("tools:install", vec![json!("ffmpeg")], cx, move |this, r, cx| match r {
                    Ok(_) => then(this, cx),
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                });
            }));
            cx.notify();
        });
    }

    /// The core's {type: "media", channel, fraction} event (owner_media.rs).
    pub fn studio_media_progress(&mut self, e: &Value) {
        if e["channel"] == "media:background" {
            self.studio.bg.percent = percent(e["fraction"].as_f64().unwrap_or(0.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ffmpeg_row_is_found_in_the_state() {
        let v = json!({ "tools": [
            { "name": "vrf", "ready": true, "available": true, "downloadBytes": 1.0 },
            { "name": "ffmpeg", "ready": false, "available": true, "downloadBytes": 119467219.0 },
        ] });
        assert_eq!(ffmpeg_row(&v), (false, true, 119467219.0));
        assert_eq!(ffmpeg_row(&json!({})), (false, false, 0.));
        assert_eq!(megabytes(119467219.0), 114);
    }

    #[test]
    fn percent_stays_in_range() {
        assert_eq!(percent(0.456), 46);
        assert_eq!(percent(2.0), 100);
        assert_eq!(percent(-1.0), 0);
    }
}
