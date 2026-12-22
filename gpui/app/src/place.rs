//! Where this copy of the program lives: a checkout's build, an installed copy or a portable one,
//! and what follows from it (its own files, its data folder).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use mm_core::app_files::Built;
use mm_core::portable_update;

/// The build's own files (build.rs), handed to mm-core before the owner starts.
static BUILT: &[Built] = include!(concat!(env!("OUT_DIR"), "/built_files.rs"));

/// The portable copy's data folder, once `settle` found this is one.
static PORTABLE_DATA: OnceLock<PathBuf> = OnceLock::new();

/// The Electron app's version, so the remote config and the catalog treat this window as it.
pub fn version() -> String {
    let package: serde_json::Value = serde_json::from_str(include_str!("../../../package.json")).unwrap_or_default();
    package["version"].as_str().unwrap_or("0.0.0").to_string()
}

/// The first thing `main` settles, after the write jail: whether this is a portable copy, whose
/// data then lies beside it. Everything that asks for the data folder asks after this.
pub fn settle() {
    mm_core::app_files::set(BUILT);
    let portable = std::env::current_exe().ok().filter(|exe| !is_dev(exe)).and_then(|exe| portable_update::portable_dir_of(&exe, cfg!(windows)));
    portable_update::set_portable_dir(portable.clone());
    // a named data folder wins (data.rs), so nothing is made beside the program for it; nor is it
    // outside a jail
    let wanted = portable.filter(|dir| std::env::var_os("MM_GPUI_USER_DATA").is_none_or(|v| v.is_empty()) && mm_core::write_jail::inside(dir));
    if let Some(data) = wanted.and_then(|dir| portable_update::data_beside(&dir)) {
        let _ = PORTABLE_DATA.set(data);
    }
}

/// The data folder beside a portable copy; None for any other copy, and for a portable one in a
/// folder that cannot be written to, which keeps its data in the ordinary place.
pub fn portable_data() -> Option<PathBuf> {
    PORTABLE_DATA.get().cloned()
}

/// Whether this process is a checkout's own build.
pub fn dev() -> bool {
    std::env::current_exe().map_or(cfg!(debug_assertions), |exe| is_dev(&exe))
}

fn is_dev(exe: &Path) -> bool {
    cfg!(debug_assertions) || built_by_cargo(exe)
}

/// Lying where cargo left it: under a `target` folder, or beside the dependency list (`mm-gpui.d`)
/// cargo writes next to a program, for a target folder named otherwise (CARGO_TARGET_DIR).
pub fn built_by_cargo(exe: &Path) -> bool {
    exe.components().any(|c| c.as_os_str() == "target") || exe.with_extension("d").is_file()
}

/// The folder the build's own files are read from when they are not built in: a checkout's root,
/// or the program's own folder (a bundle's Resources on macOS).
pub fn app_root() -> PathBuf {
    let repository = || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    match std::env::current_exe() {
        Ok(exe) if !is_dev(&exe) => resources_of(&exe, cfg!(target_os = "macos")),
        _ => repository(),
    }
}

fn resources_of(exe: &Path, macos: bool) -> PathBuf {
    let dir = exe.parent().unwrap_or(Path::new("")).to_path_buf();
    // Dota 2 Mod Manager.app/Contents/MacOS/<program>
    match dir.parent().filter(|_| macos && dir.ends_with("Contents/MacOS")) {
        Some(contents) => contents.join("Resources"),
        None => dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cargo_build_is_told_from_a_copy_that_was_put_somewhere() {
        let dir = std::env::temp_dir().join(format!("mm-place-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mm-gpui.exe");
        assert!(!built_by_cargo(&exe));
        std::fs::write(dir.join("mm-gpui.d"), "").unwrap();
        assert!(built_by_cargo(&exe), "a target folder of another name");
        assert!(built_by_cargo(Path::new("/src/gpui/target/release/mm-gpui")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_files_lie_beside_the_program_or_in_the_bundles_resources() {
        assert_eq!(resources_of(Path::new("/opt/app/mm-gpui"), false), Path::new("/opt/app"));
        assert_eq!(
            resources_of(Path::new("/Applications/D.app/Contents/MacOS/mm-gpui"), true),
            Path::new("/Applications/D.app/Contents/Resources")
        );
        assert_eq!(resources_of(Path::new("/usr/local/bin/mm-gpui"), true), Path::new("/usr/local/bin"));
    }

    #[test]
    fn the_changelogs_are_built_in() {
        for name in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
            assert!(BUILT.iter().any(|(n, bytes)| *n == name && !bytes.is_empty()), "{name}");
        }
    }
}
