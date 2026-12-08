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
        assert_eq!(made.len(), if m.bare_home { 4 } else { 3 });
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
