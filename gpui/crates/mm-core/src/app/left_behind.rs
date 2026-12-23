//! What earlier versions left on the disk and nothing reads any more, cleared a while after start:
//! the browser caches of the windows before 6.0, the installers their updater kept, and the 3D
//! models of game builds long gone. Together they take hundreds of megabytes. Settings, mods and
//! whatever a version before 6.0 would miss after a step back (Local Storage, Preferences) stay.

use std::path::{Path, PathBuf};

use crate::folder_size::folder_size;

/// Chromium's caches in the data folder of 5.x and of the versions before 4.0. A copy that runs
/// again makes them anew.
const CHROMIUM: [&str; 13] = [
    "Cache",
    "Code Cache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "Dictionaries",
    "Extension State",
    "GPUCache",
    "GPUPersistentCache",
    "GrShaderCache",
    "Session Storage",
    "ShaderCache",
    "Shared Dictionary",
    "blob_storage",
];

/// Folders under %LOCALAPPDATA%: 4.x's WebView2, and the downloads of 5.x's updater. The second
/// name is the folder over it that goes too once it is empty.
const LOCAL: [(&str, Option<&str>); 3] = [
    ("com.dota2modmanager.app/EBWebView", Some("com.dota2modmanager.app")),
    ("dota2-mod-manager/webview-runtime", Some("dota2-mod-manager")),
    ("dota2-mod-manager-updater", None),
];

/// %LOCALAPPDATA%, when `user_data` is the installed app's own: a portable copy, the sandbox and a
/// test clear nothing outside their folder.
fn local_folder(user_data: &Path) -> Option<PathBuf> {
    if !cfg!(windows) || !crate::write_jail::roots().is_empty() {
        return None;
    }
    let own = PathBuf::from(std::env::var_os("APPDATA")?).join("Dota 2 Mod Manager");
    let real = crate::write_jail::real_of;
    (real(&own) == real(user_data)).then(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))?
}

/// The folder gone; how many bytes that freed. One file of it held open leaves the rest cleared,
/// and the next start takes it.
fn clear(dir: &Path) -> u64 {
    // a link in its place is somebody's own doing
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return 0;
    }
    let before = folder_size(dir);
    let _ = std::fs::remove_dir_all(dir);
    before.saturating_sub(folder_size(dir))
}

/// Clear all of it; how many bytes that freed. `build` is the folder of the 3D models of the game
/// as it is now, None when the game is not known: then its models are left alone.
pub fn sweep(user_data: &Path, build: Option<&Path>) -> u64 {
    sweep_in(user_data, local_folder(user_data).as_deref(), build)
}

fn sweep_in(user_data: &Path, local: Option<&Path>, build: Option<&Path>) -> u64 {
    let mut freed: u64 = CHROMIUM.iter().map(|n| clear(&user_data.join(n))).sum();
    if let Some((models, now)) = build.and_then(|b| Some((b.parent()?, b.file_name()?))) {
        for e in std::fs::read_dir(models).into_iter().flatten().flatten() {
            if e.file_name() != now {
                freed += clear(&e.path());
            }
        }
    }
    if let Some(local) = local {
        for (dir, over) in LOCAL {
            freed += clear(&local.join(dir));
            if let Some(over) = over {
                let _ = std::fs::remove_dir(local.join(over)); // refused while anything is in it
            }
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_caches_go_and_everything_else_stays() {
        let root = std::env::temp_dir().join(format!("mm-left-{}", uuid::Uuid::new_v4().simple()));
        let (ud, local) = (root.join("data"), root.join("local"));
        let put = |p: PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, [0u8; 100]).unwrap();
        };
        let gone = [
            ud.join("Cache/Cache_Data/f_01"),
            ud.join("GPUCache/data_0"),
            ud.join("models3d/aaaaaaaaaaaa/map/world.glb"),
            local.join("dota2-mod-manager-updater/pending/Setup.exe"),
            local.join("com.dota2modmanager.app/EBWebView/Default/Cache/x"),
        ];
        let kept = [
            ud.join("settings.json"),
            ud.join("Local Storage/leveldb/1.log"),
            ud.join("Preferences"),
            ud.join("packs/mine.zip"),
            ud.join("models3d/bbbbbbbbbbbb/map/world.glb"),
            local.join("dota2-mod-manager-gpui/previews/1"),
            local.join("dota2-mod-manager/notes.txt"),
        ];
        gone.iter().chain(&kept).cloned().for_each(put);

        assert_eq!(sweep_in(&ud, Some(&local), Some(&ud.join("models3d/bbbbbbbbbbbb"))), 500);

        assert!(gone.iter().all(|p| !p.exists()), "{gone:?}");
        assert!(kept.iter().all(|p| p.exists()), "{kept:?}");
        assert!(!local.join("com.dota2modmanager.app").exists(), "an emptied folder goes with them");

        // no game known: every build's models stay; no local folder: nothing outside the data
        put(ud.join("models3d/aaaaaaaaaaaa/map/world.glb"));
        put(local.join("dota2-mod-manager-updater/installer.exe"));
        assert_eq!(sweep_in(&ud, None, None), 0);
        // data that is not the installed app's own gives no local folder
        assert_eq!(local_folder(&ud), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
