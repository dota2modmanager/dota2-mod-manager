//! The one door every foreign archive comes through.
//!
//! A zip describes itself in its own headers, so a hostile one can claim whatever it likes:
//! a bomb that honestly unpacks to gigabytes, or an entry named "../../../Windows/x.dll".
//! Both are stopped here. Callers get a flat list of files with forward-slash paths, already
//! stripped of anything that could escape a folder, and write through `safe_join` so a name
//! can never resolve outside the folder it was meant for.

use std::fs;
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};

use crate::file_tx::FileTx;
use crate::i18n::t;

const MB: u64 = 1024 * 1024;

/// The budgets an archive is held to (measured on real archives).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub archive_bytes: u64,
    pub entries: usize,
    pub entry_bytes: u64,
    pub total_bytes: u64,
    pub ratio: f64,
    pub ratio_floor: u64,
}

pub const LIMITS: Limits = Limits {
    archive_bytes: 2040 * MB,
    entries: 20000,
    entry_bytes: 2040 * MB,
    total_bytes: 4096 * MB,
    ratio: 200.0,
    ratio_floor: MB,
};

fn reserved() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³]|conin\$|conout\$)(\..*)?$").unwrap())
}

fn windows_refuses(part: &str) -> bool {
    part != "." && (part.ends_with('.') || part.ends_with(' ') || reserved().is_match(part))
}

/// Absolute names, drive letters, any ".." segment and any segment Windows refuses.
pub fn is_unsafe_name(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') {
        return true;
    }
    let b = rel.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return true;
    }
    rel.split('/').any(|part| part == ".." || windows_refuses(part))
}

/// path.resolve: absolute against the working folder, with "." and ".." folded away.
pub fn resolve(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Join a path out of an archive to its folder, refusing anything that resolves outside.
pub fn safe_join(root_abs: &Path, rel: &str) -> Result<PathBuf, String> {
    let root = resolve(root_abs);
    let dest = resolve(&root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)));
    if dest != root && !dest.starts_with(&root) {
        return Err(t("Недопустимый путь в архиве: {0}", &[json!(rel)]));
    }
    Ok(dest)
}

/// A file inside an archive that passed every check.
#[derive(Debug, Clone)]
pub struct ZipFile {
    pub path: String,
    pub size: u64,
    index: usize,
}

trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// A foreign archive, opened: what is safe to hand out of it, and a way to unpack it.
pub struct OpenedZip {
    pub label: String,
    pub files: Vec<ZipFile>,
    archive: zip::ZipArchive<Box<dyn ReadSeek>>,
}

/// Where an archive comes from: a file on disk or the bytes themselves.
pub enum Source<'a> {
    File(&'a Path),
    Bytes(Vec<u8>),
}

impl OpenedZip {
    /// Open a foreign archive with every claim in it checked first.
    pub fn open(source: Source, label: Option<&str>, limits: Option<Limits>) -> Result<OpenedZip, String> {
        let lim = limits.unwrap_or(LIMITS);
        let name = match (label, &source) {
            (Some(l), _) if !l.is_empty() => l.to_string(),
            (_, Source::File(p)) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            _ => t("архив", &[]),
        };
        let too_big = || t("{0}: архив слишком большой", &[json!(name)]);
        let damaged = || t("{0}: архив повреждён или не докачан", &[json!(name)]);
        let reader: Box<dyn ReadSeek> = match source {
            Source::File(p) => {
                let size = fs::metadata(p).map_err(|e| e.to_string())?.len();
                if size > lim.archive_bytes {
                    return Err(too_big());
                }
                Box::new(std::io::BufReader::new(fs::File::open(p).map_err(|e| e.to_string())?))
            }
            Source::Bytes(b) => {
                if b.len() as u64 > lim.archive_bytes {
                    return Err(too_big());
                }
                Box::new(std::io::Cursor::new(b))
            }
        };
        let mut archive = zip::ZipArchive::new(reader).map_err(|_| damaged())?;
        if archive.len() > lim.entries {
            return Err(t("{0}: в архиве слишком много файлов", &[json!(name)]));
        }
        let mut total = 0u64;
        let mut files = Vec::new();
        for index in 0..archive.len() {
            let entry = archive.by_index_raw(index).map_err(|_| damaged())?;
            let raw = String::from_utf8_lossy(entry.name_raw()).into_owned();
            if raw.ends_with('/') || raw.ends_with('\\') {
                continue;
            }
            let size = entry.size();
            let packed = entry.compressed_size();
            if size > lim.entry_bytes {
                return Err(t("{0}: файл в архиве слишком большой", &[json!(name)]));
            }
            total += size;
            if total > lim.total_bytes {
                return Err(t("{0}: архив распакуется в слишком большой объём", &[json!(name)]));
            }
            if size >= lim.ratio_floor && packed > 0 && size as f64 / packed as f64 > lim.ratio {
                return Err(t("{0}: архив сжат подозрительно плотно", &[json!(name)]));
            }
            // zip 9 answers a name it cannot decode with an error; zip 2 never failed here, so such a
            // name keeps the lossy reading above instead of failing the whole archive
            let rel = entry.name().map(|n| n.into_owned()).unwrap_or(raw).replace('\\', "/");
            if is_unsafe_name(&rel) {
                continue;
            }
            files.push(ZipFile { path: rel, size, index });
        }
        Ok(OpenedZip { label: name, files, archive })
    }

    /// One file's bytes: the inflate and the checksum both happen here.
    pub fn read(&mut self, file: &ZipFile) -> Result<Vec<u8>, String> {
        let damaged = || t("{0}: файл {1} в архиве повреждён", &[json!(self.label), json!(file.path)]);
        let mut entry = self.archive.by_index(file.index).map_err(|_| damaged())?;
        let mut out = Vec::with_capacity(file.size.min(64 * MB) as usize);
        read_up_to(&mut entry, file.size, &mut out).map_err(|_| damaged())?;
        if out.len() as u64 != file.size {
            return Err(damaged());
        }
        Ok(out)
    }

    pub fn get(&self, rel: &str) -> Option<ZipFile> {
        let wanted = rel.replace('\\', "/");
        self.files.iter().find(|f| f.path == wanted).cloned()
    }

    /// Unpack everything under `dest_root`; with a change, the whole unpack is one change.
    pub fn extract_to(&mut self, dest_root: &Path, mut tx: Option<&mut FileTx>) -> Result<usize, String> {
        let files = self.files.clone();
        for file in &files {
            let dest = safe_join(dest_root, &file.path)?;
            let data = self.read(file)?;
            match tx.as_deref_mut() {
                Some(tx) => {
                    tx.write(&dest, &data).map_err(|e| e.to_string())?;
                }
                None => {
                    if let Some(d) = dest.parent() {
                        fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    }
                    fs::write(&dest, &data).map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(files.len())
    }

    /// What the test compares: each file's path, size and bytes.
    pub fn describe(&mut self) -> Result<Value, String> {
        let files = self.files.clone();
        let mut out = Vec::new();
        for f in &files {
            let data = self.read(f)?;
            out.push(json!({ "path": f.path, "size": f.size, "sha1": sha1_hex(&data) }));
        }
        Ok(json!({ "label": self.label, "files": out }))
    }
}

/// No more than the size the header owned up to, which the budgets were counted from, and one byte over
/// it to tell: an entry that unpacks to more would otherwise fill the memory before it is refused.
fn read_up_to(from: &mut dyn Read, size: u64, out: &mut Vec<u8>) -> std::io::Result<usize> {
    from.take(size.saturating_add(1)).read_to_end(out)
}

/// sha1 as lowercase hex, the hash install/overlays.rs records every write by.
pub fn sha1_hex(data: &[u8]) -> String {
    use sha1::Digest;
    sha1::Sha1::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// A zip of (name, bytes), stored with deflate: a cursor set handed back out of the app.
pub fn write_zip(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        w.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut w, data).map_err(|e| e.to_string())?;
    }
    Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-zip-{label}-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        write_zip(&entries.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect::<Vec<_>>()).unwrap()
    }

    fn open(bytes: Vec<u8>, limits: Option<Limits>) -> Result<OpenedZip, String> {
        OpenedZip::open(Source::Bytes(bytes), Some("Mod"), limits)
    }

    /// The archive with another unpacked size written in both of its headers for the first file.
    fn claiming(mut bytes: Vec<u8>, size: u32) -> Vec<u8> {
        for (mark, at) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
            let i = bytes.windows(4).position(|w| w == mark).unwrap() + at;
            bytes[i..i + 4].copy_from_slice(&size.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn names_that_would_leave_the_folder_or_that_windows_refuses_are_unsafe() {
        for bad in [
            "", "/etc/passwd", "//server/share/x", "C:/Windows/x.dll", "c:x.dll", "../x", "a/../../x", "a/..", "con",
            "a/NUL.txt", "com1.vpk", "lpt9", "a/x.", "a/x ", "a /x",
        ] {
            assert!(is_unsafe_name(bad), "{bad:?}");
        }
        for good in ["pak01_dir.vpk", "a/b/c.txt", "a/..b/c", "console/x.txt", "a/.hidden", "./a.txt"] {
            assert!(!is_unsafe_name(good), "{good:?}");
        }
    }

    #[test]
    fn a_path_is_joined_inside_its_folder_or_refused() {
        let root = temp("join");
        assert_eq!(safe_join(&root, "a/b.txt").unwrap(), root.join("a").join("b.txt"));
        assert_eq!(safe_join(&root, "a/../b.txt").unwrap(), root.join("b.txt"));
        let next_door = format!("../{}-next/x", root.file_name().unwrap().to_string_lossy());
        for out in ["../x", "a/../../x", next_door.as_str()] {
            assert!(safe_join(&root, out).is_err(), "{out}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_hostile_archive_writes_under_its_folder_and_nowhere_else() {
        let root = temp("out");
        let dest = root.join("in");
        let bytes = zip(&[
            ("mod/pak01_dir.vpk", b"payload"),
            ("../evil.txt", b"x"),
            ("..\\evil2.txt", b"x"),
            ("mod/../../evil3.txt", b"x"),
            ("/evil4.txt", b"x"),
            ("C:\\evil5.txt", b"x"),
            ("mod/aux.txt", b"x"),
        ]);
        let mut z = open(bytes, None).unwrap();
        assert_eq!(z.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["mod/pak01_dir.vpk"]);
        assert_eq!(z.extract_to(&dest, None).unwrap(), 1);
        assert_eq!(fs::read(dest.join("mod").join("pak01_dir.vpk")).unwrap(), b"payload");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "something was written beside the folder");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn each_budget_refuses_on_its_own() {
        let big = vec![0u8; 3 * MB as usize];
        let bytes = zip(&[("a", &[1; 100]), ("b", &[2; 100])]);
        assert!(open(bytes.clone(), None).is_ok());
        for lim in [
            Limits { archive_bytes: 10, ..LIMITS },
            Limits { entries: 1, ..LIMITS },
            Limits { entry_bytes: 99, ..LIMITS },
            Limits { total_bytes: 199, ..LIMITS },
        ] {
            let err = open(bytes.clone(), Some(lim)).err().unwrap_or_else(|| panic!("{lim:?} let it through"));
            assert!(err.contains("Mod"), "the archive is named: {err}");
        }
        assert!(open(zip(&[("zeros", &big)]), None).is_err(), "a bomb that tells the truth");
        assert!(open(claiming(zip(&[("a", b"a few bytes")]), 4_000_000_000), None).is_err(), "4 GB in the header");
    }

    #[test]
    fn a_damaged_archive_or_file_is_refused() {
        assert!(open(b"<html>404</html>".to_vec(), None).is_err());
        let whole = zip(&[("a.txt", b"the bytes of a file that does not repeat: 0123456789")]);
        assert!(open(whole[..whole.len() / 2].to_vec(), None).is_err(), "cut short");

        let mut flipped = whole.clone();
        flipped[30 + "a.txt".len() + 10] ^= 0xff;
        let mut z = open(flipped, None).unwrap();
        let f = z.files[0].clone();
        assert!(z.read(&f).is_err(), "the bytes do not match their checksum");

        // more bytes than the header owned up to
        if let Ok(mut z) = open(claiming(whole, 5), None) {
            let f = z.files[0].clone();
            assert!(z.read(&f).is_err());
        }
    }

    #[test]
    fn an_entry_is_not_unpacked_past_the_size_it_owned_up_to() {
        let mut out = Vec::new();
        // longer than any header says, and still not without an end, should the limit go
        read_up_to(&mut std::io::repeat(7).take(MB), 10, &mut out).unwrap();
        assert_eq!(out.len(), 11);
    }

    #[test]
    fn an_unpack_inside_a_change_goes_back_with_it() {
        let root = temp("tx");
        fs::write(root.join("a.txt"), b"old").unwrap();
        let mut z = open(zip(&[("a.txt", b"new"), ("sub/b.txt", b"new")]), None).unwrap();
        let r: Result<(), String> = FileTx::run(None, Box::new(|_| {}), |tx| {
            z.extract_to(&root, Some(tx))?;
            Err("later step failed".into())
        });
        assert!(r.is_err());
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"old");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
