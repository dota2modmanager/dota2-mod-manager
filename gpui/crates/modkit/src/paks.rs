//! Where a command reads a file from: the game's two archives, or a mod (a VPK, the catalog's zip
//! or a folder of loose files).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use mm_core::safe_zip::{OpenedZip, Source};
use mm_core::vpk::{self, Index};
use mm_core::vpk_pack;

use crate::game::{game_folder, index_of, read_file, resolve};
use crate::parts::walk_files;

/// The game's own files: dota's pak01, then the engine's.
pub struct Game {
    pub dota: Arc<Index>,
    core: Option<Index>,
    maps: Vec<Index>,
}

impl Game {
    pub fn open(given: Option<&str>) -> Result<Game, String> {
        let folder = game_folder(given)?;
        let dota = index_of(&folder)?;
        let core = Index::open(&Path::new(&folder).join("core").join("pak01_dir.vpk")).ok();
        Ok(Game { dota, core, maps: vec![] })
    }
    /// The game's maps too, each an archive of its own beside pak01: what a terrain mod is made of.
    pub fn with_maps(mut self, given: Option<&str>) -> Result<Game, String> {
        let folder = Path::new(&game_folder(given)?).join("dota").join("maps");
        for (rel, abs) in walk_files(&folder)? {
            if rel.ends_with(".vpk") && !rel.contains('/') {
                self.maps.extend(Index::open(&abs).ok());
            }
        }
        Ok(self)
    }
    fn paks(&self) -> impl Iterator<Item = &Index> {
        std::iter::once(&*self.dota).chain(self.core.as_ref()).chain(&self.maps)
    }
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.paks().find_map(|p| p.read(path).ok().flatten())
    }
    pub fn has(&self, path: &str) -> bool {
        self.paks().any(|p| p.has(path))
    }
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.paks().flat_map(|p| p.paths())
    }
    /// Every path by the checksum of its file: how a file of a mod is told to be one of the game's.
    pub fn by_crc(&self) -> HashMap<u32, Vec<&str>> {
        let mut out: HashMap<u32, Vec<&str>> = HashMap::new();
        for pak in self.paks() {
            for p in pak.paths() {
                if let Some(crc) = pak.crc(p) {
                    out.entry(crc).or_default().push(p);
                }
            }
        }
        out.values_mut().for_each(|v| v.sort_by_key(|p| (p.len(), *p)));
        out
    }
}

/// A mod's files in one list, in the game's paths.
pub struct ModFiles {
    pub files: Vec<(String, Vec<u8>)>,
    /// what the archive holds beside game files: fonts, cursors, a text
    pub beside: Vec<String>,
    /// maps, which the game reads as archives of their own (`maps/dota.vpk`), and how many files each has
    pub maps: Vec<(String, usize)>,
    of_maps: Vec<(String, Vec<u8>)>,
}

impl ModFiles {
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.iter().find(|(p, _)| p == path).map(|(_, d)| d.as_slice())
    }

    pub fn open(path: &str) -> Result<ModFiles, String> {
        let at = resolve(path);
        let file = Path::new(&at);
        let mut out = ModFiles { files: vec![], beside: vec![], maps: vec![], of_maps: vec![] };
        if file.is_dir() {
            let mut paks = vec![];
            let mut loose = vec![];
            for (rel, abs) in walk_files(file)? {
                if is_pak(&rel) {
                    paks.push(abs)
                } else {
                    loose.push((rel, abs))
                }
            }
            for p in &paks {
                out.add_pak(p)?;
            }
            if let Some(root) = vpk_pack::find_content_root(file, 0) {
                for (rel, abs) in walk_files(&root)? {
                    if !rel.to_lowercase().ends_with(".vpk") {
                        out.files.push((rel.to_lowercase(), read_file(&abs)?));
                    }
                }
            } else {
                out.beside.extend(loose.into_iter().map(|(rel, _)| rel));
            }
        } else if at.to_lowercase().ends_with(".zip") {
            let temp = Temp::new("zip");
            let dir = &temp.0;
            let mut zip = OpenedZip::open(Source::File(file), None, None)?;
            let mut paks = vec![];
            for f in zip.files.clone() {
                let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
                if name.to_lowercase().ends_with(".vpk") {
                    let to = mm_core::safe_zip::safe_join(dir, &name)?;
                    crate::game::write_file(&to, &zip.read(&f)?)?;
                    if is_pak(&name) {
                        paks.push(to);
                    }
                } else if !name.is_empty() {
                    out.beside.push(f.path.clone());
                }
            }
            paks.iter().try_for_each(|p| out.add_pak(p))?;
        } else {
            out.add_pak(file)?;
        }
        out.settle();
        out.files.sort_by(|a, b| a.0.cmp(&b.0));
        out.files.dedup_by(|a, b| a.0 == b.0);
        Ok(out)
    }

    fn add_pak(&mut self, file: &Path) -> Result<(), String> {
        let say = |e: vpk::VpkError| format!("{}: {e}", file.display());
        let index = Index::open(file).map_err(say)?;
        let name = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let map = index.has(&format!("maps/{name}.vmap_c"));
        if map {
            self.maps.push((format!("{name}.vpk"), index.paths().count()));
        }
        let to = if map { &mut self.of_maps } else { &mut self.files };
        for p in index.paths() {
            if let Some(data) = index.read(p).map_err(say)? {
                to.push((p.to_lowercase(), data));
            }
        }
        Ok(())
    }

    /// A map's files are not the mod's: they are only looked at when the mod is nothing but a map.
    fn settle(&mut self) {
        let of_maps = std::mem::take(&mut self.of_maps);
        if self.files.is_empty() {
            self.files = of_maps;
        }
    }
}

/// A folder of our own for a command's while, gone with it.
pub struct Temp(pub std::path::PathBuf);

impl Temp {
    pub fn new(what: &str) -> Temp {
        Temp(std::env::temp_dir().join(format!("modkit-{what}-{}", std::process::id())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A mod as one VPK, for what reads only that: a VPK is itself, a folder or a zip is packed.
pub fn as_vpk(path: &str, temp: &Temp) -> Result<std::path::PathBuf, String> {
    let at = resolve(path);
    if Path::new(&at).is_file() && at.to_lowercase().ends_with(".vpk") {
        return Ok(at.into());
    }
    let files = ModFiles::open(path)?.files;
    if files.is_empty() {
        return Err(format!("no files of the game in {path}"));
    }
    let entries: Vec<_> = files.into_iter().map(|(p, d)| vpk::entry_at(&p, d.into())).collect();
    let to = temp.0.join("pak01_dir.vpk");
    crate::game::write_file(&to, &vpk::build(&entries))?;
    Ok(to)
}

/// A VPK to open: not one of the numbered volumes its index names.
fn is_pak(name: &str) -> bool {
    let low = name.to_lowercase();
    let Some(stem) = low.strip_suffix(".vpk") else { return false };
    !stem.rsplit_once('_').is_some_and(|(_, n)| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
}
