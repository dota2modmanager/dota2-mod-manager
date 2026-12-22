//! A catalog sound mod heard before it goes in: the mod window lists the sounds inside the mod
//! and plays the one clicked (owner/owner_mod_sounds.rs answers, formats/vsnd.rs decodes).
//!
//! The archive is the catalog's own download, the one an install would use. Its VPKs are put
//! beside each other in one folder of the app's data, once per version of the archive, and read
//! from there: an index holds only a VPK's tree, so a music pack of 80 MB costs its tree in memory.
//! One mod is kept at a time; opening another replaces it. Nothing is written to the game.
//!
//! Which sounds a mod is heard by: the ones it brings. Many announcer and mega-kill mods bring
//! none and only point the game's events at other sounds of the game's (a hero's lines in place
//! of the announcer's); for those the sounds their events name are listed, to be read out of the
//! game's pak01 when it has them. A mod that brings sounds of its own is not listed by its events,
//! since an events file names every sound of the hero or the announcer, the game's unchanged ones too.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::safe_zip::{safe_join, OpenedZip, Source};
use crate::vpk::Index;

/// The catalog's categories whose mods are sounds.
pub const CATEGORIES: [&str; 5] = ["hero-sounds", "sounds", "announcers", "mega-kill", "music"];

/// No list is longer than this: an announcer's events name a thousand lines, and a list that long
/// is not something anybody scrolls through to judge a mod.
pub const MOST: usize = 400;

/// What an unpacking leaves last: the mod and the version it is of. Present means it finished.
const MARK: &str = "sounds.json";

#[derive(Serialize, Deserialize, PartialEq)]
struct Mark {
    key: String,
    stamp: String,
}

/// A mod's VPKs, opened.
pub struct Opened {
    indexes: Vec<Index>,
}

/// The mod's archive at `zip` opened for listening, its VPKs in `root`: the ones there when they
/// are of this mod (`key`) and this version of its archive, put there anew otherwise.
pub fn open(zip: &Path, root: &Path, key: &str) -> Result<Opened, String> {
    let mark = Mark { key: key.to_string(), stamp: crate::mod_look::stamp_of(zip) };
    let held = fs::read(root.join(MARK)).ok().and_then(|b| serde_json::from_slice::<Mark>(&b).ok());
    if held.as_ref() != Some(&mark) {
        let _ = fs::remove_dir_all(root);
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let mut z = OpenedZip::open(Source::File(zip), None, None)?;
        for f in z.files.clone() {
            let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_lowercase();
            if name.ends_with(".vpk") {
                // side by side under their own names, so a _dir.vpk finds its volumes
                fs::write(safe_join(root, &name)?, z.read(&f)?).map_err(|e| e.to_string())?;
            }
        }
        fs::write(root.join(MARK), serde_json::to_vec(&mark).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    let mut dirs: Vec<_> = fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            n.ends_with(".vpk") && !crate::mod_look::is_volume(&n)
        })
        .collect();
    // the pak with the lower number is the one the game reads first (install/installer.rs)
    dirs.sort();
    let indexes = dirs.iter().map(|d| Index::open(d).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    Ok(Opened { indexes })
}

impl Opened {
    /// A file of the mod, from the first of its VPKs that has it.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.indexes.iter().find_map(|i| i.read(path).ok().flatten())
    }

    fn paths(&self) -> impl Iterator<Item = &str> {
        self.indexes.iter().flat_map(Index::paths)
    }

    /// The movie a menu background brings, when it is the one of its shape: exactly one WebM.
    pub fn movie(&self) -> Option<Vec<u8>> {
        let mut movies = self.paths().filter(|p| p.ends_with(".webm"));
        let (Some(movie), None) = (movies.next(), movies.next()) else { return None };
        self.read(movie)
    }

    /// The compiled sounds the mod brings.
    pub fn sounds(&self) -> Vec<String> {
        let mut out: Vec<String> = self.paths().filter(|p| p.ends_with(".vsnd_c")).map(String::from).collect();
        out.sort();
        out.dedup();
        out
    }

    /// The compiled sounds its events files name, in the order they name them.
    pub fn named_sounds(&self) -> Vec<String> {
        let events: Vec<String> = self.paths().filter(|p| p.ends_with(".vsndevts_c")).map(String::from).collect();
        let mut out = Vec::new();
        for e in events {
            let Some(file) = self.read(&e) else { continue };
            let Ok(data) = crate::resource::data_block(&file) else { continue };
            let Ok(kv) = crate::kv3::read(data) else { continue };
            for files in crate::ability_sounds::event_files(&kv).into_values() {
                out.extend(files.iter().filter_map(|f| compiled(f)));
            }
        }
        out
    }
}

/// The path a sound an events file names is compiled to ("sounds/x.vsnd" is "sounds/x.vsnd_c");
/// None for one that is not a plain path under sounds/.
pub fn compiled(named: &str) -> Option<String> {
    crate::ability_sounds::game_sound_stem(named).map(|s| format!("{s}.vsnd_c"))
}

/// One sound of the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub path: String,
    /// read out of the game's pak01, not the mod
    pub game: bool,
}

/// The sounds a mod is heard by: those it brings, or else those its events name that the game
/// has; never more than MOST, and each once.
pub fn listing(own: Vec<String>, named: Vec<String>, game_has: impl Fn(&str) -> bool) -> Vec<Listed> {
    let (list, game) = if own.is_empty() { (named, true) } else { (own, false) };
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|p| seen.insert(p.clone()) && (!game || game_has(p)))
        .take(MOST)
        .map(|path| Listed { path, game })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_is_heard_by_the_sounds_it_brings_and_only_those() {
        let own = vec!["sounds/a.vsnd_c".to_string(), "sounds/b.vsnd_c".to_string()];
        let named = vec!["sounds/vo/x.vsnd_c".to_string()];
        let l = listing(own, named, |_| true);
        assert_eq!(
            l.iter().map(|x| (x.path.as_str(), x.game)).collect::<Vec<_>>(),
            [("sounds/a.vsnd_c", false), ("sounds/b.vsnd_c", false)]
        );
    }

    #[test]
    fn a_mod_of_events_alone_is_heard_by_the_game_sounds_they_name() {
        let named = ["sounds/vo/a.vsnd_c", "sounds/vo/b.vsnd_c", "sounds/vo/a.vsnd_c", "sounds/vo/gone.vsnd_c"];
        let l = listing(vec![], named.iter().map(|s| s.to_string()).collect(), |p| !p.contains("gone"));
        assert_eq!(
            l.iter().map(|x| (x.path.as_str(), x.game)).collect::<Vec<_>>(),
            [("sounds/vo/a.vsnd_c", true), ("sounds/vo/b.vsnd_c", true)]
        );
        let many: Vec<String> = (0..MOST + 50).map(|i| format!("sounds/{i}.vsnd_c")).collect();
        assert_eq!(listing(vec![], many, |_| true).len(), MOST);
    }

    #[test]
    fn an_events_file_names_its_sounds_without_the_compiled_suffix() {
        assert_eq!(compiled("sounds/vo/announcer/ann_01.vsnd").as_deref(), Some("sounds/vo/announcer/ann_01.vsnd_c"));
        assert_eq!(compiled("Sounds\\VO\\x.wav").as_deref(), Some("sounds/vo/x.vsnd_c"));
        assert_eq!(compiled("../evil.vsnd"), None);
        assert_eq!(compiled("materials/x.vsnd"), None);
    }

    #[test]
    fn an_archive_is_unpacked_once_and_read_again_from_its_folder() {
        let dir = std::env::temp_dir().join(format!("mm-mod-sounds-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vpk = crate::vpk::build(&[crate::vpk::entry_at("sounds/ui/a.vsnd_c", b"one".to_vec().into())]);
        let zip = dir.join("mod.zip");
        fs::write(&zip, crate::safe_zip::write_zip(&[("Mod/pak40_dir.vpk".into(), vpk)]).unwrap()).unwrap();
        let root = dir.join("open");
        let o = open(&zip, &root, "sounds/Mod.zip").unwrap();
        assert_eq!(o.sounds(), ["sounds/ui/a.vsnd_c"]);
        assert_eq!(o.read("sounds/ui/a.vsnd_c").as_deref(), Some(&b"one"[..]));
        // the same mod again: what was unpacked is read, not unpacked over
        fs::write(root.join("pak40_dir.vpk.keep"), b"x").unwrap();
        assert!(open(&zip, &root, "sounds/Mod.zip").unwrap().read("sounds/ui/a.vsnd_c").is_some());
        assert!(root.join("pak40_dir.vpk.keep").exists());
        // another mod in its place: unpacked anew
        open(&zip, &root, "sounds/Other.zip").unwrap();
        assert!(!root.join("pak40_dir.vpk.keep").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Every sound of real catalog archives plays: MM_SOUND_MODS names a folder of them, any depth
    /// (`cargo test -p mm-core every_sound_of_the_catalog -- --ignored --nocapture`). On
    /// 2026-11-29, 150 archives of the five categories: 1 198 sounds, every one MP3 or PCM, 335 of
    /// them silence, and 24 archives of events alone.
    #[test]
    #[ignore]
    fn every_sound_of_the_catalog_plays() {
        let Some(top) = std::env::var_os("MM_SOUND_MODS") else { return };
        let mut zips = vec![];
        let mut dirs = vec![std::path::PathBuf::from(top)];
        while let Some(d) = dirs.pop() {
            for e in fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "zip") {
                    zips.push(p);
                }
            }
        }
        let root = std::env::temp_dir().join(format!("mm-mod-sounds-all-{}", std::process::id()));
        let (mut played, mut silent, mut events_only, mut failed) = (0, 0, 0, vec![]);
        for z in &zips {
            let o = open(z, &root, &z.to_string_lossy()).unwrap();
            let own = o.sounds();
            if own.is_empty() && !o.named_sounds().is_empty() {
                events_only += 1;
            }
            for s in own {
                match crate::vsnd::playable(&o.read(&s).unwrap()) {
                    Ok(p) => {
                        // MM_SOUND_DUMP: the sounds as the page gets them, to be listened to
                        if let Some(d) = std::env::var_os("MM_SOUND_DUMP").filter(|_| played % 97 == 0) {
                            let ext = if p.mime == "audio/mpeg" { "mp3" } else { "wav" };
                            let _ = fs::write(std::path::Path::new(&d).join(format!("{played}.{ext}")), &p.bytes);
                        }
                        played += 1;
                        silent += usize::from(p.silent);
                    }
                    Err(e) => failed.push(format!("{}: {s}: {e}", z.display())),
                }
            }
        }
        let _ = fs::remove_dir_all(&root);
        println!("{} archives, {played} sounds played ({silent} silent), {events_only} of events alone", zips.len());
        assert!(failed.is_empty(), "{failed:#?}");
    }
}
