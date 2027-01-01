//! Writing a mod into the game folder and taking it out again:
//! a catalog archive unpacked into the language folder, a tool into the app's own folder, a
//! mod's files switched on and off, and removed with Valve's own put back where a font or
//! cursor sat. Whatever touches several files runs as one change (file_tx.rs).

use std::fs;
use std::path::Path;

use regex::Regex;

use crate::disk_space::ensure_space;
use crate::file_tx::{copy_into, write_into, FileTx};
use crate::installer::{with_suffix, Installer};
use crate::installer_files::MASTER_OFF;
use crate::overlays::LibFile;
use crate::safe_zip::{is_unsafe_name, safe_join, OpenedZip, Source};

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn base_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What an install is: its catalog group, the name it goes by, the file it came as.
pub struct InstallJob<'a> {
    pub category_id: &'a str,
    pub mod_name: &'a str,
    pub local: &'a Path,
}

fn skipped(lower: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)(^|/)(guide\.txt|install\.bat|uninstall\.bat|readme[^/]*)$").unwrap());
    let base = lower.rsplit('/').next().unwrap_or("");
    base.is_empty() || lower.contains("!guide") || re.is_match(lower) || os_junk(lower)
}

/// What an operating system leaves in an archive or a folder beside the real files, never content.
///
/// Finder's "Compress" puts a `__MACOSX/` folder in every zip, with a `._name` twin (AppleDouble
/// metadata, a few kilobytes) of each file, and a Mac copying onto an exFAT or FAT drive writes the
/// same twins beside the files. A `._pak01_dir.vpk` ends in .vpk like the real one, so without this
/// it was given a pak slot of its own and written into the game as a broken archive.
pub fn os_junk(rel: &str) -> bool {
    rel.split(['/', '\\']).filter(|p| !p.is_empty()).any(|part| {
        let lower = part.to_lowercase();
        lower == "__macosx"
            || lower.starts_with("._")
            || matches!(lower.as_str(), ".ds_store" | "thumbs.db" | "desktop.ini")
    })
}

fn is_maps_path(lower: &str) -> bool {
    lower.starts_with("maps/") || lower.contains("/maps/")
}

/// An author's pak without its data stops Dota in the middle of a match, so it is refused here. One
/// that cannot be read at all is not judged.
pub fn refuse_incomplete(dir: &Path) -> Result<(), String> {
    incomplete(crate::vpk::missing_volume_beside(dir))
}

/// The refusal for what `vpk::missing_volume` found.
pub fn incomplete(missing: crate::vpk::Result<Option<u16>>) -> Result<(), String> {
    match missing {
        Ok(Some(volume)) => Err(crate::i18n::t(
            "Мод собран с ошибкой: в архиве нет файла данных _{0}.vpk. С ним Dota закрылась бы во время игры, поэтому он не установлен",
            &[serde_json::json!(format!("{volume:03}"))],
        )),
        _ => Ok(()),
    }
}

impl Installer {
    /// The writing half of install, inside the change it is handed.
    pub fn install_into(&self, tx: &mut FileTx, job: &InstallJob) -> Result<Vec<LibFile>, String> {
        let is_priority = crate::slot_zones::PRIORITY_CATEGORIES.contains(&job.category_id);
        match job.category_id {
            "fonts" => return self.install_fonts(Source::File(job.local), job.mod_name, Some(tx)),
            "cursors" => return self.install_cursor(Source::File(job.local), job.mod_name, Some(tx)),
            "tools" => return self.install_tool(job.local, job.mod_name, Some(tx)),
            _ => {}
        }
        let lang = self.lang_folder()?;
        self.ensure_lang_folder()?;
        let mut used = self.used_pak_names()?;
        let mut records = Vec::new();
        let lower_local = job.local.to_string_lossy().to_lowercase();
        if !lower_local.ends_with(".zip") {
            ensure_space(&lang, fs::metadata(job.local).map_err(io)?.len(), None)?;
        }
        if lower_local.ends_with(".vpk") {
            let pak = self.allocate_pak(&mut used, is_priority)?;
            copy_into(job.local, &lang.join(&pak), Some(tx)).map_err(io)?;
            refuse_incomplete(&lang.join(&pak))?;
            records.push(LibFile::new("lang", &pak));
            return Ok(records);
        }
        if !lower_local.ends_with(".zip") {
            let base = base_name(job.local);
            copy_into(job.local, &lang.join(&base), Some(tx)).map_err(io)?;
            records.push(LibFile::new("lang", &base));
            return Ok(records);
        }

        let mut archive = OpenedZip::open(Source::File(job.local), Some(job.mod_name), None)?;
        let kept: Vec<_> = archive.files.iter().filter(|f| !skipped(&f.path.to_lowercase())).cloned().collect();
        ensure_space(&lang, kept.iter().map(|f| f.size).sum(), None)?;
        let vpks: Vec<String> = kept
            .iter()
            .map(|f| f.path.clone())
            .filter(|rel| rel.to_lowercase().ends_with(".vpk") && !is_maps_path(&rel.to_lowercase()))
            .collect();
        let plan = self.plan_pak_names(&vpks, &mut used, is_priority)?;
        for file in &kept {
            let rel = &file.path;
            let lower = rel.to_lowercase();
            let rel_path = if is_maps_path(&lower) {
                let parts: Vec<&str> = rel.split('/').collect();
                let at = parts.iter().position(|p| p.eq_ignore_ascii_case("maps")).unwrap_or(0);
                parts[at..].join("/")
            } else if let Some(pak) = plan.get(rel) {
                pak.clone()
            } else {
                let parts: Vec<&str> = rel.split('/').collect();
                let r = if parts.len() > 1 { parts[1..].join("/") } else { rel.clone() };
                if r.is_empty() {
                    continue;
                }
                r
            };
            let data = archive.read(file)?;
            write_into(&data, &safe_join(&lang, &rel_path)?, Some(tx)).map_err(io)?;
            records.push(LibFile::new("lang", &rel_path));
        }
        for pak in plan.values().filter(|p| p.ends_with("_dir.vpk")) {
            refuse_incomplete(&lang.join(pak))?;
        }
        Ok(records)
    }

    /// A tool from the catalog, unpacked into the app's own folder rather than the game's.
    pub fn install_tool(&self, local: &Path, mod_name: &str, tx: Option<&mut FileTx>) -> Result<Vec<LibFile>, String> {
        let dest = self.tools_dir().join(tool_folder(mod_name));
        fs::create_dir_all(&dest).map_err(io)?;
        if local.to_string_lossy().to_lowercase().ends_with(".zip") {
            OpenedZip::open(Source::File(local), Some(mod_name), None)?.extract_to(&dest, tx)?;
        } else {
            copy_into(local, &dest.join(base_name(local)), tx).map_err(io)?;
        }
        Ok(vec![LibFile::new("tools", &base_name(&dest))])
    }

    /// Switch a mod's files on or off, as one change: a mod switched half off is worse than either.
    pub fn set_enabled(&self, files: &[LibFile], enabled: bool, rec_id: Option<&str>) -> Result<(), String> {
        if let Some(id) = rec_id.filter(|r| !r.is_empty()) {
            if !Self::cursor_files(files).is_empty() {
                if enabled {
                    self.deploy_cursor(id, files)?;
                } else {
                    self.undeploy_cursor(id, files)?;
                }
                return Ok(());
            }
        }
        FileTx::run(self.journal_dir.as_deref(), self.tx_log(), |tx| {
            for f in files {
                if matches!(f.root.as_str(), "tools" | "fonts" | "cursor") {
                    continue;
                }
                let abs = self.root_abs(&f.root)?.join(&f.rel_path);
                let off = with_suffix(&abs, ".off");
                if enabled && off.exists() {
                    tx.rename(&off, &abs).map_err(io)?;
                }
                if !enabled && abs.exists() {
                    tx.rename(&abs, &off).map_err(io)?;
                }
            }
            Ok::<(), String>(())
        })
    }

    /// Take a mod's files out, and put Valve's own back where a font or cursor sat, as one change.
    /// `deployed`: false says the files are not the ones on disk right now (it was switched off).
    pub fn remove(&self, files: &[LibFile], rec_id: Option<&str>, deployed: bool) -> Result<(), String> {
        self.drop_cursor_store(rec_id);
        self.drop_held_fonts(files);
        let files: Vec<LibFile> =
            if deployed { files.to_vec() } else { files.iter().filter(|f| f.root != "cursor").cloned().collect() };
        FileTx::run(self.journal_dir.as_deref(), self.tx_log(), |tx| {
            for f in &files {
                let root = self.root_abs(&f.root)?;
                if f.root == "tools" {
                    // written down by a version that took such a name as it was: the folder of every tool
                    if matches!(f.rel_path.as_str(), "" | "." | "..") {
                        continue;
                    }
                    tx.remove(&root.join(&f.rel_path)).map_err(io)?;
                    continue;
                }
                let abs = root.join(&f.rel_path);
                for p in [abs.clone(), with_suffix(&abs, ".off"), with_suffix(&abs, MASTER_OFF)] {
                    if p.exists() {
                        tx.remove(&p).map_err(io)?;
                    }
                }
                if f.root == "fonts" || f.root == "cursor" {
                    let backup = self.backups_dir().join(&f.root).join(&f.rel_path);
                    if backup.exists() {
                        copy_into(&backup, &abs, Some(tx)).map_err(io)?;
                    }
                }
            }
            Ok::<(), String>(())
        })?;
        self.forget_written(&files);
        Ok(())
    }
}

/// The folder a tool gets under the tools' own, from the name its author gave it: never that folder
/// itself, never one above it, and nothing Windows will not make.
fn tool_folder(mod_name: &str) -> String {
    let name: String = mod_name.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let name = name.trim_end_matches(['.', ' ']);
    if is_unsafe_name(name) { format!("_{name}") } else { name.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder that is a game, the app's own folder beside it, and an installer over both.
    fn setup() -> (PathBuf, Installer) {
        let root = std::env::temp_dir().join(format!("mm-write-{}", uuid::Uuid::new_v4().simple()));
        let game = root.join("game");
        fs::create_dir_all(game.join("dota")).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"valve").unwrap();
        let inst = Installer::new(Some(game), "russian").with_user_data(&root.join("ud"));
        (root, inst)
    }

    fn archive(root: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let file = root.join("Mod.zip");
        let entries: Vec<_> = entries.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect();
        fs::write(&file, crate::safe_zip::write_zip(&entries).unwrap()).unwrap();
        file
    }

    fn install(inst: &Installer, category_id: &str, local: &Path) -> Result<Vec<LibFile>, String> {
        FileTx::run(None, inst.tx_log(), |tx| inst.install_into(tx, &InstallJob { category_id, mod_name: "Mod", local }))
    }

    /// Every file under a folder with its bytes.
    fn tree(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let mut left = vec![dir.to_path_buf()];
        while let Some(d) = left.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    left.push(e.path());
                } else {
                    out.insert(e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), fs::read(e.path()).unwrap());
                }
            }
        }
        out
    }

    #[test]
    fn a_mod_goes_in_switches_off_and_on_and_comes_out_leaving_the_game_as_it_was() {
        let (root, inst) = setup();
        inst.ensure_lang_folder().unwrap();
        let game = root.join("game");
        let before = tree(&game);
        let zip = archive(&root, &[
            ("Mod/pak07_dir.vpk", b"index"),
            ("Mod/pak07_000.vpk", b"volume"),
            ("Mod/maps/dota.vpk", b"map"),
            ("Mod/readme.txt", b"words"),
            ("../../dota/pak01_dir.vpk", b"evil"),
        ]);
        let files = install(&inst, "huds", &zip).unwrap();
        let rels: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert!(rels.contains(&"pak30_dir.vpk") && rels.contains(&"pak30_000.vpk") && rels.contains(&"maps/dota.vpk"), "{rels:?}");
        assert_eq!(files.len(), 3);
        let installed = tree(&game);
        assert_eq!(installed["dota/pak01_dir.vpk"], b"valve");

        inst.set_enabled(&files, false, None).unwrap();
        let off = tree(&game);
        for r in &rels {
            assert!(!off.contains_key(&format!("dota_russian/{r}")) && off.contains_key(&format!("dota_russian/{r}.off")), "{r}");
        }
        inst.set_enabled(&files, true, None).unwrap();
        assert_eq!(tree(&game), installed);

        // on, off, and off by the master switch: each comes out
        for how in 0..3 {
            match how {
                1 => inst.set_enabled(&files, false, None).unwrap(),
                2 => {
                    inst.set_master_enabled(false).unwrap();
                }
                _ => {}
            }
            inst.remove(&files, None, true).unwrap();
            inst.set_master_enabled(true).unwrap();
            assert_eq!(tree(&game), before, "way {how}");
            install(&inst, "huds", &zip).unwrap();
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// The catalog's "Mellstroy You Are Ready": an index whose one sound is in a volume the archive
    /// does not have. Seven people's Dota closed on it (NJ5AXS and others).
    #[test]
    fn a_pak_without_its_data_file_is_refused_and_one_with_it_goes_in() {
        let (root, inst) = setup();
        inst.ensure_lang_folder().unwrap();
        let before = tree(&root.join("game"));
        let mut index = vec![];
        for n in [crate::vpk::SIGNATURE, 1, 0] {
            index.extend_from_slice(&n.to_le_bytes());
        }
        index.extend_from_slice(b"vsnd_c\0sounds\0ready\0");
        // crc, no preload, volume 0, offset 2, 4 bytes long
        index.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0, 0xff, 0xff, 0, 0, 0]);
        let tree_size = (index.len() - 12) as u32;
        index[8..12].copy_from_slice(&tree_size.to_le_bytes());

        for broken in [vec![("pak60_dir.vpk", &index[..])], vec![("pak60_dir.vpk", &index[..]), ("pak60_000.vpk", b"short")]] {
            let e = install(&inst, "sounds", &archive(&root, &broken)).unwrap_err();
            assert!(e.contains("_000.vpk"), "{e}");
            assert_eq!(tree(&root.join("game")), before);
        }
        let alone = root.join("pak60_dir.vpk");
        fs::write(&alone, &index).unwrap();
        assert!(install(&inst, "sounds", &alone).is_err());
        let told = crate::import::import_vpks(&inst, &[alone], &mut |_, _| {}).unwrap();
        assert!(told[0]["error"].as_str().unwrap().contains("_000.vpk"), "{told:?}");
        assert!(crate::import::install_vpk_buffer(&inst, &index).is_err());
        assert_eq!(tree(&root.join("game")), before);

        let whole = archive(&root, &[("pak60_dir.vpk", &index), ("pak60_000.vpk", b"enough")]);
        assert_eq!(install(&inst, "sounds", &whole).unwrap().len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_tool_stays_in_a_folder_of_its_own_whatever_it_is_called() {
        let (root, inst) = setup();
        let zip = archive(&root, &[("tool.exe", b"tool")]);
        let other = inst.tools_dir().join("Other").join("other.exe");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, b"other").unwrap();
        let before = tree(&root);
        for name in ["..", ".", "", " ", "...", "../..", "CON", "Tool."] {
            let files = inst.install_tool(&zip, name, None).unwrap();
            let folder = inst.tools_dir().join(&files[0].rel_path);
            assert_eq!(folder.parent(), Some(inst.tools_dir().as_path()), "{name:?} went to {folder:?}");
            assert_eq!(fs::read(folder.join("tool.exe")).unwrap(), b"tool", "{name:?}");
            inst.remove(&files, None, true).unwrap();
            assert_eq!(tree(&root), before, "{name:?} took something else with it, or left something");
        }
        assert_eq!(tool_folder("My Tool 1.2: x"), "My Tool 1.2_ x");
        // what an older version wrote down for such a name
        for rel in ["", ".", ".."] {
            inst.remove(&[LibFile::new("tools", rel)], None, true).unwrap();
            assert_eq!(tree(&root), before, "{rel:?}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_archive_that_breaks_halfway_leaves_nothing_behind() {
        let (root, inst) = setup();
        inst.ensure_lang_folder().unwrap();
        let before = tree(&root.join("game"));
        let zip = archive(&root, &[("Mod/pak07_dir.vpk", b"the first file is fine"), ("Mod/pak08_dir.vpk", b"the second is not: 0123456789")]);
        let mut bytes = fs::read(&zip).unwrap();
        let second = bytes.windows(4).enumerate().filter(|(_, w)| w == b"PK\x03\x04").nth(1).unwrap().0;
        bytes[second + 30 + "Mod/pak08_dir.vpk".len() + 8] ^= 0xff;
        fs::write(&zip, bytes).unwrap();
        assert!(install(&inst, "huds", &zip).is_err());
        assert_eq!(tree(&root.join("game")), before);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_switch_that_fails_on_one_file_leaves_every_file_as_it_was() {
        let (root, inst) = setup();
        let files = install(&inst, "huds", &archive(&root, &[("Mod/pak07_dir.vpk", b"a"), ("Mod/pak08_dir.vpk", b"b")])).unwrap();
        let before = tree(&root.join("game"));
        let mut broken = files.clone();
        broken.push(LibFile::new("nowhere", "x"));
        assert!(inst.set_enabled(&broken, false, None).is_err());
        assert_eq!(tree(&root.join("game")), before);
        assert!(inst.remove(&broken, None, true).is_err());
        assert_eq!(tree(&root.join("game")), before);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_font_over_the_games_own_gives_it_back_on_removal() {
        let (root, inst) = setup();
        let fonts = root.join("game").join("dota").join("panorama").join("fonts");
        fs::create_dir_all(&fonts).unwrap();
        fs::write(fonts.join("radiance.vfont"), b"valve's").unwrap();
        let zip = archive(&root, &[("Font/assets/custom/radiance.vfont", b"first"), ("Font/assets/custom/extra.ttf", b"new")]);
        let files = install(&inst, "fonts", &zip).unwrap();
        assert_eq!(fs::read(fonts.join("radiance.vfont")).unwrap(), b"first");
        // a second font over the first must not take the first for Valve's
        let zip = archive(&root, &[("Font/assets/custom/radiance.vfont", b"second")]);
        install(&inst, "fonts", &zip).unwrap();
        assert_eq!(fs::read(fonts.join("radiance.vfont")).unwrap(), b"second");
        inst.remove(&files, None, true).unwrap();
        assert_eq!(fs::read(fonts.join("radiance.vfont")).unwrap(), b"valve's");
        assert!(!fonts.join("extra.ttf").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn no_mods_folder_is_made_where_the_game_is_not() {
        let (root, mut inst) = setup();
        let zip = archive(&root, &[("Mod/pak07_dir.vpk", b"a")]);
        let elsewhere = root.join("moved away");
        fs::create_dir_all(elsewhere.join("dota").join("cfg")).unwrap();
        inst.game = Some(elsewhere.clone());
        assert!(install(&inst, "huds", &zip).is_err());
        assert!(!elsewhere.join("dota_russian").exists());
        inst.game = None;
        assert!(install(&inst, "huds", &zip).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
