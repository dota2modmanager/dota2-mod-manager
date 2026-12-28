//! The picks' pak: the item builder's looks in the language folder (and the default cosmetics of
//! every other hero when asked, stock_files.rs), for
//! the game to read with nothing of its own changed (item_files.rs says what goes in). One record in
//! My mods, marked `generated`, so its slot, its switch and the master switch work as for any mod;
//! built again in its slot when a pick changes, and taken away with the last pick.

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::hero_pedestals::{self, PedestalAsk};
use crate::i18n::t;
use crate::installer::Installer;
use crate::item_files::{item_files, LeftBehind};
use crate::library::Library;
use crate::schema_build::Built;
use crate::vpk::Entry;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// Whether a record is this pak's.
pub fn is_item_files_record(rec: &Value) -> bool {
    rec.get("generated").and_then(|g| g.get("itemFiles")) == Some(&Value::Bool(true))
}

fn mine(lib: &Library) -> Option<Value> {
    lib.list().iter().find(|r| is_item_files_record(r)).cloned()
}

/// Earlier builds of this pak that lost their record (generated_pak.rs `swap_pak`, before 6.12.2),
/// switched off: one in a lower slot is read before the build that has a record, and the player saw
/// the old models whatever the app fixed since. Told by their files, most of them this build's; a
/// `.off` file is there to switch on again, should it be somebody's mod after all.
fn former_builds_off(inst: &Installer, lib: &Library, entries: &[Entry]) -> Result<Vec<String>, String> {
    let known: Vec<Value> = lib.list().iter().filter_map(|r| r["files"].as_array()).flatten().cloned().collect();
    let ours: HashSet<String> = entries.iter().map(|e| e.path().to_lowercase()).collect();
    let lang = inst.lang_folder()?;
    let mut off = Vec::new();
    for name in inst.external_files(&known, false)?.into_iter().filter_map(|f| f.file_name) {
        let at = lang.join(&name);
        if !name.to_lowercase().ends_with("_dir.vpk") {
            continue;
        }
        let Ok(pak) = crate::vpk_shared::shared_index(&at) else { continue };
        let all = pak.paths().count();
        let same = pak.paths().filter(|p| ours.contains(&p.to_lowercase())).count();
        drop(pak);
        // a running Dota holds it: the next build tries again
        if all >= 50 && same * 5 >= all * 4 && std::fs::rename(&at, lang.join(format!("{name}.off"))).is_ok() {
            off.push(name);
        }
    }
    Ok(off)
}

/// A hero's paint moved ahead of the picks' pak when that has files of the paint: both may carry an
/// effect the item sets a colour for, and the painted one is the player's word.
pub fn paint_first(inst: &Installer, lib: &mut Library, rec: Value, log: &mut dyn FnMut(String)) -> Result<Value, String> {
    let lang = inst.lang_folder()?;
    let mut paths: Vec<String> = Vec::new();
    for f in crate::generated_pak::files_of(&rec).iter().filter(|f| f.root == "lang") {
        // a paint that is off lies there under another name
        let found = ["", ".off", ".moff"].iter().map(|end| lang.join(format!("{}{end}", f.rel_path))).find(|p| p.is_file());
        if let Some(pak) = found.and_then(|p| crate::vpk_shared::shared_index(&p).ok()) {
            paths.extend(pak.paths().map(String::from));
        }
    }
    let ahead = crate::ability_icons_service::AbilityIconsService::move_ahead;
    ahead(inst, lib, rec, &paths, &is_item_files_record, log)
}

/// The default cosmetics put in with the picks: told the paths the picks fill, it gives the files
/// that go under them.
pub type StockFill<'a> = dyn Fn(&HashSet<String>) -> Result<Vec<Entry>, String> + 'a;

/// What the player's hero has, put over the items they wear in Dota: told the picks' files, it gives
/// those that go with them (worn_in_dota.rs).
pub type WornFill<'a> = dyn Fn(&[Entry]) -> Result<Vec<Entry>, String> + 'a;

/// The pak's one record over the installer and the library, and what the last build made.
#[derive(Default)]
pub struct ItemFilesPak {
    built: Option<(Vec<Entry>, usize, Vec<LeftBehind>)>,
}

impl ItemFilesPak {
    /// What was left behind by the last build written.
    pub fn left(lib: &Library) -> Value {
        mine(lib).and_then(|r| r.get("generated").and_then(|g| g.get("left")).cloned()).unwrap_or(json!([]))
    }

    /// The picks' files, ready for `commit`: the paths they fill, lowercased. Each hero's
    /// pedestal is sewn into the model the picks leave it (hero_pedestals.rs).
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        &mut self,
        built: &Built,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
        picks: usize,
        pedestals: &PedestalAsk,
        bodies: &[(String, String)],
        worn_over: &WornFill,
        stock: &StockFill,
        log: &mut dyn FnMut(String),
    ) -> Result<HashSet<String>, String> {
        let made = item_files(&built.list, &built.beneath, read, Some(&built.files_shared))?;
        let worn = built.list.iter().filter(|p| p.item == Some(true)).map(|p| p.block.as_slice());
        let all = hero_pedestals::pedestals(&pedestals.chosen, worn);
        let mut entries = made.entries;
        if !all.is_empty() {
            let current = |p: &str| entries.iter().find(|e| e.path().to_lowercase() == p).map(|e| e.data.to_vec());
            let sewn = hero_pedestals::pedestal_files(&all, &pedestals.lifts, bodies, &current, read, true, log);
            entries = hero_pedestals::put_over(entries, sewn.entries);
        }
        let over = worn_over(&entries)?;
        entries.extend(over);
        // the default cosmetics of the other heroes, under what the picks fill
        let picked: HashSet<String> = entries.iter().map(|e| e.path().to_lowercase()).collect();
        entries.extend(stock(&picked)?);
        let paths = entries.iter().map(|e| e.path().to_lowercase()).collect();
        self.built = Some((entries, picks, made.left));
        Ok(paths)
    }

    /// The last build's files and what it left behind, for a tool that puts them somewhere of its own.
    pub fn take(&mut self) -> (Vec<Entry>, Vec<LeftBehind>) {
        self.built.take().map(|(entries, _, left)| (entries, left)).unwrap_or_default()
    }

    /// What the last build made, written.
    pub fn commit(&mut self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> Result<(), String> {
        match self.built.take() {
            Some((entries, picks, left)) => Self::write(inst, lib, &entries, picks, &left, log),
            None => Ok(()),
        }
    }

    /// The pak of these files in its slot.
    pub fn write(
        inst: &Installer,
        lib: &mut Library,
        entries: &[Entry],
        picks: usize,
        left: &[LeftBehind],
        log: &mut dyn FnMut(String),
    ) -> Result<(), String> {
        let vpk = crate::vpk::build(entries);
        let generated = json!({ "itemFiles": true, "picks": picks, "left": left });
        let name = if picks == 0 {
            t("Стандартная косметика у всех", &[])
        } else {
            t("Предметы героев: {0}", &[json!(picks)])
        };
        match mine(lib) {
            Some(rec) => {
                let off = rec.get("enabled") == Some(&Value::Bool(false));
                let files = swap_pak(inst, &rec, &vpk, off)?;
                let fields = json!({
                    "name": name, "files": files_json(&files), "generated": generated,
                    "updatedAt": crate::js::json_number(crate::library::now()),
                });
                lib.update(&rec["id"], &fields, None).map_err(io)?;
            }
            None => {
                let files = write_pak(inst, &vpk)?;
                let new = json!({
                    "name": name, "categoryId": "imported", "styleLabel": null, "fileRef": null, "preview": null,
                    "files": files_json(&files),
                });
                let made = lib.add(&new, None).map_err(io)?;
                lib.update(&made["id"], &json!({ "generated": generated }), None).map_err(io)?;
            }
        }
        let paints: Vec<Value> = lib.list().iter().filter(|r| r["generated"]["paint"].is_string()).cloned().collect();
        for paint in paints {
            paint_first(inst, lib, paint, log)?;
        }
        for name in former_builds_off(inst, lib, entries)? {
            log(format!("item files: {name} is an earlier build nobody took away, switched off"));
        }
        for l in left {
            log(format!("item files: {} without the table has not got {}", l.source, l.what.join(", ")));
        }
        Ok(())
    }

    /// The pak switched on, if it is off: what the player picks next goes into it, and an item put on
    /// a hero has to be seen in the game. A build by itself leaves the switch as it is.
    pub fn turn_on(inst: &Installer, lib: &mut Library) -> Result<(), String> {
        let Some(rec) = mine(lib).filter(|r| r.get("enabled") == Some(&Value::Bool(false))) else { return Ok(()) };
        let id = rec.get("id").map(crate::js::string);
        inst.set_enabled(&crate::generated_pak::files_of(&rec), true, id.as_deref())?;
        lib.set_enabled(&rec["id"], true, None).map(|_| ()).map_err(io)
    }

    /// The pak and its record gone: no pick left, or the table took over.
    pub fn clear(inst: &Installer, lib: &mut Library) -> Result<(), String> {
        let Some(rec) = mine(lib) else { return Ok(()) };
        let files: Vec<crate::overlays::LibFile> = rec
            .get("files")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|f| {
                        let s = |k: &str| f.get(k).map(crate::js::string).unwrap_or_default();
                        crate::overlays::LibFile::new(&s("root"), &s("relPath"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let id = rec.get("id").map(crate::js::string);
        inst.remove(&files, id.as_deref(), true)?;
        lib.remove_record(&rec["id"], None).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vpk::entry_at;

    #[test]
    fn an_earlier_build_without_a_record_is_switched_off_and_a_mod_is_not() {
        let root = std::env::temp_dir().join(format!("mm-former-{}", uuid::Uuid::new_v4().simple()));
        let lang = root.join("game/dota_russian");
        std::fs::create_dir_all(&lang).unwrap();
        std::fs::create_dir_all(root.join("game/dota")).unwrap();
        std::fs::write(root.join("game/dota/pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        let inst = Installer::new(Some(root.join("game")), "russian");
        let mut lib = Library::new(&root);
        let pak = |from: usize, to: usize| -> Vec<Entry> {
            (from..to).map(|i| entry_at(&format!("models/{i}.vmdl_c"), vec![1u8].into())).collect()
        };
        std::fs::write(lang.join("pak05_dir.vpk"), crate::vpk::build(&pak(10, 100))).unwrap();
        // shares half its files with the picks, and a small one shares all of them
        std::fs::write(lang.join("pak06_dir.vpk"), crate::vpk::build(&pak(50, 150))).unwrap();
        std::fs::write(lang.join("pak07_dir.vpk"), crate::vpk::build(&pak(0, 5))).unwrap();
        ItemFilesPak::write(&inst, &mut lib, &pak(0, 100), 1, &[], &mut |_| {}).unwrap();
        let is = |n: &str| lang.join(n).exists();
        assert!(!is("pak05_dir.vpk") && is("pak05_dir.vpk.off"));
        assert!(is("pak06_dir.vpk") && is("pak07_dir.vpk"));
        let own = inst.slot_number(lib.list().iter().find(|r| is_item_files_record(r)).unwrap()).unwrap();
        assert!(is(&format!("pak{own:02}_dir.vpk")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_paint_lies_over_the_picks_whichever_came_first() {
        let root = std::env::temp_dir().join(format!("mm-paint-first-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(root.join("game/dota_russian")).unwrap();
        std::fs::create_dir_all(root.join("game/dota")).unwrap();
        std::fs::write(root.join("game/dota/pak01_dir.vpk"), crate::vpk::build(&[])).unwrap();
        let inst = Installer::new(Some(root.join("game")), "russian");
        let mut lib = Library::new(&root);
        let pak = |paths: &[&str]| -> Vec<Entry> { paths.iter().map(|p| entry_at(p, vec![1u8].into())).collect() };
        let write = |lib: &mut Library| {
            ItemFilesPak::write(&inst, lib, &pak(&["particles/axe.vpcf_c", "models/axe.vmdl_c"]), 1, &[], &mut |_| {}).unwrap();
        };
        let slot = |lib: &Library, of: &dyn Fn(&Value) -> bool| inst.slot_number(lib.list().iter().find(|r| of(r)).unwrap()).unwrap();
        let paint = |lib: &mut Library, hero: &str, path: &str| {
            let files = write_pak(&inst, &crate::vpk::build(&pak(&[path]))).unwrap();
            let new = json!({ "name": hero, "categoryId": "hero-items", "files": files_json(&files) });
            let made = lib.add(&new, None).unwrap();
            lib.update(&made["id"], &json!({ "generated": { "paint": hero } }), None).unwrap().unwrap()
        };
        // the picks came first and lie in the lower slot, which wins
        write(&mut lib);
        let troll = paint(&mut lib, "troll", "particles/axe.vpcf_c");
        let lina = paint(&mut lib, "lina", "particles/fire.vpcf_c");
        assert!(inst.slot_number(&troll) > Some(slot(&lib, &is_item_files_record)));
        let at_first = inst.slot_number(&lina);
        // the next build of the picks puts the troll's paint ahead; Lina's shares nothing with them
        write(&mut lib);
        let of = |hero: &'static str| move |r: &Value| r["generated"]["paint"] == hero;
        assert!(slot(&lib, &of("troll")) < slot(&lib, &is_item_files_record));
        assert_eq!(Some(slot(&lib, &of("lina"))), at_first);
        let _ = std::fs::remove_dir_all(&root);
    }
}
