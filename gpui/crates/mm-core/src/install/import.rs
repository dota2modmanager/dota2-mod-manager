//! Taking in a mod the user already has: a .vpk, a .zip, a folder, or bytes off a drop.
//! A Skinchanger pack unzips to a whole game tree with the archive
//! several folders down; a Dota2Changer mod arrives as an index plus data volumes, folded into
//! one file on the way in; an author's working folder holds no archive and is packed.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Value};

use crate::file_tx::{copy_into, write_into, FileTx};
use crate::i18n::t;
use crate::installer::Installer;
use crate::installer_files::MERGE_SIZE_CAP;
use crate::installer_write::{incomplete, refuse_incomplete};
use crate::safe_zip::{safe_join, OpenedZip, Source};

fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn base_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn is_vpk(name: &str) -> bool {
    // a `._x.vpk` beside a real one, or under a zip's __MACOSX/, is the Mac's metadata, not a vpk
    name.to_lowercase().ends_with(".vpk") && !crate::installer_write::os_junk(name)
}

/// The category of a zip that is a font or a cursor set, which are no VPK: laid out as the catalog's
/// (<Name>/assets/custom/<font>, <Name>/cursor/<file>) and holding nothing else in that folder.
pub fn loose_kind(zip: &Path) -> Option<&'static str> {
    if !zip.to_string_lossy().to_lowercase().ends_with(".zip") {
        return None;
    }
    let z = OpenedZip::open(Source::File(zip), None, None).ok()?;
    let names: Vec<String> = z
        .files
        .iter()
        .map(|f| f.path.to_lowercase().replace('\\', "/"))
        .filter(|n| !n.ends_with('/') && !crate::installer_write::os_junk(n.rsplit('/').next().unwrap_or(n)))
        .collect();
    if names.iter().any(|n| n.ends_with(".vpk")) {
        return None;
    }
    let only = |folder: &str, endings: &[&str]| {
        let mut inside = names.iter().filter_map(|n| format!("/{n}").split_once(folder).map(|p| p.1.to_string())).peekable();
        inside.peek().is_some() && inside.all(|f| !f.contains('/') && endings.iter().any(|e| f.ends_with(e)))
    };
    if only("/assets/custom/", &[".otf", ".ttf", ".uifont"]) {
        Some("fonts")
    } else if only("/cursor/", &[".bmp", ".ani", ".cur", ".res"]) {
        Some("cursors")
    } else {
        None
    }
}

/// A temp folder of our own, removed when dropped.
pub struct Staged(pub PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// fs.mkdtempSync(os.tmpdir() + prefix): a fresh folder under the temp folder.
pub fn mkdtemp(prefix: &str) -> Result<Staged, String> {
    let base = std::env::temp_dir();
    for _ in 0..100 {
        let tag: String = uuid::Uuid::new_v4().simple().to_string().chars().take(6).collect();
        let dir = base.join(format!("{prefix}{tag}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(Staged(dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no temp folder".into())
}

/// Every .vpk under a dropped folder, six levels down at most.
fn scan_vpk_tree(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if depth > 6 {
        return out;
    }
    for name in crate::js::dir_names(root) {
        if crate::installer_write::os_junk(&name) {
            continue;
        }
        let full = root.join(&name);
        let Ok(st) = fs::metadata(&full) else { continue };
        if st.is_dir() {
            out.extend(scan_vpk_tree(&full, depth + 1));
        } else if is_vpk(&name) {
            out.push(full);
        }
    }
    out
}

/// Pack an author's working folder into a VPK, parked where the importer will find it.
fn stage_folder_as_vpk(dir: &Path, staged: &mut Vec<Staged>) -> Result<Option<PathBuf>, String> {
    let Some(root) = crate::vpk_pack::find_content_root(dir, 0) else { return Ok(None) };
    let buf = crate::vpk_pack::pack_folder(&root)?;
    let tmp = mkdtemp("mm-folder-")?;
    let cleaned: String =
        base_name(dir).chars().filter(|&c| !"<>:\"/\\|?*".contains(c) && c > '\u{1f}').collect::<String>();
    let trimmed = crate::js::trim(&cleaned);
    let base: String = if trimmed.is_empty() { "mod".to_string() } else { crate::js::slice_utf16(trimmed, 60) };
    let dest = tmp.0.join(format!("{base}_dir.vpk"));
    fs::write(&dest, buf).map_err(io)?;
    staged.push(tmp);
    Ok(Some(dest))
}

fn has_ending(src: &Path, endings: &[&str]) -> bool {
    let name = base_name(src).to_lowercase();
    endings.iter().any(|e| name.ends_with(e))
}

/// An archive unpacked whole by the system's own tool: Windows 11 ships bsdtar, which reads .7z and
/// .rar, and Linux and macOS have the same one. It refuses paths that lead out of the folder. The
/// one in Windows 10 reads neither, so there 7-Zip is asked where it is installed. The files land in a
/// folder named after the archive, so a mod built from them takes its name.
fn unpack_whole(src: &Path) -> Result<(Staged, PathBuf), String> {
    let tmp = mkdtemp("mm-arc-")?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = stem.trim_end_matches(['.', ' ']);
    // an older tar takes no name outside the system's own code page, and the archive's or the user's
    // often is: it works in the folder, on names of its own, and the folder is named after
    let (link, bare) = (tmp.0.join("archive"), tmp.0.join("files"));
    fs::create_dir(&bare).map_err(io)?;
    if fs::hard_link(src, &link).is_err() {
        fs::copy(src, &link).map_err(io)?;
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut cmd = std::process::Command::new(Path::new(&windows).join("System32").join("tar.exe"));
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("/usr/bin/tar");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = std::process::Command::new("bsdtar");
    cmd.current_dir(&tmp.0).args(["-xf", "archive", "-C", "files"]).stdin(std::process::Stdio::null());
    let done = cmd.output().is_ok_and(|o| o.status.success());
    #[cfg(windows)]
    let done = done || seven_zip(&tmp.0);
    let _ = fs::remove_file(&link);
    if !done {
        return Err(t("Не получилось распаковать архив: распакуй его сам и перетащи сюда папку", &[]));
    }
    let into = tmp.0.join("named").join(if stem.is_empty() { "mod" } else { stem });
    fs::create_dir(tmp.0.join("named")).map_err(io)?;
    fs::rename(&bare, &into).map_err(io)?;
    Ok((tmp, into))
}

/// The same by the 7-Zip installed on this PC; false when there is none or it could not. It too keeps
/// the paths inside the folder.
#[cfg(windows)]
fn seven_zip(dir: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|programs| Path::new(&programs).join("7-Zip").join("7z.exe"))
        .find(|exe| exe.is_file())
        .is_some_and(|exe| {
            // -p-: an archive with a password fails instead of asking for it
            let mut cmd = std::process::Command::new(exe);
            cmd.current_dir(dir).args(["x", "-y", "-p-", "-ofiles", "--", "archive"]);
            cmd.creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null());
            cmd.output().is_ok_and(|o| o.status.success())
        })
}

/// The mods in a folder: its .vpk files, or one built out of the game's files in it.
fn mods_in_folder(dir: &Path, staged: &mut Vec<Staged>) -> Result<Vec<PathBuf>, String> {
    let found = scan_vpk_tree(dir, 0);
    if !found.is_empty() {
        return Ok(found);
    }
    Ok(stage_folder_as_vpk(dir, staged)?.into_iter().collect())
}

/// What the user dropped, as a flat list of .vpk paths (and what could not be read).
fn expand_inputs(paths: &[PathBuf], staged: &mut Vec<Staged>) -> (Vec<PathBuf>, Vec<Value>) {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for src in paths {
        let label = base_name(src);
        let st = fs::metadata(src).ok();
        if st.as_ref().is_some_and(|s| s.is_dir()) {
            match mods_in_folder(src, staged) {
                Ok(found) if found.is_empty() => {
                    errors.push(json!({ "source": label, "error": t("в папке нет ни .vpk, ни файлов игры", &[]) }))
                }
                Ok(found) => files.extend(found),
                Err(e) => errors.push(json!({ "source": label, "error": e })),
            }
            continue;
        }
        if has_ending(src, &[".7z", ".rar"]) {
            let r = unpack_whole(src).and_then(|(tmp, dir)| {
                staged.push(tmp);
                mods_in_folder(&dir, staged)
            });
            match r {
                Ok(found) if found.is_empty() => {
                    errors.push(json!({ "source": label, "error": t("в архиве нет ни .vpk, ни файлов игры", &[]) }))
                }
                Ok(found) => files.extend(found),
                Err(e) => errors.push(json!({ "source": label, "error": e })),
            }
            continue;
        }
        if src.to_string_lossy().to_lowercase().ends_with(".zip") {
            let tmp = match mkdtemp("mm-zip-") {
                Ok(t) => t,
                Err(e) => {
                    errors.push(json!({ "source": label, "error": e }));
                    continue;
                }
            };
            let mut found = Vec::new();
            let r = (|| -> Result<(), String> {
                let mut z = OpenedZip::open(Source::File(src), Some(&label), None)?;
                for file in z.files.clone() {
                    if !is_vpk(&file.path) {
                        continue;
                    }
                    let dest = safe_join(&tmp.0, &file.path)?;
                    if let Some(d) = dest.parent() {
                        fs::create_dir_all(d).map_err(io)?;
                    }
                    fs::write(&dest, z.read(&file)?).map_err(io)?;
                    found.push(dest);
                }
                Ok(())
            })();
            let n = found.len();
            files.extend(found);
            staged.push(tmp);
            if let Err(e) = r {
                errors.push(json!({ "source": label, "error": e }));
                continue;
            }
            if n == 0 {
                // the game's files zipped as they are, with no .vpk: packed as such a folder is
                let built = unpack_whole(src).and_then(|(tmp, dir)| {
                    staged.push(tmp);
                    mods_in_folder(&dir, staged)
                });
                if let Some(built) = built.ok().filter(|b| !b.is_empty()) {
                    files.extend(built);
                    continue;
                }
                errors.push(json!({ "source": label, "error": t("в архиве нет .vpk файлов", &[]) }));
            }
            continue;
        }
        files.push(src.clone());
    }
    (files, errors)
}

struct Set {
    src_dir: PathBuf,
    base: String,
    dir_file: Option<PathBuf>,
    source_label: String,
    single: bool,
    /// marked to load before the rest
    priority: bool,
}

/// The mark Dota2PornFx's pack builder puts before the file of a mod that has to load before the
/// others (its shaders, optimization, parts of the interface): its guide says to give such a file
/// a lower number. Imported as one more mod in the 30s, it lost to the rest of the pack and did
/// nothing (Discord, 2026-11-26). It goes to the slots that load first, and the name loses the mark.
const LOADS_FIRST: char = '!';

/// A file's name without the mark, and whether it had it.
fn marked(file_name: &str) -> (&str, bool) {
    match file_name.strip_prefix(LOADS_FIRST) {
        Some(rest) => (rest, true),
        None => (file_name, false),
    }
}

fn dir_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)^(.*)_dir\.vpk$").unwrap())
}

fn part_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)^(.*)_\d{3}\.vpk$").unwrap())
}

/// Take these .vpk files in, one mod per set, each in its own change.
fn import_vpk_files(
    inst: &Installer,
    paths: &[PathBuf],
    on_step: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Value>, String> {
    let lang = inst.lang_folder()?;
    inst.ensure_lang_folder()?;
    let mut used = inst.used_pak_names()?;
    let mut results = Vec::new();
    let mut sets: IndexMap<String, Set> = IndexMap::new();
    for src in paths {
        let file_name = base_name(src);
        if !is_vpk(&file_name) {
            results.push(json!({ "source": file_name, "error": t("не .vpk файл", &[]) }));
            continue;
        }
        let src_dir = src.parent().map(Path::to_path_buf).unwrap_or_default();
        let m_dir = dir_re().captures(&file_name).map(|c| c[1].to_string());
        let m_part = part_re().captures(&file_name).map(|c| c[1].to_string());
        // the set's own files keep their names on disk: only the mod's name loses the mark
        let base = m_dir
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| m_part.clone().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| file_name[..file_name.len() - 4].to_string());
        let (_, priority) = marked(&file_name);
        let key = format!("{}|{}", src_dir.to_string_lossy().to_lowercase(), base.to_lowercase());
        let set = sets.entry(key).or_insert_with(|| Set {
            src_dir: src_dir.clone(),
            base: base.clone(),
            dir_file: None,
            source_label: file_name.clone(),
            single: false,
            priority,
        });
        if m_dir.is_some() {
            set.dir_file = Some(src.clone());
            set.source_label = file_name.clone();
        } else if m_part.is_none() {
            set.dir_file = Some(src.clone());
            set.single = true;
            set.source_label = file_name.clone();
        }
    }
    let total = sets.len();
    let mut done = 0;
    for set in sets.values() {
        let name = marked(&set.base).0;
        let r = FileTx::run(inst.journal_dir.as_deref(), inst.tx_log(), |tx| -> Result<Value, String> {
            if set.single {
                let pak = inst.allocate_pak(&mut used, set.priority)?;
                copy_into(set.dir_file.as_ref().unwrap(), &lang.join(&pak), Some(tx)).map_err(io)?;
                refuse_incomplete(&lang.join(&pak))?;
                return Ok(
                    json!({ "source": set.source_label, "name": name, "files": [{ "root": "lang", "relPath": pak }] }),
                );
            }
            let dir_src = set.dir_file.clone().or_else(|| {
                let guess = set.src_dir.join(format!("{}_dir.vpk", set.base));
                guess.exists().then_some(guess)
            });
            let Some(dir_src) = dir_src else {
                return Ok(
                    json!({ "source": set.source_label, "error": t("нет {0}_dir.vpk рядом с data-частями", &[json!(set.base)]) }),
                );
            };
            let pak_dir = inst.allocate_pak(&mut used, set.priority)?;
            let new_base = &pak_dir[..pak_dir.len() - "_dir.vpk".len()];
            let re = Regex::new(&format!(r"(?i)^{}_(\d{{3}})\.vpk$", regex::escape(&set.base))).unwrap();
            let mut parts: Vec<(String, String)> = crate::js::dir_names(&set.src_dir)
                .into_iter()
                .filter_map(|f| re.captures(&f).map(|c| c[1].to_string()).map(|n| (f, n)))
                .collect();
            parts.sort_by(|x, y| crate::js::locale_compare(&x.1, &y.1));
            let parts_bytes: u64 =
                parts.iter().filter_map(|(f, _)| fs::metadata(set.src_dir.join(f)).ok()).map(|m| m.len()).sum();
            if !parts.is_empty() && parts_bytes <= MERGE_SIZE_CAP {
                let merged = (|| -> Option<Vec<u8>> {
                    let for_part = |i: u16| -> crate::vpk::Result<PathBuf> {
                        Ok(set.src_dir.join(format!("{}_{i:03}.vpk", set.base)))
                    };
                    let buf = fs::read(&dir_src).ok()?;
                    Some(crate::vpk::build(&crate::vpk::read_entries(&buf, &dir_src, Some(&for_part)).ok()?))
                })();
                if let Some(buf) = merged {
                    write_into(&buf, &lang.join(&pak_dir), Some(tx)).map_err(io)?;
                    return Ok(json!({
                        "source": format!("{}_dir.vpk", set.base), "name": name, "merged": parts.len() + 1,
                        "files": [{ "root": "lang", "relPath": pak_dir }],
                    }));
                }
            }
            copy_into(&dir_src, &lang.join(&pak_dir), Some(tx)).map_err(io)?;
            let mut files = vec![json!({ "root": "lang", "relPath": pak_dir })];
            for (f, n) in &parts {
                let part = format!("{new_base}_{n}.vpk");
                copy_into(&set.src_dir.join(f), &lang.join(&part), Some(tx)).map_err(io)?;
                files.push(json!({ "root": "lang", "relPath": part }));
            }
            refuse_incomplete(&lang.join(&pak_dir))?;
            Ok(json!({ "source": format!("{}_dir.vpk", set.base), "name": name, "files": files }))
        });
        results.push(r.unwrap_or_else(|e| json!({ "source": set.source_label, "error": e })));
        done += 1;
        on_step(done, total);
    }
    Ok(results)
}

/// Import whatever the user pointed at: one result per mod, { source, name, files, merged? }
/// or { source, error }.
pub fn import_vpks(
    inst: &Installer,
    paths: &[PathBuf],
    on_step: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Value>, String> {
    let mut staged = Vec::new();
    let (files, mut errors) = expand_inputs(paths, &mut staged);
    errors.extend(import_vpk_files(inst, &files, on_step)?);
    Ok(errors)
}

/// A VPK handed over as bytes (a mod in a shared preset): parsed first, so only a real VPK
/// reaches the game folder, under a slot name of ours.
pub fn install_vpk_buffer(inst: &Installer, buf: &[u8]) -> Result<Vec<Value>, String> {
    if crate::vpk::list_paths(buf).map_err(io)?.is_empty() {
        return Err(t("Пустой VPK", &[]));
    }
    incomplete(crate::vpk::missing_volume(buf, |_| None))?;
    let lang = inst.lang_folder()?;
    inst.ensure_lang_folder()?;
    let pak = inst.allocate_pak(&mut inst.used_pak_names()?, false)?;
    write_into(buf, &lang.join(&pak), None).map_err(io)?;
    Ok(vec![json!({ "root": "lang", "relPath": pak })])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_marked_to_load_first_takes_a_priority_slot() {
        let root = std::env::temp_dir().join(format!("mm-import-mark-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let pack = root.join("d2pfxPack").join("mods");
        fs::create_dir_all(&pack).unwrap();
        let vpk_of = |p: &str| crate::vpk::build(&[crate::vpk::entry_at(p, b"x".to_vec().into())]);
        fs::write(pack.join("!pak02_dir.vpk"), vpk_of("materials/shader.vmat_c")).unwrap();
        fs::write(pack.join("pak13_dir.vpk"), vpk_of("panorama/layout/hud.vxml_c")).unwrap();
        let game = root.join("game");
        fs::create_dir_all(game.join("dota")).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        let inst = Installer::new(Some(game.clone()), "russian");
        let out =
            import_vpks(&inst, &[pack.join("!pak02_dir.vpk"), pack.join("pak13_dir.vpk")], &mut |_, _| {}).unwrap();
        let slot = |i: usize| out[i]["files"][0]["relPath"].as_str().unwrap().to_string();
        let number = |s: &str| s.trim_start_matches("pak").trim_end_matches("_dir.vpk").parse::<u32>().unwrap();
        assert!((2..=29).contains(&number(&slot(0))), "{out:?}");
        assert!(number(&slot(1)) >= 30, "{out:?}");
        assert_eq!(out[0]["name"], "pak02", "the mod's name loses the mark");
        assert!(game.join("dota_russian").join(slot(0)).exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// A .7z off a forum: the .vpk deep in it goes in under its own name; one with the game's files
    /// and no .vpk is packed; a broken one says what to do.
    #[cfg(windows)]
    #[test]
    fn a_7z_is_unpacked_by_the_system_and_its_mods_taken_in() {
        let root = std::env::temp_dir().join(format!("mm-import-7z-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game = root.join("game");
        fs::create_dir_all(game.join("dota")).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        let inst = Installer::new(Some(game), "russian");
        let pack = root.join("mods").join("inside");
        fs::create_dir_all(&pack).unwrap();
        fs::write(pack.join("blades_dir.vpk"), crate::vpk::build(&[])).unwrap();
        let loose = root.join("loose").join("panorama").join("images");
        fs::create_dir_all(&loose).unwrap();
        fs::write(loose.join("x.vtex_c"), b"x").unwrap();
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe");
        let zip = |name: &str, dir: &Path, what: &str| {
            let to = root.join(name);
            // an older Windows writes no .7z: a plain tar under that name, which it reads all the same
            let made = |how: &[&str]| {
                let mut cmd = std::process::Command::new(&tar);
                let done = cmd.current_dir(dir).args(how).args(["-cf", "made.7z", what]).output().unwrap();
                done.status.success().then_some(()).ok_or_else(|| String::from_utf8_lossy(&done.stderr).into_owned())
            };
            made(&["-a"]).or_else(|_| made(&[])).unwrap();
            fs::rename(dir.join("made.7z"), &to).unwrap();
            to
        };
        let whole = zip("мой мод.7z", &root, "mods");
        let files = zip("Clean Bar.7z", &root.join("loose"), "panorama");
        let broken = root.join("broken.rar");
        fs::write(&broken, b"not an archive").unwrap();
        let out = import_vpks(&inst, &[whole, files, broken], &mut |_, _| {}).unwrap();
        let _ = fs::remove_dir_all(&root);
        let names: Vec<_> = out.iter().filter_map(|m| m["name"].as_str()).collect();
        assert_eq!(names, ["blades", "Clean Bar"], "{out:?}");
        assert!(out.iter().any(|m| m["source"] == "broken.rar" && m["error"].is_string()), "{out:?}");
    }

    /// A zip made with Finder's "Compress", and a folder a Mac copied onto an exFAT drive: the
    /// AppleDouble twins end in .vpk too, and used to be imported as mods of their own.
    #[test]
    fn the_macs_metadata_twins_are_not_taken_for_mods() {
        let root = std::env::temp_dir().join(format!("mm-import-junk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let vpk = crate::vpk::build(&[crate::vpk::entry_at("panorama/layout/hud.vxml_c", b"x".to_vec().into())]);
        let twin = b"\x00\x05\x16\x07\x00\x02\x00\x00Mac OS X        ".to_vec();
        let game = root.join("game");
        fs::create_dir_all(game.join("dota")).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        let inst = Installer::new(Some(game.clone()), "russian");

        let zip = root.join("Clean HUD.zip");
        let bytes = crate::safe_zip::write_zip(&[
            ("Clean HUD/pak13_dir.vpk".into(), vpk.clone()),
            ("__MACOSX/Clean HUD/._pak13_dir.vpk".into(), twin.clone()),
            ("Clean HUD/.DS_Store".into(), b"junk".to_vec()),
        ])
        .unwrap();
        fs::write(&zip, bytes).unwrap();
        let out = import_vpks(&inst, std::slice::from_ref(&zip), &mut |_, _| {}).unwrap();
        assert_eq!(out.len(), 1, "one mod, not its twin as a second: {out:?}");
        assert!(out[0].get("error").is_none(), "{out:?}");

        let folder = root.join("exfat").join("mods");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("pak20_dir.vpk"), &vpk).unwrap();
        fs::write(folder.join("._pak20_dir.vpk"), &twin).unwrap();
        let out = import_vpks(&inst, &[root.join("exfat")], &mut |_, _| {}).unwrap();
        assert_eq!(out.len(), 1, "{out:?}");

        for (path, junk) in [
            ("__MACOSX/a/._b.vpk", true),
            ("mods/._pak01_dir.vpk", true),
            ("._pak01_dir.vpk", true),
            ("x/.DS_Store", true),
            ("pak01_dir.vpk", false),
            ("materials/._not_a_dot.vmat_c", true),
            ("sounds/a._b.vsnd_c", false),
        ] {
            assert_eq!(crate::installer_write::os_junk(path), junk, "{path}");
        }
        let _ = fs::remove_dir_all(&root);
    }
}
