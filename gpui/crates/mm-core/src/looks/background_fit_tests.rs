use super::*;

use crate::installer::Installer;
use crate::library::Library;

fn open(path: &str) -> crate::vpk::Index {
    crate::vpk::Index::open(std::path::Path::new(path)).unwrap()
}

/// On the game's files, with catalog backgrounds unpacked into `MM_TEST_BACKGROUNDS`: every one
/// of the movie shape gives a pak.
#[test]
fn catalog_backgrounds_are_fitted_to_the_game() {
    let (Ok(pak), Ok(dir)) = (std::env::var("MM_TEST_PAK01"), std::env::var("MM_TEST_BACKGROUNDS")) else { return };
    let game = open(&pak);
    let read = |p: &str| game.read(p).map_err(|e| e.to_string());
    let (mut fitted, mut bare, mut other) = (0, 0, Vec::new());
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let ix = crate::vpk::Index::open(&path).unwrap();
        let paths: Vec<String> = ix.paths().map(str::to_lowercase).collect();
        let theirs = |p: &str| ix.read(p).map_err(|e| e.to_string());
        let Some(m) = look_at(&paths, &theirs) else {
            other.push(path.file_name().unwrap().to_string_lossy().into_owned());
            continue;
        };
        let made = entries(&read, &m).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(made.len(), 3 + usize::from(m.bare_home) + usize::from(m.old_play));
        let manager = made.iter().find(|e| e.path() == MANAGER).unwrap();
        assert!(layout_holds(&manager.data, b"DOTADashboardBackgroundLastMatch"));
        let main = made.iter().find(|e| e.path() == "panorama/layout/dashboard.vxml_c").unwrap();
        assert!(layout_holds(&main.data, b"DOTADashboardBackgroundLastMatch"));
        assert!(!layout_holds(&main.data, b"DOTABackgroundDarkCarnival"));
        let last = made.iter().find(|e| e.path().ends_with("dashboard_background_last_match.vxml_c")).unwrap();
        assert!(layout_holds(&last.data, format!("s2r://{}", m.movie).as_bytes()), "{}", path.display());
        if m.bare_home {
            let home = made.iter().find(|e| e.path() == HOME).unwrap();
            assert!(layout_holds(&home.data, b"visibility: collapse;"), "{}", path.display());
        }
        fitted += 1;
        bare += usize::from(m.bare_home);
    }
    println!("fitted {fitted} ({bare} without the right column), left as they are {}: {other:?}", other.len());
    assert!(fitted > 100);
}

#[test]
fn a_pak_that_is_not_a_movie_background_is_left_alone() {
    let none = |_: &str| Ok(None);
    assert_eq!(look_at(&["a.webm".into()], &none), None);
}

/// The app's fit and panels paks and the music are not a background the player chose; the player's
/// own is. A non-background category is never read.
#[test]
fn only_a_chosen_background_counts_as_one() {
    let inst = Installer::new(None, "russian");
    assert!(is_menu_background(&inst, &json!({ "generated": { "background": "sha" } })));
    assert!(!is_menu_background(&inst, &json!({ "generated": { "backgroundFit": "id" } })));
    assert!(!is_menu_background(&inst, &json!({ "generated": { "menuPanels": true } })));
    assert!(!is_menu_background(&inst, &json!({ "generated": { "music": true } })));
    assert!(!is_menu_background(&inst, &json!({ "categoryId": "hud" })));
}

/// Only one menu background shows: the game reads the first copy of the layouts. Picking a new one
/// turns the others off — the player's own background and an older catalog mod both step aside — so
/// the new one is the background in force, not the one that happened to load first.
#[test]
fn choosing_a_background_switches_the_others_off() {
    let ud = std::env::temp_dir().join(format!("mm-bg-choice-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let inst = Installer::new(Some(game.clone()), "russian");
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let mut lib = Library::new(&ud);

    // a catalog movie background: the manager layout points the menu at the last match's background
    let manager =
        crate::resource::made(&[("LaCo", crate::resource::made_kv3(&[("name", "DOTADashboardBackgroundLastMatch")]))]);
    let bg = |movie: &str| {
        crate::vpk::build(&[
            crate::vpk::entry_at(MANAGER, manager.clone().into()),
            crate::vpk::entry_at(movie, b"webm".to_vec().into()),
        ])
    };
    for (slot, movie) in [("pak02", "d2mm/own.webm"), ("pak30", "d2mm/old.webm"), ("pak31", "d2mm/new.webm")] {
        std::fs::write(folder.join(format!("{slot}_dir.vpk")), bg(movie)).unwrap();
    }
    let add = |lib: &mut Library, name: &str, rel: &str| {
        let rec = json!({ "name": name, "categoryId": "backgrounds", "files": [{ "root": "lang", "relPath": rel }] });
        lib.add(&rec, None).unwrap()["id"].clone()
    };
    let own = add(&mut lib, "Own", "pak02_dir.vpk");
    lib.update(&own, &json!({ "generated": { "background": "sha" } }), None).unwrap();
    let old = add(&mut lib, "Old", "pak30_dir.vpk");
    let new = add(&mut lib, "New", "pak31_dir.vpk");

    assert!(is_menu_background(&inst, lib.find(&own).unwrap()));
    assert!(is_menu_background(&inst, lib.find(&old).unwrap()));
    // the player's own background loads first, so it is the one the game shows and nothing is fitted
    assert!(in_force(&inst, &lib).is_none());

    // choosing the new catalog background turns the own and the older one off
    let off = disable_other_backgrounds(&inst, &mut lib, Some(&new));
    assert_eq!(off, vec![json!("Own"), json!("Old")]);
    assert_eq!(lib.find(&own).unwrap()["enabled"], json!(false));
    assert_eq!(lib.find(&old).unwrap()["enabled"], json!(false));
    assert_ne!(lib.find(&new).unwrap()["enabled"], json!(false));
    // now the new one is the background in force
    let (force, m) = in_force(&inst, &lib).unwrap();
    assert_eq!(force["id"], new);
    assert_eq!(m.movie, "d2mm/new.webm");

    let _ = std::fs::remove_dir_all(ud);
}

/// On a made game folder: a catalog background that ships its own play page loses it to the
/// game's current one — the fit pak holds the game's copy, so what a patch put on that page (the
/// event's banner) survives. A record an older version of the app left gets its generator stamp.
#[test]
fn a_backgrounds_old_play_page_gives_way_to_the_games() {
    let ud = std::env::temp_dir().join(format!("mm-bg-play-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();

    // a panel the fitter's rewrites walk — eType, name and its children — as LaCo holds one
    let panel = |name: &str| {
        use crate::kv3::{Block, Node, Value as Kv};
        let mut m = indexmap::IndexMap::new();
        m.insert("eType".into(), Node::new(Kv::Str("PANEL".into())));
        m.insert("name".into(), Node::new(Kv::Str(name.into())));
        m.insert("vecChildren".into(), Node::new(Kv::Array { items: Vec::new(), element: None, ty: 8 }));
        crate::resource::made(&[("LaCo", crate::kv3::write(&Block::made(Node::new(Kv::Object(m.into())))).unwrap())])
    };
    let marked = |what: &str| crate::resource::made(&[("LaCo", crate::resource::made_kv3(&[("name", what)]))]);
    let layouts = [
        (crate::menu_background::DASHBOARD, panel("DOTADashboardBackgroundManager")),
        (MANAGER, panel("DOTADashboardBackgroundManager")),
        (crate::menu_background::LAST_MATCH, panel("DOTADashboardBackgroundLastMatch")),
        (PLAY, marked("NEW_EVENT_BANNER")),
    ];
    let layouts: Vec<_> = layouts.iter().map(|(p, d)| crate::vpk::entry_at(p, d.clone().into())).collect();
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&layouts)).unwrap();

    let inst = Installer::new(Some(game.clone()), "russian");
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    // the mod: the manager shape, one movie, and a play page of the game before the patch
    let theirs = crate::vpk::build(&[
        crate::vpk::entry_at(MANAGER, marked("DOTADashboardBackgroundLastMatch").into()),
        crate::vpk::entry_at("d2mm/bg.webm", b"webm".to_vec().into()),
        crate::vpk::entry_at(PLAY, marked("OLD_PLAY_PAGE").into()),
    ]);
    std::fs::write(folder.join("pak30_dir.vpk"), &theirs).unwrap();
    let mut lib = Library::new(&ud);
    let rec = json!({ "name": "Doll", "categoryId": "backgrounds", "files": [{ "root": "lang", "relPath": "pak30_dir.vpk" }] });
    let id = lib.add(&rec, None).unwrap()["id"].clone();

    assert_eq!(sync(&inst, &mut lib, &game), Ok(true));
    let ours = mine(&lib).unwrap();
    let rel = files_of(ours.get("files").unwrap_or(&Value::Null)).remove(0);
    let ix = crate::vpk::Index::open(&inst.lang_file_on_disk(&rel.rel_path).unwrap()).unwrap();
    let play = ix.read(PLAY).unwrap().expect("the fit pak holds the play page");
    assert!(layout_holds(&play, b"NEW_EVENT_BANNER"), "the game's current play page wins");
    assert!(!layout_holds(&play, b"OLD_PLAY_PAGE"));
    assert_eq!(ours["generated"]["v"], json!(crate::generated_pak::GENERATOR_VERSION));
    assert_eq!(sync(&inst, &mut lib, &game), Ok(false), "nothing to do the second time");

    // a record an older version of the generators left: the pak needs no build, but the record
    // gets the current stamp, so the repair pass stops asking for one
    let mut old_rec = mine(&lib).unwrap();
    old_rec["generated"] = json!({ "backgroundFit": id, "v": 0 });
    lib.remove_record(&old_rec["id"], None).unwrap();
    lib.push_record(old_rec, None).unwrap();
    assert_eq!(sync(&inst, &mut lib, &game), Ok(false));
    assert_eq!(mine(&lib).unwrap()["generated"]["v"], json!(crate::generated_pak::GENERATOR_VERSION));

    let _ = std::fs::remove_dir_all(ud);
}

/// The panels' pak holds the background's layouts too and loads before the mod it started from. In
/// 5.1.0 it was taken for the player's own background, and the fitted pak went away.
#[test]
fn the_panels_pak_does_not_hide_the_background_behind_it() {
    let ud = std::env::temp_dir().join(format!("mm-bg-panels-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let inst = Installer::new(Some(game), "russian");
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let manager =
        crate::resource::made(&[("LaCo", crate::resource::made_kv3(&[("name", "DOTADashboardBackgroundLastMatch")]))]);
    let layout = || crate::vpk::entry_at(MANAGER, manager.clone().into());
    let movie = crate::vpk::entry_at("d2mm/a.webm", b"webm".to_vec().into());
    std::fs::write(folder.join("pak02_dir.vpk"), crate::vpk::build(&[layout()])).unwrap();
    std::fs::write(folder.join("pak30_dir.vpk"), crate::vpk::build(&[layout(), movie])).unwrap();
    let mut lib = Library::new(&ud);
    let mut add = |name: &str, rel: &str| {
        let rec = json!({ "name": name, "categoryId": "backgrounds", "files": [{ "root": "lang", "relPath": rel }] });
        lib.add(&rec, None).unwrap()["id"].clone()
    };
    let (panels, castle) = (add("panels", "pak02_dir.vpk"), add("castle", "pak30_dir.vpk"));
    lib.update(&panels, &json!({ "generated": { "menuPanels": ["event:art"] } }), None).unwrap();

    let (source, found) = in_force(&inst, &lib).expect("the mod's background is the one in force");
    assert_eq!((&source["id"], found.movie.as_str()), (&castle, "d2mm/a.webm"));
    let _ = std::fs::remove_dir_all(ud);
}

#[test]
fn with_no_background_on_nothing_is_written() {
    let ud = std::env::temp_dir().join(format!("mm-bg-fit-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let inst = Installer::new(Some(game.clone()), "russian");
    std::fs::create_dir_all(inst.lang_folder().unwrap()).unwrap();
    let mut lib = Library::new(&ud);
    assert_eq!(sync(&inst, &mut lib, &game), Ok(false));
    assert!(lib.list().is_empty());
    let _ = std::fs::remove_dir_all(ud);
}

/// The whole way on a made game folder: a catalog background put on gets the app's pak before it,
/// a second pass changes nothing, and with the mod off the pak goes.
#[test]
fn the_pak_follows_the_background_it_is_built_over() {
    let (Ok(pak), Ok(dir)) = (std::env::var("MM_TEST_PAK01"), std::env::var("MM_TEST_BACKGROUNDS")) else { return };
    let real = open(&pak);
    let ud = std::env::temp_dir().join(format!("mm-bg-fit-{}", uuid::Uuid::new_v4().simple()));
    let game = ud.join("game");
    std::fs::create_dir_all(game.join("dota")).unwrap();
    let layouts: Vec<_> =
        ["dashboard", "dashboard_background_manager", "dashboard_background_last_match", "dashboard_page_home"]
            .iter()
            .map(|n| {
                let path = format!("panorama/layout/{n}.vxml_c");
                let data = real.read(&path).unwrap().unwrap();
                crate::vpk::entry_at(&path, data.into())
            })
            .collect();
    std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&layouts)).unwrap();
    let theirs = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().contains("Doll"))
        .unwrap();

    let inst = Installer::new(Some(game.clone()), "russian");
    let folder = inst.lang_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(theirs, folder.join("pak02_dir.vpk")).unwrap();
    let mut lib = Library::new(&ud);
    let rec = serde_json::json!({ "name": "Doll", "categoryId": "backgrounds",
        "files": [{ "root": "lang", "relPath": "pak02_dir.vpk" }] });
    let id = lib.add(&rec, None).unwrap()["id"].clone();

    assert_eq!(sync(&inst, &mut lib, &game), Ok(true));
    let ours = mine(&lib).unwrap();
    let theirs = lib.find(&id).unwrap().clone();
    assert!(inst.slot_number(&ours).unwrap() < inst.slot_number(&theirs).unwrap());
    assert_eq!(sync(&inst, &mut lib, &game), Ok(false), "nothing to do the second time");

    lib.set_enabled(&id, false, None).unwrap();
    assert_eq!(sync(&inst, &mut lib, &game), Ok(true));
    assert!(mine(&lib).is_none());
    let _ = std::fs::remove_dir_all(ud);
}
