//! The build's own files: the changelogs, and the tokens CI writes into a release. The window's
//! program carries them inside itself (gpui/app/build.rs), so a copy moved anywhere still has them;
//! a checkout reads them off the disk, where the tools leave them.

use std::path::Path;
use std::sync::OnceLock;

/// A file's name from the build's root, with `/` between its parts, and its bytes.
pub type Built = (&'static str, &'static [u8]);

static BUILT: OnceLock<&'static [Built]> = OnceLock::new();

/// The files the program was built with. Called once, before the owner starts.
pub fn set(files: &'static [Built]) {
    let _ = BUILT.set(files);
}

/// The file `rel` of this build: the one built in, or else the one under `app_root`.
pub(crate) fn read(app_root: &Path, rel: &str) -> Option<Vec<u8>> {
    read_of(BUILT.get().copied().unwrap_or_default(), app_root, rel)
}

/// [`read`] as text; a file that is not UTF-8 counts as missing.
pub(crate) fn read_text(app_root: &Path, rel: &str) -> Option<String> {
    String::from_utf8(read(app_root, rel)?).ok()
}

fn read_of(built: &[Built], app_root: &Path, rel: &str) -> Option<Vec<u8>> {
    if let Some((_, bytes)) = built.iter().find(|(name, _)| *name == rel) {
        return Some(bytes.to_vec());
    }
    std::fs::read(app_root.join(rel)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_built_in_file_wins_over_the_disk_and_a_missing_one_is_none() {
        let root = std::env::temp_dir().join(format!("mm-app-files-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(root.join("build").join("stats")).unwrap();
        std::fs::write(root.join("CHANGELOG.md"), "disk").unwrap();
        std::fs::write(root.join("build").join("stats").join("x.bin"), [1, 2]).unwrap();
        let built: &[Built] = &[("CHANGELOG.md", b"built in")];
        assert_eq!(read_of(built, &root, "CHANGELOG.md").as_deref(), Some(&b"built in"[..]));
        assert_eq!(read_of(&[], &root, "CHANGELOG.md").as_deref(), Some(&b"disk"[..]));
        assert_eq!(read_of(built, &root, "build/stats/x.bin"), Some(vec![1, 2]));
        assert_eq!(read_of(built, &root, "build/stats/none"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
