//! The game's text in a font of the user's own: one for the text, one for its bold weights and one
//! for the titles, each optional. One record in My mods.
//!
//! The interface asks for two families, Radiance (text) and Reaver (titles), each a file per weight
//! in panorama/fonts. The user's font is written over every file of its part, dressed as that file
//! (formats/font_file.rs). RadianceM, the digits timers count in, goes with the text. The fonts of
//! single events are left alone.
//!
//! The files are loose ones over the game's, like a catalog font's (install/overlays.rs): the game's
//! are backed up on the first write and come back when the record goes. One font is on at a time,
//! this one or a catalog's: the last put on takes the place of the other (`take_over`). The fonts the user gave are
//! kept in userData/own-font by their sha1. What was built from them is kept as a zip beside the
//! backups, so that Steam's file check can be answered without the user (`restore_deployed`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::file_tx::FileTx;
use crate::font_file::FontFile;
use crate::i18n::t;
use crate::installer::Installer;
use crate::library::Library;
use crate::overlays::{files_of, files_value};
use crate::safe_zip::{Source, sha1_hex};

/// The most one font may weigh, as on the catalog's site. The full Chinese ones are 10 to 20 MB.
pub const MAX_FONT: usize = 40 * 1024 * 1024;
/// A font over this goes only over the weights the interface is mostly set in: a copy for each of
/// the game's thirty files would take a gigabyte.
const HEAVY: usize = 4 * 1024 * 1024;
/// The parts of the interface a font is picked for.
pub const PARTS: [&str; 3] = ["text", "bold", "title"];
/// From this weight up a file of the text font is one of its bold ones.
const BOLD: u16 = 600;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// The zip the record's files were written from.
pub fn built_zip(inst: &Installer) -> PathBuf {
    inst.backups_dir().join("own-font.zip")
}

/// The record this window made; `own_font` of a record says the same of one.
fn mine(lib: &Library) -> Option<Value> {
    lib.list().iter().find(|r| is_own_font(r)).cloned()
}

pub fn is_own_font(rec: &Value) -> bool {
    rec.get("generated").and_then(|g| g.get("ownFont")).is_some_and(Value::is_object)
}

/// The game's font files a part covers, by name: the text's lighter and bolder ones, the titles'.
/// With no bold font picked the text font is all of Radiance.
pub(crate) fn part_of(name: &str, weight: u16, bold_picked: bool) -> Option<&'static str> {
    let name = name.to_lowercase();
    // a change under way keeps its undo copies in the same folder, named after the file they are of
    if !name.ends_with(".otf") && !name.ends_with(".ttf") {
        None
    } else if name.starts_with("reaver-") {
        Some("title")
    } else if !name.starts_with("radiance-") && !name.starts_with("radiancem-") {
        None
    } else if weight >= BOLD && bold_picked {
        Some("bold")
    } else {
        Some("text")
    }
}

/// Whether a font goes over this file of the game's.
pub(crate) fn covers(font: &FontFile, name: &str) -> bool {
    let name = name.to_lowercase();
    if name.starts_with("radiancem-") && !('0'..='9').all(|c| font.has(c)) {
        return false;
    }
    let main = ["-light.", "-regular.", "-semibold.", "-bold."].iter().any(|w| name.contains(w));
    font.weighs() <= HEAVY || (main && !name.starts_with("radiancem-"))
}

/// The font of `rec` was just written: every other font of the interface leaves My mods, and the files
/// only they had are the game's again. Their names.
pub fn take_over(inst: &Installer, lib: &mut Library, rec: &Value) -> Result<Vec<String>, String> {
    let mine: Vec<String> = files_of(&rec["files"]).into_iter().map(|f| f.rel_path).collect();
    let there = crate::js::dir_names(&inst.live_dir("fonts")?);
    // names that differ in case alone are one file on Windows, and on Linux two when both are listed
    let two = |a: &String, b: &String| a != b && there.contains(a) && there.contains(b);
    let under = |f: &crate::overlays::LibFile| {
        mine.iter().any(|m| m.eq_ignore_ascii_case(&f.rel_path) && !two(m, &f.rel_path))
    };
    let mut gone = Vec::new();
    for other in lib.list().to_vec() {
        let files = files_of(&other["files"]);
        let fonts_only = files.iter().all(|f| f.root == "fonts");
        if other["id"] == rec["id"] || !fonts_only || !files.iter().any(|f| part_of(&f.rel_path, 0, false).is_some()) {
            continue;
        }
        let left: Vec<_> = files.into_iter().filter(|f| !under(f)).collect();
        inst.remove(&left, other["id"].as_str(), true)?;
        lib.remove_record(&other["id"], None).map_err(io)?;
        gone.push(crate::js::string(&other["name"]));
    }
    Ok(gone)
}

pub struct OwnFont {
    store: PathBuf,
}

impl OwnFont {
    pub fn new(user_data: &Path) -> Self {
        OwnFont { store: user_data.join("own-font") }
    }

    fn kept(&self, sha: &str) -> Option<Vec<u8>> {
        let ok = sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| fs::read(self.store.join(format!("{sha}.font"))).ok()).flatten()
    }

    /// The game's own fonts this covers: the backup's copy where something was written over one.
    pub(crate) fn originals(inst: &Installer) -> Result<Vec<(String, FontFile)>, String> {
        let (live, backup) = (inst.live_dir("fonts")?, inst.backups_dir().join("fonts"));
        let mut out = Vec::new();
        for name in crate::js::dir_names(&live) {
            if part_of(&name, 0, false).is_none() {
                continue;
            }
            let kept = fs::read(backup.join(&name));
            if let Ok(font) = kept.or_else(|_| fs::read(live.join(&name))).map_err(io).and_then(|b| FontFile::read(&b))
            {
                out.push((name, font));
            }
        }
        if out.is_empty() {
            return Err(t("Не нашёл шрифты Доты. Проверь файлы игры в Steam", &[]));
        }
        Ok(out)
    }

    /// The font on each part, null where it is the game's: its family and file name, whether it
    /// has Russian letters, and the file itself, for the window to draw with.
    pub fn state(&self, lib: &Library) -> Value {
        use base64::Engine;
        let rec = mine(lib);
        let parts: Map<String, Value> = PARTS
            .iter()
            .map(|p| {
                let on = rec.as_ref().map(|r| r["generated"]["ownFont"][p].clone()).unwrap_or(Value::Null);
                let bytes = on["sha"].as_str().and_then(|s| self.kept(s));
                let shown = bytes.and_then(|b| FontFile::read(&b).ok().map(|f| (b, f))).map(|(b, f)| {
                    json!({
                        "file": on["file"], "family": f.family(), "russian": f.has('Ж') && f.has('я'),
                        "font": { "$b64": base64::engine::general_purpose::STANDARD.encode(&b) },
                    })
                });
                (p.to_string(), shown.unwrap_or(Value::Null))
            })
            .collect();
        json!({ "parts": parts })
    }

    /// `font` (its file name and bytes) on a part, or the game's own back on it when it is None.
    pub fn set(
        &self,
        inst: &Installer,
        lib: &mut Library,
        part: &str,
        font: Option<(&str, &[u8])>,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        inst.require_game_folder()?;
        if !PARTS.contains(&part) {
            return Err(t("Нужен файл шрифта TTF, OTF или WOFF", &[]));
        }
        let old = mine(lib);
        let mut picks: Map<String, Value> =
            old.as_ref().and_then(|r| r["generated"]["ownFont"].as_object().cloned()).unwrap_or_default();
        match font {
            None => {
                picks.shift_remove(part);
            }
            Some((file, bytes)) => {
                if bytes.len() > MAX_FONT {
                    return Err(t("Шрифт больше {0} МБ", &[json!(MAX_FONT / 1024 / 1024)]));
                }
                let font = FontFile::read(bytes)?;
                // a web font is kept unpacked: the window draws its sample with the kept file
                let plain = if bytes.starts_with(b"wOFF") { font.bytes() } else { bytes.to_vec() };
                let bytes = plain.as_slice();
                let sha = sha1_hex(bytes);
                fs::create_dir_all(&self.store).map_err(io)?;
                let to = self.store.join(format!("{sha}.font"));
                if !to.exists() {
                    crate::file_tx::write_into(bytes, &to, None).map_err(io)?;
                }
                picks.insert(part.to_string(), json!({ "file": crate::js::slice_utf16(file, 120), "sha": sha }));
            }
        }
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        if !picks.is_empty() {
            let mut fonts: Vec<(String, FontFile)> = Vec::new();
            for (p, v) in &picks {
                let bytes = v["sha"].as_str().and_then(|s| self.kept(s));
                let bytes =
                    bytes.ok_or_else(|| t("Файл шрифта пропал, выбери его заново: {0}", &[v["file"].clone()]))?;
                fonts.push((p.clone(), FontFile::read(&bytes)?));
            }
            for (name, original) in Self::originals(inst)? {
                let part = part_of(&name, original.weight(), picks.contains_key("bold"));
                if let Some((_, f)) = fonts.iter().find(|(p, f)| Some(p.as_str()) == part && covers(f, &name)) {
                    entries.push((format!("own_font/assets/custom/{name}"), f.dressed_as(&original)));
                }
            }
            if entries.is_empty() {
                return Err(t("Не нашёл шрифты Доты. Проверь файлы игры в Steam", &[]));
            }
        }
        // everything that can be refused was: only now does the old one go
        if let Some(old) = &old {
            inst.remove(&files_of(&old["files"]), old["id"].as_str(), true)?;
        }
        let zip_file = built_zip(inst);
        if entries.is_empty() {
            if let Some(old) = &old {
                lib.remove_record(&old["id"], None).map_err(io)?;
            }
            let _ = fs::remove_file(&zip_file);
            self.tidy(&picks);
            log("own font: back to the game's".into());
            return Ok(Value::Null);
        }
        let zip = crate::safe_zip::write_zip(&entries)?;
        fs::create_dir_all(inst.backups_dir()).map_err(io)?;
        crate::file_tx::write_into(&zip, &zip_file, None).map_err(io)?;
        let name = t("Свой шрифт", &[]);
        let generated = json!({ "ownFont": picks });
        let rec = FileTx::run(inst.journal_dir.as_deref(), inst.tx_log(), |tx| -> Result<Value, String> {
            let written = inst.install_font_files(Source::Bytes(zip.clone()), &name, Some(tx))?;
            let id = match &old {
                Some(old) => old["id"].clone(),
                None => {
                    let new = json!({
                        "name": name, "categoryId": "fonts", "styleLabel": null, "fileRef": null, "preview": null,
                        "files": files_value(&written),
                    });
                    lib.add(&new, Some(&mut *tx)).map_err(io)?["id"].clone()
                }
            };
            let fields = json!({
                "files": files_value(&written), "generated": generated, "enabled": true,
                "updatedAt": crate::js::json_number(crate::library::now()),
            });
            Ok(lib.update(&id, &fields, Some(tx)).map_err(io)?.unwrap_or(Value::Null))
        })?;
        self.tidy(&picks);
        for name in take_over(inst, lib, &rec)? {
            log(format!("own font: takes the place of {name}"));
        }
        log(format!("own font: {} file(s) over the game's", entries.len()));
        Ok(rec)
    }

    /// What was kept for a record that is gone: a catalog font took its place.
    pub fn forget_if_gone(&self, inst: &Installer, lib: &Library) {
        if mine(lib).is_none() {
            let _ = fs::remove_file(built_zip(inst));
            self.tidy(&Map::new());
        }
    }

    /// The fonts no part has any more: megabytes each.
    fn tidy(&self, picks: &Map<String, Value>) {
        for name in crate::js::dir_names(&self.store) {
            if !picks.values().any(|v| v["sha"].as_str().is_some_and(|s| name == format!("{s}.font"))) {
                let _ = fs::remove_file(self.store.join(name));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font_file::tests::made;

    #[test]
    fn each_file_of_the_game_belongs_to_a_part() {
        assert_eq!(part_of("radiance-regular.otf", 400, true), Some("text"));
        assert_eq!(part_of("Radiance-Bold.otf", 700, true), Some("bold"));
        assert_eq!(part_of("radiance-bold.otf", 700, false), Some("text"));
        assert_eq!(part_of("reaver-black.otf", 900, true), Some("title"));
        assert_eq!(part_of("radiancem-bold.otf", 700, true), Some("bold"), "a timer's digits go with the text");
        for left in ["radiance-light.otf.my6fuh7i0-2.mmtx", "thai.uifont", "ravenhook.otf", "creepster-regular.ttf"] {
            assert_eq!(part_of(left, 400, true), None, "{left}");
        }
    }

    #[test]
    fn a_font_goes_over_its_part_and_the_games_comes_back() {
        let root = std::env::temp_dir().join(format!("mm-own-font-{}", uuid::Uuid::new_v4().simple()));
        let (game, ud) = (root.join("game"), root.join("ud"));
        let dir = game.join("dota").join("panorama").join("fonts");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&ud).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"valve").unwrap();
        fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        let theirs = [("radiance-regular.otf", 400), ("radiance-bold.otf", 700), ("reaver-bold.otf", 700)]
            .map(|(n, w)| (n, made(1000, w, "Game", 'A', &[])));
        for (n, b) in &theirs {
            fs::write(dir.join(n), b).unwrap();
        }
        fs::write(dir.join("radiancem-regular.otf"), b"digits").unwrap();
        let inst = Installer::new(Some(game), "russian").with_user_data(&ud);
        let mut lib = Library::new(&ud);
        let svc = OwnFont::new(&ud);
        let read = |n: &str| FontFile::read(&fs::read(dir.join(n)).unwrap()).unwrap();
        let log = &mut |_: String| {};

        assert!(svc.set(&inst, &mut lib, "text", Some(("x.txt", b"no font")), log).is_err());
        assert!(lib.list().is_empty());

        let (text, bold) = (made(2048, 400, "Mine", 'Ж', &[]), made(2048, 700, "Mine", 'Я', &[]));
        svc.set(&inst, &mut lib, "text", Some(("mine.ttf", &text)), log).unwrap();
        assert!(read("radiance-regular.otf").has('Ж') && read("radiance-bold.otf").has('Ж'));
        assert_eq!(read("radiance-bold.otf").weight(), 700, "the weight stays the game file's");
        assert!(read("reaver-bold.otf").has('A'), "the titles were not picked");

        let rec = svc.set(&inst, &mut lib, "bold", Some(("bold.ttf", &bold)), log).unwrap();
        assert!(read("radiance-regular.otf").has('Ж') && read("radiance-bold.otf").has('Я'));
        assert_eq!(lib.list().len(), 1);
        assert_eq!(svc.state(&lib)["parts"]["bold"]["family"], "Mine");
        assert!(svc.state(&lib)["parts"]["title"].is_null());

        // Steam's file check took one back: it is put on again from the zip that was kept
        fs::write(dir.join("radiance-bold.otf"), &theirs[1].1).unwrap();
        assert_eq!(inst.lost_to_verify(lib.list()), [0]);
        assert_eq!(inst.restore_deployed(&rec).unwrap(), Some("store"));
        assert!(read("radiance-bold.otf").has('Я'));

        svc.set(&inst, &mut lib, "text", None, log).unwrap();
        svc.set(&inst, &mut lib, "bold", None, log).unwrap();
        for (n, b) in &theirs {
            assert_eq!(&fs::read(dir.join(n)).unwrap(), b, "{n}");
        }
        assert_eq!(fs::read(dir.join("radiancem-regular.otf")).unwrap(), b"digits");
        assert!(lib.list().is_empty() && crate::js::dir_names(&ud.join("own-font")).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_catalog_font_goes_over_every_weight_and_the_last_one_put_on_stays() {
        let root = std::env::temp_dir().join(format!("mm-cat-font-{}", uuid::Uuid::new_v4().simple()));
        let (game, ud) = (root.join("game"), root.join("ud"));
        let dir = game.join("dota").join("panorama").join("fonts");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&ud).unwrap();
        fs::write(game.join("dota").join("pak01_dir.vpk"), b"valve").unwrap();
        fs::write(game.join("dota").join("gameinfo.gi"), b"").unwrap();
        let names = [
            ("radiance-light.otf", 300),
            ("radiance-bold.otf", 700),
            ("reaver-regular.otf", 400),
            ("reaver-black.otf", 900),
        ];
        let theirs = names.map(|(n, w)| (n, made(1000, w, "Game", 'A', &[])));
        for (n, b) in &theirs {
            fs::write(dir.join(n), b).unwrap();
        }
        let inst = Installer::new(Some(game), "russian").with_user_data(&ud);
        let mut lib = Library::new(&ud);
        let read = |n: &str| FontFile::read(&fs::read(dir.join(n)).unwrap()).unwrap();
        // an archive as the catalog's are: one file of each family, named as the author liked
        let put = |lib: &mut Library, name: &str, letter: char, families: &[(&str, u16)]| {
            let files: Vec<(String, Vec<u8>)> = families
                .iter()
                .map(|(n, w)| (format!("{name}/assets/custom/{n}"), made(1000, *w, "Radiance", letter, &[])))
                .collect();
            let zip = crate::safe_zip::write_zip(&files).unwrap();
            FileTx::run(inst.journal_dir.as_deref(), inst.tx_log(), |tx| -> Result<Value, String> {
                let written = inst.install_fonts(Source::Bytes(zip.clone()), name, Some(&mut *tx))?;
                lib.add(&json!({ "name": name, "categoryId": "fonts", "files": files_value(&written) }), Some(tx))
                    .map_err(io)
            })
            .unwrap()
        };
        let both = [("Radiance-Light.otf", 300), ("Reaver-Regular.otf", 400)];
        put(&mut lib, "One", 'Ж', &both);
        for (n, w) in names {
            assert!(read(n).has('Ж'), "{n} is still the game's");
            assert_eq!(read(n).weight(), w, "{n}");
        }
        assert_eq!(crate::js::dir_names(&dir).len(), names.len(), "nothing of the change itself is left behind");
        // the second font brings the text alone: the titles are the game's, not the first font's
        let two = put(&mut lib, "Two", 'Я', &both[..1]);
        assert_eq!(take_over(&inst, &mut lib, &two).unwrap(), ["One"]);
        assert!(read("radiance-bold.otf").has('Я') && read("reaver-black.otf").has('A'));

        let svc = OwnFont::new(&ud);
        let log = &mut |_: String| {};
        svc.set(&inst, &mut lib, "title", Some(("own.ttf", &made(1000, 400, "Own", 'Ы', &[]))), log).unwrap();
        assert_eq!(lib.list().len(), 1, "the player's font took the catalog one's place");
        assert!(read("reaver-black.otf").has('Ы') && read("radiance-bold.otf").has('A'));
        svc.set(&inst, &mut lib, "title", None, log).unwrap();
        for (n, b) in &theirs {
            assert_eq!(&fs::read(dir.join(n)).unwrap(), b, "{n}");
        }
        let _ = fs::remove_dir_all(&root);
    }
}
