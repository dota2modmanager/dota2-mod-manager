//! The search-path patch against a real directory: a throwaway game tree, patched, signed and
//! reverted, with and without a signature list (Valve's Linux build ships none). These carry
//! over what test/patcher-tree.test.ts and test/patcher.test.ts held the TypeScript to.

use std::fs;
use std::path::{Path, PathBuf};

use super::{apply, paths, resign, revert, state, FOLDER};
use crate::kv::{latin1, to_latin1};
use crate::patcher_gameinfo::MARKER;
use crate::patcher_signatures::{file_hashes, signature_line};

const GAMEINFO: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame_AudioLanguage\tdota_*LANGUAGE*\n\t\t\tGame\t\t\t\tdota\n\t\t\tGame\t\t\t\tcore\n\t\t\tMod\t\t\t\t\tdota\n\t\t\tWrite\t\t\t\tdota\n\t\t}\n\t}\n}\n";

const BRANCH: &str = "\"GameInfo\"\r\n{\r\n\tgame \t\t\"Dota 2\"\r\n\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n";

struct Tree {
    root: PathBuf,
    game: PathBuf,
    backups: PathBuf,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A game tree in a fresh temporary folder; `list` gives it a dota.signatures.
fn tree(name: &str, list: Option<&str>) -> Tree {
    let root = std::env::temp_dir().join(format!("mm-patcher-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let game = root.join("game");
    fs::create_dir_all(game.join("dota")).unwrap();
    fs::write(game.join("dota").join("gameinfo.gi"), GAMEINFO).unwrap();
    fs::write(game.join("dota").join("gameinfo_branchspecific.gi"), to_latin1(BRANCH)).unwrap();
    if let Some(text) = list {
        let sig = paths(&game).signatures;
        fs::create_dir_all(sig.parent().unwrap()).unwrap();
        fs::write(&sig, to_latin1(text)).unwrap();
    }
    Tree { backups: root.join("backups"), root, game }
}

fn read(p: &Path) -> String {
    latin1(&fs::read(p).unwrap())
}

/// A list for one build of the game: Valve's entry for the branch file, two DLLs and a DIGEST,
/// each seeded with the build's letter.
fn list_for(build: char, branch: &[u8]) -> String {
    let h = file_hashes(branch);
    let rep = |n: usize| build.to_string().repeat(n);
    format!(
        "...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:{};CRC:{}\r\n...\\client.dll~SHA1:{};CRC:{}\r\n...\\dota2.exe~SHA1:{};CRC:{}\r\nDIGEST:{}\r\n",
        h.sha1, h.crc, rep(40), rep(8), rep(40), rep(8), rep(64)
    )
}

fn exe_hash(text: &str) -> Option<String> {
    let at = text.find("dota2.exe~SHA1:")? + "dota2.exe~SHA1:".len();
    Some(text[at..at + 40].to_string())
}

#[test]
fn a_signature_line_is_the_path_sha1_and_little_endian_crc_the_game_expects() {
    // "123456789" is the standard check input: its CRC-32 is 0xCBF43926, which the list stores
    // low byte first. The expectation comes from outside this code, so a CRC written the wrong
    // way round (a list the client rejects) cannot pass by agreeing with itself.
    assert_eq!(
        signature_line(b"123456789"),
        r"...\..\..\dota\gameinfo_branchspecific.gi~SHA1:F7C3BC1D808E04732ADF679965CCC34CA7AE3441;CRC:2639F4CB"
    );
}

#[test]
fn an_install_with_no_signature_list_is_still_patched_and_says_it_cannot_be_signed() {
    let t = tree("nolist", None);
    let st = apply(&t.game, FOLDER, &t.backups).unwrap();
    let branch = read(&paths(&t.game).branch);
    assert!(branch.contains(MARKER) && branch.contains(FOLDER), "the branch file carries the patch");
    assert!(st.patched);
    assert!(!st.signable && !st.signed, "nothing to sign into, which is not an unsigned patch");
    assert!(t.game.join(FOLDER).is_dir(), "the folder the patch registers exists");
    assert!(!paths(&t.game).signatures.exists(), "and no list was invented for it");
}

#[test]
fn an_install_with_a_list_gets_the_patch_signed_into_it() {
    let t = tree("signed", Some(&list_for('A', BRANCH.as_bytes())));
    let st = apply(&t.game, FOLDER, &t.backups).unwrap();
    let line = signature_line(&fs::read(paths(&t.game).branch).unwrap());
    assert!(read(&paths(&t.game).signatures).contains(&line));
    assert!(st.patched && st.signed && st.signable);
}

#[test]
fn reverting_puts_both_files_back_exactly_as_they_were() {
    for list in [None, Some(list_for('A', BRANCH.as_bytes()))] {
        let t = tree(if list.is_some() { "revert-list" } else { "revert-nolist" }, list.as_deref());
        apply(&t.game, FOLDER, &t.backups).unwrap();
        let st = revert(&t.game, Some(FOLDER), &t.backups).unwrap();
        assert_eq!(read(&paths(&t.game).branch), BRANCH);
        if let Some(l) = &list {
            assert_eq!(read(&paths(&t.game).signatures), *l);
        }
        assert!(!st.patched);
        assert!(!t.game.join(FOLDER).exists(), "the empty folder went with the patch");
    }
}

#[test]
fn applying_three_times_does_not_stack_the_patch_or_pile_up_our_line() {
    let t = tree("twice", Some(&list_for('A', BRANCH.as_bytes())));
    apply(&t.game, FOLDER, &t.backups).unwrap();
    let once = read(&paths(&t.game).branch);
    for _ in 0..2 {
        apply(&t.game, FOLDER, &t.backups).unwrap();
    }
    assert_eq!(read(&paths(&t.game).branch), once, "patching again changed nothing");
    // twice by design: the folder goes on a Game line and on a Mod line, each with the marker
    assert_eq!(once.matches(MARKER).count(), 2);
    let sig = read(&paths(&t.game).signatures);
    assert_eq!(sig.matches("gameinfo_branchspecific").count(), 2, "Valve's entry and ours, no more");
    assert_eq!(exe_hash(&sig).as_deref(), Some("A".repeat(40).as_str()), "Valve's own lines are untouched");
}

#[test]
fn the_patch_is_signed_into_the_list_the_installed_build_shipped_not_an_older_one() {
    // 2026-09-11: the list was rebuilt from a July copy, the client compared its DLLs with an
    // old build's hashes and refused matchmaking.
    let t = tree("stale", Some(&list_for('A', BRANCH.as_bytes())));
    apply(&t.game, FOLDER, &t.backups).unwrap();
    let sig = paths(&t.game).signatures;
    // Dota updates to build B while our line is still in the file
    let patched = fs::read(paths(&t.game).branch).unwrap();
    let b = format!("{}\r\n{}\r\n", list_for('B', BRANCH.as_bytes()).trim_end(), signature_line(&patched));
    fs::write(&sig, to_latin1(&b)).unwrap();

    apply(&t.game, FOLDER, &t.backups).unwrap();
    let after = read(&sig);
    assert_eq!(
        exe_hash(&after).as_deref(),
        Some("B".repeat(40).as_str()),
        "the list belongs to the build installed now"
    );
    assert_eq!(after.matches("gameinfo_branchspecific").count(), 2, "Valve's entry and ours, once");
}

#[test]
fn a_backup_from_an_older_build_is_replaced_or_reverting_would_put_the_old_build_back() {
    let h = file_hashes(BRANCH.as_bytes());
    let listed = format!(
        "...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:{};CRC:{}\r\nDIGEST:{}\r\n",
        h.sha1,
        h.crc,
        "C".repeat(40)
    );
    let t = tree("old-backup", Some(&listed));
    apply(&t.game, FOLDER, &t.backups).unwrap();
    // the copy taken before an update: the same file with a line Valve has since changed
    fs::write(t.backups.join("gameinfo_branchspecific.gi.orig"), to_latin1(&BRANCH.replace("570", "569"))).unwrap();

    apply(&t.game, FOLDER, &t.backups).unwrap();
    assert!(read(&paths(&t.game).branch).contains("570"), "the patch was rebuilt on the build installed now");
    revert(&t.game, Some(FOLDER), &t.backups).unwrap();
    assert_eq!(read(&paths(&t.game).branch), BRANCH);
    assert!(state(&t.game, Some(FOLDER)).unwrap().vanilla_ok);
}

#[test]
fn reverting_with_the_backup_gone_or_spoiled_still_puts_back_the_file_valve_signed() {
    for spoil in ["gone", "spoiled"] {
        let t = tree(&format!("backup-{spoil}"), Some(&list_for('C', BRANCH.as_bytes())));
        apply(&t.game, FOLDER, &t.backups).unwrap();
        if spoil == "gone" {
            fs::remove_dir_all(&t.backups).unwrap();
        } else {
            let old = to_latin1(&BRANCH.replace("570", "569"));
            fs::write(t.backups.join("gameinfo_branchspecific.gi.orig"), old).unwrap();
        }
        let st = revert(&t.game, Some(FOLDER), &t.backups).unwrap();
        assert_eq!(read(&paths(&t.game).branch), BRANCH, "backup {spoil}: our edit stayed, its signature line went");
        assert!(!st.patched && st.vanilla_ok);
    }
}

#[test]
fn a_tree_with_no_gameinfo_is_refused() {
    let t = tree("missing", None);
    fs::remove_file(paths(&t.game).gameinfo).unwrap();
    assert!(apply(&t.game, FOLDER, &t.backups).is_err());
}

#[test]
fn a_patch_whose_line_an_update_took_from_the_list_is_signed_again_without_touching_gameinfo() {
    let t = tree("resign", Some(&list_for('A', BRANCH.as_bytes())));
    apply(&t.game, FOLDER, &t.backups).unwrap();
    let p = paths(&t.game);
    let branch_before = fs::read(&p.branch).unwrap();
    // the update: Valve's list for build B, our line not in it, gameinfo_branchspecific.gi untouched
    fs::write(&p.signatures, to_latin1(&list_for('B', BRANCH.as_bytes()))).unwrap();
    let st = state(&t.game, Some(FOLDER)).unwrap();
    assert!(st.patched && st.signable && !st.signed && !st.outdated);

    let st = resign(&t.game, FOLDER, &t.backups).unwrap();
    assert!(st.signed);
    assert_eq!(fs::read(&p.branch).unwrap(), branch_before, "only the list was written");
    let sig = read(&p.signatures);
    assert_eq!(exe_hash(&sig).as_deref(), Some("B".repeat(40).as_str()), "after the new build's own content");
    assert!(sig.trim_end().ends_with(&signature_line(&branch_before)));
    assert_eq!(sig.matches("gameinfo_branchspecific").count(), 2, "Valve's entry and ours, once");
}

#[test]
fn signing_again_is_a_no_op_for_a_signed_or_unpatched_install() {
    let t = tree("resign-idle", Some(&list_for('A', BRANCH.as_bytes())));
    let p = paths(&t.game);
    let vanilla = read(&p.signatures);
    resign(&t.game, FOLDER, &t.backups).unwrap();
    assert_eq!(read(&p.signatures), vanilla, "nothing patched, nothing to sign");
    apply(&t.game, FOLDER, &t.backups).unwrap();
    let signed = read(&p.signatures);
    assert!(resign(&t.game, FOLDER, &t.backups).unwrap().signed);
    assert_eq!(read(&p.signatures), signed, "signed already, the list is left alone");
}

/// A folder for mods by any name, dota_english say, is read by a line of its own beside ours.
#[test]
fn a_folder_of_the_users_own_gets_its_lines_and_loses_them_with_the_patch() {
    let t = tree("own-folder", Some(&list_for('A', BRANCH.as_bytes())));
    let both = "dota_mods;dota_english";
    apply(&t.game, FOLDER, &t.backups).unwrap();
    assert!(state(&t.game, Some(both)).unwrap().outdated, "the folder is not named yet");
    let st = apply(&t.game, both, &t.backups).unwrap();
    assert!(st.signed && !st.outdated && t.game.join("dota_english").is_dir());
    let branch = read(&paths(&t.game).branch);
    let lines = crate::patcher_gameinfo::search_path_lines(&crate::patcher_gameinfo::search_paths_block(&branch).unwrap());
    let ours: Vec<&str> = lines.iter().map(String::as_str).filter(|l| !l.contains("core") && !l.starts_with("Write")).collect();
    assert_eq!(
        ours[1..],
        ["Game dota_mods", "Game dota_english", "Game dota", "Mod dota_mods", "Mod dota_english", "Mod dota"]
    );
    assert_eq!(crate::patcher_gameinfo::our_folders(&branch), both);
    assert!(state(&t.game, Some(FOLDER)).unwrap().outdated, "the folder is given up again");
    fs::write(t.game.join("dota_english").join("pak30_dir.vpk"), "a mod").unwrap();
    revert(&t.game, Some(FOLDER), &t.backups).unwrap();
    assert_eq!(read(&paths(&t.game).branch), BRANCH);
    assert!(t.game.join("dota_english").join("pak30_dir.vpk").exists(), "the mods in it are not ours to delete");
}

/// A report from 25.12.2026: gameinfo.gi was gone and Dota would not start.
#[test]
fn a_lost_gameinfo_comes_back_from_the_copy_kept_at_the_last_patch() {
    let t = tree("lost-gameinfo", None);
    let gi = paths(&t.game).gameinfo;
    fs::write(&gi, GAMEINFO.replace("\t}\n}", &format!("\t}}\n\t\"x\"\t\"1\"\t// {MARKER}\n}}"))).unwrap();
    apply(&t.game, FOLDER, &t.backups).unwrap();
    fs::remove_file(&gi).unwrap();
    assert!(apply(&t.game, FOLDER, &t.backups).unwrap().patched);
    assert_eq!(read(&gi), GAMEINFO, "Valve's own, without our lines");
    // half a file is no file
    fs::remove_file(&gi).unwrap();
    fs::write(t.backups.join("gameinfo.gi.orig"), &GAMEINFO[..60]).unwrap();
    assert!(apply(&t.game, FOLDER, &t.backups).is_err() && !gi.exists());
}

#[cfg(windows)]
#[test]
fn a_file_someone_holds_open_is_written_or_left_as_it_was() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = tree("held", None);
    let gi = paths(&t.game).gameinfo;
    // what the other program allows: 1 to read, 2 to write, 4 to move and delete
    for (share, written) in [(1, false), (1 | 2, true), (1 | 4, true), (1 | 2 | 4, true)] {
        fs::write(&gi, "old").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(share).open(&gi).unwrap();
        assert_eq!(super::write_atomic(&gi, b"new").is_ok(), written, "{share}");
        assert_eq!(read(&gi), if written { "new" } else { "old" }, "{share}");
        drop(held);
        assert_eq!(read(&gi), if written { "new" } else { "old" }, "{share}, let go");
        assert_eq!(fs::read_dir(gi.parent().unwrap()).unwrap().count(), 2, "{share}: nothing left beside it");
    }
}

/// Reports SYSSNZ ("old mods do not delete") and EJX6Y8: another program's folder stood before the
/// game's own in the branch file. Our copy of the original had it too, so taking the patch off left
/// it there, and putting the patch on wrote a second block under it.
#[test]
fn another_programs_search_paths_go_when_what_is_left_is_valves_file() {
    let foreign = "\t\t//\r\n\t\t// SearchPaths are relative to the exe\r\n\t\t//\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\tGame\t\t\t\tDota2SkinChanger\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tMod\t\t\t\t\tDota2SkinChanger\r\n\t\t}\r\n\r\n\t\t\"UserSettingsPathID\"\t\"USRLOCAL\"\r\n\t}\r\n}\r\n";
    let changed = BRANCH.replace("\t}\r\n}\r\n", &format!("\r\n{foreign}"));
    let t = tree("foreign", Some(&list_for('A', BRANCH.as_bytes())));
    let branch = paths(&t.game).branch;
    fs::write(&branch, to_latin1(&changed)).unwrap();
    assert_eq!(state(&t.game, Some(FOLDER)).unwrap().foreign.as_deref(), Some("Dota2SkinChanger"));

    let on = apply(&t.game, FOLDER, &t.backups).unwrap();
    assert!(on.patched && on.signed && on.foreign.is_none(), "{on:?}");
    assert_eq!(read(&branch).matches("SearchPaths\r\n").count(), 1);
    revert(&t.game, Some(FOLDER), &t.backups).unwrap();
    assert_eq!(read(&branch), BRANCH);

    // with the patch never put on, and the copy of an older version that kept the foreign folder
    fs::write(&branch, to_latin1(&changed)).unwrap();
    fs::write(t.backups.join("gameinfo_branchspecific.gi.orig"), to_latin1(&changed)).unwrap();
    assert!(super::unpatch(&t.game, Some(FOLDER), &t.backups).unwrap());
    assert_eq!(read(&branch), BRANCH);

    // anything that does not lead back to Valve's file is left as it is
    let other = changed.replace("570", "571");
    fs::write(&branch, to_latin1(&other)).unwrap();
    fs::remove_dir_all(&t.backups).unwrap();
    assert!(!super::unpatch(&t.game, Some(FOLDER), &t.backups).unwrap());
    assert_eq!(read(&branch), other);
}
