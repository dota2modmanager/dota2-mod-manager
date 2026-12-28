//! A hero's old items out of the builds the player brought into the app: a pak of many heroes made by
//! the item builder once, or by another program, alone or inside a pack. Its items stay on the hero
//! in every slot the new look leaves alone, so he stood in two sets at once, and nobody could tell
//! where the second came from (reports 7QJD2T, PRYMYB, P7YC8E).
//!
//! `mods:heroBuilds` names the builds that dress a hero, `mods:dropHero` takes him out of them.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::hero_names::key;
use crate::installer::Installer;
use crate::library::Library;
use crate::overlays::{files_of, files_value};
use crate::owner::{arg, Owner, R};
use crate::vpk::{self, Entry};
use crate::vpk_analyze::{analyze_vpk_paths, hero_of_path};

pub const CHANNELS: &[&str] = &["mods:heroBuilds", "mods:dropHero"];

/// Fewer heroes than this is a set or a skin the player brought for the hero himself.
const HEROES_OF_A_BUILD: usize = 3;

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| answer(o, channel, args))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> R {
    let hero = crate::js::string(&arg(args, 0));
    Ok(match channel {
        "mods:heroBuilds" => {
            let c = o.core();
            let names: Vec<Value> = builds(&c.installer, c.library.list(), &hero).into_iter().map(|b| json!(b.name)).collect();
            json!({ "builds": names })
        }
        _ => {
            if let Some(stop) = o.blocked("toggle") {
                return Ok(stop);
            }
            let dropped = {
                let mut core = o.core();
                let crate::owner::Core { installer, library, .. } = &mut *core;
                drop_hero(installer, library, &hero)
            };
            match dropped {
                Ok(dropped) => {
                    let _ = o.refresh_schema_in_background().recv();
                    json!({ "ok": true, "dropped": dropped })
                }
                Err(e) => json!({ "error": e }),
            }
        }
    })
}

/// A build that dresses the hero: a mod of its own, or a member of a pack.
struct Build {
    record: Value,
    member: Option<Value>,
    name: String,
    file: PathBuf,
}

fn on(v: &Value) -> bool {
    v.get("enabled") != Some(&Value::Bool(false))
}

fn is_build(v: &Value) -> bool {
    on(v) && v["categoryId"] == "imported" && !crate::item_files_service::is_item_files_record(v)
}

/// Whether the pak is a build of many heroes and this one among them.
fn dresses(file: &Path, hero: &str) -> bool {
    let Ok(paths) = vpk::read_index_file(file).and_then(|b| vpk::list_paths(&b)) else { return false };
    let heroes = analyze_vpk_paths(&paths).heroes;
    let with_models: Vec<String> = heroes.iter().filter(|h| h.models > 0).map(|h| key(&h.id)).collect();
    with_models.len() >= HEROES_OF_A_BUILD && with_models.iter().any(|h| h == hero)
}

fn builds(inst: &Installer, records: &[Value], hero: &str) -> Vec<Build> {
    let hero = key(hero.strip_prefix("npc_dota_hero_").unwrap_or(hero));
    let mut out = Vec::new();
    let name = |v: &Value| v["name"].as_str().unwrap_or("").to_string();
    for r in records.iter().filter(|r| on(r)) {
        if r["kind"] == "pack" {
            for m in r["members"].as_array().into_iter().flatten().filter(|m| is_build(m)) {
                let file = inst.pack_member_file(&crate::js::string(&r["id"]), &crate::js::string(&m["id"]));
                out.push(Build { record: r["id"].clone(), member: Some(m["id"].clone()), name: name(m), file });
            }
        } else if is_build(r) {
            let dir = files_of(&r["files"]).into_iter().find(|f| f.root == "lang" && f.rel_path.ends_with("_dir.vpk"));
            let Some(file) = dir.and_then(|f| inst.lang_file_on_disk(&f.rel_path).ok()) else { continue };
            out.push(Build { record: r["id"].clone(), member: None, name: name(r), file });
        }
    }
    out.retain(|b| dresses(&b.file, &hero));
    out
}

/// The hero's files taken out of every build that dresses him; how many files went. The rest of
/// each build stays as it was.
fn drop_hero(inst: &Installer, lib: &mut Library, hero: &str) -> Result<usize, String> {
    let io = |e: std::io::Error| e.to_string();
    let found = builds(inst, lib.list(), hero);
    let hero = key(hero.strip_prefix("npc_dota_hero_").unwrap_or(hero));
    let mut dropped = 0;
    let mut packs: Vec<Value> = Vec::new();
    for b in &found {
        let Some(rec) = lib.find(&b.record).cloned() else { continue };
        let keep = |entries: Vec<Entry>| -> (Vec<u8>, usize) {
            let all = entries.len();
            let kept: Vec<Entry> =
                entries.into_iter().filter(|e| hero_of_path(&e.path().to_lowercase()).is_none_or(|h| key(h) != hero)).collect();
            (vpk::build(&kept), all - kept.len())
        };
        match &b.member {
            Some(member) => {
                let buf = std::fs::read(&b.file).map_err(io)?;
                let (left, gone) = keep(vpk::read_entries(&buf, &b.file, None).map_err(|e| e.to_string())?);
                crate::file_tx::write_into(&left, &b.file, None).map_err(io)?;
                dropped += gone;
                let said = crate::installer_repack::record_analysis(inst, &left)?;
                let mut members = rec["members"].clone();
                for m in members.as_array_mut().into_iter().flatten().filter(|m| m["id"] == *member) {
                    for k in ["info", "heroes", "fp"] {
                        m[k] = said[k].clone();
                    }
                }
                lib.update(&rec["id"], &json!({ "members": members }), None).map_err(io)?;
                if !packs.contains(&rec["id"]) {
                    packs.push(rec["id"].clone());
                }
            }
            None => {
                let mut files = files_of(&rec["files"]);
                dropped += inst.drop_files(&mut files, &|p| hero_of_path(p).is_some_and(|h| key(h) == hero))?;
                let mut fields = json!({ "files": files_value(&files) });
                if let Some(said) = inst.analyze_record(&files) {
                    for k in ["info", "heroes", "subjects", "fp"] {
                        fields[k] = said[k].clone();
                    }
                }
                lib.update(&rec["id"], &fields, None).map_err(io)?;
            }
        }
    }
    for id in packs {
        if let Some(pack) = lib.find(&id).cloned() {
            crate::owner_packs::deploy_into(inst, lib, &pack)?;
        }
    }
    Ok(dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pak(heroes: &[&str]) -> Vec<u8> {
        let mut e: Vec<Entry> = Vec::new();
        for h in heroes {
            e.push(vpk::entry_at(&format!("models/items/{h}/old_helm/old_helm.vmdl_c"), b"m".to_vec().into()));
            e.push(vpk::entry_at(&format!("particles/econ/items/{h}/old_helm/glow.vpcf_c"), b"p".to_vec().into()));
        }
        e.push(vpk::entry_at("materials/shared/noise.vtex_c", b"t".to_vec().into()));
        vpk::build(&e)
    }

    fn paths(file: &Path) -> Vec<String> {
        vpk::list_paths(&vpk::read_index_file(file).unwrap()).unwrap()
    }

    /// PRYMYB, 2026-12-27: a build of 40 heroes imported in the summer stayed on under the new looks.
    #[test]
    fn a_hero_comes_out_of_an_old_build_and_out_of_one_inside_a_pack() {
        let root = std::env::temp_dir().join(format!("mm-hero-builds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lang = root.join("dota_russian");
        std::fs::create_dir_all(&lang).unwrap();
        std::fs::create_dir_all(root.join("dota")).unwrap();
        std::fs::write(root.join("dota").join("pak01_dir.vpk"), vpk::build(&[])).unwrap();
        let mut inst = Installer::new(Some(root.clone()), "russian");
        inst.user_data = root.join("ud");
        let mut lib = Library::new(&root);
        let mut add = |rec: Value| lib.add(&rec, None).unwrap()["id"].clone();
        let one = |name: &str, rel: &str| json!({ "name": name, "categoryId": "imported", "styleLabel": null, "fileRef": null, "preview": null, "files": [{ "root": "lang", "relPath": rel }] });
        std::fs::write(lang.join("pak40_dir.vpk"), pak(&["axe", "lina", "pudge"])).unwrap();
        std::fs::write(lang.join("pak41_dir.vpk"), pak(&["axe"])).unwrap();
        add(one("Summer build", "pak40_dir.vpk"));
        add(one("Axe by hand", "pak41_dir.vpk"));
        let pack = add(json!({ "name": "Pack", "categoryId": "pack", "styleLabel": null, "fileRef": null, "preview": null, "files": [] }));
        let members = json!([{ "id": "m1", "name": "Inner build", "categoryId": "imported", "enabled": true }]);
        lib.update(&pack, &json!({ "kind": "pack", "members": members }), None).unwrap();
        let inner = inst.pack_member_file(pack.as_str().unwrap(), "m1");
        std::fs::create_dir_all(inner.parent().unwrap()).unwrap();
        std::fs::write(&inner, pak(&["axe", "lina", "sven"])).unwrap();

        let names = |lib: &Library, hero: &str| -> Vec<String> {
            builds(&inst, lib.list(), hero).into_iter().map(|b| b.name).collect()
        };
        // the skin of one hero is the player's own choice for him
        let mut found = names(&lib, "npc_dota_hero_axe");
        found.sort();
        assert_eq!(found, ["Inner build", "Summer build"]);
        assert_eq!(names(&lib, "sven"), ["Inner build"]);

        assert_eq!(drop_hero(&inst, &mut lib, "axe").unwrap(), 4);
        assert!(names(&lib, "axe").is_empty());
        for file in [&lang.join("pak40_dir.vpk"), &inner] {
            let left = paths(file);
            assert!(!left.iter().any(|p| p.contains("/axe/")) && left.iter().any(|p| p.contains("/lina/")), "{left:?}");
            assert!(left.iter().any(|p| p == "materials/shared/noise.vtex_c"));
        }
        assert_eq!(paths(&lang.join("pak41_dir.vpk")).len(), 3);
        // the pack in the game is made again too
        let files = files_of(&lib.find(&pack).unwrap()["files"]);
        let shown = paths(&lang.join(&files.iter().find(|f| f.rel_path.ends_with("_dir.vpk")).unwrap().rel_path));
        assert!(!shown.iter().any(|p| p.contains("/axe/")) && shown.iter().any(|p| p.contains("/sven/")), "{shown:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
