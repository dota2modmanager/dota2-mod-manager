//! What the web window kept in its localStorage: how this window looks and what the player has
//! already seen of it. The core has no use for any of it, so it is a file of the window's own in
//! the user data folder. A lost or unreadable file only means a "New" tag comes back once.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

/// catalog/prefs.ts: the toolbar's sort and author, which every category starts from.
pub const SORT: &str = "catalogSort";
pub const AUTHOR: &str = "catalogAuthor";
/// pages/my_mods.rs: the order My mods is shown in.
pub const LIBRARY_SORT: &str = "librarySort";
/// views/hero-grid.ts: Heroes as a list rather than the grid.
pub const HERO_LIST: &str = "heroList";
/// catalog/follow-news.ts: the last start that looked for followed authors' mods, in seconds.
pub const FOLLOW_SEEN: &str = "followSeen";
/// shell/match-new.ts: the dialog with "Plan to play as" was opened once.
pub const PLAN_SEEN: &str = "matchPlanSeen";
/// views/studio-seen.ts: the Workshop tiles opened at least once.
const STUDIO_SEEN: &str = "studioSeen";

/// views/studio-seen.ts ALL: the tiles the tab's dot counts.
const STUDIO_TILES: &[&str] =
    &["music", "portraits", "sounds", "decor", "background", "hud", "cursor", "font", "rank", "grids", "creator", "ability-texts"];
/// What the app could do before the Workshop existed is no news, nor what stands in Items.
const STUDIO_OLD: &[&str] = &["builder", "import", "paint", "ai"];

#[derive(Default)]
pub struct Kept {
    file: Option<PathBuf>,
    values: Map<String, Value>,
}

impl Kept {
    pub fn load() -> Self {
        Self::at(crate::data::real_user_data().join("window-state.json"))
    }

    fn at(file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).ok();
        let values = text.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Kept { file: Some(file), values }
    }

    pub fn text(&self, key: &str) -> &str {
        self.values.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn value(&self, key: &str) -> Value {
        self.values.get(key).cloned().unwrap_or(Value::Null)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.values.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn number(&self, key: &str) -> f64 {
        self.values.get(key).and_then(Value::as_f64).unwrap_or(0.)
    }

    /// Kept at once; a folder that cannot be written keeps it for this run only.
    pub fn set(&mut self, key: &str, value: Value) {
        if self.values.get(key) == Some(&value) {
            return;
        }
        self.values.insert(key.to_string(), value);
        if let Some(file) = &self.file
            && let Err(e) = std::fs::write(file, Value::Object(self.values.clone()).to_string())
        {
            log::warn!("window-state.json: {e}");
        }
    }

    fn studio_seen(&self) -> Vec<&str> {
        self.values.get(STUDIO_SEEN).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect()
    }

    /// Whether a Workshop tile still says "New".
    pub fn studio_is_new(&self, tile: &str) -> bool {
        !STUDIO_OLD.contains(&tile) && !self.studio_seen().contains(&tile)
    }

    pub fn studio_mark(&mut self, tile: &str) {
        if self.studio_is_new(tile) {
            let mut seen = self.studio_seen();
            seen.push(tile);
            let seen = json!(seen);
            self.set(STUDIO_SEEN, seen);
        }
    }

    /// The dot on the Workshop's tab, while any tile is still new.
    pub fn studio_dot(&self) -> bool {
        STUDIO_TILES.iter().any(|t| self.studio_is_new(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_there_after_a_restart_and_a_broken_file_is_an_empty_one() {
        let file = std::env::temp_dir().join(format!("mm-kept-{}.json", std::process::id()));
        let mut k = Kept::at(file.clone());
        k.set(SORT, json!("date"));
        k.set(FOLLOW_SEEN, json!(12));
        k.studio_mark("hud");
        let again = Kept::at(file.clone());
        assert_eq!((again.text(SORT), again.number(FOLLOW_SEEN)), ("date", 12.));
        assert!(!again.studio_is_new("hud") && again.studio_is_new("rank"));
        std::fs::write(&file, "[not json").unwrap();
        assert_eq!(Kept::at(file.clone()).text(SORT), "");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn the_workshop_dot_goes_with_the_last_new_tile() {
        let mut k = Kept::default();
        assert!(k.studio_dot() && !k.studio_is_new("builder") && !k.studio_is_new("paint"));
        STUDIO_TILES.iter().for_each(|t| k.studio_mark(t));
        assert!(!k.studio_dot());
    }
}
