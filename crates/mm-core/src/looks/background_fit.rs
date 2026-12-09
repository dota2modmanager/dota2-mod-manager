//! A catalog menu background fitted to the game as it is now.
//!
//! Most of them are one shape: a movie, the last match's background showing it, and the menu told
//! to use that background. The telling is a line in the game's own layouts, which they ship as
//! copies: after a patch such a copy is of an older game (a crash risk), and a mod without
//! `dashboard.vxml` is covered by whatever the game's own now forces, the event's background. So a
//! pak of the app's sits above the mod with the game's current layouts and the mod's movie in them.
//! A play page the mod ships is the old game's too and hides what a patch put on it — the event's
//! banner — so the game's current one goes over it as well.
//! The mod's own pak is not touched, and after a patch this one is built again.

use std::path::Path;

use serde_json::{json, Value};

use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::installer::Installer;
use crate::kv3::{Node, Value as Kv};
use crate::library::Library;
use crate::menu_background::{background_layouts_for, panels, rewrite, set_attribute, Look, Read};
use crate::overlays::files_of;
use crate::vpk::Entry;

const HOME: &str = "panorama/layout/dashboard_page_home.vxml_c";
const MANAGER: &str = "panorama/layout/dashboard_background_manager.vxml_c";
const PLAY: &str = "panorama/layout/play.vxml_c";
const COLUMN: &[u8] = b"DOTAFrontpageContents";

/// A mod this can fit: its movie, whether it takes the right column off the home page, and whether
/// it ships a play page of its own.
#[derive(Debug, PartialEq)]
struct Mod {
    movie: String,
    bare_home: bool,
    old_play: bool,
}

fn layout_holds(file: &[u8], what: &[u8]) -> bool {
    crate::resource::data(file, "LaCo", 0)
        .ok()
        .and_then(|laco| crate::kv3::read(laco).ok())
        .is_some_and(|kv| holds(&kv.root, what))
}

fn holds(n: &Node, what: &[u8]) -> bool {
    match &n.value {
        Kv::Str(s) => s.as_bytes() == what,
        Kv::Object(m) => m.values().any(|v| holds(v, what)),
        Kv::Array { items, .. } => items.iter().any(|v| holds(v, what)),
        _ => false,
    }
}

/// What a pak says of itself: Some when it is a movie background that points the menu at the last
/// match's background.
fn look_at(paths: &[String], read: Read) -> Option<Mod> {
    let manager = read(MANAGER).ok().flatten()?;
    if !layout_holds(&manager, b"DOTADashboardBackgroundLastMatch") {
        return None;
    }
    let mut movies = paths.iter().filter(|p| p.ends_with(".webm"));
    let (Some(movie), None) = (movies.next(), movies.next()) else { return None };
    let bare_home = read(HOME).ok().flatten().is_some_and(|home| !layout_holds(&home, COLUMN));
    let old_play = read(PLAY).ok().flatten().is_some();
    Some(Mod { movie: movie.clone(), bare_home, old_play })
}

/// The pak's files: the game's layouts with the mod's movie, its home page without the right
/// column when the mod has none, and the game's current play page when the mod ships one of its
/// own, which after a patch is the old game's.
fn entries(game: Read, m: &Mod) -> Result<Vec<Entry>, String> {
    let mut out: Vec<Entry> = background_layouts_for(game, Look { dim: 0.0, blur: 0.0 }, &m.movie)?
        .into_iter()
        .map(|(path, data)| crate::vpk::entry_at(&path, data.into()))
        .collect();
    if m.bare_home {
        if let Some(home) = game(HOME)? {
            let bare = rewrite(&home, |root| {
                for path in panels(root, "Panel").iter().rev() {
                    let panel = crate::menu_background::at_mut(root, path);
                    if holds(panel, b"TodayPages") && !holds(panel, b"StatLine") {
                        set_attribute(panel, "style", "visibility: collapse;");
                        break;
                    }
                }
                Ok(())
            })?;
            out.push(crate::vpk::entry_at(HOME, bare.into()));
        }
    }
    // the mod's own play page is the pre-patch game's: the game's current one over it (the app's
    // pak loads first) keeps what a patch put on that page, the event's banner among it
    if m.old_play {
        if let Some(play) = game(PLAY)? {
            out.push(crate::vpk::entry_at(PLAY, play.into()));
        }
    }
    Ok(out)
}

fn mine(lib: &Library) -> Option<Value> {
    lib.list().iter().find(|r| r.get("generated").is_some_and(|g| g.get("backgroundFit").is_some())).cloned()
}

/// The background in force: the first switched-on record of the load order that has the menu's
/// background layouts, when it is a mod this fits. The player's own background (made by the app out
/// of the game's layouts) needs no fitting, and ends the search like any other shape.
fn in_force(inst: &Installer, lib: &Library) -> Option<(Value, Mod)> {
    let lang = inst.lang_folder().ok()?;
    let mut paks: Vec<(u32, &Value, String)> = lib
        .list()
        .iter()
        .filter(|r| r.get("enabled") != Some(&Value::Bool(false)))
        // the app's own paks over the menu: this one, and the panels' (menu_panels.rs)
        .filter(|r| {
            r.get("generated").is_none_or(|g| g.get("backgroundFit").is_none() && g.get("menuPanels").is_none())
        })
        .filter_map(|r| {
            let rel = files_of(r.get("files").unwrap_or(&Value::Null))
                .into_iter()
                .find(|f| f.root == "lang" && f.rel_path.to_lowercase().ends_with("_dir.vpk"))?
                .rel_path;
            Some((inst.slot_number(r)?, r, rel))
        })
        .collect();
    paks.sort_by_key(|p| p.0);
    for (_, rec, rel) in paks {
        let Ok(ix) = crate::vpk_shared::shared_index(&lang.join(&rel)) else { continue };
        if !matches!(ix.read(MANAGER), Ok(Some(_))) {
            continue;
        }
        // the first one with the file is the one the game loads
        if rec.get("generated").is_some() {
            return None;
        }
        let paths: Vec<String> = ix.paths().map(str::to_lowercase).collect();
        let read = |p: &str| ix.read(p).map_err(|e| e.to_string());
        return look_at(&paths, &read).map(|m| (rec.clone(), m));
    }
    None
}

/// The movie behind the menu now: a mod's of this shape, or the player's own background's.
pub fn movie_in_force(inst: &Installer, lib: &Library) -> Option<String> {
    let own = lib.list().iter().any(|r| {
        r.get("enabled") != Some(&Value::Bool(false))
            && r.get("generated").and_then(|g| g.get("background")).is_some_and(crate::js::truthy)
    });
    in_force(inst, lib).map(|(_, m)| m.movie).or_else(|| own.then(|| crate::menu_background::MOVIE.to_string()))
}

fn remove(inst: &Installer, lib: &mut Library, rec: &Value) -> Result<(), String> {
    let id = rec.get("id").map(crate::js::string);
    inst.remove(&files_of(rec.get("files").unwrap_or(&Value::Null)), id.as_deref(), true)?;
    lib.remove_record(&rec["id"], None).map_err(|e| e.to_string())
}

/// Bring the app's pak in step with the mods and the game: built over the background in force,
/// taken away when there is none to fit. True when something changed on disk.
pub fn sync(inst: &Installer, lib: &mut Library, game: &Path) -> Result<bool, String> {
    let old = mine(lib);
    // switched off by the player: left alone, off
    if old.as_ref().is_some_and(|r| r.get("enabled") == Some(&Value::Bool(false))) {
        return Ok(false);
    }
    let Some((source, found)) = in_force(inst, lib) else {
        let Some(old) = old else { return Ok(false) };
        remove(inst, lib, &old)?;
        return Ok(true);
    };
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    let read = |p: &str| ix.read(p).map_err(|e| e.to_string());
    let vpk = crate::vpk::build(&entries(&read, &found)?);
    let io = |e: std::io::Error| e.to_string();
    let g = json!({ "backgroundFit": source.get("id").cloned().unwrap_or(Value::Null) });
    let same = old.as_ref().is_some_and(|r| {
        files_of(r.get("files").unwrap_or(&Value::Null))
            .first()
            .and_then(|f| inst.lang_file_on_disk(&f.rel_path).ok())
            .is_some_and(|p| std::fs::read(p).is_ok_and(|on_disk| on_disk == vpk))
    });
    let rec = match old {
        Some(old) if same => {
            // the pak on disk is right, but a record stamped by an older version of the app gets
            // the current stamp only here: left out, every repair pass would rebuild it forever
            if old.get("generated").and_then(|g| g.get("v")).and_then(Value::as_u64)
                == Some(crate::generated_pak::GENERATOR_VERSION)
            {
                old
            } else {
                lib.update(&old["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null)
            }
        }
        Some(old) => {
            let files = swap_pak(inst, &old, &vpk, false)?;
            let fields = json!({ "files": files_json(&files), "generated": g });
            lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null)
        }
        None => {
            let files = write_pak(inst, &vpk)?;
            let new = json!({
                "name": crate::i18n::t("Фон меню под текущий патч", &[]), "categoryId": "backgrounds",
                "styleLabel": null, "fileRef": null, "preview": null, "files": files_json(&files),
            });
            let made = lib.add(&new, None).map_err(io)?;
            lib.update(&made["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null)
        }
    };
    // the first copy of a file wins: before the mod it was built over
    let before = inst.slot_number(&rec).zip(inst.slot_number(&source)).is_some_and(|(ours, theirs)| ours < theirs);
    if !before {
        for (id, files) in inst.swap_slots(&rec, &source)? {
            lib.update(&id, &json!({ "files": files }), None).map_err(io)?;
        }
        return Ok(true);
    }
    Ok(!same)
}

/// A record that puts a menu background in force: the player's own (generated.background), or a
/// catalog or imported mod whose pak carries the manager layout. The app's fit and panels paks and
/// the music are not a background the player chose. Only one can show: the game reads the first
/// copy of the layouts, so the others have to step aside when one is picked (as cursors do).
pub fn is_menu_background(inst: &Installer, rec: &Value) -> bool {
    if let Some(g) = rec.get("generated") {
        return g.get("background").is_some_and(crate::js::truthy);
    }
    // only these categories can hold a chosen background; reading every mod's pak would be costly
    let cat = rec.get("categoryId").and_then(Value::as_str).unwrap_or("");
    if cat != "backgrounds" && cat != "imported" {
        return false;
    }
    let Ok(lang) = inst.lang_folder() else { return false };
    let Some(rel) = files_of(rec.get("files").unwrap_or(&Value::Null))
        .into_iter()
        .find(|f| f.root == "lang" && f.rel_path.to_lowercase().ends_with("_dir.vpk"))
        .map(|f| f.rel_path)
    else {
        return false;
    };
    let Ok(ix) = crate::vpk_shared::shared_index(&lang.join(&rel)) else { return false };
    matches!(ix.read(MANAGER), Ok(Some(_)))
}

/// Switch off every menu background but one; the names of those that gave way.
pub fn disable_other_backgrounds(inst: &Installer, lib: &mut Library, except_id: Option<&Value>) -> Vec<Value> {
    let others: Vec<Value> = lib
        .list()
        .iter()
        .filter(|r| {
            r.get("id") != except_id && r.get("enabled") != Some(&Value::Bool(false)) && is_menu_background(inst, r)
        })
        .cloned()
        .collect();
    let mut off = Vec::new();
    for rec in others {
        let id = crate::js::string(&rec["id"]);
        if inst.set_enabled(&files_of(rec.get("files").unwrap_or(&Value::Null)), false, Some(&id)).is_ok()
            && lib.set_enabled(&rec["id"], false, None).is_ok()
        {
            off.push(rec.get("name").cloned().unwrap_or(Value::Null));
        }
    }
    off
}

#[cfg(test)]
#[path = "background_fit_tests.rs"]
mod tests;
