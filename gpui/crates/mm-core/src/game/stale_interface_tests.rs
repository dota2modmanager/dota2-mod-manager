use super::*;

use crate::installer::Installer;
use crate::library::Library;
use crate::settings::Settings;

const LAYOUT: &str = "panorama/layout/play.vxml_c";
const PICTURE: &str = "panorama/images/play_button_png.vtex_c";

fn mark(level: &str, looks: &[&str]) -> Value {
    json!({ "level": level, "looks": looks, "layout": 1 })
}

#[test]
fn a_mark_counts_only_for_interface_files_and_the_look_it_names() {
    let rec = json!({ "categoryId": "parts", "name": "Play Button", "styleLabel": "Red" });
    let marks = |m: Value| json!({ "parts|Play Button|": m });
    assert_eq!(marked(&marks(mark("layout", &[])), &rec), Some(1));
    assert_eq!(marked(&marks(mark("layout", &["Red"])), &rec), Some(1));
    assert_eq!(marked(&marks(mark("layout", &["Blue"])), &rec), None);
    assert_eq!(marked(&marks(mark("models", &[])), &rec), None);
    assert_eq!(marked(&json!({}), &rec), None);
    let background = json!({ "categoryId": "backgrounds", "name": "Play Button" });
    assert_eq!(marked(&json!({ "backgrounds|Play Button|": mark("layout", &[]) }), &background), None);
}

#[test]
fn a_marked_mod_loses_the_games_layouts_and_one_with_nothing_else_goes_off() {
    let ud = std::env::temp_dir().join(format!("mm-stale-ui-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let vpk = |paths: &[&str]| {
        let entries: Vec<_> = paths.iter().map(|p| crate::vpk::entry_at(p, b"x".to_vec().into())).collect();
        crate::vpk::build(&entries)
    };
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), vpk(&[LAYOUT])).unwrap();

    let mut settings = Settings::new(&ud);
    let mut lib = Library::new(&ud);
    let inst = Installer::new(Some(game.clone()), "russian");
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    for (pak, name, paths) in
        [("pak61_dir.vpk", "Button", vec![LAYOUT, PICTURE]), ("pak62_dir.vpk", "Bare layout", vec![LAYOUT])]
    {
        std::fs::write(folder.join(pak), vpk(&paths)).unwrap();
        let rec = json!({ "name": name, "categoryId": "parts", "fileRef": "x.zip",
            "files": [{ "root": "lang", "relPath": pak }] });
        lib.add(&rec, None).unwrap();
    }
    let marks = json!({ "parts|Button|": mark("layout", &[]), "parts|Bare layout|": mark("layout", &[]) });

    let mut log = |_: String| {};
    let mut deployed = |_: std::collections::HashSet<String>| {};
    let mut ctx =
        Ctx { inst: &inst, lib: &mut lib, settings: &mut settings, log: &mut log, on_deployed: &mut deployed };
    let done = carry_stale(&mut ctx, &game, &marks, &mut |_| {});
    assert_eq!(done.carried, vec![json!("Button")]);
    assert_eq!(done.off, vec![json!("Bare layout")]);

    let rec = ctx.lib.list().iter().find(|r| r["name"] == "Button").unwrap().clone();
    assert!(rec["fpOriginal"].is_string());
    let pak = folder.join(rec["files"][0]["relPath"].as_str().unwrap());
    let left = crate::vpk::read_entries(&std::fs::read(&pak).unwrap(), &pak, None).unwrap();
    let left: Vec<String> = left.iter().map(|e| e.path()).collect();
    assert_eq!(left, vec![PICTURE.to_string()]);

    // a mod with two such files and a build that changed one: which one is not known, left alone
    let two = ["panorama/layout/play.vxml_c", "panorama/layout/other.vxml_c"];
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), vpk(&two)).unwrap();
    std::fs::write(folder.join("pak63_dir.vpk"), vpk(&two)).unwrap();
    let rec = json!({ "name": "Two", "categoryId": "parts", "fileRef": "x.zip",
        "files": [{ "root": "lang", "relPath": "pak63_dir.vpk" }] });
    ctx.lib.add(&rec, None).unwrap();
    let left = carry_stale(&mut ctx, &game, &json!({ "parts|Two|": mark("layout", &[]) }), &mut |_| {});
    assert!(left.carried.is_empty() && left.off.is_empty());

    // nothing left to take out
    let again = carry_stale(&mut ctx, &game, &marks, &mut |_| {});
    assert!(again.carried.is_empty() && again.off.is_empty());
    let _ = std::fs::remove_dir_all(ud);
}

/// Report 2N4FU2: the play button of a shared pack brought the old play page, and Dota did not start.
#[test]
fn a_marked_mod_in_a_pack_loses_them_in_the_packs_own_copy() {
    let ud = std::env::temp_dir().join(format!("mm-stale-pack-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let vpk = |paths: &[&str]| {
        let entries: Vec<_> = paths.iter().map(|p| crate::vpk::entry_at(p, b"x".to_vec().into())).collect();
        crate::vpk::build(&entries)
    };
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), vpk(&[LAYOUT])).unwrap();
    let mut settings = Settings::new(&ud);
    let mut lib = Library::new(&ud);
    let inst = Installer::new(Some(game.clone()), "russian").with_user_data(&ud);
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();

    let other = "models/heroes/axe/axe.vmdl_c";
    let mods: [(&str, &str, bool, &[&str]); 4] = [
        ("a", "Button", true, &[LAYOUT, PICTURE]),
        ("b", "Switched off", false, &[LAYOUT, PICTURE]),
        ("c", "Bare layout", true, &[LAYOUT]),
        ("d", "Hero", true, &[other]),
    ];
    let members: Vec<Value> = mods
        .iter()
        .map(|(id, name, on, _)| json!({ "id": id, "name": name, "categoryId": "parts", "styleLabel": null, "enabled": on }))
        .collect();
    let rec =
        json!({ "name": "Shared pack", "categoryId": "combined", "kind": "pack", "files": [], "members": members });
    let pack = lib.add(&rec, None).unwrap();
    let pack_id = crate::js::string(&pack["id"]);
    std::fs::create_dir_all(inst.pack_folder(&pack_id)).unwrap();
    for (id, _, _, paths) in &mods {
        std::fs::write(inst.pack_member_file(&pack_id, id), vpk(paths)).unwrap();
    }
    crate::owner_packs::deploy_into(&inst, &mut lib, &pack).unwrap();
    let held = |file: &Path| {
        let left = crate::vpk::read_entries(&std::fs::read(file).unwrap(), file, None).unwrap();
        let mut left: Vec<String> = left.iter().map(|e| e.path()).collect();
        left.sort();
        left
    };
    let deployed = |lib: &Library| {
        let rec = lib.list().iter().find(|r| r["kind"] == "pack").unwrap().clone();
        (held(&folder.join(rec["files"][0]["relPath"].as_str().unwrap())), rec)
    };
    assert!(deployed(&lib).0.contains(&LAYOUT.to_string()), "the pack brings the old page");

    let marks = json!({ "parts|Button|": mark("layout", &[]), "parts|Switched off|": mark("layout", &[]),
        "parts|Bare layout|": mark("layout", &[]) });
    let (mut log, mut on_deployed) = (|_: String| {}, |_: std::collections::HashSet<String>| {});
    let mut ctx =
        Ctx { inst: &inst, lib: &mut lib, settings: &mut settings, log: &mut log, on_deployed: &mut on_deployed };
    let done = carry_stale(&mut ctx, &game, &marks, &mut |_| {});
    assert_eq!(done.carried, vec![json!("Button"), json!("Switched off")]);
    assert_eq!(done.off, vec![json!("Bare layout")]);
    let again = carry_stale(&mut ctx, &game, &marks, &mut |_| {});
    assert!(again.carried.is_empty() && again.off.is_empty(), "nothing left to take out");

    let (paths, rec) = deployed(&lib);
    assert_eq!(paths, vec![other.to_string(), PICTURE.to_string()]);
    let on: Vec<_> = rec["members"].as_array().unwrap().iter().map(|m| m["enabled"] == true).collect();
    assert_eq!(on, [true, false, false, true]);
    assert_eq!(held(&inst.pack_member_file(&pack_id, "b")), vec![PICTURE.to_string()]);
    let _ = std::fs::remove_dir_all(ud);
}
