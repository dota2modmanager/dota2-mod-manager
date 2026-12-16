//! The ConVars lines against text and against a throwaway game tree, with and without a signature
//! list, next to the search-path patch they share the files with.

use std::fs;
use std::path::PathBuf;

use super::{follow_master, Settings, strip, sync, target, with_convars, DOTA_PLUS, EMOTICONS};
use crate::kv::{latin1, to_latin1};
use crate::patcher::{apply, paths, revert, FOLDER};
use crate::patcher_gameinfo::MARKER;
use crate::patcher_signatures::{file_hashes, signature_line};

/// The shape of Valve's file: CRLF, tabs, a ConVars block among others, the search paths.
const GAMEINFO: &str = "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tGame\t\t\t\tcore\r\n\t\t\tMod\t\t\t\t\tdota\r\n\t\t\tWrite\t\t\t\tdota\r\n\t\t}\r\n\t}\r\n\r\n\tConVars\r\n\t{\r\n\t\t\"dota_enable_spatial_audio\"\t\t\t\t\t\t\"1\"\r\n\t\t\"cl_predict\"\t\t\t\t\"0\"\r\n\t}\r\n\r\n\tpulse\r\n\t{\r\n\t\t\"pulse_enabled\"\t\t\t\t\t\"1\"\r\n\t}\r\n}\r\n";

const BRANCH: &str = "\"GameInfo\"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n";

fn all() -> Vec<(&'static str, &'static str)> {
    DOTA_PLUS.iter().chain(EMOTICONS.iter()).copied().collect()
}

#[test]
fn lines_go_at_the_end_of_the_convars_block_and_come_out_byte_for_byte() {
    let out = with_convars(GAMEINFO, &all()).unwrap();
    let want = "\t\t\"cl_predict\"\t\t\t\t\"0\"\r\n\t\t\"dota_force_plus\"\t\"1\"\t// Dota 2 Mod Manager\r\n\t\t\"dota_override_plus_status\"\t\"1\"\t// Dota 2 Mod Manager\r\n\t\t\"dota_versus_scene_featured_hero_force_plus_subscriber\"\t\"1\"\t// Dota 2 Mod Manager\r\n\t\t\"dota_hud_chat_enable_all_emoticons\"\t\"1\"\t// Dota 2 Mod Manager\r\n\t}\r\n\r\n\tpulse";
    assert!(out.contains(want), "{out}");
    assert_eq!(strip(&out), GAMEINFO);
}

#[test]
fn a_switch_turned_off_takes_its_lines_and_leaves_the_others() {
    let both = target(GAMEINFO, &all()).unwrap();
    let emotes = target(&both, &EMOTICONS).unwrap();
    assert!(!emotes.contains("dota_force_plus"));
    assert!(emotes.contains("dota_hud_chat_enable_all_emoticons\"\t\"1\"\t// Dota 2 Mod Manager"));
    assert_eq!(target(&emotes, &[]).unwrap(), GAMEINFO);
    // written again it is the same text, so a start with nothing changed writes nothing
    assert_eq!(target(&both, &all()).unwrap(), both);
}

#[test]
fn a_variable_valve_already_sets_is_left_to_valve() {
    let valve = GAMEINFO.replace("\t\t\"cl_predict\"", "\t\t\"dota_force_plus\" \"1\"\r\n\t\t\"cl_predict\"");
    let out = with_convars(&valve, &DOTA_PLUS).unwrap();
    assert_eq!(out.matches("dota_force_plus").count(), 1);
    assert!(out.contains("\"dota_override_plus_status\"\t\"1\"\t// Dota 2 Mod Manager"));
}

#[test]
fn a_file_with_no_convars_block_gets_one_of_ours() {
    let bare = "\"GameInfo\"\n{\n\tpulse\n\t{\n\t}\n}\n";
    let out = with_convars(bare, &EMOTICONS).unwrap();
    assert_eq!(
        out,
        "\"GameInfo\"\n{\n\tpulse\n\t{\n\t}\n\tConVars\t// Dota 2 Mod Manager\n\t{\t// Dota 2 Mod Manager\n\t\t\"dota_hud_chat_enable_all_emoticons\"\t\"1\"\t// Dota 2 Mod Manager\n\t}\t// Dota 2 Mod Manager\n}\n"
    );
    assert_eq!(strip(&out), bare);
}

struct Tree {
    root: PathBuf,
    game: PathBuf,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tree(name: &str, signed: bool) -> Tree {
    let root = std::env::temp_dir().join(format!("mm-convars-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let game = root.join("game");
    fs::create_dir_all(game.join("dota")).unwrap();
    fs::write(game.join("dota").join("gameinfo.gi"), GAMEINFO).unwrap();
    fs::write(game.join("dota").join("gameinfo_branchspecific.gi"), BRANCH).unwrap();
    if signed {
        let (g, b) = (file_hashes(GAMEINFO.as_bytes()), file_hashes(BRANCH.as_bytes()));
        let list = format!(
            "...\\..\\..\\dota\\gameinfo.gi~SHA1:{};CRC:{}\r\n...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:{};CRC:{}\r\nDIGEST:{}\r\n",
            g.sha1, g.crc, b.sha1, b.crc, "A".repeat(64)
        );
        let sig = paths(&game).signatures;
        fs::create_dir_all(sig.parent().unwrap()).unwrap();
        fs::write(&sig, list).unwrap();
    }
    Tree { root, game }
}

#[test]
fn a_signed_game_gets_our_line_for_gameinfo_after_the_digest_and_loses_it_again() {
    let t = tree("signed", true);
    let p = paths(&t.game);
    let vanilla = latin1(&fs::read(&p.signatures).unwrap());
    assert!(sync(&t.game, &all()).unwrap());
    let gi = fs::read(&p.gameinfo).unwrap();
    assert!(latin1(&gi).contains(MARKER));
    let sig = latin1(&fs::read(&p.signatures).unwrap());
    let h = file_hashes(&gi);
    assert!(sig.ends_with(&format!(
        "DIGEST:{}\r\n...\\..\\..\\dota\\gameinfo.gi~SHA1:{};CRC:{}\r\n",
        "A".repeat(64),
        h.sha1,
        h.crc
    )));
    // nothing changed, nothing written
    assert!(!sync(&t.game, &all()).unwrap());
    assert!(sync(&t.game, &[]).unwrap());
    assert_eq!(fs::read(&p.gameinfo).unwrap(), GAMEINFO.as_bytes());
    assert_eq!(latin1(&fs::read(&p.signatures).unwrap()), vanilla);
}

#[test]
fn the_search_path_patch_keeps_our_gameinfo_line_and_we_keep_its_line() {
    let t = tree("both", true);
    let p = paths(&t.game);
    let backups = t.root.join("backups");
    apply(&t.game, FOLDER, &backups).unwrap();
    sync(&t.game, &EMOTICONS).unwrap();
    let both = latin1(&fs::read(&p.signatures).unwrap());
    let branch_line = signature_line(&fs::read(&p.branch).unwrap());
    assert!(both.contains(&branch_line));
    assert!(both.contains(&format!("gameinfo.gi~SHA1:{}", file_hashes(&fs::read(&p.gameinfo).unwrap()).sha1)));
    // applied again (the safe-mode switch, a repair) the gameinfo line stays
    apply(&t.game, FOLDER, &backups).unwrap();
    assert!(latin1(&fs::read(&p.signatures).unwrap()).contains("dota\\gameinfo.gi~SHA1"));
    // reverted, the branch line goes and ours stays with the edited file
    revert(&t.game, Some(FOLDER), &backups).unwrap();
    let after = latin1(&fs::read(&p.signatures).unwrap());
    assert!(!after.contains(&branch_line));
    assert!(after.lines().last().unwrap().starts_with("...\\..\\..\\dota\\gameinfo.gi~SHA1"));
}

#[test]
fn an_unsigned_game_only_gets_gameinfo_written() {
    let t = tree("unsigned", false);
    let p = paths(&t.game);
    assert!(sync(&t.game, &DOTA_PLUS).unwrap());
    assert!(!p.signatures.exists());
    let gi = latin1(&fs::read(&p.gameinfo).unwrap());
    assert!(gi.contains("\"dota_force_plus\"\t\"1\"\t// Dota 2 Mod Manager"));
    assert_eq!(to_latin1(&strip(&gi)), GAMEINFO.as_bytes());
}

#[test]
fn the_master_switch_takes_dota_plus_out_of_gameinfo_and_puts_it_back() {
    let t = tree("master", true);
    let p = paths(&t.game);
    let before = fs::read(&p.signatures).unwrap();
    fs::create_dir_all(t.game.join("dota_russian")).unwrap();
    let inst = crate::installer::Installer::new(Some(t.game.clone()), "russian");
    let mut settings = Settings::new(&t.root);
    settings.set("dotaGamePath", serde_json::json!(t.game.to_string_lossy())).unwrap();
    settings.set("forceDotaPlus", serde_json::json!(true)).unwrap();
    let edited = || latin1(&fs::read(&p.gameinfo).unwrap()).contains("dota_force_plus");
    follow_master(&inst, &settings, &mut |_| {});
    assert!(edited());

    inst.set_master_enabled(false).unwrap();
    follow_master(&inst, &settings, &mut |_| {});
    assert_eq!(fs::read(&p.gameinfo).unwrap(), GAMEINFO.as_bytes(), "the game's warning names this switch");
    assert_eq!(fs::read(&p.signatures).unwrap(), before);
    assert_eq!(settings.get("forceDotaPlus"), Some(&serde_json::json!(true)), "the setting waits for the mods");

    inst.set_master_enabled(true).unwrap();
    follow_master(&inst, &settings, &mut |_| {});
    assert!(edited());
}
