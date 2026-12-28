//! A build in three steps (begin, make, finish), as the shell runs it in the background: the
//! state is let go while it is made, so what changed meanwhile must not be written over.

use super::*;
use crate::schema_deploy::SCHEMA_VPK;
use std::sync::atomic::{AtomicUsize, Ordering};

fn item(id: &str, name: &str) -> String {
    format!(
        "		\"{id}\"
		{{
			\"name\"		\"{name}\"
			\"prefab\"		\"default_item\"
		}}
"
    )
}

fn large(count: usize) -> Vec<u8> {
    let body: String = (1..=count).map(|i| item(&i.to_string(), &format!("Item {i}"))).collect();
    format!(
        "\"items_game\"
{{
	\"items\"
	{{
{body}	}}
}}
"
    )
    .into_bytes()
}

fn has(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mm-schema-steps-{label}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn game_with(label: &str, text: &[u8]) -> TempDir {
    let dir = TempDir::new(label);
    std::fs::create_dir_all(dir.0.join("dota")).unwrap();
    std::fs::write(dir.0.join("dota").join("pak01_dir.vpk"), schema_deploy::build_schema_vpk(text, &[])).unwrap();
    dir
}

/// The library, the settings and the installer of a game whose table is `text`, with the patch on.
struct Setup {
    game: TempDir,
    _ud: TempDir,
    inst: crate::installer::Installer,
    lib: crate::library::Library,
    settings: crate::settings::Settings,
}

fn set_up(label: &str, text: &[u8]) -> Setup {
    let game = game_with(label, text);
    let ud = TempDir::new(&format!("{label}-ud"));
    let inst = crate::installer::Installer::new(Some(game.0.clone()), "russian");
    let lib = crate::library::Library::new(&ud.0);
    let mut settings = crate::settings::Settings::new(&ud.0);
    settings.set("dotaGamePath", json!(game.0.to_string_lossy())).unwrap();
    settings.set("schemaPatch", json!(true)).unwrap();
    Setup { game, _ud: ud, inst, lib, settings }
}

/// A mod in the library whose record changes item `id`.
fn add_mod(lib: &mut crate::library::Library, name: &str, id: &str, new_name: &str) -> serde_json::Value {
    let rec = lib.add(&json!({ "name": name, "categoryId": "imported", "files": [] }), None).unwrap();
    let block = item(id, new_name);
    lib.update(&rec["id"], &json!({ "schema": [{ "id": id, "name": new_name, "block": block }] }), None).unwrap();
    rec
}

fn table_written(game: &Path) -> Option<Vec<u8>> {
    let pak = game.join(crate::patcher::FOLDER).join(SCHEMA_VPK);
    std::fs::read(pak).ok()
}

#[test]
fn a_build_made_in_three_steps_writes_the_same_table_as_one_made_at_once() {
    use crate::schema_service::{Begun, Ctx, SchemaService};
    let mut s = set_up("steps", &large(1200));
    valve_files(&s.game.0);
    add_mod(&mut s.lib, "Renamer", "2", "Renamed");
    let mut svc = SchemaService::new(&s._ud.0, false);
    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &s.inst, lib: &mut s.lib, settings: &mut s.settings, log: &mut log, on_deployed: &mut deployed };
    let Begun::Job(job) = svc.begin(&mut ctx) else { panic!("a mod with a block is a build to make") };
    let made = SchemaService::make(job, &|| false, &mut |_, _| {}, &mut |_| {});
    let out = svc.finish(&mut ctx, made, &|| false);
    assert!(out.ok && out.deployed == Some(true), "{out:?}");
    assert_eq!(out.patches, Some(1));
    let pak = table_written(&s.game.0).expect("the table was written");
    assert!(has(&pak, "\"Renamed\""));
    assert_eq!(ctx.settings.get("schemaPending"), Some(&json!(false)));
}

#[test]
fn a_build_whose_library_changed_while_it_was_made_is_not_written() {
    use crate::schema_service::{Begun, Ctx, SchemaService};
    let mut s = set_up("changed", &large(1200));
    valve_files(&s.game.0);
    add_mod(&mut s.lib, "Renamer", "2", "Renamed");
    let mut svc = SchemaService::new(&s._ud.0, false);
    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let job = {
        let mut ctx = Ctx {
            inst: &s.inst,
            lib: &mut s.lib,
            settings: &mut s.settings,
            log: &mut log,
            on_deployed: &mut deployed,
        };
        let Begun::Job(job) = svc.begin(&mut ctx) else { panic!("a build to make") };
        job
    };
    // made with nothing held: the window turned the mod off meanwhile
    let made = SchemaService::make(job, &|| false, &mut |_, _| {}, &mut |_| {});
    let id = s.lib.list()[0]["id"].clone();
    s.lib.update(&id, &json!({ "enabled": false }), None).unwrap();
    let mut ctx =
        Ctx { inst: &s.inst, lib: &mut s.lib, settings: &mut s.settings, log: &mut log, on_deployed: &mut deployed };
    let out = svc.finish(&mut ctx, made, &|| false);
    assert_eq!(out.superseded, Some(true), "{out:?}");
    assert_eq!(table_written(&s.game.0), None, "a table of a library that is gone was written");
    // still owed: the next start builds it
    assert_eq!(ctx.settings.get("schemaPending"), Some(&json!(true)));
}

#[test]
fn a_build_begun_while_another_was_made_wins_and_the_older_one_is_not_written() {
    use crate::schema_service::{Begun, Ctx, SchemaService};
    let mut s = set_up("newer", &large(1200));
    valve_files(&s.game.0);
    add_mod(&mut s.lib, "Renamer", "2", "Renamed");
    let mut svc = SchemaService::new(&s._ud.0, false);
    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &s.inst, lib: &mut s.lib, settings: &mut s.settings, log: &mut log, on_deployed: &mut deployed };
    let Begun::Job(older) = svc.begin(&mut ctx) else { panic!("a build to make") };
    let older = SchemaService::make(older, &|| false, &mut |_, _| {}, &mut |_| {});
    // a build in place (the patch switched, a repair) ran to the end meanwhile
    let newer = svc.refresh(&mut ctx, &|| false, &mut |_, _| {});
    assert_eq!(newer.deployed, Some(true), "{newer:?}");
    std::fs::remove_file(s.game.0.join(crate::patcher::FOLDER).join(SCHEMA_VPK)).unwrap();
    let out = svc.finish(&mut ctx, older, &|| false);
    assert_eq!(out.superseded, Some(true), "{out:?}");
    assert_eq!(table_written(&s.game.0), None, "the older build wrote over the newer one");
}

const GAMEINFO: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\t\t\tdota\n\t\t\tGame\t\t\t\tcore\n\t\t\tMod\t\t\t\t\tdota\n\t\t\tWrite\t\t\t\tdota\n\t\t}\n\t}\n}\n";
const BRANCH: &str = "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n";

/// The files the patch works on, as Valve ships them: the game's own gameinfo and a signature
/// list with an entry for the branch file.
fn valve_files(game: &Path) {
    let p = patcher::paths(game);
    std::fs::create_dir_all(p.signatures.parent().unwrap()).unwrap();
    std::fs::write(&p.gameinfo, GAMEINFO).unwrap();
    std::fs::write(&p.branch, BRANCH).unwrap();
    let h = crate::patcher_signatures::file_hashes(BRANCH.as_bytes());
    let list = format!(
        "...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:{};CRC:{}\r\nDIGEST:{}\r\n",
        h.sha1,
        h.crc,
        "c".repeat(64)
    );
    std::fs::write(&p.signatures, list).unwrap();
}

/// What a Dota update or Steam's check does to a patched game: Valve's list back, our line out.
fn lose_the_line(game: &Path) {
    let sig = patcher::paths(game).signatures;
    let text = String::from_utf8(std::fs::read(&sig).unwrap()).unwrap();
    std::fs::write(&sig, crate::patcher_signatures::strip_signatures(&text)).unwrap();
}

fn heal_with(s: &mut Setup, svc: &mut SchemaService) -> Healed {
    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &s.inst, lib: &mut s.lib, settings: &mut s.settings, log: &mut log, on_deployed: &mut deployed };
    svc.heal(&mut ctx, true)
}

#[test]
fn safe_mode_takes_a_patch_whose_line_is_gone_off_the_game() {
    let mut s = set_up("heal-safe-unsigned", &large(1200));
    valve_files(&s.game.0);
    let p = patcher::paths(&s.game.0);
    let mut svc = SchemaService::new(&s._ud.0, false);
    patcher::apply(&s.game.0, patcher::FOLDER, &svc.backup_dir).unwrap();
    lose_the_line(&s.game.0);
    s.settings.set("schemaPatch", json!(false)).unwrap();
    let st = patcher::state(&s.game.0, Some(patcher::FOLDER)).unwrap();
    assert!(st.patched && st.signable && !st.signed, "the setup is a patch left unsigned");

    let out = heal_with(&mut s, &mut svc);
    assert!(out.ok, "{out:?}");
    assert_eq!(out.healed, vec!["vanilla"]);
    assert_eq!(std::fs::read_to_string(&p.gameinfo).unwrap(), GAMEINFO, "the game's own gameinfo is back");
    let sig = std::fs::read_to_string(&p.signatures).unwrap();
    assert!(!crate::patcher_signatures::has_signature_patch(&sig), "no line of ours");
}

#[test]
fn safe_mode_leaves_a_vanilla_game_alone() {
    let mut s = set_up("heal-safe-vanilla", &large(1200));
    valve_files(&s.game.0);
    let p = patcher::paths(&s.game.0);
    let before = [&p.gameinfo, &p.branch, &p.signatures].map(|f| std::fs::read(f).unwrap());
    s.settings.set("schemaPatch", json!(false)).unwrap();
    let mut svc = SchemaService::new(&s._ud.0, false);

    let out = heal_with(&mut s, &mut svc);
    assert!(out.ok && out.healed.is_empty(), "{out:?}");
    let after = [&p.gameinfo, &p.branch, &p.signatures].map(|f| std::fs::read(f).unwrap());
    assert_eq!(before, after, "nothing written");
    assert!(!svc.backup_dir.exists(), "not even a backup");
}

#[test]
fn patch_mode_signs_a_current_patch_again_without_rewriting_gameinfo() {
    let mut s = set_up("heal-resign", &large(1200));
    valve_files(&s.game.0);
    let p = patcher::paths(&s.game.0);
    let mut svc = SchemaService::new(&s._ud.0, false);
    patcher::apply(&s.game.0, patcher::FOLDER, &svc.backup_dir).unwrap();
    lose_the_line(&s.game.0);
    let (gameinfo, branch) = (std::fs::read(&p.gameinfo).unwrap(), std::fs::read(&p.branch).unwrap());

    let out = heal_with(&mut s, &mut svc);
    assert!(out.ok, "{out:?}");
    assert!(out.healed.contains(&"patch"), "{out:?}");
    let st = patcher::state(&s.game.0, Some(patcher::FOLDER)).unwrap();
    assert!(st.patched && st.signed);
    assert_eq!(std::fs::read(&p.gameinfo).unwrap(), gameinfo, "gameinfo.gi not rewritten");
    assert_eq!(std::fs::read(&p.branch).unwrap(), branch, "the branch file not rewritten");
}

#[test]
fn safe_mode_takes_even_a_signed_current_patch_off_the_game() {
    let mut s = set_up("heal-safe-signed", &large(1200));
    valve_files(&s.game.0);
    let p = patcher::paths(&s.game.0);
    let mut svc = SchemaService::new(&s._ud.0, false);
    patcher::apply(&s.game.0, patcher::FOLDER, &svc.backup_dir).unwrap();
    s.settings.set("schemaPatch", json!(false)).unwrap();
    let st = patcher::state(&s.game.0, Some(patcher::FOLDER)).unwrap();
    assert!(st.patched && st.signed && !st.outdated, "the setup is a patch in good order");

    let out = heal_with(&mut s, &mut svc);
    assert!(out.ok, "{out:?}");
    assert_eq!(out.healed, vec!["vanilla"]);
    assert_eq!(std::fs::read_to_string(&p.gameinfo).unwrap(), GAMEINFO);
    let sig = std::fs::read_to_string(&p.signatures).unwrap();
    assert!(!crate::patcher_signatures::has_signature_patch(&sig));
}

#[test]
fn mods_switched_off_leave_valves_files_and_the_patch_comes_back_with_them() {
    let mut s = set_up("master-off", &large(1200));
    valve_files(&s.game.0);
    std::fs::create_dir_all(s.game.0.join("dota_russian")).unwrap();
    add_mod(&mut s.lib, "Rifle", "7", "Modded");
    let p = patcher::paths(&s.game.0);
    let bytes = || [&p.gameinfo, &p.branch, &p.signatures].map(|f| std::fs::read(f).unwrap());
    let valve = bytes();
    let mut svc = SchemaService::new(&s._ud.0, false);
    let refresh = |s: &mut Setup, svc: &mut SchemaService, on: Option<bool>| {
        let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
        let mut ctx = Ctx {
            inst: &s.inst,
            lib: &mut s.lib,
            settings: &mut s.settings,
            log: &mut log,
            on_deployed: &mut deployed,
        };
        match on {
            Some(on) => svc.set_enabled(&mut ctx, on),
            None => json!(svc.refresh(&mut ctx, &|| false, &mut |_, _| {})),
        }
    };
    let r = refresh(&mut s, &mut svc, Some(true));
    assert_eq!(r["deployed"], true, "{r}");
    assert!(patcher::state(&s.game.0, Some(patcher::FOLDER)).unwrap().patched);

    s.inst.set_master_enabled(false).unwrap();
    // an edit an older version left under mods that are off goes at the next start
    assert_eq!(heal_with(&mut s, &mut svc).healed, vec!["vanilla"]);
    assert_eq!(bytes(), valve);
    assert_eq!(refresh(&mut s, &mut svc, None)["deployed"], false);
    // a start, a patch or the table's own switch do not put the edit back
    assert!(heal_with(&mut s, &mut svc).healed.is_empty());
    refresh(&mut s, &mut svc, Some(true));
    assert_eq!(bytes(), valve, "the files Dota checks, as Valve shipped them");
    assert_eq!(s.settings.get("schemaPatch"), Some(&json!(true)), "the setting stays");
    assert_eq!(state(&s.inst, &s.lib, &s.settings, false)["modsOff"], true);

    s.inst.set_master_enabled(true).unwrap();
    assert_eq!(refresh(&mut s, &mut svc, None)["deployed"], true);
    let st = patcher::state(&s.game.0, Some(patcher::FOLDER)).unwrap();
    assert!(st.patched && st.signed, "the table is of no use without its search path");
    // the switch alone, with no start in between
    s.inst.set_master_enabled(false).unwrap();
    refresh(&mut s, &mut svc, None);
    assert_eq!(bytes(), valve);
}

#[test]
fn turning_the_table_off_reverts_the_patch_even_when_the_pak_cannot_be_removed() {
    let mut s = set_up("off-undeploy-fails", &large(1200));
    valve_files(&s.game.0);
    let p = patcher::paths(&s.game.0);
    let mut svc = SchemaService::new(&s._ud.0, false);
    patcher::apply(&s.game.0, patcher::FOLDER, &svc.backup_dir).unwrap();
    // a folder where the pak should be: removing it as a file fails
    let pak = s.game.0.join(patcher::FOLDER).join(SCHEMA_VPK);
    std::fs::create_dir_all(pak.join("stuck")).unwrap();

    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &s.inst, lib: &mut s.lib, settings: &mut s.settings, log: &mut log, on_deployed: &mut deployed };
    let out = svc.set_enabled(&mut ctx, false);
    assert!(out.get("error").is_some(), "the failure is still told: {out}");
    assert_eq!(std::fs::read_to_string(&p.gameinfo).unwrap(), GAMEINFO, "the patch is off the game");
    let sig = std::fs::read_to_string(&p.signatures).unwrap();
    assert!(!crate::patcher_signatures::has_signature_patch(&sig));
}

#[test]
fn stock_look_yields_to_existing_ids_and_paths_and_budgets_alphabetically() {
    use crate::vpk::{empty, entry_at};
    let mk = |id: &str, files: &[&str]| SchemaPatch {
        id: id.into(),
        block: Vec::new(),
        assets: files.iter().map(|f| entry_at(f, empty())).collect(),
        source: String::new(),
    };
    let list = [mk("200", &["own/taken.vmdl_c"])];
    let beneath = [entry_at("under/base.vmdl_c", empty())];
    let stock = vec![
        ("npc_dota_hero_axe".into(), mk("200", &["axe/other.vmdl_c"])), // same id as list -> dropped
        ("npc_dota_hero_axe".into(), mk("201", &["Own/Taken.vmdl_c", "axe/keep.vmdl_c"])), // colliding asset dropped
        ("npc_dota_hero_axe".into(), mk("202", &["under/base.vmdl_c"])), // only asset in beneath -> dropped
        ("npc_dota_hero_lina".into(), mk("301", &["lina/a.vmdl_c", "lina/b.vmdl_c"])),
    ];
    // table (1) + list (1) + beneath (1) = 3; budget 4 lets axe (+1) in and leaves lina (+2) out
    let kept = budget_stock_patches(stock, &list, &beneath, &["axe".into(), "lina".into()], 4);
    assert_eq!(kept.patches.len(), 1);
    assert_eq!(kept.patches[0].id, "201");
    assert_eq!(kept.patches[0].assets.len(), 1);
    assert_eq!(kept.patches[0].assets[0].path(), "axe/keep.vmdl_c");
    assert_eq!(kept.left, ["lina"]);
}

#[test]
fn stock_props_yields_to_existing_ids_and_paths_while_keeping_visuals_only_patches() {
    use crate::vpk::{empty, entry_at};
    let mk = |id: &str, files: &[&str]| SchemaPatch {
        id: id.into(),
        block: Vec::new(),
        assets: files.iter().map(|f| entry_at(f, empty())).collect(),
        source: String::new(),
    };
    let list = [mk("200", &["own/taken.vmdl_c"])];
    let beneath = [entry_at("under/base.vmdl_c", empty())];
    let patches = vec![
        mk("200", &["ward/other.vmdl_c"]),                    // same id as list -> dropped
        mk("201", &["Own/Taken.vmdl_c", "ward/keep.vmdl_c"]), // colliding asset dropped
        mk("301", &["under/base.vmdl_c"]),                    // asset in beneath, block kept
        mk("302", &["courier/shared.vmdl_c"]),                // kept with asset
        mk("303", &["courier/shared.vmdl_c"]),                // duplicate asset dropped, block kept
    ];
    let (kept, wards, couriers) = filter_stock_props(patches, 2, &list, &beneath);
    assert_eq!(wards, 1);
    assert_eq!(couriers, 3);
    let ids: Vec<&str> = kept.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["201", "301", "302", "303"]);
    assert_eq!(kept[0].assets.iter().map(|e| e.path()).collect::<Vec<_>>(), ["ward/keep.vmdl_c"]);
    assert!(kept[1].assets.is_empty());
    assert_eq!(kept[2].assets.iter().map(|e| e.path()).collect::<Vec<_>>(), ["courier/shared.vmdl_c"]);
    assert!(kept[3].assets.is_empty());
}

#[test]
fn plan_stock_others_switch_overrides_stock_look_excluded_only_while_plan_is_active() {
    let dir = std::env::temp_dir().join(format!("mm-schema-plan-stock-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Settings::new(&dir);
    s.set("matchMode", json!(true)).unwrap();
    s.set("matchPlanned", json!(true)).unwrap();
    s.set("matchPlanHeroes", json!(["luna", "axe"])).unwrap();
    s.set("stockLookOn", json!(true)).unwrap();
    s.set("stockLookExcluded", json!(["pudge", "lina"])).unwrap();

    // switch off: Settings' stockLookOn + stockLookExcluded stay unchanged
    let (on, excl) = stock_look_inputs(&s);
    assert!(on);
    assert_eq!(excl, HashSet::from(["pudge".into(), "lina".into()]));

    // switch on while plan is active: excluded becomes ONLY the planned heroes
    s.set("matchPlanStockOthers", json!(true)).unwrap();
    let (on, excl) = stock_look_inputs(&s);
    assert!(on);
    assert_eq!(excl, HashSet::from(["luna".into(), "axe".into()]));

    // even when global stockLookOn is off, switch on while plan is active runs stock_look with planned excluded
    s.set("stockLookOn", json!(false)).unwrap();
    let (on, excl) = stock_look_inputs(&s);
    assert!(on);
    assert_eq!(excl, HashSet::from(["luna".into(), "axe".into()]));

    // once plan is cleared (or Restart & play), behaviour falls back to Settings
    s.set("matchPlanHeroes", json!([])).unwrap();
    s.set("matchPlanned", json!(false)).unwrap();
    let (on, excl) = stock_look_inputs(&s);
    assert!(!on);
    assert_eq!(excl, HashSet::from(["pudge".into(), "lina".into()]));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stock_look_without_the_table_writes_the_default_cosmetics_as_a_pak_of_files() {
    use crate::schema_service::{Begun, Ctx, SchemaService};
    let table = include_str!("stock_files_tests.rs");
    let text = table.split("const TABLE: &str = r#\"").nth(1).unwrap().split("\"#;").next().unwrap().as_bytes();
    let empty = crate::vpk::entry_at("particles/dev/empty_particle.vpcf_c", b"EMPTY".to_vec().into());
    let game = TempDir::new("stockfiles");
    std::fs::create_dir_all(game.0.join("dota")).unwrap();
    std::fs::write(game.0.join("dota").join("pak01_dir.vpk"), schema_deploy::build_schema_vpk(text, &[empty])).unwrap();
    let ud = TempDir::new("stockfiles-ud");
    let inst = crate::installer::Installer::new(Some(game.0.clone()), "russian");
    let mut lib = crate::library::Library::new(&ud.0);
    let mut settings = crate::settings::Settings::new(&ud.0);
    settings.set("dotaGamePath", json!(game.0.to_string_lossy())).unwrap();
    settings.set("schemaPatch", json!(false)).unwrap();
    settings.set("stockLookOn", json!(true)).unwrap();
    settings.set("stockLookExcluded", json!(["lina"])).unwrap();
    let mut svc = SchemaService::new(&ud.0, true);
    let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &inst, lib: &mut lib, settings: &mut settings, log: &mut log, on_deployed: &mut deployed };
    let Begun::Job(job) = svc.begin(&mut ctx) else { panic!("stock look with no picks is still a build") };
    let made = SchemaService::make(job, &|| false, &mut |_, _| {}, &mut |_| {});
    let out = svc.finish(&mut ctx, made, &|| false);
    assert!(out.ok, "{out:?}");
    assert!(table_written(&game.0).is_none(), "the table stays off");
    let rec = lib.list().iter().find(|r| crate::item_files_service::is_item_files_record(r)).cloned().expect("a pak");
    let rel = rec["files"][0]["relPath"].as_str().expect("a file in the language folder").to_string();
    let lang = inst.ensure_lang_folder().unwrap();
    let pak = std::fs::read(lang.join(&rel)).unwrap();
    assert!(has(&pak, "paid_flame"), "axe's paid effect is in the pak");
    assert!(!has(&pak, "hair_fire"), "an excluded hero keeps their cosmetics");
}

/// The bytes of `path` in the pak at `at`.
fn in_pak(at: &Path, path: &str) -> Option<Vec<u8>> {
    crate::vpk::Index::open(at).ok()?.read(path).ok().flatten()
}

#[test]
fn a_mod_goes_over_the_item_worn_in_dota_with_the_table_and_without_and_comes_off_it_again() {
    use crate::vpk::entry_at;
    use crate::worn_in_dota::tests::{item as worn, soc};
    let table = include_str!("stock_files_tests.rs");
    let small = table.split("const TABLE: &str = r#\"").nth(1).unwrap().split("\"#;").next().unwrap();
    // a game's table is never this small: the same items among many more
    let filler: String = (1000..3000).map(|i| item(&i.to_string(), "Filler")).collect();
    let text = small.replacen("\"100\"", &format!("{filler}\t\t\"100\""), 1);
    let text = text.as_bytes();
    let (own, theirs) = ("models/heroes/axe/axe_weapon.vmdl_c", "models/items/axe/paid_blade.vmdl_c");
    let empty = entry_at("particles/dev/empty_particle.vpcf_c", b"EMPTY".to_vec().into());
    let mut s = set_up("worn-in-dota", text);
    valve_files(&s.game.0);
    let dota = s.game.0.join("dota");
    std::fs::write(dota.join("pak01_dir.vpk"), schema_deploy::build_schema_vpk(text, &[empty])).unwrap();
    std::fs::write(dota.join("cache_7_1.soc"), soc(&[worn(200, 0, &[(2, 0)]), worn(300, 0, &[(25, 0)])])).unwrap();
    let lang = s.inst.ensure_lang_folder().unwrap();
    let modded = crate::vpk::build(&[entry_at(own, b"MOD".to_vec().into())]);
    std::fs::write(lang.join("pak30_dir.vpk"), modded).unwrap();
    let mut svc = SchemaService::new(&s._ud.0, true);
    let mut refresh = |s: &mut Setup| {
        let (mut log, mut deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
        let mut ctx = crate::schema_service::Ctx {
            inst: &s.inst,
            lib: &mut s.lib,
            settings: &mut s.settings,
            log: &mut log,
            on_deployed: &mut deployed,
        };
        let changed = ctx.worn_changed();
        let out = svc.refresh(&mut ctx, &|| false, &mut |_, _| {});
        assert!(out.ok && !ctx.worn_changed(), "{out:?}");
        changed
    };

    assert!(refresh(&mut s));
    let table_pak = s.game.0.join(crate::patcher::FOLDER).join(SCHEMA_VPK);
    assert_eq!(in_pak(&table_pak, theirs).as_deref(), Some(&b"MOD"[..]));
    let made = table_written(&s.game.0).unwrap();
    assert!(!has(&made, "paid_flame") && has(&made, "hair_fire"), "the worn item of a hero with no mod is itself");

    s.settings.set("schemaPatch", json!(false)).unwrap();
    assert!(!refresh(&mut s));
    let pak = |s: &Setup| {
        let rec = s.lib.list().iter().find(|r| crate::item_files_service::is_item_files_record(r)).cloned()?;
        Some(lang.join(rec["files"][0]["relPath"].as_str()?))
    };
    let at = pak(&s).expect("a pak of files");
    assert_eq!(in_pak(&at, theirs).as_deref(), Some(&b"MOD"[..]));
    assert_eq!(in_pak(&at, "particles/econ/items/axe/paid_flame.vpcf_c").as_deref(), Some(&b"EMPTY"[..]));

    // 4d4mf, 2026-12-27: a mod that has the worn item's model too keeps it, whatever its plain one is
    let both = crate::vpk::build(&[entry_at(own, b"MOD".to_vec().into()), entry_at(theirs, b"ITS OWN".to_vec().into())]);
    std::fs::write(lang.join("pak30_dir.vpk"), both).unwrap();
    refresh(&mut s);
    assert_eq!(in_pak(&pak(&s).expect("its effects are still off"), theirs), None);
    s.settings.set("schemaPatch", json!(true)).unwrap();
    refresh(&mut s);
    assert_eq!(in_pak(&table_pak, theirs), None);
    s.settings.set("schemaPatch", json!(false)).unwrap();
    refresh(&mut s);

    s.settings.set("replaceWorn", json!(false)).unwrap();
    assert!(refresh(&mut s));
    assert!(pak(&s).is_none(), "nothing is written over the worn item any more");
}
