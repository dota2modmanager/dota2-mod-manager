//! Console variables the game reads at start from the ConVars block of gameinfo.gi: two switches in
//! Settings, one forcing Dota Plus on the client and one unlocking every chat emoticon.
//!
//! The lines go into the game's own gameinfo.gi, each ending in the marker the search-path patch
//! uses, so taking them out again is dropping every line that carries it: the file is Valve's
//! again byte for byte. A Dota update or Steam's file check puts Valve's file back, so the lines
//! are written again at every start (game/game_upkeep.rs) and whenever a switch flips. Where the
//! game keeps a signature list (Windows), it records gameinfo.gi too, so our line for the edited
//! file goes after the DIGEST, the way game/patcher.rs signs the branch file.
//!
//! Texts here are the files as latin1: one char per byte.

use std::fs;
use std::path::Path;

use regex::Regex;
use serde_json::Value;

use crate::kv::{latin1, to_latin1};
use crate::patcher::{paths, write_atomic};
use crate::patcher_gameinfo::{block_end, MARKER};
use crate::patcher_signatures::with_gameinfo_line;
use crate::settings::Settings;

/// Dota Plus on the client: the Plus-only parts of the game shown as if subscribed.
pub const DOTA_PLUS: [(&str, &str); 3] = [
    ("dota_force_plus", "1"),
    ("dota_override_plus_status", "1"),
    ("dota_versus_scene_featured_hero_force_plus_subscriber", "1"),
];

/// Every chat emoticon usable, not only the owned ones.
pub const EMOTICONS: [(&str, &str); 1] = [("dota_hud_chat_enable_all_emoticons", "1")];

/// The settings that switch each group on.
pub const SETTINGS: [&str; 2] = ["forceDotaPlus", "allEmoticons"];

/// The variables the settings ask for, in a fixed order.
pub fn wanted(settings: &Settings) -> Vec<(&'static str, &'static str)> {
    let on = |k: &str| settings.get(k) == Some(&Value::Bool(true));
    let mut out = Vec::new();
    if on("forceDotaPlus") {
        out.extend(DOTA_PLUS);
    }
    if on("allEmoticons") {
        out.extend(EMOTICONS);
    }
    out
}

/// The file without any line of ours.
pub fn strip(text: &str) -> String {
    text.split_inclusive('\n').filter(|l| !l.contains(MARKER)).collect()
}

fn convars_at(text: &str) -> Option<(usize, usize)> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?m)^[ \t]*"?ConVars"?[ \t]*(//[^\n]*)?\r?$"#).unwrap());
    let at = re.find(text)?.end();
    let open = at + text[at..].find('{')?;
    Some((open, block_end(text, open)?))
}

/// Whether the block already sets `key` to `value` on a line of Valve's.
fn valve_sets(block: &str, key: &str, value: &str) -> bool {
    let (k, v) = (regex::escape(key), regex::escape(value));
    Regex::new(&format!(r#"(?m)^[ \t]*"?{k}"?[ \t]+"?{v}"?[ \t]*(//.*)?\r?$"#)).unwrap().is_match(block)
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// Valve's file (no line of ours in it) with the variables added: at the end of its ConVars block,
/// or in a block of our own before the file's last brace when it has none. A variable Valve already
/// sets to the same value is left to Valve's line.
pub fn with_convars(base: &str, convars: &[(&str, &str)]) -> Result<String, String> {
    let eol = if base.contains("\r\n") { "\r\n" } else { "\n" };
    let row = |indent: &str, k: &str, v: &str| format!("{indent}\"{k}\"\t\"{v}\"\t// {MARKER}{eol}");
    if let Some((open, close)) = convars_at(base) {
        let block = &base[open..close];
        let at = line_start(base, close);
        // whole lines only: a line of Valve's with the marker in it would go when ours are taken out
        if !base[at..close].trim().is_empty() {
            return Err("gameinfo.gi: the ConVars block closes on a line of its own content".into());
        }
        let indent = format!("{}\t", &base[at..close]);
        let rows: String =
            convars.iter().filter(|(k, v)| !valve_sets(block, k, v)).map(|(k, v)| row(&indent, k, v)).collect();
        return Ok(format!("{}{rows}{}", &base[..at], &base[at..]));
    }
    let Some(last) = base.rfind('}') else {
        return Err("gameinfo.gi: no closing brace".into());
    };
    let at = line_start(base, last);
    if !base[at..last].trim().is_empty() {
        return Err("gameinfo.gi: the last brace shares its line".into());
    }
    let rows: String = convars.iter().map(|(k, v)| row("\t\t", k, v)).collect();
    Ok(format!(
        "{}\tConVars\t// {MARKER}{eol}\t{{\t// {MARKER}{eol}{rows}\t}}\t// {MARKER}{eol}{}",
        &base[..at],
        &base[at..]
    ))
}

/// What gameinfo.gi should read with these variables in it.
pub fn target(text: &str, convars: &[(&str, &str)]) -> Result<String, String> {
    let base = strip(text);
    if convars.is_empty() {
        Ok(base)
    } else {
        with_convars(&base, convars)
    }
}

/// Bring the game's gameinfo.gi, and its signature list where there is one, to what the settings
/// ask for. Writes nothing when both already agree. Answers whether a file was written.
pub fn sync(game: &Path, convars: &[(&str, &str)]) -> Result<bool, String> {
    let p = paths(game);
    if !p.gameinfo.exists() && !crate::patcher::rescue(&p.gameinfo, None) {
        return Ok(false);
    }
    let text = latin1(&fs::read(&p.gameinfo).map_err(|e| e.to_string())?);
    let want = target(&text, convars)?;
    let mut wrote = false;
    if want != text {
        write_atomic(&p.gameinfo, &to_latin1(&want))?;
        wrote = true;
    }
    if p.signatures.exists() {
        let sig = latin1(&fs::read(&p.signatures).map_err(|e| e.to_string())?);
        let buf = want.contains(MARKER).then(|| to_latin1(&want));
        let next = with_gameinfo_line(&sig, buf.as_deref());
        if next != sig {
            write_atomic(&p.signatures, &to_latin1(&next))?;
            wrote = true;
        }
    }
    Ok(wrote)
}

/// At start and when a switch flips: the settings' variables written, a line to the log when
/// anything changed. With every mod switched off (`mods_off`) the file is Valve's whatever the
/// settings say, and they are kept for when the mods are back. No game path, nothing to do.
pub fn reconcile(
    game: Option<&Path>,
    settings: &Settings,
    mods_off: bool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let Some(game) = game else { return Ok(()) };
    let convars = if mods_off { Vec::new() } else { wanted(settings) };
    if sync(game, &convars)? {
        let names: Vec<&str> = convars.iter().map(|(k, _)| *k).collect();
        log(if names.is_empty() {
            "gameinfo convars: taken out".to_string()
        } else {
            format!("gameinfo convars: {}", names.join(", "))
        });
    }
    Ok(())
}

/// Dota Plus and the emoticons after the master switch: gameinfo.gi is one of the files Dota checks,
/// so with the mods off it is Valve's own, and the settings' lines come back with the mods.
pub fn follow_master(inst: &crate::installer::Installer, settings: &Settings, log: &mut dyn FnMut(String)) {
    let game = settings.get("dotaGamePath").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(Path::new);
    if let Err(e) = reconcile(game, settings, inst.master_is_off().unwrap_or(false), log) {
        log(format!("gameinfo convars: {e}"));
    }
}

#[cfg(test)]
#[path = "gameinfo_convars_tests.rs"]
mod tests;
