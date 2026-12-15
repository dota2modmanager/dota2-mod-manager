//! The channels that turn a file of the user's into what the menu and the compiler take, with
//! the browser the system has (tools/browser_codec.rs) or ffmpeg (tools/ffmpeg.rs): media:ready (is
//! there a program for this file, or has ffmpeg to be fetched), media:background (a picture, GIF or video to a WebM) and media:song
//! (a song to a WAV). The window sends a path, never the bytes. The encode runs with the core's lock
//! let go, and the progress goes out as {type: "media", channel, fraction}.

use std::path::PathBuf;

use base64::Engine;
use serde_json::{json, Value};

use crate::owner::{arg, Owner, R};
use crate::tools::browser_codec::{self, Made};
use crate::tools::ffmpeg;

pub const CHANNELS: &[&str] = &["media:ready", "media:background", "media:song"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// The answer when ffmpeg is not there: the window asks to fetch it (tools:install) and tries again.
pub fn needs_tool() -> Value {
    json!({ "error": crate::i18n::t("Нужен ffmpeg: его можно скачать один раз", &[]), "needsTool": "ffmpeg" })
}

enum With {
    Browser(PathBuf),
    Ffmpeg(PathBuf),
}

/// What can do this file, in the order to try: on Windows Edge, which is always there, and ffmpeg
/// if it was fetched; elsewhere the system's ffmpeg, then a Chromium.
fn programs(user_data: &std::path::Path, src: &std::path::Path) -> Vec<With> {
    let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let browser = browser_codec::mime(&ext).and_then(|_| browser_codec::find()).map(With::Browser);
    let ffmpeg = ffmpeg::exe_path(user_data).map(With::Ffmpeg);
    let order = if cfg!(windows) { [browser, ffmpeg] } else { [ffmpeg, browser] };
    order.into_iter().flatten().collect()
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let user_data = o.core().user_data.clone();
    let src = PathBuf::from(crate::js::string(&arg(args, 0)));
    let with = programs(&user_data, &src);
    if channel == "media:ready" {
        return json!({ "ok": true, "ready": !with.is_empty() });
    }
    let work = user_data.join("ffmpeg-work");
    let mut say = |part: f64| o.progress(json!({ "type": "media", "channel": channel, "fraction": part }));
    let b64 = |b: &[u8]| json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(b) });
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut last = needs_tool();
    for program in with {
        let made = match (channel, &program) {
            ("media:background", With::Browser(exe)) => browser_codec::run(exe, &work, "background", &src, &mut say),
            (_, With::Browser(exe)) => browser_codec::run(exe, &work, "song", &src, &mut say),
            ("media:background", With::Ffmpeg(exe)) => ffmpeg::background(exe, &work, &src, &mut say)
                .map(|c| Made { bytes: c.webm, width: c.width, height: c.height, seconds: c.seconds }),
            (_, With::Ffmpeg(exe)) => {
                ffmpeg::song(exe, &work, &src, &mut say).map(|(bytes, seconds)| Made { bytes, width: 0, height: 0, seconds })
            }
        };
        match made {
            Ok(c) if channel == "media:background" => {
                return json!({
                    "ok": true, "name": name, "webm": b64(&c.bytes), "bytes": c.bytes.len(),
                    "width": c.width, "height": c.height, "seconds": c.seconds,
                })
            }
            Ok(c) => return json!({ "ok": true, "name": name, "wav": b64(&c.bytes), "seconds": c.seconds }),
            Err(e) => last = json!({ "error": e }),
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tool_is_named_in_the_answer() {
        let v = needs_tool();
        assert_eq!(v["needsTool"], "ffmpeg");
        assert!(v["error"].is_string());
        assert_eq!(CHANNELS, ["media:ready", "media:background", "media:song"]);
    }
}
