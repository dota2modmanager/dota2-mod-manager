//! The mod window's own state and the decisions it makes (renderer/views/catalog/mod-window.ts,
//! catalog/modal/sounds.ts, status.ts, creator-of.ts, views/catalog/install.ts, lists.ts).

use std::collections::HashSet;

use serde_json::Value;

use crate::data::{CatalogData, ModCard};
use crate::L;

/// sounds.ts SOUND_CATEGORIES: the catalog's categories whose mods are sounds.
pub const SOUND_CATEGORIES: [&str; 5] = ["hero-sounds", "sounds", "announcers", "mega-kill", "music"];

/// credits.ts CREDIT_ROLES: people, not addresses; their links are not buttons.
const CREDIT_ROLES: [&str; 3] = ["author", "modded", "sender"];

/// One sound of the list (mod_sounds.rs Listed), with what a click found out about it.
pub struct SoundRow {
    pub path: String,
    pub game: bool,
    pub loading: bool,
    pub info: Option<SoundInfo>,
}

/// What catalog:modSound answered about one sound. There is no player in the port yet: the row
/// shows the length or the silence instead of playing (SoundList.tsx).
pub enum SoundInfo {
    Ready(f64),
    Silent(f64),
    Failed(String),
}

/// SoundList.tsx List: the sounds asked for, coming, failed, or shown.
#[derive(Default)]
pub enum Sounds {
    #[default]
    Idle,
    Wait,
    Failed(String),
    Shown(Vec<SoundRow>),
}

/// One thing of the main menu (looks/menu_panels.rs Item).
pub struct PanelItem {
    pub key: String,
    pub kind: String,
    pub title: String,
}

/// MenuPanels.tsx: the game's list and the pick not yet applied.
pub struct Panels {
    pub items: Vec<PanelItem>,
    pub hidden: HashSet<String>,
    pub busy: bool,
}

/// install.ts Entry: one member a pack install puts in, with the look it goes in as.
#[derive(Clone)]
pub struct PackEntry {
    pub card: ModCard,
    pub style: usize,
}

/// install.ts installMany: the members left to put in, and the count for the one toast at the end.
pub struct PackRun {
    pub left: Vec<PackEntry>,
    pub ok: usize,
    pub skip: usize,
    pub fail: usize,
    pub reasons: Vec<String>,
}

/// Everything the mod window keeps beyond the card it shows, in one place (mod-window.ts ModWindow).
#[derive(Default)]
pub struct ModWindowInfo {
    /// the mod this state is of, "<category>|<name>"; an answer for another one is dropped
    pub key: String,
    /// the catalog's own JSON of the open mod: its links, and a pack's members
    pub raw: Option<Value>,
    pub sounds: Sounds,
    pub panels: Option<Panels>,
    /// a pack's members dropped for this install (mod-window.ts packExcluded)
    pub pack_excluded: HashSet<String>,
    pub pack_run: Option<PackRun>,
}

impl ModWindowInfo {
    /// A new window starts afresh; the answers of the old one no longer fit it.
    pub fn reset(&mut self, key: String) {
        *self = ModWindowInfo { key, ..Default::default() };
    }

    /// Whether an answer that comes is still for the mod the window shows.
    pub fn current(&self, key: &str) -> bool {
        self.key == key
    }
}

/// favorites.ts favKey.
pub fn fav_key(cat: &str, name: &str) -> String {
    format!("{cat}|{name}")
}

/// mod-window.ts target: the archive an install downloads, or None for a link.
pub fn target_of(file: Option<&str>) -> Option<&str> {
    let f = file?;
    let low = f.to_lowercase();
    (low.ends_with(".vpk") || low.ends_with(".zip")).then_some(f)
}

/// sounds.ts modSounds: whether this mod's window has a sound list.
pub fn sounds_for(cat: &str, target: Option<&str>) -> bool {
    target.is_some() && SOUND_CATEGORIES.contains(&cat)
}

/// sounds.ts soundLabel: the file's name, and the folder under sounds/ it is in.
pub fn sound_label(path: &str) -> (String, String) {
    let stem = path.strip_suffix(".vsnd_c").or_else(|| path.strip_suffix(".VSND_C")).unwrap_or(path);
    let mut parts: Vec<&str> = stem.split('/').collect();
    let name = parts.pop().filter(|s| !s.is_empty()).unwrap_or(path).to_string();
    if parts.first() == Some(&"sounds") {
        parts.remove(0);
    }
    (name, parts.join("/"))
}

/// sounds.ts clock: 0:04, 3:27; nothing for a length nobody knows.
pub fn clock(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| s.is_finite() && *s > 0.) else { return String::new() };
    let s = s.round().max(1.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// install.ts packMemberName: a pack's entry is a name, or { name, style }.
pub fn pack_member_name(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Object(o) => o.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string(),
        _ => String::new(),
    }
}

/// mod-window.ts isPack.
pub fn is_pack(raw: Option<&Value>) -> bool {
    raw.is_some_and(|m| m["type"] == "pack")
}

/// The pack's members' names, as its `mods` list names them.
pub fn pack_names(raw: &Value) -> Vec<String> {
    raw["mods"].as_array().into_iter().flatten().map(pack_member_name).filter(|n| !n.is_empty()).collect()
}

/// mod-window.ts LINK_LABEL: what a link button is called.
pub fn link_label(kind: &str) -> String {
    match kind {
        "preview" => L!("Превью"),
        "source" => L!("Источник"),
        "author" => L!("Автор"),
        "bug" => L!("Баг"),
        "guide" => L!("Гайд"),
        "source-code" => L!("Исходники"),
        "" => L!("Ссылка"),
        other => other.to_string(),
    }
}

/// media.ts isMedia, the extensions the built-in player shows.
fn is_media(url: &str) -> bool {
    let low = url.to_lowercase();
    [".webm", ".mp4", ".png", ".webp", ".jpg", ".jpeg", ".gif"].iter().any(|e| low.ends_with(e))
}

/// mod-window.ts otherLinks: the catalog's links minus the people and the preview's own media.
/// Only whole http addresses are opened: resolveUrl's catalog-relative ones are not ported.
pub fn extra_links(raw: Option<&Value>) -> Vec<(String, String)> {
    let Some(links) = raw.and_then(|m| m["links"].as_array()) else { return vec![] };
    links
        .iter()
        .filter_map(|l| {
            let kind = l["type"].as_str().unwrap_or("");
            let url = l["url"].as_str()?;
            if CREDIT_ROLES.contains(&kind) || (kind == "preview" && is_media(url)) {
                return None;
            }
            (url.starts_with("http://") || url.starts_with("https://")).then(|| (url.to_string(), link_label(kind)))
        })
        .collect()
}

/// creator-of.ts creatorOf: the first author, how many mods the catalog credits them with in all
/// and in this category. Names match as the toolbar's author list matches them, case apart.
pub fn creator_of(card: &ModCard, catalog: &CatalogData) -> Option<(String, usize, usize)> {
    let name = card.authors.first()?.clone();
    let same = |a: &String| a.to_lowercase() == name.to_lowercase();
    let theirs = |m: &ModCard| m.authors.iter().any(&same);
    let mods = catalog.categories.iter().flat_map(|c| &c.mods).filter(|m| theirs(m)).count();
    let here = catalog.category(&card.cat_id).map(|c| c.mods.iter().filter(|m| theirs(m)).count()).unwrap_or(0);
    Some((name, mods.max(1), here.max(1)))
}

/// status.ts modStates: what the window says about the installed record, in the order to deal
/// with it. `covered` and `schema` come from the row's extras and tags (lib_data.rs, data.rs).
pub fn state_keys(enabled: bool, packed: bool, covered: bool, schema_off: bool, pre_patch: bool) -> Vec<&'static str> {
    let mut out = vec![];
    if !enabled {
        out.push("off");
        if packed {
            out.push("packed");
        }
        return out;
    }
    if packed {
        out.push("packed");
    }
    if covered {
        out.push("covered");
    }
    if schema_off {
        out.push("schema");
    }
    if pre_patch {
        out.push("prePatch");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sound_rows_are_named_and_timed() {
        assert_eq!(sound_label("sounds/weapons/axe/attack.vsnd_c"), ("attack".into(), "weapons/axe".into()));
        assert_eq!(sound_label("sounds/blip.vsnd_c"), ("blip".into(), String::new()));
        assert_eq!(clock(Some(4.2)), "0:04");
        assert_eq!(clock(Some(207.)), "3:27");
        assert_eq!(clock(None), "");
        assert_eq!(clock(Some(0.)), "");
    }

    #[test]
    fn only_archives_are_install_targets() {
        assert_eq!(target_of(Some("a/b.VPK")), Some("a/b.VPK"));
        assert_eq!(target_of(Some("x.zip")), Some("x.zip"));
        assert_eq!(target_of(Some("https://example.com")), None);
        assert_eq!(target_of(None), None);
        assert!(sounds_for("music", Some("a.vpk")));
        assert!(!sounds_for("heroes", Some("a.vpk")));
        assert!(!sounds_for("music", None));
    }

    #[test]
    fn pack_entries_carry_names_both_ways() {
        let raw = json!({ "type": "pack", "mods": ["A", { "name": " B ", "style": "x" }, "", 3] });
        assert!(is_pack(Some(&raw)));
        assert_eq!(pack_names(&raw), vec!["A".to_string(), "B".to_string()]);
        assert!(!is_pack(None));
    }

    #[test]
    fn links_leave_people_and_media_out() {
        let raw = json!({ "links": [
            { "type": "author", "url": "https://x/author" },
            { "type": "preview", "url": "https://x/clip.webm" },
            { "type": "source", "url": "https://x/src" },
            { "type": "guide", "url": "wiki/guide" },
            { "type": "", "url": "https://x" },
        ] });
        let links = extra_links(Some(&raw));
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "https://x/src");
        assert_eq!(links[1].1, L!("Ссылка"));
    }

    #[test]
    fn states_come_in_the_order_to_deal_with() {
        assert_eq!(state_keys(false, true, true, true, true), vec!["off", "packed"]);
        assert_eq!(state_keys(true, true, true, true, true), vec!["packed", "covered", "schema", "prePatch"]);
        assert_eq!(state_keys(true, false, false, false, false), Vec::<&str>::new());
    }
}
