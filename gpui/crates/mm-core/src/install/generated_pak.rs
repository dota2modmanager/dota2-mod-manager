//! A pak the app built itself, written into the mods folder like an installed one:
//! a numbered pak in the early part of the load order, and on a rebuild the
//! new one in the slot the old one had.

use serde_json::{json, Value};

use crate::installer::Installer;
use crate::overlays::LibFile;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// The version of the app's generators, stamped as `v` into every `generated` field the library
/// writes (library.rs update). Raise it when this version builds a generated file the game loads
/// and an older version built one it does not — the pedestal particles of #1045, which named an
/// initializer a patch had taken away — and the next repair pass builds the old ones again.
pub const GENERATOR_VERSION: u64 = 1;

/// Whether a `generated` field was written by the current generators. A field without a stamp
/// counts as version 1: the stamp came with version 1, and calling every record built before it
/// stale would rebuild every generated pak (own music recompiles for minutes) on the first start
/// after the upgrade, for nothing.
pub fn is_current(generated: &Value) -> bool {
    generated.get("v").and_then(Value::as_u64).unwrap_or(1) >= GENERATOR_VERSION
}

/// The ids of the app's own records built by an older version of its generators.
pub fn stale_generated(lib: &crate::library::Library) -> Vec<String> {
    lib.list()
        .iter()
        .filter(|r| r.get("generated").is_some_and(Value::is_object))
        .filter(|r| !is_current(&r["generated"]))
        .map(|r| crate::js::string(&r["id"]))
        .filter(|id| !id.is_empty())
        .collect()
}

/// The ids and names of the app's own records whose pak is gone from the mods folder (deleted by
/// hand, or taken by a cleanup that took it for an unknown file). The pak can be built again from
/// what the record says; the record is not dropped for it.
pub fn missing_generated(inst: &Installer, lib: &crate::library::Library) -> Vec<(String, String)> {
    lib.list()
        .iter()
        .filter(|r| r.get("generated").is_some_and(Value::is_object))
        .filter(|r| r.get("kind").and_then(Value::as_str) != Some("pack"))
        .filter(|r| !inst.lang_primary_present(r))
        .map(|r| (crate::js::string(&r["id"]), crate::js::string(&r["name"])))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

/// A record's files, as the installer takes them.
pub fn files_of(rec: &Value) -> Vec<LibFile> {
    rec.get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|f| {
                    let s = |k: &str| f.get(k).map(crate::js::string).unwrap_or_default();
                    LibFile::new(&s("root"), &s("relPath"))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn as_json(files: &[LibFile]) -> Value {
    json!(files.iter().map(|f| json!({ "root": f.root, "relPath": f.rel_path })).collect::<Vec<_>>())
}

/// The built pak written into a slot in the early part of the load order; the files it took.
pub fn write_pak(inst: &Installer, vpk: &[u8]) -> Result<Vec<LibFile>, String> {
    let lang = inst.ensure_lang_folder()?;
    let mut used = inst.used_pak_names()?;
    let name = inst.allocate_pak(&mut used, true)?;
    crate::file_tx::write_into(vpk, &lang.join(&name), None).map_err(io)?;
    Ok(vec![LibFile::new("lang", &name)])
}

/// `vpk` in place of the record's pak: written beside it, then moved into the slot the old one
/// had, and switched off when `off`. The caller builds first, so a build that fails leaves the old one.
/// So does an old pak that cannot go, held by a running Dota: the new one is taken back. It used to
/// stay with no record, ahead of every later build (report UBZDX5, 2026-12-28).
pub fn swap_pak(inst: &Installer, rec: &Value, vpk: &[u8], off: bool) -> Result<Vec<LibFile>, String> {
    let old_base = inst.slot_base(rec);
    let mut files = write_pak(inst, vpk)?;
    let rec_id = rec.get("id").map(crate::js::string);
    if let Err(e) = inst.remove(&files_of(rec), rec_id.as_deref(), true) {
        let _ = inst.remove(&files, None, true);
        return Err(e);
    }
    let made = json!({ "files": as_json(&files) });
    let new_base = inst.slot_base(&made);
    if let (Some(old), Some(new)) = (&old_base, &new_base) {
        if old != new {
            // the old pak is gone by now: one that cannot move is kept where it is, with its record
            if let Ok(moved) = inst.move_to_slot(&made, old, Some(new), None) {
                files = files_of(&json!({ "files": moved }));
            }
        }
    }
    if off {
        inst.set_enabled(&files, false, rec_id.as_deref())?;
    }
    Ok(files)
}

/// The record's files as the library keeps them.
pub fn files_json(files: &[LibFile]) -> Value {
    as_json(files)
}

fn pak_number(rel: &str) -> f64 {
    let re = regex::Regex::new(r"(?i)pak(\d+)_").expect("a fixed pattern");
    re.captures(rel).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(f64::INFINITY)
}

/// A file's bytes and the record whose pak they came from, None for the game's own.
pub type InForce = (Vec<u8>, Option<Value>);

/// The copy of a game file in force before a generated pak of ours: the first switched-on mod's,
/// in load order (the first copy wins, as in the game), else the game's own in pak01; None when
/// neither has it. `own` is the generated record itself, which never counts. A mod's copy that
/// `usable` refuses is passed over and named to `passed_over`.
pub fn file_in_force(
    game: &std::path::Path,
    lang_folder: &std::path::Path,
    records: &[Value],
    own: Option<&str>,
    file: &str,
    usable: &dyn Fn(&[u8]) -> bool,
    passed_over: &mut dyn FnMut(&Value),
) -> Result<Option<InForce>, String> {
    let dir_vpk = regex::Regex::new(r"(?i)_dir\.vpk$").expect("a fixed pattern");
    let mut paks: Vec<(&Value, String)> = records
        .iter()
        .filter(|r| {
            r.get("id").map(crate::js::string).as_deref() != own && r.get("enabled") != Some(&Value::Bool(false))
        })
        .flat_map(|r| {
            files_of(r)
                .into_iter()
                .filter(|f| f.root == "lang" && dir_vpk.is_match(&f.rel_path))
                .map(move |f| (r, f.rel_path))
        })
        .collect();
    paks.sort_by(|a, b| pak_number(&a.1).total_cmp(&pak_number(&b.1)));
    for (r, rel) in paks {
        // a pak that cannot be read is not the one in force either
        let Ok(ix) = crate::vpk_shared::shared_index(&lang_folder.join(&rel)) else { continue };
        if let Ok(Some(data)) = ix.read(file) {
            if usable(&data) {
                return Ok(Some((data, Some(r.clone()))));
            }
            passed_over(r);
        }
    }
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    Ok(ix.read(file).map_err(|e| e.to_string())?.map(|d| (d, None)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    struct Tree(std::path::PathBuf);

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A throwaway game with a mods folder holding `names` as empty paks.
    fn game_with_paks(label: &str, names: &[&str]) -> (Tree, Installer) {
        let root = std::env::temp_dir().join(format!("mm-own-{label}-{}", uuid::Uuid::new_v4().simple()));
        let lang = root.join("game").join("dota_russian");
        std::fs::create_dir_all(&lang).unwrap();
        for n in names {
            std::fs::write(lang.join(n), crate::vpk::build(&[])).unwrap();
        }
        let inst = Installer::new(Some(root.join("game")), "russian");
        (Tree(root), inst)
    }

    /// Report UBZDX5: Dota held the old pak, and each build tried left its new one in the folder.
    #[cfg(windows)]
    #[test]
    fn a_pak_the_game_holds_open_leaves_no_second_one_behind() {
        use std::os::windows::fs::OpenOptionsExt;
        let (tree, inst) = game_with_paks("held", &["pak30_dir.vpk"]);
        std::fs::create_dir_all(tree.0.join("game/dota")).unwrap();
        std::fs::write(tree.0.join("game/dota/pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        let lang = inst.lang_folder().unwrap();
        let paks = || {
            let names = std::fs::read_dir(&lang).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
            let mut names: Vec<String> = names.filter(|n| n.ends_with(".vpk")).collect();
            names.sort();
            names
        };
        let rec = json!({ "id": "picks", "files": [{ "root": "lang", "relPath": "pak30_dir.vpk" }] });
        let new = crate::vpk::build(&[crate::vpk::entry_at("models/a.vmdl_c", vec![1u8].into())]);
        // read by others, neither moved nor deleted: how the game keeps its paks
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(lang.join("pak30_dir.vpk")).unwrap();
        assert!(swap_pak(&inst, &rec, &new, false).is_err());
        assert_eq!(paks(), ["pak30_dir.vpk"]);
        drop(held);
        let files = swap_pak(&inst, &rec, &new, false).unwrap();
        assert_eq!(files[0].rel_path, "pak30_dir.vpk");
        assert_eq!(paks(), ["pak30_dir.vpk"]);
        assert_eq!(std::fs::read(lang.join("pak30_dir.vpk")).unwrap(), new);
    }

    // pak64 was called "an unknown file" and deleted by hand on Discord; the app's own paks must
    // never come out of the list as something to adopt, switch or delete
    #[test]
    fn an_own_pak_is_never_offered_as_a_foreign_file() {
        let (_tree, inst) = game_with_paks("foreign", &["pak64_dir.vpk", "pak30_dir.vpk", "pak31_dir.vpk"]);
        // the library lost the record of pak30, the note on disk still says it is the app's
        inst.write_ownership(&["pak30_dir.vpk".to_string()], "now");
        let lang = inst.lang_folder().unwrap();
        assert!(lang.join(crate::installer_files::README_FILE).exists(), "the note beside the paks");

        let found = inst.external_files(&[], false).unwrap();
        let by_name = |n: &str| found.iter().find(|f| f.file_name.as_deref() == Some(n));
        assert!(by_name("pak64_dir.vpk").is_none(), "the notice pak is not listed");
        assert!(by_name("pak30_dir.vpk").unwrap().own, "an own pak is marked");
        assert!(!by_name("pak31_dir.vpk").unwrap().own, "a stranger's pak is not");
        assert!(found.iter().all(|f| f.file_name.as_deref() != Some(crate::installer_files::README_FILE)));
        assert!(inst.is_own_file("pak64_dir.vpk") && inst.is_own_file("PAK30_dir.vpk.off"));
        assert!(!inst.is_own_file("pak31_dir.vpk"));
    }

    #[test]
    fn an_empty_pak_nobody_owns_is_deleted_and_nothing_else_is() {
        let all = ["pak01_dir.vpk", "pak05_dir.vpk", "pak06_dir.vpk", "pak07_dir.vpk", "pak30_dir.vpk", "pak64_dir.vpk"];
        let (_tree, inst) = game_with_paks("empty", &all);
        let lang = inst.lang_folder().unwrap();
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let clear = |n: &str, at| {
            let f = std::fs::File::create(lang.join(n)).unwrap();
            f.set_modified(at).unwrap();
        };
        // Valve's own, a leftover, one being copied in right now, and a mod's; pak07 has a mod in it
        clear("pak01_dir.vpk", hour_ago);
        clear("pak05_dir.vpk", hour_ago);
        clear("pak06_dir.vpk", std::time::SystemTime::now());
        clear("pak30_dir.vpk", hour_ago);
        // the app's own notice (report JVS9K8)
        clear("pak64_dir.vpk", hour_ago);
        let known = [json!({ "root": "lang", "relPath": "pak30_dir.vpk" })];
        assert_eq!(inst.drop_empty_paks(&known), ["pak05_dir.vpk", "pak64_dir.vpk"]);
        let left: Vec<&str> = all.into_iter().filter(|n| lang.join(n).exists()).collect();
        assert_eq!(left, ["pak01_dir.vpk", "pak06_dir.vpk", "pak07_dir.vpk", "pak30_dir.vpk"]);
    }

    #[test]
    fn a_generated_record_without_its_pak_is_found_and_one_with_it_is_not() {
        let (tree, inst) = game_with_paks("missing", &["pak20_dir.vpk"]);
        let mut lib = Library::new(&tree.0.join("ud"));
        let rec = |id: &str, pak: &str| json!({ "id": id, "name": id, "files": [{ "root": "lang", "relPath": pak }], "generated": { "map": true } });
        lib.push_record(rec("here", "pak20_dir.vpk"), None).unwrap();
        lib.push_record(rec("gone", "pak21_dir.vpk"), None).unwrap();
        // a mod the user installed is not the app's to build again
        lib.push_record(
            json!({ "id": "mod", "name": "mod", "files": [{ "root": "lang", "relPath": "pak22_dir.vpk" }] }),
            None,
        )
        .unwrap();
        assert_eq!(missing_generated(&inst, &lib), vec![("gone".to_string(), "gone".to_string())]);
    }

    /// The generator's version is stamped where every write of a record goes (library.rs update),
    /// so one an older version of the app built is found — and nothing else is.
    #[test]
    fn a_generated_record_carries_its_generators_version() {
        let ud = std::env::temp_dir().join(format!("mm-gen-stamp-{}", uuid::Uuid::new_v4().simple()));
        let mut lib = Library::new(&ud);
        let id = lib.add(&json!({ "name": "Music" }), None).unwrap()["id"].clone();
        assert!(stale_generated(&lib).is_empty());

        lib.update(&id, &json!({ "generated": { "music": true } }), None).unwrap();
        assert_eq!(lib.find(&id).unwrap()["generated"]["v"], json!(GENERATOR_VERSION));
        assert!(stale_generated(&lib).is_empty());

        // a record written before the stamp existed counts as version 1: no rebuild storm
        lib.push_record(json!({ "id": "pre", "name": "Pre", "generated": { "map": true } }), None).unwrap();
        assert!(stale_generated(&lib).is_empty());
        // a record an older version of the generators wrote: its stamp is behind
        lib.push_record(json!({ "id": "old", "name": "Old", "generated": { "map": true, "v": 0 } }), None).unwrap();
        assert_eq!(stale_generated(&lib), vec!["old".to_string()]);
        // built again by this version: the write stamps it current
        lib.update(&json!("old"), &json!({ "generated": { "map": true } }), None).unwrap();
        assert!(stale_generated(&lib).is_empty());

        // a record that is not generated is never asked for a stamp
        let plain = lib.add(&json!({ "name": "Plain" }), None).unwrap()["id"].clone();
        lib.update(&plain, &json!({ "enabled": false }), None).unwrap();
        assert!(lib.find(&plain).unwrap().get("generated").is_none());
        assert!(stale_generated(&lib).is_empty());

        let _ = std::fs::remove_dir_all(&ud);
    }
}
