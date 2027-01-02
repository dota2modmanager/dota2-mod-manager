//! The bases' and game-check's rules, on folders made here.

use std::path::{Path, PathBuf};

use mm_core::vpk::{build, entry_at};
use serde_json::json;

use crate::{bases, game_check};

const SEARCH: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame_AudioLanguage\tdota_*LANGUAGE*\n\t\t\tGame_LowViolence\tdota_lv\n\t\t\tGame\t\t\t\tdota\n\t\t\tGame\t\t\t\tcore\n\t\t\tMod\t\t\t\t\tdota\n\t\t}\n\t}\n}\n";
const SCHEMA: &str = "\"items_game\"\r\n{\r\n\t\"items\"\r\n\t{\r\n\t\t\"1\"\r\n\t\t{\r\n\t\t\t\"name\"\t\"stock\"\r\n\t\t}\r\n\t\t\"2\"\r\n\t\t{\r\n\t\t\t\"model_player\"\t\"models/heroes/x/x.vmdl\"\r\n\t\t}\r\n\t}\r\n}\r\n";

/// A folder that goes when the test ends.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("mm-ci-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

fn put(file: PathBuf, data: impl AsRef<[u8]>) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, data).unwrap();
}

fn pak(files: &[(&str, &str)]) -> Vec<u8> {
    build(&files.iter().map(|(p, d)| entry_at(p, d.as_bytes().to_vec().into())).collect::<Vec<_>>())
}

/// A whole Steam library, not a game folder alone: with no Steam user four levels above the game,
/// the launch options are looked for in the Steam installed on the machine.
fn game(name: &str) -> (Temp, PathBuf) {
    let lib = temp(name);
    let root = lib.0.join("steamapps/common/dota 2 beta/game");
    put(lib.0.join("userdata/1234/config/localconfig.vdf"), "\"UserLocalConfigStore\"\n{\n}\n");
    for d in ["dota_russian", "core", "bin/win64"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    put(root.join("dota/gameinfo.gi"), SEARCH);
    put(root.join("dota/gameinfo_branchspecific.gi"), SEARCH);
    put(root.join("dota/cfg/boot.vcfg"), "\"boot\"\n{\n\t\"UILanguage\"\t\t\"english\"\n\t\"AudioLanguage\"\t\t\"russian\"\n}\n");
    put(
        root.join("dota/pak01_dir.vpk"),
        pak(&[("scripts/items/items_game.txt", SCHEMA), ("models/heroes/x/x.vmdl_c", "valve model")]),
    );
    (lib, root)
}

fn problems(root: &Path) -> String {
    game_check::check(root).unwrap()["problems"].to_string()
}

#[test]
fn a_clean_game_mounts_the_language_folder_first_and_loads() {
    let (_lib, root) = game("clean");
    assert_eq!(game_check::mount_order(&root), ["dota_russian", "dota", "core"]);
    let r = game_check::check(&root).unwrap();
    assert_eq!(r["schema"]["from"], "dota/pak01_dir.vpk");
    assert_eq!(r["schema"]["checkedBlocks"], 0);
    assert_eq!(r["ok"], true, "{}", r["problems"]);
}

#[test]
fn a_language_key_the_engine_no_longer_reads_mounts_nothing() {
    let (_lib, root) = game("keys");
    let old = SEARCH.replace("Game_AudioLanguage\t", "Game_Language\t\t");
    put(root.join("dota/gameinfo_branchspecific.gi"), &old);
    assert_eq!(game_check::mount_order(&root), ["dota", "core"]);
    assert_eq!(game_check::unknown_language_keys(&root), ["Game_Language"]);
    assert!(problems(&root).contains("Game_Language"));
    // an older build still mounts by the older key
    put(root.join("dota/gameinfo.gi"), &old);
    assert_eq!(game_check::mount_order(&root), ["dota_russian", "dota", "core"]);
    assert!(game_check::unknown_language_keys(&root).is_empty());
}

#[test]
fn the_lowest_pak_of_the_first_folder_wins() {
    let (_lib, root) = game("order");
    put(root.join("dota_russian/pak03_dir.vpk"), pak(&[("panorama/a.txt", "three")]));
    put(root.join("dota_russian/pak02_dir.vpk"), pak(&[("panorama/a.txt", "two")]));
    let loaded = game_check::load(&root);
    assert_eq!(loaded.resolve("panorama/a.txt"), Some(("dota_russian", Some("pak02_dir.vpk"))));
    assert_eq!(loaded.read("panorama/a.txt").unwrap(), b"two");
    assert_eq!(loaded.resolve("models/heroes/x/x.vmdl_c"), Some(("dota", Some("pak01_dir.vpk"))));
    assert_eq!(loaded.resolve("nothing/here.txt"), None);
}

#[test]
fn a_flipped_byte_and_a_model_nothing_ships_are_problems() {
    let (_lib, root) = game("broken");
    let ours = root.join("dota_russian/pak02_dir.vpk");
    let mut flipped = pak(&[("panorama/a.txt", "intact text")]);
    let at = flipped.windows(6).position(|w| w == b"intact").unwrap();
    flipped[at] ^= 0xff;
    put(ours.clone(), flipped);
    assert!(problems(&root).contains("pak02_dir.vpk: panorama/a.txt: bytes do not match the CRC"));

    let changed = SCHEMA.replace("x/x.vmdl", "x/paid.vmdl");
    put(ours.clone(), pak(&[("scripts/items/items_game.txt", &changed)]));
    let r = game_check::check(&root).unwrap();
    assert_eq!(r["schema"]["from"], "dota_russian/pak02_dir.vpk");
    assert_eq!(r["schema"]["checkedBlocks"], 1, "only the block the app changed");
    assert_eq!(r["schema"]["missing"], json!(["models/heroes/x/paid.vmdl_c"]));
    put(ours, pak(&[("scripts/items/items_game.txt", &changed), ("models/heroes/x/paid.vmdl_c", "copied model")]));
    assert_eq!(game_check::check(&root).unwrap()["ok"], true);
}

#[test]
fn a_bases_list_names_files_as_git_does_and_leaves_the_vpk_out() {
    assert_eq!(bases::blob_sha(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    let dir = temp("bases");
    put(dir.0.join("one/models/a.vmdl_c"), "a");
    put(dir.0.join("one/pak01_dir.vpk"), "v");
    put(dir.0.join("Two/notes.txt"), "n");
    let mut said = Vec::new();
    let (text, dropped) = bases::manifest_of(&dir.0, &mut said).unwrap();
    let list: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(list["bases"]["one"].as_object().unwrap().len(), 1);
    assert_eq!(dropped, ["Two"], "a file outside models/, materials/, particles/ is not taken");
    assert!(text.find("\"Two\"") < text.find("\"one\""));
    assert_eq!(bases::base64_of(b"ab"), "YWI=");
}

#[test]
fn a_base_model_is_told_by_its_materials() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(bases::kind_of(&s(&[]), &s(&["a"])), "empty");
    assert_eq!(bases::kind_of(&s(&["a"]), &s(&["a", "b"])), "stock");
    assert_eq!(bases::kind_of(&s(&["a", "c"]), &s(&["a", "b"])), "own");
}

#[test]
fn a_gem_is_asked_for_by_its_name_and_a_wrong_one_lists_the_games() {
    let dir = temp("gem");
    let table = "\"items_game\"\n{\n\t\"colors\"\n\t{\n\t\t\"unusual_rubiline\"\n\t\t{\n\t\t\t\"color_name\"\t\t\"UnusualRubiline\"\n\t\t\t\"hex_color\"\t\t\"#D11FA1\"\n\t\t}\n\t}\n}\n";
    put(dir.0.join("dota/pak01_dir.vpk"), pak(&[("scripts/items/items_game.txt", table)]));
    let args = ["--gem", "Midas Gold", "--game", dir.0.to_str().unwrap()].map(String::from);
    let e = modkit::tools::recolor(&args, &mut Vec::new()).unwrap_err();
    assert!(e.contains("no gem \"Midas Gold\"; the game has: Rubiline"), "{e}");
    // the gem is found, and printed, before the build finds this game has nothing to recolour
    let args = ["--gem", "rubiline", "--out", dir.0.join("out.vpk").to_str().unwrap(), "--game", dir.0.to_str().unwrap()].map(String::from);
    let mut said = Vec::new();
    let _ = modkit::tools::recolor(&args, &mut said);
    assert!(String::from_utf8_lossy(&said).starts_with("Rubiline: #d11fa1"));
}
