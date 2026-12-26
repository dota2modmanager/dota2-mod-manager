//! Point the sandbox's settings at the sandbox game before a run, or refuse to start.
//! `npm run start:sandbox` runs it before the app (`mm-ci sandbox start`).
//!
//! The app re-detects the game whenever the saved path stops being an install, and detection
//! finds the real one through Steam. On 2026-10-03 the sandbox settings still named a sandbox
//! inside a copy of the repository deleted days before; the app took the real game instead,
//! saved it, and rewrote the ownership note in the real language folder. A sandbox run has
//! exactly one right game folder, so it is written in before every start instead of trusted.
//!
//! The version the app last showed "What's new" for is pinned the same way. A sandbox seeded
//! before a version bump opened every run after it on that window, because a scripted run never
//! clicks it away, and every MM_SHOT came back as a picture of the changelog (2026-10-07).

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

/// A game folder the app would keep, as its settings check it (`installer.rs` `validate_game_path`).
pub fn is_game(game: &Path) -> bool {
    game.join("dota").join("pak01_dir.vpk").exists()
}

/// Returns `Some(reason)` when the run must not start, or `None` once the path is pinned.
pub fn pin_game_path(
    user_data: &Path,
    game: &Path,
    log: &mut dyn FnMut(&str),
    version: Option<&str>,
) -> Option<String> {
    if !is_game(game) {
        return Some(format!(
            "no sandbox game at {}, run: npm run sandbox:seed",
            game.display()
        ));
    }
    let file = user_data.join("settings.json");
    let raw = match fs::read_to_string(&file) {
        Ok(s) => s,
        Err(_) => {
            return Some(format!(
                "no sandbox settings at {}, run: npm run sandbox:seed",
                file.display()
            ));
        }
    };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let mut settings: Value = match serde_json::from_str::<Value>(clean) {
        Ok(v) if v.is_object() => v,
        _ => {
            return Some(format!(
                "no sandbox settings at {}, run: npm run sandbox:seed",
                file.display()
            ));
        }
    };

    let game_str = game.to_string_lossy().into_owned();
    let mut changed = false;
    let current = settings
        .get("dotaGamePath")
        .and_then(Value::as_str)
        .unwrap_or("");
    if current != game_str {
        let shown = if current.is_empty() {
            "no game"
        } else {
            current
        };
        log(&format!(
            "sandbox settings named {shown}; pinned to {game_str}"
        ));
        settings["dotaGamePath"] = json!(game_str);
        changed = true;
    }
    if let Some(ver) = version.filter(|v| !v.is_empty()) {
        if settings.get("lastSeenVersion").and_then(Value::as_str) != Some(ver) {
            settings["lastSeenVersion"] = json!(ver);
            changed = true;
        }
    }
    if changed {
        if let Ok(pretty) = serde_json::to_string_pretty(&settings) {
            let _ = fs::write(&file, format!("{pretty}\n"));
        }
    }
    None
}
