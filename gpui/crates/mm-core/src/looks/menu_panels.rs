//! The main menu's event panels, each shown or hidden: the tiles of the right column and, over a
//! background of one's own, the current event's art and its block of buttons.
//!
//! Nothing here names a tile: the list is read from the game's `frontpage_contents` layout, each
//! tile titled by the first string its own layout shows, so a tile Valve removes is gone from the
//! list and a new one is in it. The event is the one a tile's layout (`front_page_cell_<event>`)
//! names and that has a background of its own (`events/<event>/background_<event>`).
//!
//! The event's switches: the game's main layout forces the event's background, and a background mod
//! forces its own. With either switch on, the event's is forced; with its art off the mod's movie
//! goes into the event's layout, under its block of buttons; with both off the menu shows the mod's.
//!
//! The pak starts every file from the copy in force: a mod's if one replaces it, else the game's, so
//! mods of other parts of the interface are not touched. A copy that cannot be read is left alone.

use std::path::Path;

use serde_json::{json, Value};

use crate::generated_pak::{file_in_force, files_json, swap_pak, write_pak};
use crate::installer::Installer;
use crate::kv3::Node;
use crate::library::Library;
use crate::menu_background::{at_mut, children, movie_panels, panels, rewrite, set_attribute, Look, Read};
use crate::overlays::files_of;
use crate::vpk::Entry;

const CONTENTS: &str = "panorama/layout/frontpage_contents.vxml_c";
const HOME: &str = "panorama/layout/dashboard_page_home.vxml_c";
const DASHBOARD: &str = crate::menu_background::DASHBOARD;
const MANAGER: &str = crate::menu_background::MANAGER;
const FORCE: &str = "override-background";
/// The background a movie mod, and the app's own, show.
const MOVIE_BACKGROUND: &str = "DOTADashboardBackgroundLastMatch";
const TILE: &str = "CustomLayoutPanel";
/// The event's own two switches, beside the tiles' keys.
pub const ART: &str = "event:art";
pub const BLOCK: &str = "event:block";

/// A thing of the main menu that can be hidden. `kind`: "tile", "art" or "block".
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: String,
    pub kind: &'static str,
    pub title: String,
}

struct Tile {
    item: Item,
    layout: String,
}

struct Event {
    layout: String,
    /// the background the game's main layout forces, which is this layout's own panel
    panel: String,
}

fn text(n: &Node, k: &str) -> Option<String> {
    n.get(k).and_then(Node::as_str).map(str::to_string)
}

/// A panel's children, whether stored as one `child` or a list.
fn kids(n: &Node) -> Vec<&Node> {
    match n.get("vecChildren").map(|v| &v.value) {
        Some(crate::kv3::Value::Array { items, .. }) => items.iter().collect(),
        _ => n.get("child").into_iter().collect(),
    }
}

fn attr(panel: &Node, name: &str) -> Option<String> {
    kids(panel)
        .into_iter()
        .find(|c| text(c, "eType").as_deref() == Some("PANEL_ATTRIBUTE") && text(c, "name").as_deref() == Some(name))
        .and_then(|c| c.get("child"))
        .and_then(|v| text(v, "name"))
}

/// Every panel of the tree with its attribute `name`, in order.
fn attributes<'a>(n: &'a Node, name: &str, out: &mut Vec<(&'a Node, String)>) {
    if text(n, "eType").as_deref() == Some("PANEL") {
        if let Some(v) = attr(n, name) {
            out.push((n, v));
        }
    }
    match &n.value {
        crate::kv3::Value::Object(m) => m.values().for_each(|v| attributes(v, name, out)),
        crate::kv3::Value::Array { items, .. } => items.iter().for_each(|v| attributes(v, name, out)),
        _ => {}
    }
}

fn block(file: &[u8]) -> Result<crate::kv3::Block, String> {
    let laco = crate::resource::data(file, "LaCo", 0).map_err(|e| e.0)?;
    crate::kv3::read(laco).map_err(|e| e.0)
}

fn tree(file: &[u8]) -> Result<Node, String> {
    Ok(block(file)?.root)
}

/// A token's words in the game's localization file.
fn localized(table: &str, token: &str) -> Option<String> {
    let want = format!("\"{}\"", token.trim_start_matches('#').to_ascii_lowercase());
    table.lines().find_map(|l| {
        let l = l.trim_start();
        let head = l.get(..want.len())?;
        (head.to_ascii_lowercase() == want).then(|| l[want.len()..].split('"').nth(1).map(str::to_string))?
    })
}

/// `s2r://panorama/layout/x.vxml` as pak01 has it.
fn compiled(src: &str) -> String {
    let path = src.trim_start_matches("s2r://").to_ascii_lowercase();
    format!("{}_c", path.trim_end_matches("_c"))
}

/// The words a tile is known by: its title string if it has one, else the first it shows that is
/// whole without the game's own values.
fn title_of(found: &[(&Node, String)], table: &str) -> Option<String> {
    let words = |title_only: bool| {
        found
            .iter()
            .filter(|(_, v)| v.starts_with('#') && (!title_only || v.to_ascii_lowercase().contains("title")))
            .find_map(|(_, v)| localized(table, v).filter(|w| !w.contains('{')))
    };
    words(true).or_else(|| words(false))
}

/// A tile's key, the layout it shows and that layout's name.
fn tile_of(panel: &Node) -> Option<(String, String, String)> {
    let layout = compiled(&attr(panel, "layout")?);
    let stem = layout.rsplit('/').next().unwrap_or(&layout).trim_end_matches(".vxml_c").to_string();
    let key = format!("tile:{}", attr(panel, "id").unwrap_or_else(|| stem.clone()));
    Some((key, layout, stem))
}

fn tiles(read: Read, table: &str) -> Result<Vec<Tile>, String> {
    let Some(file) = read(CONTENTS)? else { return Ok(Vec::new()) };
    let root = tree(&file)?;
    let mut out = Vec::new();
    for path in &panels(&root, TILE) {
        let mut node = &root;
        for &i in path {
            node = match &node.value {
                crate::kv3::Value::Object(m) => m.get_index(i).expect("a path walk found").1,
                crate::kv3::Value::Array { items, .. } => &items[i],
                _ => unreachable!("a path walk found"),
            };
        }
        let Some((key, layout, stem)) = tile_of(node) else { continue };
        let title = read(&layout)?
            .and_then(|f| tree(&f).ok())
            .and_then(|t| {
                let mut found = Vec::new();
                attributes(&t, "text", &mut found);
                title_of(&found, table)
            })
            .unwrap_or_else(|| stem.clone());
        out.push(Tile { item: Item { key, kind: "tile", title }, layout });
    }
    Ok(out)
}

/// The classes of the event background's parts: its art and heroes, and its block of buttons.
const ART_CLASSES: [&str; 2] = ["ActContainer", "BackgroundSceneContainer"];
const BLOCK_CLASSES: [&str; 1] = ["ActUIContainer"];

fn has_class(classes: &str, of: &[&str]) -> bool {
    classes.split_whitespace().any(|c| of.contains(&c))
}

/// The current event's background: the game forces one, a tile names its event, and its layout
/// holds that panel with parts known here.
fn event(read: Read, tiles: &[Tile]) -> Result<Option<(Event, Vec<&'static str>)>, String> {
    let Some(main) = read(DASHBOARD)? else { return Ok(None) };
    let Some(panel) = forced(&main)? else { return Ok(None) };
    for t in tiles {
        let Some(name) = t.layout.rsplit('/').next().and_then(|n| n.strip_prefix("front_page_cell_")) else {
            continue;
        };
        let name = name.trim_end_matches(".vxml_c");
        let layout = format!("panorama/layout/events/{name}/background_{name}.vxml_c");
        let Some(file) = read(&layout)? else { continue };
        let root = tree(&file)?;
        if panels(&root, &panel).is_empty() {
            continue;
        }
        let mut found = Vec::new();
        attributes(&root, "class", &mut found);
        let mut parts = Vec::new();
        if found.iter().any(|(_, c)| has_class(c, &ART_CLASSES)) {
            parts.push(ART);
        }
        if found.iter().any(|(_, c)| has_class(c, &BLOCK_CLASSES)) {
            parts.push(BLOCK);
        }
        if !parts.is_empty() {
            return Ok(Some((Event { layout, panel }, parts)));
        }
    }
    Ok(None)
}

/// The background a layout forces on its background manager, if it does.
fn forced(file: &[u8]) -> Result<Option<String>, String> {
    let root = tree(file)?;
    let mut found = Vec::new();
    attributes(&root, FORCE, &mut found);
    Ok(found.into_iter().next().map(|(_, v)| v))
}

/// A layout with its background managers forced to `to`, or None when it already is.
fn forcing(file: &[u8], to: &str) -> Result<Option<Vec<u8>>, String> {
    if forced(file)?.as_deref() == Some(to) {
        return Ok(None);
    }
    rewrite(file, |root| {
        let found = panels(root, "DOTADashboardBackgroundManager");
        for p in found.iter().rev() {
            set_attribute(at_mut(root, p), FORCE, to);
        }
        Ok(())
    })
    .map(Some)
}

/// What the game has now that can be hidden. `table`: its localization file's text.
pub fn items(read: Read, table: &str) -> Result<Vec<Item>, String> {
    let tiles = tiles(read, table)?;
    let mut out = Vec::new();
    if let Some((_, parts)) = event(read, &tiles)? {
        for key in parts {
            let kind = if key == ART { "art" } else { "block" };
            out.push(Item { key: key.to_string(), kind, title: String::new() });
        }
    }
    out.extend(tiles.into_iter().map(|t| t.item));
    Ok(out)
}

fn collapse(panel: &mut Node) {
    set_attribute(panel, "style", "visibility: collapse;");
}

/// Collapse every panel under `root` that has one of these classes.
fn collapse_classes(root: &mut Node, of: &[&str]) {
    if text(root, "eType").as_deref() == Some("PANEL") && attr(root, "class").is_some_and(|c| has_class(&c, of)) {
        collapse(root);
        return;
    }
    match &mut root.value {
        crate::kv3::Value::Object(m) => m.values_mut().for_each(|v| collapse_classes(v, of)),
        crate::kv3::Value::Array { items, .. } => items.iter_mut().for_each(|v| collapse_classes(v, of)),
        _ => {}
    }
}

/// The home page in force with the game's right column put back, or None when it has one.
fn with_column(home: &[u8], game: &[u8]) -> Result<Option<Vec<u8>>, String> {
    if !panels(&tree(home)?, "DOTAFrontpageContents").is_empty() {
        return Ok(None);
    }
    let theirs = block(game)?;
    let mut ids = Vec::new();
    attributes(&theirs.root, "id", &mut ids);
    // its line numbers point into the game's file, and it goes into another
    let Some(column) = ids.iter().find(|(_, id)| id == "TodayPages").map(|(n, _)| theirs.detached(n)) else {
        return Ok(None);
    };
    rewrite(home, |root| {
        let page = panels(root, "DOTAHomePage").into_iter().next().ok_or("no home page panel")?;
        children(at_mut(root, &page)).push(column);
        Ok(())
    })
    .map(Some)
}

/// What the pak takes.
#[derive(Default)]
pub struct Built {
    pub entries: Vec<Entry>,
    /// files in force that could not be read, left as they are
    pub skipped: Vec<String>,
}

/// The pak's files with `hidden` (the items' keys) off. `game` reads pak01, `held` the copy in
/// force, `movie` is the background's movie when one is behind the menu.
pub fn entries(game: Read, held: Read, table: &str, hidden: &[String], movie: Option<&str>) -> Result<Built, String> {
    let get = |read: Read, f: &str| read(f)?.ok_or_else(|| crate::i18n::t("В игре нет файла {0}", &[json!(f)]));
    let off = |key: &str| hidden.iter().any(|h| h == key);
    let tiles = tiles(game, table)?;
    let mut out = Built::default();
    let put = |out: &mut Built, path: &str, made: Result<Option<Vec<u8>>, String>| match made {
        Ok(Some(data)) => out.entries.push(crate::vpk::entry_at(path, data.into())),
        Ok(None) => {}
        Err(_) => out.skipped.push(path.to_string()),
    };
    if tiles.iter().any(|t| off(&t.item.key)) {
        let made = rewrite(&get(held, CONTENTS)?, |root| {
            // the later ones first: a panel's change leaves the paths before it
            for path in panels(root, TILE).iter().rev() {
                let panel = at_mut(root, path);
                if tile_of(panel).is_some_and(|(key, ..)| off(&key)) {
                    collapse(panel);
                }
            }
            Ok(())
        });
        put(&mut out, CONTENTS, made.map(Some));
    }
    if tiles.iter().any(|t| !off(&t.item.key)) {
        let made = with_column(&get(held, HOME)?, &get(game, HOME)?);
        put(&mut out, HOME, made);
    }
    let Some((event, parts)) = event(game, &tiles)? else { return Ok(out) };
    let art = parts.contains(&ART) && !off(ART);
    let block = parts.contains(&BLOCK) && !off(BLOCK);
    let to = match (art || block, movie) {
        (true, _) => event.panel.as_str(),
        (false, Some(_)) => MOVIE_BACKGROUND,
        // nothing of one's own behind the menu: the event's, with both of its parts collapsed
        (false, None) => event.panel.as_str(),
    };
    for file in [DASHBOARD, MANAGER] {
        let made = get(held, file).and_then(|f| {
            // the game's manager forces nothing of its own: its main layout names the event's
            let left = to == event.panel && forced(&f)?.is_none();
            if left {
                Ok(None)
            } else {
                forcing(&f, to)
            }
        });
        put(&mut out, file, made);
    }
    if to == event.panel && !(art && block) {
        let made = rewrite(&get(held, &event.layout)?, |root| {
            if !art {
                collapse_classes(root, &ART_CLASSES);
            }
            if !block {
                collapse_classes(root, &BLOCK_CLASSES);
            }
            // the movie behind the block, where the art was
            if let (false, Some(movie)) = (art, movie) {
                let path = panels(root, &event.panel).into_iter().next().ok_or("no event panel")?;
                let panel = at_mut(root, &path);
                let made = movie_panels(Look { dim: 0.0, blur: 0.0 }, panel, movie);
                let list = children(panel);
                let at = list.iter().position(|c| text(c, "eType").as_deref() == Some("PANEL")).unwrap_or(list.len());
                list.splice(at..at, made);
            }
            Ok(())
        });
        put(&mut out, &event.layout, made.map(Some));
    }
    Ok(out)
}

fn mine(lib: &Library) -> Option<Value> {
    lib.list()
        .iter()
        .find(|r| r.get("generated").and_then(|g| g.get("menuPanels")).is_some_and(Value::is_array))
        .cloned()
}

fn hidden_of(rec: &Value) -> Vec<String> {
    rec.pointer("/generated/menuPanels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// The service the menupanels:* channels call.
pub struct MenuPanels<'a> {
    pub game: &'a Path,
    /// "russian" or "english": the language the tiles are titled in
    pub lang: &'a str,
}

impl MenuPanels<'_> {
    fn pak01(&self) -> Result<std::sync::Arc<crate::vpk::Index>, String> {
        crate::vpk_shared::shared_index(&self.game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())
    }

    /// The game's words in this language: `dota_<lang>` first, then the files events keep their own in.
    fn table(&self, ix: &crate::vpk::Index) -> Result<String, String> {
        let end = format!("_{}.txt", self.lang);
        let mut files: Vec<String> = ix
            .paths()
            .filter(|p| p.starts_with("resource/localization/") && p.ends_with(&end))
            .map(str::to_string)
            .collect();
        files.sort_by_key(|p| (!p.ends_with(&format!("/dota{end}")), p.clone()));
        let mut out = String::new();
        for f in files {
            let data = ix.read(&f).map_err(|e| e.to_string())?.unwrap_or_default();
            out.push_str(&String::from_utf8_lossy(&data));
            out.push('\n');
        }
        Ok(out)
    }

    /// What the window shows: each thing the game has, and whether it is shown.
    pub fn state(&self, inst: &Installer, lib: &Library) -> Result<Value, String> {
        let rec = mine(lib);
        // with no pick yet, a movie behind the menu already keeps the event's parts away
        let hidden = rec.as_ref().map(hidden_of).unwrap_or_else(|| {
            crate::background_fit::movie_in_force(inst, lib).map_or_else(Vec::new, |_| vec![ART.into(), BLOCK.into()])
        });
        let ix = self.pak01()?;
        let game = |p: &str| ix.read(p).map_err(|e| e.to_string());
        let list = items(&game, &self.table(&ix)?)?;
        Ok(json!({
            "installed": rec.is_some_and(|r| r.get("enabled") != Some(&Value::Bool(false))),
            "items": list
                .iter()
                .map(|i| json!({ "key": i.key, "kind": i.kind, "title": i.title, "shown": !hidden.contains(&i.key) }))
                .collect::<Vec<_>>(),
        }))
    }

    /// The pak's files over the mods as they are now, and which mods' copies they started from.
    fn build(&self, inst: &Installer, lib: &Library, hidden: &[String]) -> Result<(Built, Vec<Value>), String> {
        let ix = self.pak01()?;
        let game = |p: &str| ix.read(p).map_err(|e| e.to_string());
        let own = mine(lib).and_then(|r| r.get("id").map(crate::js::string));
        let lang = inst.lang_folder()?;
        let sources = std::cell::RefCell::new(Vec::new());
        let held = |p: &str| -> Result<Option<Vec<u8>>, String> {
            let got = file_in_force(self.game, &lang, lib.list(), own.as_deref(), p, &|_| true, &mut |_| {})?;
            Ok(got.map(|(data, from)| {
                sources.borrow_mut().extend(from);
                data
            }))
        };
        let movie = crate::background_fit::movie_in_force(inst, lib);
        let built = entries(&game, &held, &self.table(&ix)?, hidden, movie.as_deref())?;
        Ok((built, sources.into_inner()))
    }

    /// Build the pak with `hidden` off and put it above the mods it started from; with nothing to
    /// change, the record goes. Answers the record, or null.
    pub fn install(
        &self,
        inst: &Installer,
        lib: &mut Library,
        hidden: &[String],
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let (built, sources) = self.build(inst, lib, hidden)?;
        for file in &built.skipped {
            log(format!("menu panels: {file} of a mod could not be read, left as it is"));
        }
        let io = |e: std::io::Error| e.to_string();
        let old = mine(lib);
        if built.entries.is_empty() && hidden.is_empty() {
            if let Some(old) = old {
                let id = old.get("id").map(crate::js::string);
                inst.remove(&files_of(&old), id.as_deref(), true)?;
                lib.remove_record(&old["id"], None).map_err(io)?;
            }
            return Ok(Value::Null);
        }
        let vpk = crate::vpk::build(&built.entries);
        let g = json!({ "menuPanels": hidden });
        if let Some(old) = old.as_ref().filter(|r| Self::holds(inst, r, hidden, &vpk)) {
            return Self::above(inst, lib, old, &sources);
        }
        let rec = if let Some(old) = old {
            let files = swap_pak(inst, &old, &vpk, false)?;
            let fields = json!({ "files": files_json(&files), "generated": g, "enabled": true });
            lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null)
        } else {
            let files = write_pak(inst, &vpk)?;
            let new = json!({
                "name": crate::i18n::t("Плашки главного меню", &[]), "categoryId": "backgrounds",
                "styleLabel": null, "fileRef": null, "preview": null, "files": files_json(&files),
            });
            let made = lib.add(&new, None).map_err(io)?;
            lib.update(&made["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null)
        };
        Self::above(inst, lib, &rec, &sources)
    }

    /// Whether the record already is this build.
    fn holds(inst: &Installer, rec: &Value, hidden: &[String], vpk: &[u8]) -> bool {
        rec.get("enabled") != Some(&Value::Bool(false))
            && hidden_of(rec) == hidden
            && files_of(rec)
                .first()
                .and_then(|f| inst.lang_file_on_disk(&f.rel_path).ok())
                .is_some_and(|p| std::fs::read(p).is_ok_and(|on_disk| on_disk == vpk))
    }

    /// The first copy of a file wins: this pak takes the slot of the earliest mod it started from
    /// that is before it.
    fn above(inst: &Installer, lib: &mut Library, rec: &Value, sources: &[Value]) -> Result<Value, String> {
        let own = inst.slot_number(rec);
        let first = sources
            .iter()
            .filter(|r| inst.slot_number(r).zip(own).is_some_and(|(theirs, ours)| theirs < ours))
            .min_by_key(|r| inst.slot_number(r));
        if let Some(other) = first {
            for (id, files) in inst.swap_slots(rec, other)? {
                lib.update(&id, &json!({ "files": files }), None).map_err(|e| e.to_string())?;
            }
        }
        let id = rec.get("id");
        Ok(lib.list().iter().find(|r| r.get("id") == id).cloned().unwrap_or(Value::Null))
    }

    /// After a Dota update: the record among `ids` built again from the new layouts; the ids built.
    pub fn rebuild(
        &self,
        inst: &Installer,
        lib: &mut Library,
        ids: &[String],
        log: &mut dyn FnMut(String),
    ) -> Vec<String> {
        let id = mine(lib).and_then(|r| r.get("id").map(crate::js::string));
        match id.filter(|id| ids.contains(id)) {
            Some(id) if self.refresh(inst, lib, log) => vec![id],
            _ => Vec::new(),
        }
    }

    /// Built again over the mods as they are now: after a mod was put on or taken off, and after a
    /// Dota update.
    pub fn refresh(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> bool {
        let Some(rec) = mine(lib).filter(|r| r.get("enabled") != Some(&Value::Bool(false))) else { return false };
        match self.install(inst, lib, &hidden_of(&rec), log) {
            Ok(_) => true,
            Err(e) => {
                log(format!("menu panels: could not build again: {e}"));
                false
            }
        }
    }
}

#[cfg(test)]
#[path = "menu_panels_tests.rs"]
mod tests;
