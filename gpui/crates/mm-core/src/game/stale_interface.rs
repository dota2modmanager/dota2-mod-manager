//! A catalog mod whose interface files are older than the game, put on after the patch.
//!
//! game_repair.rs carries over the mods that were on when a patch landed: it compares the game with
//! a note taken before the update. A mod installed afterwards was in no such note, and an old layout
//! of it stops Dota at start all the same ("Unable to find child ... in layout file play.xml").
//! The catalog's comparison (catalog/patch_impact.rs) knows those mods by name: uploaded before a
//! build that changed layouts or scripts they replace. It says how many, not which, so a pak loses
//! them only when the build changed as many as the mod has: then every one of them is old. A mod with
//! more of them than that is left as it is. Menu backgrounds are fitted instead of cut
//! (looks/background_fit.rs). A second pass finds nothing to take out.
//!
//! A pack keeps a copy of each mod in it and is built from those again with every switch in it, so
//! there the copies lose their old files, switched off ones too: the next switch would bring them back.

use std::path::Path;

use serde_json::{json, Value};

use crate::file_tx::FileTx;
use crate::overlays::files_of;
use crate::schema_service::Ctx;

/// What a pass did, by the mods' names.
#[derive(Debug, Default)]
pub struct Stale {
    /// the old interface files taken out, the mod still on
    pub carried: Vec<Value>,
    /// nothing was left of the mod without them
    pub off: Vec<Value>,
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// How many interface files of this record's the catalog's marks say are older than the game.
fn marked(marks: &Value, rec: &Value) -> Option<usize> {
    if text(rec, "categoryId") == "backgrounds" {
        return None;
    }
    let key = format!("{}|{}|", text(rec, "categoryId"), text(rec, "name"));
    let mark = marks.get(key).filter(|m| text(m, "level") == "layout")?;
    // a build that reached only some looks of a mod says which
    let looks = mark.get("looks").and_then(Value::as_array).filter(|l| !l.is_empty());
    let look = text(rec, "styleLabel");
    looks
        .is_none_or(|l| look.is_empty() || l.iter().any(|x| x.as_str() == Some(look)))
        .then(|| mark.get("layout").and_then(Value::as_u64).unwrap_or(0) as usize)
}

fn interface_code(path: &str) -> bool {
    path.starts_with("panorama/") && (path.ends_with(".vxml_c") || path.ends_with(".vjs_c"))
}

/// Take the old interface files out of every marked catalog mod that is on.
pub fn carry_stale(ctx: &mut Ctx, game: &Path, marks: &Value, diag: &mut dyn FnMut(String)) -> Stale {
    let mut out = Stale::default();
    if ctx.inst.master_is_off().unwrap_or(false) {
        return out;
    }
    let recs: Vec<Value> = ctx
        .lib
        .list()
        .iter()
        .filter(|r| r.get("enabled") != Some(&Value::Bool(false)))
        .filter(|r| crate::mod_update::updatable(r) && marked(marks, r).is_some())
        .cloned()
        .collect();
    for rec in recs {
        let name = rec.get("name").cloned().unwrap_or(Value::Null);
        match carry(ctx, game, &rec, marked(marks, &rec).unwrap_or(0)) {
            Ok(None) => {}
            Ok(Some(true)) => out.carried.push(name),
            Ok(Some(false)) => out.off.push(name),
            Err(e) => diag(format!("old interface files: {}: {e}", crate::js::string(&name))),
        }
    }
    let packs: Vec<Value> = ctx.lib.list().iter().filter(|r| text(r, "kind") == "pack").cloned().collect();
    for pack in packs {
        if let Err(e) = carry_pack(ctx, game, pack, marks, &mut out) {
            diag(format!("old interface files: a pack: {e}"));
        }
    }
    if !out.carried.is_empty() || !out.off.is_empty() {
        diag(format!("old interface files: taken out of {} mod(s), {} switched off", out.carried.len(), out.off.len()));
    }
    out
}

/// What is left of a pak without its old interface files. None: it has none, or more than the build
/// changed.
fn without_old(buf: &[u8], at: &Path, game: &Path, changed: usize) -> Result<Option<Vec<crate::vpk::Entry>>, String> {
    let entries = crate::vpk::read_entries(buf, at, None).map_err(|e| e.to_string())?;
    let pak01 = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    let read = |p: &str| pak01.read(p).ok().flatten();
    let old: Vec<String> = entries
        .iter()
        .map(|e| e.path().to_ascii_lowercase())
        .filter(|p| interface_code(p) && read(p).is_some())
        .collect();
    if old.is_empty() || old.len() > changed {
        return Ok(None);
    }
    Ok(Some(crate::hud_repatch::repatch_entries(entries, &old, &read).0))
}

/// The marked mods of a pack, in the copies it keeps, and the pack built again when one changed.
/// A mod with nothing else in it is switched off; its copy stays as it was.
fn carry_pack(ctx: &mut Ctx, game: &Path, mut pack: Value, marks: &Value, out: &mut Stale) -> Result<(), String> {
    let pack_id = crate::js::string(&pack["id"]);
    let mut done = Stale::default();
    for m in pack.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(changed) = marked(marks, m) else { continue };
        let file = ctx.inst.pack_member_file(&pack_id, &crate::js::string(&m["id"]));
        // a copy that cannot be read or written is passed by: the pack is built again for the others
        let Ok(buf) = std::fs::read(&file) else { continue };
        let Ok(Some(kept)) = without_old(&buf, &file, game, changed) else { continue };
        let on = m.get("enabled").is_some_and(crate::js::truthy);
        if !kept.is_empty() {
            if crate::file_tx::write_into(&crate::vpk::build(&kept), &file, None).is_err() {
                continue;
            }
            done.carried.push(m["name"].clone());
        } else if on {
            m["enabled"] = json!(false);
            done.off.push(m["name"].clone());
        }
    }
    if !done.carried.is_empty() || !done.off.is_empty() {
        crate::owner_packs::deploy_into(ctx.inst, ctx.lib, &pack)?;
        out.carried.append(&mut done.carried);
        out.off.append(&mut done.off);
    }
    Ok(())
}

/// None: the mod has no such file, or more than the build changed. Some(true): they are out and the mod stays on. Some(false):
/// there was nothing else, and the mod is off.
fn carry(ctx: &mut Ctx, game: &Path, rec: &Value, changed: usize) -> Result<Option<bool>, String> {
    let files = files_of(rec.get("files").unwrap_or(&Value::Null));
    // the pak is replaced as a whole: a mod of more than one is left as it is
    let mut dirs = files.iter().filter(|f| f.root == "lang" && f.rel_path.to_lowercase().ends_with("_dir.vpk"));
    let (Some(pak), None) = (dirs.next(), dirs.next()) else { return Ok(None) };
    let dir = ctx.inst.lang_file_on_disk(&pak.rel_path)?;
    let buf = std::fs::read(&dir).map_err(|e| e.to_string())?;
    let Some(kept) = without_old(&buf, &dir, game, changed)? else { return Ok(None) };
    let id = rec.get("id").cloned().unwrap_or(Value::Null);
    if kept.is_empty() {
        let id_text = crate::js::string(&id);
        FileTx::run(ctx.inst.journal_dir.as_deref(), ctx.inst.tx_log(), |tx| {
            ctx.inst.set_enabled(&files, false, Some(&id_text))?;
            ctx.lib.set_enabled(&id, false, Some(tx)).map_err(|e| e.to_string()).map(|_| ())
        })?;
        return Ok(Some(false));
    }
    let made = crate::generated_pak::swap_pak(ctx.inst, rec, &crate::vpk::build(&kept), false)?;
    let mut fields = json!({ "files": crate::generated_pak::files_json(&made) });
    // the catalog still knows the mod by the file it gave, or it would offer an update for ever
    if !rec.get("fpOriginal").is_some_and(crate::js::truthy) {
        if let Ok(fp) = crate::vpk::fingerprint_vpk(&buf) {
            fields["fpOriginal"] = json!(fp);
        }
    }
    ctx.lib.update(&id, &fields, None).map_err(|e| e.to_string())?;
    Ok(Some(true))
}

#[cfg(test)]
#[path = "stale_interface_tests.rs"]
mod tests;
