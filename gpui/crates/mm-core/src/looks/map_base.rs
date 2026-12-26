//! What the map the Optimization window builds is made from: the game's default map, one of the
//! game's terrains (maps/dota_winter.vpk, moved to the default map's names by map_build.rs), or a
//! terrain of the catalog. A catalog terrain is one of two things: a whole maps/dota.vpk ready to go
//! (Dota Effect Studio's: Dota+ Winter, the TI terrains), which is the base, or a pak of the
//! game's ground materials redrawn (LowPoly, DarkPoly, Dark Terrain), which goes into the
//! Optimization pak over the default map. Either is downloaded as an install would and kept in
//! the user's data, so a build after a Dota update finds it without the network.

use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};

/// A base as the record names it: "game:winter", "catalog:LowPoly.zip"; none is the default map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    Game(String),
    Catalog(String),
}

impl Base {
    pub fn parse(s: &str) -> Option<Base> {
        if let Some(w) = s.strip_prefix("game:") {
            let ok = !w.is_empty() && w.len() <= 16 && w.bytes().all(|b| b.is_ascii_alphanumeric());
            return ok.then(|| Base::Game(w.to_string()));
        }
        let f = s.strip_prefix("catalog:")?;
        let ok = !f.is_empty() && f.len() <= 200 && !f.contains(['/', '\\', '\0']) && !f.contains("..");
        ok.then(|| Base::Catalog(f.to_string()))
    }
    pub fn name(&self) -> String {
        match self {
            Base::Game(w) => format!("game:{w}"),
            Base::Catalog(f) => format!("catalog:{f}"),
        }
    }
    /// The word of a game terrain, whose files move to the default map's names.
    pub fn word(&self) -> Option<&str> {
        match self {
            Base::Game(w) => Some(w),
            Base::Catalog(_) => None,
        }
    }
}

/// Where a catalog terrain's map is kept: one folder per archive name.
pub fn catalog_map(user_data: &Path, file: &str) -> PathBuf {
    let hash = hex::encode(Sha1::digest(file.as_bytes()));
    user_data.join("map-bases").join(&hash[..12]).join("dota.vpk")
}

/// Where a catalog terrain that is a pak of materials is kept, beside where a map would be.
pub fn catalog_pak(user_data: &Path, file: &str) -> PathBuf {
    catalog_map(user_data, file).with_file_name("pak.vpk")
}

/// Whether a catalog terrain has been taken out of its archive, as a map or as a pak.
pub fn catalog_kept(user_data: &Path, file: &str) -> bool {
    catalog_map(user_data, file).is_file() || catalog_pak(user_data, file).is_file()
}

/* The note beside a kept copy: which upload it was taken from and when that upload's map was
 * built. A kept copy was never looked at again, so an author's re-upload (the terrains rebuilt
 * for a new map) passed it by: the build kept the old geometry while the record claimed the new
 * upload's date (terrain_age.rs dates "Своя карта" by the catalog's answer). */
fn base_note(user_data: &Path, file: &str) -> PathBuf {
    catalog_map(user_data, file).with_file_name("base.json")
}

/// Remember what the kept copy was taken from. Both parts are optional; with neither there is
/// nothing to remember and no note is written.
pub fn note_kept(user_data: &Path, file: &str, sha: Option<&str>, built_at: Option<f64>) {
    if sha.is_none() && built_at.is_none() {
        return;
    }
    let note = base_note(user_data, file);
    if let Some(d) = note.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let v = serde_json::json!({ "sha256": sha, "builtAt": built_at });
    let _ = std::fs::write(note, crate::js::stringify(&v, ""));
}

fn read_note(user_data: &Path, file: &str) -> Option<serde_json::Value> {
    let s = std::fs::read_to_string(base_note(user_data, file)).ok()?;
    serde_json::from_str(&s).ok()
}

/// The published hash the kept copy was taken from; None with no note (a copy kept before notes
/// existed, or a download the catalog gave no hash for).
pub fn kept_sha(user_data: &Path, file: &str) -> Option<String> {
    read_note(user_data, file)?.get("sha256")?.as_str().map(str::to_string)
}

/// When the kept copy's map was built, as noted at its download: the date of the geometry the
/// build actually uses, which the catalog's current answer is not once the author re-uploads.
pub fn kept_built_at(user_data: &Path, file: &str) -> Option<f64> {
    read_note(user_data, file)?.get("builtAt")?.as_f64().filter(|n| n.is_finite())
}

/// The archive a base's map is read from: None when it is not there (a catalog terrain not yet
/// downloaded, a terrain this game has not got).
pub fn base_file(game: &Path, user_data: &Path, base: Option<&Base>) -> Option<PathBuf> {
    let p = match base {
        None => game.join("dota").join("maps").join("dota.vpk"),
        Some(Base::Game(w)) => game.join("dota").join("maps").join(format!("dota_{w}.vpk")),
        // a pak of materials goes over the default map
        Some(Base::Catalog(f)) if catalog_pak(user_data, f).is_file() => {
            game.join("dota").join("maps").join("dota.vpk")
        }
        Some(Base::Catalog(f)) => catalog_map(user_data, f),
    };
    p.is_file().then_some(p)
}

/// The map archive `map` with `files` over its own, written to `out`: what the window's 3D map is
/// drawn from when the look is made of a map and mods.
pub fn map_with(map: &Path, files: Vec<crate::vpk::Entry>, out: &Path) -> Result<(), String> {
    let own = crate::vpk::Index::open(map).map_err(|e| e.to_string())?;
    let mut entries: indexmap::IndexMap<String, crate::vpk::Entry> = indexmap::IndexMap::new();
    for p in own.paths() {
        if let Some(d) = own.read(p).map_err(|e| e.to_string())? {
            entries.insert(p.to_string(), crate::vpk::entry_at(p, d.into()));
        }
    }
    entries.extend(files.into_iter().map(|e| (e.path(), e)));
    std::fs::write(out, crate::vpk::build(&entries.into_values().collect::<Vec<_>>())).map_err(|e| e.to_string())
}

/// A catalog terrain's pak of materials, as entries for the Optimization pak; none for a map.
pub fn catalog_entries(user_data: &Path, base: Option<&Base>) -> Vec<crate::vpk::Entry> {
    let Some(Base::Catalog(f)) = base else { return vec![] };
    let Ok(ix) = crate::vpk::Index::open(&catalog_pak(user_data, f)) else { return vec![] };
    let paths: Vec<String> = ix.paths().map(str::to_string).collect();
    paths.into_iter().filter_map(|p| Some(crate::vpk::entry_at(&p, ix.read(&p).ok()??.into()))).collect()
}

/// The maps/dota.vpk out of a catalog terrain's archive, written where the base is kept; an
/// archive with a pak of materials instead has the pak kept beside it (catalog_pak).
pub fn take_catalog_map(zip: &Path, to: &Path) -> Result<(), String> {
    let mut z = crate::safe_zip::OpenedZip::open(crate::safe_zip::Source::File(zip), None, None)?;
    let map = z
        .files
        .iter()
        .find(|f| {
            let l = f.path.replace('\\', "/").to_lowercase();
            l == "maps/dota.vpk" || l.ends_with("/maps/dota.vpk")
        })
        .cloned();
    let (file, to) = match map {
        Some(f) => (f, to.to_path_buf()),
        None => {
            let pak = z
                .files
                .iter()
                .find(|f| f.path.to_lowercase().ends_with(".vpk"))
                .cloned()
                .ok_or_else(|| crate::i18n::t("в архиве нет .vpk файлов", &[]))?;
            (pak, to.with_file_name("pak.vpk"))
        }
    };
    let to = to.as_path();
    let bytes = z.read(&file)?;
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let part = to.with_extension("vpk.part");
    std::fs::write(&part, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_by_its_name() {
        assert_eq!(Base::parse("game:winter"), Some(Base::Game("winter".into())));
        assert_eq!(Base::parse("catalog:LowPoly & Trees.zip"), Some(Base::Catalog("LowPoly & Trees.zip".into())));
        assert_eq!(Base::parse("game:../x"), None);
        assert_eq!(Base::parse("catalog:../x.zip"), None);
        assert_eq!(Base::parse("winter"), None);
        assert_eq!(Base::parse("catalog:LowPoly.zip").unwrap().name(), "catalog:LowPoly.zip");
    }

    #[test]
    fn a_mods_file_goes_over_the_maps_own() {
        let dir = std::env::temp_dir().join(format!("mm-map-with-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let e = |p: &str, b: &[u8]| crate::vpk::entry_at(p, b.to_vec().into());
        let (map, out) = (dir.join("dota.vpk"), dir.join("out.vpk"));
        std::fs::write(&map, crate::vpk::build(&[e("maps/dota/world.vwrld_c", b"w"), e("models/tree.vmdl_c", b"old")])).unwrap();
        map_with(&map, vec![e("models/tree.vmdl_c", b"new"), e("models/more.vmdl_c", b"m")], &out).unwrap();
        let ix = crate::vpk::Index::open(&out).unwrap();
        let read = |p: &str| ix.read(p).unwrap().unwrap();
        assert_eq!(read("maps/dota/world.vwrld_c"), b"w");
        assert_eq!((read("models/tree.vmdl_c"), read("models/more.vmdl_c")), (b"new".to_vec(), b"m".to_vec()));
        drop(ix);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The note beside a kept copy says which upload it is and when that upload's map was built;
    /// without it a re-upload passes the copy by and the build dates itself by the wrong upload.
    #[test]
    fn the_note_beside_a_kept_copy_says_what_it_was_taken_from() {
        let ud = std::env::temp_dir().join(format!("mm-base-note-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        assert_eq!(kept_sha(&ud, "T.zip"), None);
        assert_eq!(kept_built_at(&ud, "T.zip"), None);
        note_kept(&ud, "T.zip", Some("ab12"), Some(1000.0));
        assert_eq!(kept_sha(&ud, "T.zip").as_deref(), Some("ab12"));
        assert_eq!(kept_built_at(&ud, "T.zip"), Some(1000.0));
        // a re-upload noted over it: the copy is now that upload's
        note_kept(&ud, "T.zip", Some("cd34"), Some(2000.0));
        assert_eq!(kept_sha(&ud, "T.zip").as_deref(), Some("cd34"));
        assert_eq!(kept_built_at(&ud, "T.zip"), Some(2000.0));
        // a download the catalog gave no hash for still carries the date
        note_kept(&ud, "T.zip", None, Some(3000.0));
        assert_eq!(kept_sha(&ud, "T.zip"), None);
        assert_eq!(kept_built_at(&ud, "T.zip"), Some(3000.0));
        let _ = std::fs::remove_dir_all(&ud);
    }
}
