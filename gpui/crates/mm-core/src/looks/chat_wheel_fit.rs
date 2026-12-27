//! The chat wheel's phrases of a mod, filled up with what the game has gained since.
//!
//! A mod that opens every hero's phrases ships the game's whole list of them as it was that day.
//! When a new hero comes out his phrases are not in it, and Dota does not start at all once the
//! wheel's categories, the game's or another mod's, name one: "Chat wheel category hero_chat_bex
//! references message bex_laugh that doesn't exist" (report EJX6Y8). So a pak of the app's sits
//! above the mod with the mod's own lists and, in them, the phrases only the game has. The mod's
//! pak is not touched, and after a patch this one is built again (as background_fit.rs does).

use std::collections::btree_map::{BTreeMap, Entry};
use std::collections::HashSet;
use std::path::Path;

use serde_json::{json, Value};

use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::installer::Installer;
use crate::kv::{block_bounds, children, Bounds, KvError};
use crate::library::Library;
use crate::overlays::files_of;

/// The categories name phrases, they do not make them.
const CATEGORIES: &str = "scripts/chat_wheel_categories.txt";

fn is_list(path: &str) -> bool {
    path.starts_with("scripts/chat_wheel") && path.ends_with(".txt") && path != CATEGORIES
}

/// A phrase: a block with values of its own, where a hero's group holds blocks only.
fn is_phrase(text: &[u8], body: Bounds) -> Result<bool, KvError> {
    Ok(children(text, body)?.iter().any(|c| !c.is_block()))
}

fn names(text: &[u8], body: Bounds, out: &mut HashSet<Vec<u8>>) -> Result<(), KvError> {
    for c in children(text, body)?.iter() {
        let Some(inner) = c.body else { continue };
        if is_phrase(text, inner)? {
            out.insert(c.key.to_ascii_lowercase());
        } else {
            names(text, inner, out)?;
        }
    }
    Ok(())
}

/// The phrases of the game's block that `have` lacks. Those whose group the mod has go to `into`,
/// before that group's closing brace; the rest are answered, each in its group.
fn lacking(
    game: &[u8],
    body: Bounds,
    theirs: Option<(&[u8], Bounds)>,
    have: &HashSet<Vec<u8>>,
    into: &mut Vec<(usize, Vec<u8>)>,
) -> Result<Vec<u8>, KvError> {
    let mut out = Vec::new();
    for c in children(game, body)?.iter() {
        let Some(inner) = c.body else { continue };
        if is_phrase(game, inner)? {
            if !have.contains(&c.key.to_ascii_lowercase()) {
                out.extend_from_slice(&game[c.start..c.end]);
                out.push(b'\n');
            }
            continue;
        }
        let same = match theirs {
            Some((text, b)) => children(text, b)?
                .iter()
                .find(|t| t.is_block() && t.key.eq_ignore_ascii_case(c.key))
                .and_then(|t| t.body)
                .map(|b| (text, b)),
            None => None,
        };
        let more = lacking(game, inner, same, have, into)?;
        if !more.is_empty() {
            out.push(b'"');
            out.extend_from_slice(c.key);
            out.extend_from_slice(b"\"\n{\n");
            out.extend_from_slice(&more);
            out.extend_from_slice(b"}\n");
        }
    }
    match theirs {
        Some((_, b)) if !out.is_empty() => {
            into.push((b.1 - 1, std::mem::take(&mut out)));
            Ok(out)
        }
        _ => Ok(out),
    }
}

fn root(text: &[u8]) -> Result<Bounds, KvError> {
    block_bounds(text, 0)
}

/// The mod's list with the game's missing phrases in it; None when it has them all.
fn filled(theirs: &[u8], game: &[u8]) -> Result<Option<Vec<u8>>, KvError> {
    let theirs = theirs.strip_prefix(b"\xef\xbb\xbf").unwrap_or(theirs);
    let game = game.strip_prefix(b"\xef\xbb\xbf").unwrap_or(game);
    let (t, g) = (root(theirs)?, root(game)?);
    let (mut have, mut into) = (HashSet::new(), Vec::new());
    names(theirs, t, &mut have)?;
    lacking(game, g, Some((theirs, t)), &have, &mut into)?;
    if into.is_empty() {
        return Ok(None);
    }
    into.sort_by_key(|i| std::cmp::Reverse(i.0));
    let mut out = theirs.to_vec();
    for (at, text) in into {
        out.splice(at..at, [b"\n".as_slice(), &text].concat());
    }
    Ok(Some(out))
}

fn is_fit(r: &Value) -> bool {
    r.get("generated").is_some_and(|g| g.get("chatWheelFit").is_some())
}

/// Every phrase list a switched-on mod brings, from the first in the load order that has it: the
/// copy the game reads.
fn in_force(inst: &Installer, lib: &Library) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let lang = inst.lang_folder()?;
    let mut paks: Vec<(u32, String)> = lib
        .list()
        .iter()
        .filter(|r| r.get("enabled") != Some(&Value::Bool(false)) && !is_fit(r))
        .filter_map(|r| {
            let rel = files_of(r.get("files").unwrap_or(&Value::Null))
                .into_iter()
                .find(|f| f.root == "lang" && f.rel_path.to_lowercase().ends_with("_dir.vpk"))?
                .rel_path;
            Some((inst.slot_number(r)?, rel))
        })
        .collect();
    paks.sort_by_key(|p| p.0);
    let mut out = BTreeMap::new();
    for (_, rel) in paks {
        // a pak that cannot be read is not the one in force either
        let Ok(ix) = crate::vpk_shared::shared_index(&lang.join(&rel)) else { continue };
        for p in ix.paths().filter(|p| is_list(&p.to_lowercase())) {
            if let (Entry::Vacant(free), Ok(Some(data))) = (out.entry(p.to_lowercase()), ix.read(p)) {
                free.insert(data);
            }
        }
    }
    Ok(out)
}

/// Bring the app's pak in step with the mods and the game; taken away when no mod's list lacks
/// anything. True when something changed on disk.
pub fn sync(inst: &Installer, lib: &mut Library, game: &Path, log: &mut dyn FnMut(String)) -> Result<bool, String> {
    let io = |e: std::io::Error| e.to_string();
    let old = lib.list().iter().find(|r| is_fit(r)).cloned();
    // switched off by the player: left alone, off
    if old.as_ref().is_some_and(|r| r.get("enabled") == Some(&Value::Bool(false))) {
        return Ok(false);
    }
    let lists = in_force(inst, lib)?;
    let mut entries: Vec<crate::vpk::Entry> = Vec::new();
    if !lists.is_empty() {
        let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        for (path, theirs) in &lists {
            let Some(ours) = ix.read(path).map_err(|e| e.to_string())? else { continue };
            match filled(theirs, &ours) {
                Ok(Some(text)) => entries.push(crate::vpk::entry_at(path, text.into())),
                Ok(None) => {}
                Err(e) => log(format!("chat wheel: {path} of a mod left as it is: {e}")),
            }
        }
    }
    if entries.is_empty() {
        let Some(old) = old else { return Ok(false) };
        let id = old.get("id").map(crate::js::string);
        inst.remove(&files_of(old.get("files").unwrap_or(&Value::Null)), id.as_deref(), true)?;
        lib.remove_record(&old["id"], None).map_err(io)?;
        return Ok(true);
    }
    let paths: Vec<String> = entries.iter().map(|e| e.path().to_string()).collect();
    let vpk = crate::vpk::build(&entries);
    let same = old.as_ref().is_some_and(|r| {
        files_of(r.get("files").unwrap_or(&Value::Null))
            .first()
            .and_then(|f| inst.lang_file_on_disk(&f.rel_path).ok())
            .is_some_and(|p| std::fs::read(p).is_ok_and(|on_disk| on_disk == vpk))
    });
    let g = json!({ "chatWheelFit": true });
    let rec = match old {
        // a record stamped by an older version of the app gets the current stamp (background_fit.rs)
        Some(old) if same && old.get("generated").is_some_and(crate::generated_pak::is_current) => old,
        Some(old) if same => lib.update(&old["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null),
        Some(old) => {
            let files = swap_pak(inst, &old, &vpk, false)?;
            let fields = json!({ "files": files_json(&files), "generated": g });
            lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null)
        }
        None => {
            let files = write_pak(inst, &vpk)?;
            let new = json!({
                "name": crate::i18n::t("Фразы колеса чата под текущий патч", &[]), "categoryId": "other",
                "styleLabel": null, "fileRef": null, "preview": null, "files": files_json(&files),
            });
            let made = lib.add(&new, None).map_err(io)?;
            lib.update(&made["id"], &json!({ "generated": g }), None).map_err(io)?.unwrap_or(Value::Null)
        }
    };
    // the first copy of a file wins: before every mod it was built over
    let was = inst.slot_number(&rec);
    let ahead = crate::ability_icons_service::AbilityIconsService::move_ahead;
    let rec = ahead(inst, lib, rec, &paths, &|_| true, log)?;
    Ok(!same || inst.slot_number(&rec) != was)
}

#[cfg(test)]
#[path = "chat_wheel_fit_tests.rs"]
mod tests;
