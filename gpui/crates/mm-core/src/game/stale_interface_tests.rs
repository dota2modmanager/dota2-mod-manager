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
