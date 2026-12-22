//! A jailed run whose game folder links to a real game: the way tools/site/site-shots.mjs runs the
//! app on the real game's files, with dota, bin and core junctioned into a throwaway folder. On
//! 2026-12-04 such a run built a pick with the item table on, and the patcher wrote the search-path
//! patch through the dota and bin junctions into the real game. Every write into the game asks the
//! jail first now (write_jail::guard).
//!
//! Its own test binary: the jail is one per process, and the library's tests write outside it.

use std::fs;
use std::path::{Path, PathBuf};

use mm_core::{file_tx, patcher, schema_deploy, write_jail};

const GAMEINFO: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame_AudioLanguage\tdota_*LANGUAGE*\n\t\t\tGame\t\t\t\tdota\n\t\t\tGame\t\t\t\tcore\n\t\t\tMod\t\t\t\t\tdota\n\t\t\tWrite\t\t\t\tdota\n\t\t}\n\t}\n}\n";
const BRANCH: &str = "\"GameInfo\"\r\n{\r\n\tgame \t\t\"Dota 2\"\r\n\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n";

struct Tree(PathBuf);
impl Drop for Tree {
    fn drop(&mut self) {
        // the link first, so the folder it points at is not emptied through it
        let _ = fs::remove_dir(self.0.join("jail").join("game").join("dota"));
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `link` made to point at the folder `to`: a junction on Windows, as site-shots makes them.
fn link(to: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(to)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "mklink /J {} {}", link.display(), to.display());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
}

#[test]
fn a_write_through_a_link_in_the_jailed_game_is_refused() {
    let root = std::env::temp_dir().join(format!("mm-jail-links-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let t = Tree(root.clone());
    let real = root.join("real").join("game");
    fs::create_dir_all(real.join("dota")).unwrap();
    fs::write(real.join("dota").join("gameinfo.gi"), GAMEINFO).unwrap();
    fs::write(real.join("dota").join("gameinfo_branchspecific.gi"), BRANCH).unwrap();
    let jail = root.join("jail");
    let game = jail.join("game");
    fs::create_dir_all(&game).unwrap();
    link(&real.join("dota"), &game.join("dota"));
    write_jail::install(std::slice::from_ref(&jail));

    // the patch: the branch file is the real game's
    let e = patcher::apply(&game, patcher::FOLDER, &jail.join("backups")).unwrap_err();
    assert!(e.contains("write jail"), "{e}");
    assert_eq!(fs::read_to_string(real.join("dota").join("gameinfo_branchspecific.gi")).unwrap(), BRANCH);

    // a file the installer or an overlay writes, and the item table, in a folder behind the link
    let dest = game.join("dota").join("pak90_dir.vpk");
    assert!(file_tx::write_into(b"x", &dest, None).is_err());
    let mut tx = file_tx::FileTx::new(None, Box::new(|_| {}));
    assert!(tx.write(&dest, b"x").is_err());
    tx.rollback();
    assert!(schema_deploy::write(&game, "dota", b"x").is_err());
    assert!(fs::read_dir(real.join("dota")).unwrap().count() == 2, "nothing new in the real game");

    // the jail's own folders still take writes
    let own = game.join("dota_russian").join("pak02_dir.vpk");
    file_tx::write_into(b"x", &own, None).unwrap();
    schema_deploy::write(&game, patcher::FOLDER, b"x").unwrap();
    drop(t);
}
