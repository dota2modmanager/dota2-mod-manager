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

/// The default cosmetics put in with the picks: told the paths the picks fill, it gives the files
/// that go under them.
pub type StockFill<'a> = dyn Fn(&HashSet<String>) -> Result<Vec<Entry>, String> + 'a;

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
    pub fn build(
        &mut self,
        built: &Built,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
        picks: usize,
        pedestals: &PedestalAsk,
        stock: &StockFill,
        log: &mut dyn FnMut(String),
    ) -> Result<HashSet<String>, String> {
        let made = item_files(&built.list, &built.beneath, read, Some(&built.files_shared))?;
        let worn = built.list.iter().filter(|p| p.item == Some(true)).map(|p| p.block.as_slice());
        let all = hero_pedestals::pedestals(&pedestals.chosen, worn);
        let mut entries = made.entries;
        if !all.is_empty() {
            let current = |p: &str| entries.iter().find(|e| e.path().to_lowercase() == p).map(|e| e.data.to_vec());
            let sewn = hero_pedestals::pedestal_files(&all, &pedestals.lifts, &current, read, pedestals.hide_base, log);
            entries = hero_pedestals::put_over(entries, sewn.entries);
        }
        // the default cosmetics of the other heroes, under what the picks fill
        let picked: HashSet<String> = entries.iter().map(|e| e.path().to_lowercase()).collect();
        entries.extend(stock(&picked)?);
        let paths = entries.iter().map(|e| e.path().to_lowercase()).collect();
        self.built = Some((entries, picks, made.left));
        Ok(paths)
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
        for l in left {
            log(format!("item files: {} without the table has not got {}", l.source, l.what.join(", ")));
        }
        Ok(())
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
