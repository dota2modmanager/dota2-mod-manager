//! The little game folder of loose files a catalog mod is unpacked into before it is shown in 3D
//! (mod_look.rs): where the files go, and the gameinfo.gi that sends the toolchain to the real game
//! for anything the mod does not bring.

use std::path::{Path, PathBuf};

/// Where a mod's loose files go under its folder, the game's archive layout inside.
pub fn source_of(root: &Path) -> PathBuf {
    root.join("source").join("game").join("mm")
}

/// A gameinfo.gi that sends the toolchain to the mod's own files first and the game's after: with
/// the game alone, a model of the mod lost every material the mod brings (drawn green or white).
pub fn game_info(mod_dir: &Path, dota: &Path) -> String {
    let p = |d: &Path| d.to_string_lossy().replace('\\', "/");
    let mut out = String::from("\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n");
    for d in [mod_dir, dota] {
        out.push_str(&format!("\t\t\tGame\t\"{}\"\n", p(d)));
    }
    out.push_str("\t\t}\n\t}\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mod_is_searched_before_the_game() {
        let gi = game_info(Path::new(r"C:\m\mm"), Path::new(r"C:\g\dota"));
        let (m, g) = (gi.find("C:/m/mm").unwrap(), gi.find("C:/g/dota").unwrap());
        assert!(m < g, "{gi}");
    }
}
