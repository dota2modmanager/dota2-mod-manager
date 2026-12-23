//! What tools/sandbox.js and tools/dota-bench.mjs ask of mm-core: the packs of the sandbox's game,
//! made from the real one, and a mod put into the game and taken out as the app does it. Answers
//! are JSON on one line, for tools/lib/mm-ci.mjs.

use std::path::Path;

use mm_core::item_builder_assets::AssetCopy;
use mm_core::vpk::{self, entry_at, Entry, Index};
use mm_core::{
    data, file_tx, gamelang, installer, item_builder_slots, item_effect_patch, net_fetch, patcher, patcher_gameinfo, schema,
    unusual_effects, Catalog, RAW_BASE,
};
use serde_json::{json, Value};

use crate::game::{latin1, read_file, write_file};

/// The items whose files the sandbox carries, so the builder can be run there: a whole set
/// (Blightfall, so "Equip the whole set" builds every piece) and one more wearable.
const BUILDER_SAMPLE: [&str; 6] = [
    "Blightfall - Head",
    "Blightfall - Shoulder",
    "Blightfall - Back",
    "Blightfall - Weapon",
    "Blightfall - Mount",
    "Compendium Rider of Avarice Helmet",
];

/// Paths in the order they were first wanted, each once.
#[derive(Default)]
struct Wanted {
    order: Vec<String>,
    seen: std::collections::HashSet<String>,
}

impl Wanted {
    fn add(&mut self, p: String) {
        if self.seen.insert(p.clone()) {
            self.order.push(p);
        }
    }
    fn compiled(&mut self, p: &str) {
        let p = p.to_lowercase().replace('\\', "/");
        self.add(if p.ends_with("_c") { p } else { format!("{p}_c") });
    }
    /// The files that are there, of what is wanted.
    fn read(&self, index: &Index) -> Result<Vec<Entry>, String> {
        let mut out = Vec::new();
        for p in &self.order {
            if let Some(data) = index.read(p).map_err(|e| e.to_string())? {
                out.push(entry_at(p, data.into()));
            }
        }
        Ok(out)
    }
}

/// What a build of these items copies and names, with each of these effects on it: the model and
/// particles, and the effects' own. Answers the items' names the builder offers.
fn builder_files(table: &[u8], names: &[&str], effects: &[Vec<String>], want: &mut Wanted) -> Result<Vec<String>, String> {
    let mut found: Vec<String> = Vec::new();
    for slot in item_builder_slots::item_slots(table).map_err(|e| e.to_string())? {
        for o in slot.options.iter().filter(|o| names.contains(&o.name.as_str())) {
            if !found.contains(&o.name) {
                found.push(o.name.clone());
            }
            for fx in effects {
                let Ok(built) = item_effect_patch(table, &o.id, fx, None, None, None) else { continue };
                for r in crate::game_check::asset_refs(&latin1(&built.block)) {
                    want.add(r);
                }
                for c in &built.assets.asset_copies {
                    // a hero's own model has no paths here: it is found in the hero's script
                    if let AssetCopy::Unit { from, to, .. } | AssetCopy::Path { from, to, .. } = c {
                        want.compiled(from);
                        want.compiled(to);
                    }
                }
            }
        }
    }
    Ok(found)
}

fn own_effects() -> impl Iterator<Item = Vec<String>> {
    data::item_effects().iter().map(|e| vec![e.id.clone()])
}

/// sandbox-pak <the real game> <out.vpk>: the sandbox's pak01. The item table, and what the app
/// reads out of the archive besides it: every hero's two portraits and script (the builder's hub
/// shows them, grouped by the attribute the script names), the sample items' files, the game's text
/// in the app's three languages and its chat file in every one, and what the arcana window builds
/// from. A few dozen MB; the real archive is tens of gigabytes.
pub fn sandbox_pak(real: &Path, out: &Path) -> Result<Value, String> {
    let index = Index::open(&real.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    let table = crate::game::items_game(&index)?;
    let mut want = Wanted::default();
    for slot in item_builder_slots::item_slots(&table).map_err(|e| e.to_string())? {
        for id in &slot.hero_ids {
            want.add(format!("panorama/images/heroes/npc_dota_hero_{id}_png.vtex_c"));
            want.add(format!("panorama/images/heroes/selection/npc_dota_hero_{id}_png.vtex_c"));
            want.add(format!("scripts/npc/heroes/npc_dota_hero_{id}.txt"));
        }
    }
    builder_files(&table, &BUILDER_SAMPLE, &own_effects().collect::<Vec<_>>(), &mut want)?;
    for lang in gamelang::DOTA_LANGUAGES {
        want.add(format!("resource/localization/chat_{lang}.txt"));
    }
    for file in ["dota", "items"] {
        for lang in ["english", "russian", "schinese"] {
            want.add(format!("resource/localization/{file}_{lang}.txt"));
        }
    }
    arcana_files(&index, "terrorblade-arcana", "terrorblade", &mut want);
    let mut entries = vec![entry_at(schema::SCHEMA_REL, table.clone().into())];
    let extras = want.read(&index)?;
    let files = extras.len();
    entries.extend(extras);
    write_file(out, &vpk::build(&entries))?;
    Ok(json!({ "table": table.len(), "files": files }))
}

/// What the arcana window builds an arcana from: the hero's particles and materials, the arcana's
/// models, its pictures and the plain ones they stand in for.
fn arcana_files(index: &Index, set: &str, hero: &str, want: &mut Wanted) {
    let recolor = data::recolor_sets().iter().find(|(id, _)| id == set).map(|(_, s)| s);
    let arcana = data::arcana_sets().iter().find(|(id, _)| id == set).map(|(_, s)| s);
    let (Some(recolor), Some(arcana)) = (recolor, arcana) else { return };
    let prefixes: Vec<&String> = recolor.own.iter().chain(&recolor.shared).chain(&recolor.materials).collect();
    for p in index.paths() {
        let colored = (p.ends_with(".vpcf_c") || p.ends_with(".vmat_c")) && prefixes.iter().any(|f| p.starts_with(f.as_str()));
        let model = arcana.models.iter().any(|(to, m)| to == p || m.from == p);
        let picture = p.starts_with("panorama/images/")
            && p.contains(hero)
            && (p.contains("_alt1") || p.contains("arcana") || !p.contains("/econ/"));
        if colored || model || picture {
            want.add(p.to_string());
        }
    }
}

/// sandbox-item <the sandbox's pak01> <the real game> <item name>...: the named items' files added
/// to the sandbox's pack, for building them in the app with any effect it offers.
pub fn sandbox_item(pak: &Path, real: &Path, names: &[&str]) -> Result<Value, String> {
    let own = Index::open(pak).map_err(|e| e.to_string())?;
    let table = crate::game::items_game(&own)?;
    let mut effects = vec![vec![]];
    effects.extend(own_effects());
    let offered = unusual_effects::offered_unusual(&table, |_| true).map_err(|e| e.to_string())?;
    effects.extend(offered.into_iter().map(|e| vec![e.id]));
    let mut want = Wanted::default();
    let found = builder_files(&table, names, &effects, &mut want)?;
    let real = Index::open(&real.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    want.order.retain(|p| !own.has(p));
    let have = Wanted { order: own.paths().map(String::from).collect(), ..Default::default() };
    let mut entries = have.read(&own)?;
    let added = want.read(&real)?;
    let files = added.len();
    entries.extend(added);
    drop(own);
    let next = pak.with_extension("vpk.new");
    write_file(&next, &vpk::build(&entries))?;
    std::fs::rename(&next, pak).map_err(|e| format!("{}: {e}", pak.display()))?;
    Ok(json!({ "found": found, "files": files }))
}

/// vpk-build <out.vpk>, with {"files": [{"path", "text"} or {"path", "from"}]} on stdin: a small
/// pack of the caller's own, each file's text given or read from disk.
pub fn vpk_build(out: &Path, request: &Value) -> Result<Value, String> {
    let mut entries = Vec::new();
    for f in request["files"].as_array().ok_or("no list of files")? {
        let path = f["path"].as_str().ok_or("a file without a path")?;
        let data = match (f["text"].as_str(), f["from"].as_str()) {
            (Some(text), _) => text.as_bytes().to_vec(),
            (None, Some(from)) => read_file(Path::new(from))?,
            _ => return Err(format!("{path}: neither text nor from")),
        };
        entries.push(entry_at(path, data.into()));
    }
    write_file(out, &vpk::build(&entries))?;
    Ok(json!({ "files": entries.len() }))
}

/// strip-patch <gameinfo_branchspecific.gi>: the app's search path taken out of the file.
pub fn strip_patch(file: &Path) -> Result<Value, String> {
    let before = latin1(&read_file(file)?);
    let after = patcher_gameinfo::strip_patch(&before);
    if after != before {
        write_file(file, &mm_core::kv::to_latin1(&after))?;
    }
    Ok(json!({ "stripped": after != before }))
}

/// catalog <user data>: the catalog as the app has it, brought down now.
pub fn catalog(user_data: &Path) -> Result<Value, String> {
    let catalog = Catalog::new(user_data, None, None, Box::new(net_fetch::now_ms));
    let all = catalog.load(&net_fetch::Net::new(net_fetch::now_ms), true)?;
    Ok(json!({ "source": RAW_BASE, "mods": all["mods"]["modsData"] }))
}

/// bench-install <mod.vpk> <game> <language>: the mod in a free slot of the language folder, by the
/// app's installer; where it went.
pub fn bench_install(mod_vpk: &Path, game: &Path, lang: &str) -> Result<Value, String> {
    // the installer keeps downloads and backups somewhere: for one file, a folder that goes again
    let scratch = std::env::temp_dir().join(format!("d2mm-bench-{}", std::process::id()));
    let inst = installer::Installer::new(Some(game.to_path_buf()), lang).with_user_data(&scratch);
    let placed = (|| {
        inst.ensure_lang_folder()?;
        let pak = inst.allocate_pak(&mut inst.used_pak_names()?, true)?;
        let to = inst.lang_folder()?.join(pak);
        file_tx::write_into(&read_file(mod_vpk)?, &to, None).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok::<_, String>(json!({ "file": to.display().to_string() }))
    })();
    let _ = std::fs::remove_dir_all(&scratch);
    placed
}

/// patch-state <game> [<backups>]: whether the app's search path is in the game and signed. With the
/// folder the app keeps its backups in, a patch that a Dota update unsigned or outdated is applied
/// again first, as the app does on its next start.
pub fn patch_state(game: &Path, heal: Option<&Path>) -> Result<Value, String> {
    let mut st = patcher::state(game, Some(patcher::FOLDER))?;
    if let Some(backups) = heal.filter(|_| st.patched && (st.outdated || (st.signable && !st.signed))) {
        patcher::apply(game, patcher::FOLDER, backups)?;
        st = patcher::state(game, Some(patcher::FOLDER))?;
    }
    let signatures = patcher::paths(game).signatures.display().to_string();
    Ok(json!({ "folder": patcher::FOLDER, "patched": st.patched, "signed": st.signed, "signable": st.signable,
        "outdated": st.outdated, "signatures": signatures }))
}

/// patch-apply <game> <backups>: the app's search path put into the game, as with safe mode off.
pub fn patch_apply(game: &Path, backups: &Path) -> Result<Value, String> {
    patcher::apply(game, patcher::FOLDER, backups)?;
    patch_state(game, None)
}
