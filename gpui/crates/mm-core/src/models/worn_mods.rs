//! The files of the mods that are on, over the game's own: what the hero's 3D view reads, so that he
//! stands in the sets put on him in the catalog or brought by hand, as in the game.
//!
//! The item builder's picks are not read from here. The plan dresses the hero in them itself, and
//! what is tried on goes over the mods.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::installer::Installer;
use crate::installer_files::MASTER_OFF;
use crate::schema_merge::Patch;
use crate::vpk::Index;

/// The mods' paks in the order the game reads them.
#[derive(Default)]
pub struct WornMods {
    paks: Vec<Index>,
}

fn on(rec: &Value) -> bool {
    rec.get("enabled") != Some(&Value::Bool(false))
}

/// The number of a `pakNN_dir.vpk` that is on, whether or not every mod is switched off at once.
fn pak_number(name: &str) -> Option<u32> {
    let name = name.to_lowercase();
    let name = name.strip_suffix(MASTER_OFF).unwrap_or(&name);
    name.strip_prefix("pak")?.strip_suffix("_dir.vpk")?.parse().ok()
}

/// The recolours to leave out of the mods' paks.
#[derive(Clone, Copy)]
pub enum Without<'a> {
    Nothing,
    RecolourOf(&'a str),
    Recolours,
}

/// The mods' paks as they lie in their folder, the first one read by the game first. Left out: the
/// app's own pak, the item builder's, and the recolours `without` names.
pub fn paks(inst: &Installer, records: &[Value], without: Without) -> Vec<PathBuf> {
    let Ok(folder) = inst.lang_folder() else { return vec![] };
    let left = |r: &Value| match (without, r["generated"]["paint"].as_str()) {
        (Without::Recolours, Some(_)) => true,
        (Without::RecolourOf(hero), Some(of)) => hero == of,
        _ => r["categoryId"].as_str() == Some("cosmetic") || crate::item_files_service::is_item_files_record(r),
    };
    let left_out: Vec<String> = records
        .iter()
        .filter(|r| left(r))
        .flat_map(|r| r["files"].as_array().into_iter().flatten())
        .filter_map(|f| Some(f["relPath"].as_str()?.to_lowercase()))
        .collect();
    let mut found: Vec<(u32, String)> = crate::js::dir_names(&folder)
        .into_iter()
        .filter_map(|name| Some((pak_number(&name)?, name)))
        .filter(|(n, name)| {
            let plain = name.to_lowercase();
            let plain = plain.strip_suffix(MASTER_OFF).unwrap_or(&plain);
            *n != crate::slot_zones::APP_PAK
                && !crate::installer_files::is_official_lang_file(plain)
                && !left_out.iter().any(|l| l == plain)
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| folder.join(name)).collect()
}

impl WornMods {
    /// One that cannot be read is named to `log`, and the game's file is seen in its place.
    pub fn open(paks: &[PathBuf], log: &dyn Fn(&str)) -> WornMods {
        let open = |p: &PathBuf| Index::open(p).map_err(|e| log(&format!("preview3d: {}: {e}", p.display()))).ok();
        WornMods { paks: paks.iter().filter_map(open).collect() }
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.paks.iter().find_map(|p| p.read(path).ok().flatten())
    }

    pub fn has(&self, path: &str) -> bool {
        self.paks.iter().any(|p| p.has(path))
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.paks.iter().flat_map(Index::paths)
    }
}

type Table = Arc<(Vec<u8>, String)>;
/// The last table made, by the game's own and the changes in it: the hero is opened again for each
/// item tried on.
static MADE: Mutex<Option<(Table, String, Table)>> = Mutex::new(None);

/// The table let go while nobody looks at the app (owner_rest.rs).
pub fn let_go() {
    *MADE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The item table with the blocks the mods that are on change in it, as the game gets it.
pub fn table(vanilla: &Table, records: &[Value]) -> Result<Table, String> {
    let patches: Vec<Patch> = records
        .iter()
        .filter(|r| on(r) && r["categoryId"].as_str() != Some("cosmetic"))
        .flat_map(|r| r["schema"].as_array().into_iter().flatten().map(move |d| (r, d)))
        .map(|(r, d)| Patch {
            id: crate::js::string(&d["id"]),
            block: crate::kv::to_latin1(&crate::js::string(&d["block"])),
            source: r["name"].as_str().unwrap_or_default().into(),
        })
        .collect();
    if patches.is_empty() {
        return Ok(vanilla.clone());
    }
    let key = format!("{:?}", patches.iter().map(|p| (&p.id, crc32fast::hash(&p.block))).collect::<Vec<_>>());
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, table)) = made.as_ref().filter(|(from, k, _)| Arc::ptr_eq(from, vanilla) && *k == key) {
        return Ok(table.clone());
    }
    let text = crate::schema_merge::merge(&vanilla.0, &patches).map_err(|e| e.to_string())?.text;
    let table = Arc::new((text, vanilla.1.clone()));
    *made = Some((vanilla.clone(), key, table.clone()));
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vpk::{build, entry_at};
    use serde_json::json;

    fn put(dir: &std::path::Path, name: &str, inside: &[(&str, &str)]) {
        let files = inside.iter().map(|(p, d)| entry_at(p, d.as_bytes().to_vec().into())).collect::<Vec<_>>();
        std::fs::write(dir.join(name), build(&files)).unwrap();
    }

    #[test]
    fn the_hero_wears_the_mods_that_are_on_and_the_lowest_number_wins() {
        let root = std::env::temp_dir().join(format!("mm-worn-{}", uuid::Uuid::new_v4().simple()));
        let game = root.join("game");
        let dir = game.join("dota_russian");
        std::fs::create_dir_all(&dir).unwrap();
        put(&dir, "pak30_dir.vpk", &[("models/a.vmdl_c", "set")]);
        put(&dir, "pak31_dir.vpk.moff", &[("models/a.vmdl_c", "later"), ("models/b.vmdl_c", "all off")]);
        put(&dir, "pak29_dir.vpk.off", &[("models/a.vmdl_c", "off")]);
        put(&dir, "pak28_dir.vpk", &[("models/a.vmdl_c", "recolour")]);
        put(&dir, "pak27_dir.vpk", &[("models/a.vmdl_c", "pick")]);
        put(&dir, "pak26_dir.vpk", &[("models/a.vmdl_c", "picks without the table")]);
        put(&dir, "pak01_dir.vpk", &[("models/a.vmdl_c", "voices")]);
        put(&dir, "pak64_dir.vpk", &[("models/a.vmdl_c", "app")]);
        let inst = Installer::new(Some(game), "russian");
        let records = [
            json!({ "categoryId": "imported", "generated": { "itemFiles": true }, "files": [{ "relPath": "pak26_dir.vpk" }] }),
            json!({ "categoryId": "cosmetic", "files": [{ "relPath": "pak27_dir.vpk" }] }),
            json!({ "categoryId": "heroes", "generated": { "paint": "npc_dota_hero_axe" }, "files": [{ "relPath": "pak28_dir.vpk" }] }),
        ];
        let seen = |without: Without| {
            let paks = paks(&inst, &records, without);
            let mods = WornMods::open(&paks, &|e| panic!("{e}"));
            (paks.len(), mods.read("models/a.vmdl_c").unwrap(), mods.read("models/b.vmdl_c").unwrap())
        };
        assert_eq!(seen(Without::Nothing), (3, b"recolour".to_vec(), b"all off".to_vec()));
        assert_eq!(seen(Without::RecolourOf("npc_dota_hero_axe")), (2, b"set".to_vec(), b"all off".to_vec()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_table_holds_the_blocks_of_the_mods_that_are_on() {
        let text = b"\"items_game\"\n{\n\t\"items\"\n\t{\n\t\t\"5\"\n\t\t{\n\t\t\t\"name\"\t\"old\"\n\t\t}\n\t}\n}\n".to_vec();
        let vanilla: Table = Arc::new((text, "stamp".into()));
        let block = |name: &str| json!([{ "id": "5", "block": format!("\"5\"\n{{\n\"name\" \"{name}\"\n}}") }]);
        let off = [json!({ "enabled": false, "schema": block("off") })];
        assert!(Arc::ptr_eq(&table(&vanilla, &off).unwrap(), &vanilla));
        let made = table(&vanilla, &[json!({ "schema": block("new") })]).unwrap();
        let made = String::from_utf8_lossy(&made.0);
        assert!(made.contains("new") && !made.contains("old"), "{made}");
    }
}
