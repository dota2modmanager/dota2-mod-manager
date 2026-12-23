//! The channels that turn a file of the user's into what the menu and the compiler take, with
//! ffmpeg (tools/ffmpeg.rs): media:background (a picture, GIF or video to a WebM), media:portrait
//! (a GIF or video to the hero picker's movie) and media:song
//! (a song to a WAV). The window sends a path, never the bytes. The encode runs with the core's lock
//! let go, and the progress goes out as {type: "media", channel, fraction}.

use std::path::PathBuf;

use base64::Engine;
use serde_json::{json, Value};

use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &["media:background", "media:portrait", "media:song"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// The answer when ffmpeg is not there: the window asks to fetch it (tools:install) and tries again.
pub fn needs_tool() -> Value {
    json!({ "error": crate::i18n::t("Нужен ffmpeg: его можно скачать один раз", &[]), "needsTool": "ffmpeg" })
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let user_data = o.core().user_data.clone();
    let Some(exe) = crate::tools::ffmpeg::exe_path(&user_data) else { return needs_tool() };
    let src = PathBuf::from(crate::js::string(&arg(args, 0)));
    let work = user_data.join("ffmpeg-work");
    let mut say = |part: f64| o.progress(json!({ "type": "media", "channel": channel, "fraction": part }));
    let b64 = |b: &[u8]| json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(b) });
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    use crate::tools::ffmpeg;
    match channel {
        "media:background" | "media:portrait" => match if channel == "media:portrait" {
            ffmpeg::portrait(&exe, &work, &src, &mut say)
        } else {
            ffmpeg::background(&exe, &work, &src, &mut say)
        } {
            Ok(c) => json!({
                "ok": true, "name": name, "webm": b64(&c.webm), "bytes": c.webm.len(),
                "width": c.width, "height": c.height, "seconds": c.seconds,
            }),
            Err(e) => json!({ "error": e }),
        },
        _ => match crate::tools::ffmpeg::song(&exe, &work, &src, &mut say) {
            Ok((wav, seconds)) => json!({ "ok": true, "name": name, "wav": b64(&wav), "seconds": seconds }),
            Err(e) => json!({ "error": e }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tool_is_named_in_the_answer() {
        let v = needs_tool();
        assert_eq!(v["needsTool"], "ffmpeg");
        assert!(v["error"].is_string());
        assert_eq!(CHANNELS, ["media:background", "media:portrait", "media:song"]);
    }
}
