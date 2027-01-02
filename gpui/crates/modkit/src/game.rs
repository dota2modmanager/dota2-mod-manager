//! The game a command works on, and the few things every command does with files: where the game
//! is (`--game`, else the app's settings, else where Steam put it) and its pak01, read through the
//! app's own VPK reader.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mm_core::vpk::Index;
use mm_core::{js, steam, vpk_shared};

/// The command that runs this program from the repository's root.
pub const RUN: &str = "modkit";

/// The app's own folder, which the commands only read.
pub fn app_data() -> PathBuf {
    let base = match std::env::var("APPDATA") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => crate::parts::home().join(".config"),
    };
    base.join("Dota 2 Mod Manager")
}

/// The game folder the app has in its settings.
pub fn app_game_path() -> Option<String> {
    let text = std::fs::read(app_data().join("settings.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_slice(&text).ok()?;
    settings["dotaGamePath"].as_str().filter(|p| !p.is_empty()).map(String::from)
}

/// "<...>/dota 2 beta/game", or an error that says what to pass.
pub fn game_folder(given: Option<&str>) -> Result<String, String> {
    given
        .map(String::from)
        .or_else(app_game_path)
        .or_else(steam::find_dota_game_path)
        .filter(|g| pak01_of(g).exists())
        .ok_or_else(|| "Dota 2 not found: pass --game \"<...>/steamapps/common/dota 2 beta/game\"".into())
}

pub fn pak01_of(game: &str) -> PathBuf {
    Path::new(game).join("dota").join("pak01_dir.vpk")
}

pub fn index_of(game: &str) -> Result<Arc<Index>, String> {
    vpk_shared::shared_index(&pak01_of(game)).map_err(|e| e.to_string())
}

/// The game's folder and its pak01.
pub fn pak01(given: Option<&str>) -> Result<(String, Arc<Index>), String> {
    let game = game_folder(given)?;
    let index = index_of(&game)?;
    Ok((game, index))
}

/// The game's own item table, as the bytes it is written in.
pub fn items_game(index: &Index) -> Result<Vec<u8>, String> {
    read_game(index, "scripts/items/items_game.txt")?.ok_or_else(|| "no items_game.txt in the game".into())
}

pub fn read_game(index: &Index, path: &str) -> Result<Option<Vec<u8>>, String> {
    index.read(path).map_err(|e| e.to_string())
}

pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A file written with the folders above it.
pub fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(say)?;
    }
    std::fs::write(path, data).map_err(say)
}

/// A file copied with the folders above the new one.
pub fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
}

/// Node's path.resolve: the path from the working folder, `.` and `..` worked out.
pub fn resolve(path: &str) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let text = js::path_join(&[&full.to_string_lossy()]);
    let cut = text.trim_end_matches(['/', '\\']);
    // a root keeps its separator
    if cut.is_empty() || cut.ends_with(':') {
        text
    } else {
        cut.to_string()
    }
}

/// Bytes as Latin-1, the way the game's tables are read.
pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}
