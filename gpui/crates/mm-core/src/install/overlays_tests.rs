//! Whether Steam's file check took a font or cursor back, against a throwaway game tree. On
//! 2026-09-17 a font that ships some of Valve's own files unchanged read as "put back" on every
//! start: what the app wrote itself has to count as the app's file.

use std::fs;
use std::path::PathBuf;

use serde_json::json;

use super::{LibFile, WRITTEN};
use crate::installer::Installer;
use crate::installer_folder::FONTS_SUBDIR;
use crate::safe_zip::sha1_hex;

struct Tree {
    root: PathBuf,
    inst: Installer,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A game whose fonts folder holds `live`, and a backup of Valve's file holding `orig`.
fn tree(name: &str, live: &[u8], orig: &[u8]) -> Tree {
    let root = std::env::temp_dir().join(format!("mm-overlays-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let game = root.join("game");
    let fonts = FONTS_SUBDIR.iter().fold(game.clone(), |p, s| p.join(s));
    fs::create_dir_all(&fonts).unwrap();
    fs::write(fonts.join("a.ttf"), live).unwrap();
    let ud = root.join("ud");
    fs::create_dir_all(ud.join("backups").join("fonts")).unwrap();
    fs::write(ud.join("backups").join("fonts").join("a.ttf"), orig).unwrap();
    let mut inst = Installer::new(Some(game), "russian");
    inst.user_data = ud;
    Tree { root, inst }
}

fn font() -> LibFile {
    LibFile::new("fonts", "a.ttf")
}

#[test]
fn a_file_holding_valves_bytes_again_is_taken_back_by_a_verify() {
    let t = tree("verify", b"valve", b"valve");
    assert!(t.inst.vanilla_is_back(&font(), &t.inst.written()));
}

#[test]
fn a_file_the_app_wrote_itself_is_not_taken_for_one_a_verify_put_back() {
    // the mod ships Valve's bytes for this file unchanged: live and backup match, yet the app
    // wrote it, so nothing was taken back
    let t = tree("ours", b"valve", b"valve");
    t.inst.note_written("fonts", &[("a.ttf".into(), Some(sha1_hex(b"valve")))]);
    assert!(!t.inst.vanilla_is_back(&font(), &t.inst.written()));
    assert!(t.inst.backups_dir().join(WRITTEN).exists(), "the record is kept on disk");
}

#[test]
fn the_master_switch_takes_the_fonts_out_and_puts_them_back() {
    let t = tree("master", b"ours", b"valve");
    let fonts = t.inst.live_dir("fonts").unwrap();
    let lang = t.inst.lang_folder().unwrap();
    fs::create_dir_all(&lang).unwrap();
    fs::create_dir_all(fonts.join("Sub")).unwrap();
    fs::write(fonts.join("Sub").join("Extra.ttf"), b"added").unwrap();
    fs::write(fonts.join("game.ttf"), b"the game's").unwrap();
    let hash = |b: &[u8]| Some(sha1_hex(b));
    t.inst.note_written("fonts", &[("a.ttf".into(), hash(b"ours")), ("Sub/Extra.ttf".into(), hash(b"added"))]);
    let record = json!({ "enabled": true, "files": [font().to_value()] });

    // twice: an install while the switch is off turns it off again
    for _ in 0..2 {
        t.inst.set_master_enabled(false).unwrap();
        assert_eq!(fs::read(fonts.join("a.ttf")).unwrap(), b"valve");
        assert!(!fonts.join("Sub").join("Extra.ttf").exists());
        assert_eq!(fs::read(fonts.join("game.ttf")).unwrap(), b"the game's");
        assert!(t.inst.lost_to_verify(std::slice::from_ref(&record)).is_empty(), "not put back as lost to Steam");
    }

    t.inst.set_master_enabled(true).unwrap();
    assert_eq!(fs::read(fonts.join("a.ttf")).unwrap(), b"ours");
    assert_eq!(fs::read(fonts.join("Sub").join("Extra.ttf")).unwrap(), b"added");
    assert_eq!(fs::read(t.inst.backups_dir().join("fonts").join("a.ttf")).unwrap(), b"valve");
    assert!(!t.inst.vanilla_is_back(&font(), &t.inst.written()));

    // removed while off, it stays out
    t.inst.set_master_enabled(false).unwrap();
    t.inst.remove(&[font()], None, true).unwrap();
    t.inst.set_master_enabled(true).unwrap();
    assert_eq!(fs::read(fonts.join("a.ttf")).unwrap(), b"valve");
}

#[test]
fn a_mod_file_still_in_place_is_not_taken_back() {
    let t = tree("modded", b"modded", b"valve");
    assert!(!t.inst.vanilla_is_back(&font(), &t.inst.written()));
}

#[test]
fn only_enabled_records_whose_files_went_back_are_reported() {
    let t = tree("records", b"valve", b"valve");
    let files = json!([{ "root": "fonts", "relPath": "a.ttf" }]);
    let records = [json!({ "enabled": true, "files": files }), json!({ "enabled": false, "files": files })];
    assert_eq!(t.inst.lost_to_verify(&records), vec![0]);
}
