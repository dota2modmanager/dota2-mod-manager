//! What My mods' rows and pill windows read off `mods:list` beyond the row itself
//! (renderer/library/types.ts, views/library/delisted.ts, core/terrain-age.ts): who covers a row,
//! what a patch touched, the items switched off in a pack, and whether a terrain can be fixed.
//! The state of the five pill/picker windows lives here too, in one enum the Shell draws as a layer.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::studio::StudioTool;
use super::studio_arcana::set_static;
use crate::data::CatalogData;

/// types.ts Cover: a mod (or foreign file) that wins files from this row.
#[derive(Clone, Default)]
pub struct Cover {
    pub key: Option<String>,
    pub name: String,
    pub files: u64,
    pub paths: Vec<String>,
}

/// types.ts prePatch: what a Dota update changed or removed of the mod's files.
#[derive(Clone, Default)]
pub struct PrePatch {
    pub since: Option<String>,
    pub changed: u64,
    pub removed: u64,
    pub changed_paths: Vec<String>,
    pub removed_paths: Vec<String>,
}

/// Which window built a mod of the app's own, and for whom (`record.generated`).
#[derive(Clone, Debug, PartialEq)]
pub enum BuiltBy {
    /// an item's own colour: the set and the colour on now
    Arcana(&'static str, Option<[u8; 3]>),
    /// a hero recoloured by part
    Paint(String),
    Sounds(String),
    Icons(String),
    ItemIcons,
    /// a window with one thing to set
    Tool(StudioTool),
}

/// record-actions.ts menuFor, the conditions on `gen`. The map's looks have no window here yet.
pub fn built_by(g: &Value) -> Option<BuiltBy> {
    let word = |k: &str| g[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let rgb = |i: usize| g["color"].get(i)?.as_u64().and_then(|n| u8::try_from(n).ok());
    if let Some(set) = word("set").and_then(|s| set_static(&s)) {
        return Some(BuiltBy::Arcana(set, rgb(0).zip(rgb(1)).zip(rgb(2)).map(|((r, g), b)| [r, g, b])));
    }
    if let Some(hero) = word("paint") {
        return Some(BuiltBy::Paint(hero));
    }
    if let Some(hero) = word("sounds") {
        return Some(BuiltBy::Sounds(hero));
    }
    if let Some(hero) = word("abilityIcons") {
        return Some(BuiltBy::Icons(hero));
    }
    if g["itemIcons"].is_object() {
        return Some(BuiltBy::ItemIcons);
    }
    let tool = if word("background").is_some() {
        StudioTool::Background
    } else if g["hud"].is_number() {
        StudioTool::Hud
    } else if g["cursor"].is_object() {
        StudioTool::Cursor
    } else if g["rank"].is_object() {
        StudioTool::Rank
    } else if g["abilityTexts"].is_object() {
        StudioTool::AbilityTexts
    } else if g["ownFont"].is_object() {
        StudioTool::Font
    } else {
        crate::Shell::map_tool_of(g)?
    };
    Some(BuiltBy::Tool(tool))
}

/// The extras of one installed record, parsed once per `mods:list`.
#[derive(Clone, Default)]
pub struct RecExtra {
    pub covered_by: Vec<Cover>,
    pub pre_patch: Option<PrePatch>,
    pub stale_map: bool,
    /// record.partsOff: how many items are switched off inside the pack
    pub parts_off: usize,
    pub file_ref: Option<String>,
    /// raw `preview` field from `mods:list`, passed back to `mods:install` on reinstallStuck
    pub preview: Option<String>,
    /// generated.map as a list of names ("Своя карта"); None for a word or no map
    pub generated_map: Option<Vec<String>>,
    /// the window that built the mod, when it is one of the app's own
    pub built_by: Option<BuiltBy>,
    /// it stands and is switched on
    pub on: bool,
    /// part of "Своя карта": the map itself, or a set of its trees or towers
    pub of_map: bool,
    /// an effect out of the effects editor
    pub of_effect: bool,
}

fn covers(v: &Value) -> Vec<Cover> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|c| Cover {
            key: c["key"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
            name: c["name"].as_str().unwrap_or("").to_string(),
            files: c["files"].as_u64().unwrap_or(0),
            paths: c["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect(),
        })
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect()
}

/// Parse one record's extras out of its `mods:list` JSON.
pub fn parse_extra(m: &Value) -> RecExtra {
    let pp = &m["prePatch"];
    let pre_patch = pp.is_object().then(|| PrePatch {
        since: pp["since"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        changed: pp["changed"].as_u64().unwrap_or(0),
        removed: pp["removed"].as_u64().unwrap_or(0),
        changed_paths: strings(&pp["changedPaths"]),
        removed_paths: strings(&pp["removedPaths"]),
    });
    // generated.map is a list of names for "Своя карта", a word for a MapLooks record
    let generated_map = m["generated"]["map"].as_array().map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect());
    RecExtra {
        covered_by: covers(&m["coveredBy"]),
        pre_patch,
        stale_map: m["staleMap"] == true,
        parts_off: m["partsOff"].as_array().map_or(0, Vec::len),
        file_ref: m["fileRef"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        preview: m["preview"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        generated_map,
        built_by: built_by(&m["generated"]),
        on: m["enabled"] != false,
        of_map: m["generated"]["map"].is_array() || matches!(m["generated"]["map"].as_str(), Some("trees" | "towers")),
        of_effect: m["generated"]["effect"].as_str().is_some_and(|e| !e.is_empty()),
    }
}

/// delisted.ts isDelisted / catalog/mods.ts delistedFrom: the catalog no longer lists the mod.
/// A pack, an http ref, or a category the catalog does not carry is never delisted.
pub fn delisted_from(files: &HashSet<String>, names: &HashSet<String>, name: &str, file_ref: Option<&str>, pack: bool) -> bool {
    let Some(ref_) = file_ref else { return false };
    if pack || ref_.starts_with("http://") || ref_.starts_with("https://") || files.is_empty() {
        return false;
    }
    !files.contains(ref_) && !names.contains(&name.to_lowercase())
}

/// Whether the catalog this window holds still lists the record (delisted.ts isDelisted).
pub fn is_delisted(catalog: &CatalogData, category_id: &str, name: &str, file_ref: Option<&str>, pack: bool) -> bool {
    let Some(cat) = catalog.category(category_id) else { return false };
    let mut files = HashSet::new();
    let mut names = HashSet::new();
    for m in &cat.mods {
        names.insert(m.name.to_lowercase());
        if let Some(f) = &m.file {
            files.insert(f.clone());
        }
        for s in &m.styles {
            if let Some(f) = &s.file {
                files.insert(f.clone());
            }
        }
    }
    delisted_from(&files, &names, name, file_ref, pack)
}

/// core/terrain-age.ts Ages: the catalog's answer per archive name.
#[derive(Clone, Default)]
pub struct Ages {
    pub ages: HashMap<String, f64>,
    pub stale: HashMap<String, bool>,
}

impl Ages {
    pub fn from(v: &Value) -> Self {
        Ages {
            ages: v["ages"].as_object().into_iter().flatten().filter_map(|(k, n)| Some((k.clone(), n.as_f64()?))).collect(),
            stale: v["stale"].as_object().into_iter().flatten().filter_map(|(k, b)| Some((k.clone(), b.as_bool()?))).collect(),
        }
    }
}

/// core/terrain-age.ts StaleFix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StaleFix {
    Update,
    Rebuild,
    None,
    Awaiting,
    NotStale,
}

impl StaleFix {
    /// Whether a fix is on offer (the pill and the menu item open the window only then).
    pub fn actionable(self) -> bool {
        matches!(self, StaleFix::Update | StaleFix::Rebuild)
    }
}

const CATALOG_BASE: &str = "base:catalog:";

/// core/terrain-age.ts staleFixOf: what can be done about a stale whole-map terrain.
pub fn stale_fix_of(stale_map: bool, category_id: &str, file_ref: Option<&str>, generated_map: Option<&Vec<String>>, ages: Option<&Ages>) -> StaleFix {
    if !stale_map {
        return StaleFix::NotStale;
    }
    let own = generated_map.is_some();
    let zip = file_ref.is_some_and(|f| f.to_lowercase().ends_with(".zip"));
    if !own && (category_id != "terrains" || !zip) {
        return StaleFix::NotStale;
    }
    // one's own map on a catalog base names that base; a catalog terrain is its own file
    let file: Option<String> = match generated_map {
        Some(names) => names.iter().find_map(|n| n.strip_prefix(CATALOG_BASE).map(str::to_string)),
        None => file_ref.map(str::to_string),
    };
    // one's own map on the game's map needs no news from the catalog: a rebuild fixes it
    if own && file.is_none() {
        return StaleFix::Rebuild;
    }
    let Some(ages) = ages else { return StaleFix::Awaiting };
    let key = file.unwrap_or_default();
    if ages.stale.get(&key).copied().unwrap_or(false) {
        return StaleFix::None;
    }
    if ages.ages.contains_key(&key) {
        return if own { StaleFix::Rebuild } else { StaleFix::Update };
    }
    if own { StaleFix::Rebuild } else { StaleFix::None }
}

/// core/terrain-age.ts staleTerrainText: what the stale pill says, per the fix on offer.
pub fn stale_terrain_text(fix: StaleFix) -> String {
    match fix {
        StaleFix::Update => crate::L!("Автор выложил сборку для новой карты. Открой метку, чтобы обновить ландшафт."),
        StaleFix::Rebuild => crate::L!("Карту можно пересобрать под новую. Открой метку, чтобы пересобрать с теми же настройками."),
        StaleFix::None => crate::L!("Новой сборки пока нет: автор не обновил ландшафт под новую карту. Он остаётся выключенным."),
        _ => crate::L!("Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит."),
    }
}

// ---- the five windows' state -------------------------------------------------------------------

/// mod-parts.ts: the pack's items with their switches. `off` holds the keys unticked now.
pub struct PartsDialog {
    pub id: String,
    pub name: String,
    pub parts: Vec<Value>,
    pub off: HashSet<String>,
    pub busy: bool,
}

/// pick-mods.ts: the standalone mods to put into a pack, and which are ticked.
pub struct PickDialog {
    /// the pack the mods go into; None makes a new one of them
    pub id: Option<String>,
    pub title: String,
    pub ok: String,
    pub candidates: Vec<(String, String, String)>,
    pub sel: HashSet<String>,
}

/// covers.ts: who covers a row, and the load-order index a move button targets.
pub struct CoversDialog {
    pub key: String,
    pub name: String,
    pub covers: Vec<Cover>,
    /// per cover, the index to move this row to (None when it has no place)
    pub targets: Vec<Option<usize>>,
    /// which cover's file list is unfolded
    pub open: HashSet<usize>,
}

/// pre-patch.ts: what a patch touched, and the choice on offer.
pub struct PrePatchDialog {
    pub id: String,
    pub name: String,
    pub patch: PrePatch,
    pub update_available: bool,
    pub enabled: bool,
    pub open_changed: bool,
    pub open_removed: bool,
}

/// stale-map.ts: a terrain the new map left behind, with its one fix.
pub struct StaleMapDialog {
    pub id: String,
    pub name: String,
    pub fix: StaleFix,
}

/// The one window open over My mods, if any.
pub enum LibOverlay {
    /// one thing out of a preset, large (preset_look.rs)
    Inside(super::preset_inside::InsideItem),
    Parts(PartsDialog),
    Pick(PickDialog),
    Covers(CoversDialog),
    PrePatch(PrePatchDialog),
    StaleMap(StaleMapDialog),
}

impl super::my_mods::LibraryState {
    /// Read the rows' extras once per `mods:list`: who covers each, what a patch touched, the items
    /// switched off in a pack, and a foreign file's covers (views/library/state.ts, build.ts).
    pub fn note_list(&mut self, v: &Value) {
        self.extras = v["installed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| Some((m["id"].as_str()?.to_string(), parse_extra(m))))
            .collect();
        self.ext_covers = v["external"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| Some((f["key"].as_str()?.to_string(), covers(&f["coveredBy"]))))
            .collect();
        // lib_thumbs.rs: what each tile's picture is chosen from, and a new look at the patch
        self.thumb_src.clear();
        self.thumb_cache.clear();
        self.banners_asked = false;
        for m in v["installed"].as_array().into_iter().flatten() {
            let Some(id) = m["id"].as_str() else { continue };
            self.thumb_src.insert(id.to_string(), super::lib_thumbs::src_of(m));
            for x in m["members"].as_array().into_iter().flatten() {
                self.thumb_src.insert(format!("{id}/{}", x["id"].as_str().unwrap_or("")), super::lib_thumbs::src_of(x));
            }
        }
        let external = || v["external"].as_array().into_iter().flatten();
        for f in external() {
            self.thumb_src.insert(format!("ext:{}", f["key"].as_str().unwrap_or("")), super::lib_thumbs::src_of(f));
        }
        // Banners.tsx adoptAll: a recognised file that is not a copy of an installed mod
        self.ext_matched = external().filter(|f| f["match"].as_array().is_some_and(|a| !a.is_empty()) && !f["duplicateOf"].is_string()).count();
        // FolderBanners.tsx verifyStuck: fonts/cursors Steam reverted with no cached archive left
        self.stuck = v["verifyStuck"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some((x["id"].as_str()?.to_string(), x["name"].as_str()?.to_string())))
            .collect();
        self.banners.rev = self.banners.rev.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extras_read_covers_patch_and_parts_off() {
        let m = json!({
            "coveredBy": [{ "key": "w1", "name": "Winner", "files": 3, "paths": ["a", "b"] }],
            "prePatch": { "since": "7.39", "changed": 2, "removed": 1, "changedPaths": ["c"], "removedPaths": ["r"] },
            "staleMap": true, "partsOff": ["k1", "k2"], "fileRef": "LowPoly.zip",
            "generated": { "map": ["base:catalog:LowPoly.zip", "weather:snow"] }
        });
        let e = parse_extra(&m);
        assert_eq!(e.covered_by.len(), 1);
        assert_eq!(e.covered_by[0].files, 3);
        assert_eq!(e.covered_by[0].key.as_deref(), Some("w1"));
        assert_eq!(e.pre_patch.as_ref().unwrap().changed, 2);
        assert_eq!(e.pre_patch.as_ref().unwrap().since.as_deref(), Some("7.39"));
        assert_eq!(e.parts_off, 2);
        assert!(e.stale_map);
        assert_eq!(e.generated_map.as_ref().unwrap().len(), 2);
        // a word map is not one's own list
        assert!(parse_extra(&json!({ "generated": { "map": "trees" } })).generated_map.is_none());
    }

    #[test]
    fn delisted_needs_a_ref_and_an_absent_file_and_name() {
        let files: HashSet<String> = ["Other.zip".to_string()].into_iter().collect();
        let names: HashSet<String> = ["other mod".to_string()].into_iter().collect();
        assert!(delisted_from(&files, &names, "Gone", Some("Gone.zip"), false));
        // still listed by file or by name
        assert!(!delisted_from(&files, &names, "Other Mod", Some("Gone.zip"), false));
        assert!(!delisted_from(&files, &names, "Gone", Some("Other.zip"), false));
        // a pack, an http ref, no ref, or an empty catalog is never delisted
        assert!(!delisted_from(&files, &names, "Gone", Some("Gone.zip"), true));
        assert!(!delisted_from(&files, &names, "Gone", Some("https://x/Gone.zip"), false));
        assert!(!delisted_from(&files, &names, "Gone", None, false));
        assert!(!delisted_from(&HashSet::new(), &names, "Gone", Some("Gone.zip"), false));
    }

    #[test]
    fn stale_fix_follows_terrain_age_ts() {
        let ages = Ages {
            ages: [("Fresh.zip".to_string(), 100.)].into_iter().collect(),
            stale: [("Old.zip".to_string(), true)].into_iter().collect(),
        };
        // a catalog terrain with a current build: update
        assert_eq!(stale_fix_of(true, "terrains", Some("Fresh.zip"), None, Some(&ages)), StaleFix::Update);
        // the catalog's current upload is still old: nothing to do
        assert_eq!(stale_fix_of(true, "terrains", Some("Old.zip"), None, Some(&ages)), StaleFix::None);
        // unknown archive, catalog terrain: no newer build on offer
        assert_eq!(stale_fix_of(true, "terrains", Some("Mystery.zip"), None, Some(&ages)), StaleFix::None);
        // before the answer arrives
        assert_eq!(stale_fix_of(true, "terrains", Some("Fresh.zip"), None, None), StaleFix::Awaiting);
        // one's own map on the game's map rebuilds without the catalog
        let own = vec!["base:game:winter".to_string()];
        assert_eq!(stale_fix_of(true, "terrains", None, Some(&own), None), StaleFix::Rebuild);
        // one's own map on a catalog base follows that base's age
        let own_base = vec!["base:catalog:Fresh.zip".to_string()];
        assert_eq!(stale_fix_of(true, "terrains", None, Some(&own_base), Some(&ages)), StaleFix::Rebuild);
        let own_old = vec!["base:catalog:Old.zip".to_string()];
        assert_eq!(stale_fix_of(true, "terrains", None, Some(&own_old), Some(&ages)), StaleFix::None);
        // not a whole-map terrain, or not stale
        assert_eq!(stale_fix_of(true, "hud", Some("Fresh.zip"), None, Some(&ages)), StaleFix::NotStale);
        assert_eq!(stale_fix_of(true, "terrains", Some("Fresh.vpk"), None, Some(&ages)), StaleFix::NotStale);
        assert_eq!(stale_fix_of(false, "terrains", Some("Fresh.zip"), None, Some(&ages)), StaleFix::NotStale);
        assert!(StaleFix::Update.actionable() && StaleFix::Rebuild.actionable());
        assert!(!StaleFix::None.actionable() && !StaleFix::Awaiting.actionable());
    }

    #[test]
    fn a_map_built_here_is_known_by_its_whole_or_its_trees() {
        let of = |m: Value| { let e = parse_extra(&m); (e.on, e.of_map, e.of_effect) };
        assert_eq!(of(serde_json::json!({ "generated": { "map": ["base:winter"] } })), (true, true, false));
        assert_eq!(of(serde_json::json!({ "generated": { "map": "trees" }, "enabled": false })), (false, true, false));
        assert_eq!(of(serde_json::json!({ "generated": { "map": "terrain" } })), (true, false, false));
        assert_eq!(of(serde_json::json!({ "generated": { "effect": "a.vpcf" } })), (true, false, true));
        assert_eq!(of(serde_json::json!({ "name": "a mod of the catalog" })), (true, false, false));
    }
}
