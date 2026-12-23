//! Putting a preset on: an own one whose mods may have gone, or a
//! received one that is still a wish list. The Presets screen and the command line both come
//! through here: the same catalog downloads, the same one-cursor rule, the table built once.
//!
//! What the app around it does is handed in: the download of a catalog mod (`Deps::fetch`, it
//! moves with the catalog), a look put on, a pack built, the progress line. Building the item
//! table and redeploying after the master switch are the caller's: the answer says which.

use std::collections::HashSet;
use std::path::Path;

use serde_json::{json, Value};

use crate::i18n::t;
use crate::installer::Installer;
use crate::js::{string, truthy};
use crate::library::Library;
use crate::preset_plan::CatalogIndex;
use crate::settings::Settings;

/// One look on in its slot: the record it is now.
pub type PickLook<'a> = dyn FnMut(&mut Library, &Value) -> Result<Option<Value>, String> + 'a;

/// What putting a preset on needs from the app around it.
pub struct Deps<'a> {
    pub inst: &'a Installer,
    pub lib: &'a mut Library,
    pub settings: Option<&'a mut Settings>,
    /// the game's own item table, for lifting the blocks out of a received mod
    pub vanilla: Option<&'a [u8]>,
    /// why looks are off right now (the remote config), or None
    pub cosmetics_blocked: Option<String>,
    /// a catalog hit downloaded and unpacked into the game: the files it became
    pub fetch: &'a mut dyn FnMut(&Value) -> Result<Vec<Value>, String>,
    /// one look on, without writing the table (`schema_cosmetics::pick_cosmetic`)
    pub pick: &'a mut PickLook<'a>,
    /// a pack's VPK rebuilt
    pub deploy_pack: &'a mut dyn FnMut(&mut Library, &Value),
    pub progress: &'a mut dyn FnMut(Value),
}

/// How applying went, and what the caller has to do now.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Outcome {
    /// `{ ok, installed, missing?, errors }` or `{ error }`, as the window gets it
    pub answer: Value,
    /// the item table needs a build
    pub schema: bool,
    /// mods arrived: what follows the master switch has to run (`afterDeployMaster`)
    pub after_master: bool,
    /// the preset whose shuffle lists follow its looks once they are built (shuffle_preset.rs)
    pub lists: Option<Value>,
}

fn name_of(v: &Value) -> String {
    v.get("name").map_or_else(|| "undefined".into(), string)
}

/// One mod out of the catalog, by the name a preset remembers it under, into the library: the
/// record, or None with the reason pushed onto `errors`.
pub fn install_from_catalog(
    d: &mut Deps,
    identity: &Value,
    cat: &CatalogIndex,
    errors: &mut Vec<String>,
) -> Result<Option<Value>, String> {
    let (c, n, s) = (identity.get("categoryId"), identity.get("name"), identity.get("styleLabel"));
    if let Some(have) = d.lib.find_by_key(c.unwrap_or(&Value::Null), n.unwrap_or(&Value::Null), s) {
        return Ok(Some(have.clone()));
    }
    // an entry with no file to fetch is as good as absent
    let Some(hit) = cat.lookup(c, n, s).filter(|h| h.get("fileRef").is_some_and(truthy)).cloned() else {
        errors.push(format!("{}: {}", name_of(identity), t("нет в каталоге", &[])));
        return Ok(None);
    };
    let cursors = hit.get("categoryId").and_then(Value::as_str) == Some("cursors");
    if cursors {
        crate::cursors::disable_other_cursors(d.inst, d.lib, None); // one cursor at a time
    }
    let files = (d.fetch)(&hit)?;
    let get = |k: &str| hit.get(k).cloned().unwrap_or(Value::Null);
    let rec = d
        .lib
        .add(&json!({ "categoryId": get("categoryId"), "name": get("name"), "styleLabel": get("styleLabel"), "fileRef": get("fileRef"), "preview": get("preview"), "files": files }), None)
        .map_err(|e| e.to_string())?;
    if cursors {
        let _ = d.inst.ensure_cursor_store(rec["id"].as_str(), &crate::overlays::files_of(&json!(files)));
    }
    Ok(Some(rec))
}

/// Room for `need` mods made once, before a preset installs any: folding in the middle of one
/// would take records the preset is about to switch on by their ids (owner_packs.rs make_room).
fn room_before(d: &mut Deps, need: usize) {
    if need == 0 {
        return;
    }
    let on = d.settings.as_deref().is_none_or(crate::owner_packs::auto_pack_on);
    let _ = crate::owner_packs::make_room(d.inst, d.lib, on, false, need);
}

/// Which of the preset's mods go into packs of their own so that all of them fit: `need` slots are
/// asked for and `free` are there. The size of each pack; none when everything fits as it is.
///
/// Dota reads about seventy paks of the usual zone, and a preset may name five hundred mods: the
/// ones past the last slot used to fail one by one, so a preset of 158 arrived as 72. A mod is
/// installed into a slot before it is packed, so a pack is never larger than what is free just then.
fn pack_sizes(need: usize, free: usize) -> Vec<usize> {
    let (mut left, mut free) = (need, free);
    let mut sizes = Vec::new();
    while left > free {
        // a pack of `size` mods gives back all their slots but one
        let size = (left - free + 1).max(2).min(free);
        if size < 2 {
            break;
        }
        sizes.push(size);
        left -= size;
        free -= 1;
    }
    sizes
}

/// The wish list with what the slots cannot hold gathered into packs named after the preset. The
/// first of its mods are the ones packed, and the packs go in first, so the order they load in stays.
fn fit_into_slots(d: &Deps, preset: &Value, wanted: Vec<Value>) -> Vec<Value> {
    use crate::slot_zones::{free_slots, Zone, PRIORITY_CATEGORIES};
    let used = d.inst.used_pak_names();
    let (true, Ok(used)) = (d.settings.as_deref().is_none_or(crate::owner_packs::auto_pack_on), used) else {
        return wanted;
    };
    let get = |e: &Value, k: &str| e.get(k).cloned().unwrap_or(Value::Null);
    // what will ask for a slot of the usual zone and can share one
    let packs = |e: &Value| {
        let category = e.get("categoryId").and_then(Value::as_str).unwrap_or("");
        matches!(e.get("kind").and_then(Value::as_str), Some("catalog" | "embedded"))
            && !matches!(category, "fonts" | "cursors")
            && !PRIORITY_CATEGORIES.contains(&category)
            && d.lib.find_by_key(&get(e, "categoryId"), &get(e, "name"), e.get("styleLabel")).is_none()
    };
    // a pack the preset itself carries takes one slot, once its mods have been through theirs
    let own_packs = wanted.iter().filter(|e| e.get("kind").and_then(Value::as_str) == Some("pack")).count();
    let need = wanted.iter().filter(|e| packs(e)).count();
    // one slot stays for the next mod the person installs
    let free = free_slots(Zone::Normal, &used).saturating_sub(own_packs + 1);
    let sizes = pack_sizes(need, free);
    if sizes.is_empty() {
        return wanted;
    }
    let (loose, rest): (Vec<Value>, Vec<Value>) = wanted.into_iter().partition(|e| packs(e));
    let mut loose = loose.into_iter();
    let name = name_of(preset);
    let mut out: Vec<Value> = Vec::new();
    for (i, size) in sizes.iter().enumerate() {
        let members: Vec<Value> = loose.by_ref().take(*size).collect();
        let name = if i == 0 { name.clone() } else { format!("{name} {}", i + 1) };
        out.push(json!({ "kind": "pack", "name": name, "members": members }));
    }
    out.extend(loose);
    out.extend(rest);
    out
}

/// An own preset: whatever the catalog still has of its gone mods installed first, a mod of the
/// user's own named as missing, then the preset applied. A mod that could not be switched fails
/// the preset; one that could not be fetched is a warning.
pub fn apply_own(d: &mut Deps, preset: &Value, cat: &CatalogIndex) -> Result<Outcome, String> {
    let absent: Vec<Value> =
        d.lib.preset_members(Some(preset))?.into_iter().filter(|m| m.rec.is_none()).map(|m| m.identity).collect();
    let mut missing = Vec::new();
    let mut errors = Vec::new();
    let mut installed = 0;
    room_before(d, absent.len());
    for identity in &absent {
        if identity.get("categoryId").and_then(Value::as_str) == Some("imported") {
            missing.push(name_of(identity));
            continue;
        }
        (d.progress)(json!({ "type": "stage", "label": identity.get("name"), "stage": t("установка", &[]) }));
        match install_from_catalog(d, identity, cat, &mut errors) {
            Ok(Some(_)) => installed += 1,
            Ok(None) => {}
            Err(e) => errors.push(format!("{}: {e}", name_of(identity))),
        }
    }
    // looks switched off remotely: the mods alone, and why
    let has_picks = preset.get("picks").and_then(Value::as_array).is_some_and(|p| !p.is_empty());
    let off = if has_picks { d.cosmetics_blocked.clone() } else { None };
    if let Some(why) = &off {
        errors.push(why.clone());
    }
    let applied = apply(d, preset, off.is_none())?;
    if installed > 0 {
        (d.progress)(json!({ "type": "done", "label": preset.get("name") }));
    }
    let answer = if applied.errors.is_empty() {
        json!({ "ok": true, "installed": installed, "missing": missing, "errors": errors })
    } else {
        errors.extend(applied.errors);
        json!({ "error": errors.join("\n") })
    };
    let lists = applied.looks.then(|| preset.clone());
    Ok(Outcome { answer, schema: applied.schema_touched, after_master: installed > 0, lists })
}

fn apply(d: &mut Deps, preset: &Value, picks: bool) -> Result<crate::presets_service::Applied, String> {
    let pick = &mut *d.pick;
    let mut on = |lib: &mut Library, p: &Value| pick(lib, p).map(|_| ());
    crate::presets_service::apply_preset(d.lib, d.inst, d.settings.as_deref_mut(), preset, picks, &mut on)
}

/// A received preset, from a .d2mm or a link: each entry fetched, unpacked or picked, then put on
/// as an ordinary preset.
pub fn resolve(d: &mut Deps, preset: &Value, cat: &CatalogIndex) -> Result<Outcome, String> {
    let stash = preset.get("source").and_then(|s| s.get("file")).filter(|f| truthy(f)).map(string);
    let mut bundle = match stash.as_deref().filter(|s| Path::new(s).exists()) {
        Some(s) => match crate::preset_share::PresetFile::open(Path::new(s)) {
            Ok(b) => Some(b),
            Err(e) => {
                let answer = json!({ "error": e });
                return Ok(Outcome { answer, schema: false, after_master: false, lists: None });
            }
        },
        None => None,
    };
    let wanted = preset.get("wanted").and_then(Value::as_array).cloned().unwrap_or_default();
    let need = wanted
        .iter()
        .map(|e| {
            if e.get("kind").and_then(Value::as_str) == Some("pack") {
                1
            } else {
                usize::from(e.get("kind").and_then(Value::as_str) != Some("cosmetic"))
            }
        })
        .sum();
    room_before(d, need);
    let wanted = fit_into_slots(d, preset, wanted);
    let mut fps = crate::preset_plan::installed_fp_index(d.lib, d.inst);
    let mut errors: Vec<String> = Vec::new();
    let mut schema = false;
    // the ids of the library records that now provide this mod (a multi-hero bundle splits into
    // several), or none when it could not be resolved at all
    let mut resolve_entry = |d: &mut Deps, entry: &Value, errors: &mut Vec<String>| -> Vec<Value> {
        let r = (|| -> Result<Vec<Value>, String> {
            match entry.get("kind").and_then(Value::as_str) {
                Some("catalog") => {
                    Ok(install_from_catalog(d, entry, cat, errors)?.map(|r| vec![r["id"].clone()]).unwrap_or_default())
                }
                Some("embedded") => {
                    let fp = entry.get("fp").filter(|f| truthy(f)).map(string);
                    if let Some(on_disk) = fp.as_ref().and_then(|f| fps.get(f)) {
                        return Ok(vec![on_disk.clone()]);
                    }
                    let Some(b) = bundle.as_mut() else {
                        errors.push(format!("{}: {}", name_of(entry), t("файл пресета недоступен", &[])));
                        return Ok(vec![]);
                    };
                    (d.progress)(json!({ "type": "stage", "label": entry.get("name"), "stage": t("установка", &[]) }));
                    let files = crate::import::install_vpk_buffer(
                        d.inst,
                        &b.read_mod(&entry.get("file").map(string).unwrap_or_default())?,
                    )?;
                    // exactly the treatment a dragged-in file gets
                    let a = crate::adopt::adopt_imported_files(
                        d.inst,
                        d.lib,
                        d.vanilla,
                        &files,
                        entry.get("name").and_then(Value::as_str),
                        None,
                        None,
                    )?;
                    schema |= a.schema;
                    // somebody else's file: theirs to publish, not this user's (tools/own_work.rs)
                    for r in &a.records {
                        d.lib.update(&r["id"], &json!({ "shared": true }), None).map_err(|e| e.to_string())?;
                    }
                    if let (Some(fp), [one]) = (fp, a.records.as_slice()) {
                        fps.insert(fp, one["id"].clone());
                    }
                    Ok(a.records.iter().map(|r| r["id"].clone()).collect())
                }
                Some("cosmetic") => {
                    if d.cosmetics_blocked.is_some() {
                        return Ok(vec![]);
                    }
                    // the table is built once for the whole preset, at the end
                    let rec = (d.pick)(d.lib, entry)?;
                    schema = true;
                    Ok(rec.map(|r| vec![r["id"].clone()]).unwrap_or_default())
                }
                kind => {
                    let why = if kind == Some("missing") {
                        entry.get("reason").filter(|r| truthy(r)).map(string)
                    } else {
                        None
                    };
                    errors.push(format!("{}: {}", name_of(entry), why.unwrap_or_else(|| t("нет в файле", &[]))));
                    Ok(vec![])
                }
            }
        })();
        r.unwrap_or_else(|e| {
            errors.push(format!("{}: {e}", name_of(entry)));
            vec![]
        })
    };
    let mut ids: Vec<Value> = Vec::new();
    for entry in wanted {
        if entry.get("kind").and_then(Value::as_str) == Some("pack") {
            let mut member_ids = Vec::new();
            for m in entry.get("members").and_then(Value::as_array).cloned().unwrap_or_default() {
                member_ids.extend(resolve_entry(d, &m, &mut errors));
            }
            match crate::presets_service::pack_from_records(
                d.lib,
                d.inst,
                &name_of(&entry),
                &member_ids,
                d.deploy_pack,
            )? {
                Some(built) => ids.push(built["id"].clone()),
                None => ids.extend(member_ids),
            }
        } else {
            ids.extend(resolve_entry(d, &entry, &mut errors));
        }
    }
    // from here this is an ordinary preset: its mods, and the looks the sender's file asked for
    let mut seen = HashSet::new();
    let made: Vec<Value> =
        ids.into_iter().filter(|id| seen.insert(string(id))).filter_map(|id| d.lib.find(&id).cloned()).collect();
    let mods: Vec<Value> = made.iter().filter(|r| Library::in_preset(Some(r))).map(Library::identity_of).collect();
    let picks: Vec<Value> = made.iter().filter(|r| Library::is_pick(Some(r))).map(Library::pick_of).collect();
    // a pack counts as the mods in it: "installed 3" for a preset of a hundred reads as a failure
    let installed: usize = made
        .iter()
        .filter(|r| Library::in_preset(Some(r)))
        .map(|r| r.get("members").and_then(Value::as_array).map_or(1, |m| m.len().max(1)))
        .sum();
    let mut fields = json!({ "mods": mods, "picks": picks });
    if let Some(mut source) = preset.get("source").cloned().filter(Value::is_object) {
        source["file"] = Value::Null;
        fields["source"] = source;
    }
    let id = preset.get("id").cloned().unwrap_or(Value::Null);
    d.lib.update_preset(&id, &fields, None).map_err(|e| e.to_string())?;
    d.lib.drop_preset_fields(&id, &["modIds", "wanted"], None).map_err(|e| e.to_string())?;
    drop(bundle);
    if let Some(s) = &stash {
        let _ = std::fs::remove_file(s);
    }
    let now = d.lib.get_preset(&id).cloned().unwrap_or(Value::Null);
    let blocked = d.cosmetics_blocked.is_some();
    let applied = apply(d, &now, !blocked)?;
    errors.extend(applied.errors);
    (d.progress)(json!({ "type": "done", "label": now.get("name") }));
    Ok(Outcome {
        answer: json!({ "ok": true, "installed": installed, "errors": errors }),
        // a mod that arrived already enabled never passes through the switch, so its lifted blocks need the build too
        schema: schema || applied.schema_touched,
        after_master: true,
        lists: applied.looks.then_some(now),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot_zones::{free_slots, pak_base, Zone};

    #[test]
    fn packs_are_made_only_for_what_does_not_fit_and_never_past_the_free_slots() {
        assert!(pack_sizes(60, 60).is_empty());
        assert_eq!(pack_sizes(61, 60), [2]);
        assert_eq!(pack_sizes(100, 60), [41]);
        for (need, free) in [(158, 66), (500, 66), (500, 40), (5, 3)] {
            let sizes = pack_sizes(need, free);
            let loose = need - sizes.iter().sum::<usize>();
            assert!(loose + sizes.len() <= free, "{need} into {free}: {sizes:?}");
            for (i, s) in sizes.iter().enumerate() {
                assert!(*s >= 2 && *s <= free - i, "{need} into {free}: {sizes:?}");
            }
        }
        // a handful of slots cannot take hundreds: what is packed is packed, and the rest fails with
        // the reason it always had
        assert_eq!(pack_sizes(30, 3), [3, 2]);
        assert!(pack_sizes(5, 1).is_empty());
    }

    /// 158 mods of the catalog for a game with a few slots taken: every one of them is in the game
    /// afterwards, and the order they were named in is the order they load in.
    #[test]
    fn a_preset_of_more_mods_than_slots_is_installed_whole() {
        const MODS: usize = 158;
        let root = std::env::temp_dir().join(format!("mm-big-preset-{}", uuid::Uuid::new_v4().simple()));
        let lang = root.join("game").join("dota_russian");
        std::fs::create_dir_all(&lang).unwrap();
        std::fs::create_dir_all(root.join("game").join("dota")).unwrap();
        std::fs::write(root.join("game").join("dota").join("pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        for n in [30, 31, 40] {
            std::fs::write(lang.join(format!("{}_dir.vpk", pak_base(n))), crate::vpk::build(&[])).unwrap();
        }
        let ud = root.join("ud");
        std::fs::create_dir_all(&ud).unwrap();
        let mut inst = Installer::new(Some(root.join("game")), "russian");
        inst.user_data = ud.clone();
        let mut lib = Library::new(&ud);
        let list: Vec<Value> = (0..MODS).map(|n| json!({ "name": format!("Mod {n}"), "file": format!("{n}.zip") })).collect();
        let cat = CatalogIndex::new(Some(&json!({ "mods": { "modsData": { "heroes": list } } })));
        let wanted: Vec<Value> =
            (0..MODS).map(|n| json!({ "kind": "catalog", "categoryId": "heroes", "name": format!("Mod {n}"), "styleLabel": null })).collect();
        let preset = lib.add_shared_preset(&json!({ "name": "Big", "wanted": wanted }), None).unwrap();

        let mut fetch = |hit: &Value| -> Result<Vec<Value>, String> {
            let n = hit["name"].as_str().unwrap().trim_start_matches("Mod ").to_string();
            let pak = inst.allocate_pak(&mut inst.used_pak_names()?, false)?;
            let one = crate::vpk::entry_at(&format!("materials/mod{n}.vtex_c"), n.into_bytes().into());
            std::fs::write(lang.join(&pak), crate::vpk::build(&[one])).unwrap();
            Ok(vec![json!({ "root": "lang", "relPath": pak })])
        };
        let mut deploy = |lib: &mut Library, p: &Value| {
            crate::owner_packs::deploy_into(&inst, lib, p).unwrap();
        };
        let out = resolve(
            &mut Deps {
                inst: &inst,
                lib: &mut lib,
                settings: None,
                vanilla: None,
                cosmetics_blocked: None,
                fetch: &mut fetch,
                pick: &mut |_, _| Ok(None),
                deploy_pack: &mut deploy,
                progress: &mut |_| {},
            },
            &preset,
            &cat,
        )
        .unwrap();
        assert_eq!(out.answer, json!({ "ok": true, "installed": MODS, "errors": [] }));

        let mut there = HashSet::new();
        for f in std::fs::read_dir(&lang).unwrap().flatten() {
            if f.file_name().to_string_lossy().ends_with("_dir.vpk") {
                there.extend(crate::vpk::list_paths(&std::fs::read(f.path()).unwrap()).unwrap());
            }
        }
        for n in 0..MODS {
            assert!(there.contains(&format!("materials/mod{n}.vtex_c")), "mod {n} is not in the game");
        }
        assert!(free_slots(Zone::Normal, &inst.used_pak_names().unwrap()) >= 1, "a slot for the next mod");
        // the preset is on, and putting it on again brings nothing twice
        let now = lib.get_preset(&preset["id"]).cloned().unwrap();
        assert!(crate::presets_service::preset_is_on(&lib, &now, None).unwrap());
        assert!(lib.preset_members(Some(&now)).unwrap().iter().all(|m| m.rec.is_some()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
