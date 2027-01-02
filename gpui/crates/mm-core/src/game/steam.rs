//! Finding Steam, and then Dota inside it.
//!
//! Only the first step differs by platform: Windows keeps the answer in the registry, Linux in
//! one of four folders depending on how Steam was installed, macOS in the one folder under
//! Application Support. After that it is Steam's own layout: libraryfolders.vdf lists the other
//! drives and the game sits under steamapps/common.

use std::path::Path;

use regex::Regex;

use crate::installer::validate_game_path;

/// Node's `path.join` for the platform asked about: the parts joined and normalized, `.` and
/// `..` resolved, and on Windows either slash written as a backslash.
pub fn join(windows: bool, parts: &[&str]) -> String {
    let sep = if windows { '\\' } else { '/' };
    let raw: String = parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(&sep.to_string());
    if raw.is_empty() {
        return ".".into();
    }
    let raw = if windows { raw.replace('/', "\\") } else { raw };
    // what stays in front: a drive, a UNC server and share, or the root
    let (prefix, rest) = if windows {
        let b = raw.as_bytes();
        if raw.starts_with("\\\\") && !raw.starts_with("\\\\\\") {
            let mut it = raw[2..].splitn(3, '\\');
            let (server, share) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
            if !server.is_empty() && !share.is_empty() {
                let rest = it.next().unwrap_or("");
                (format!("\\\\{server}\\{share}\\"), rest.to_string())
            } else {
                ("\\".into(), raw.trim_start_matches('\\').to_string())
            }
        } else if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            let after = &raw[2..];
            if after.starts_with('\\') {
                (format!("{}\\", &raw[..2]), after.trim_start_matches('\\').to_string())
            } else {
                (raw[..2].to_string(), after.to_string())
            }
        } else if raw.starts_with('\\') {
            ("\\".into(), raw.trim_start_matches('\\').to_string())
        } else {
            (String::new(), raw.clone())
        }
    } else if raw.starts_with('/') {
        ("/".into(), raw.trim_start_matches('/').to_string())
    } else {
        (String::new(), raw.clone())
    };
    let absolute = prefix.ends_with(sep);
    let mut out: Vec<&str> = Vec::new();
    for seg in rest.split(sep) {
        match seg {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|l| *l != "..") {
                    out.pop();
                } else if !absolute {
                    out.push("..");
                }
            }
            s => out.push(s),
        }
    }
    let trailing = rest.ends_with(sep) && !out.is_empty();
    let mut body = out.join(&sep.to_string());
    if trailing {
        body.push(sep);
    }
    if prefix.is_empty() && body.is_empty() {
        return ".".into();
    }
    format!("{prefix}{body}")
}

/// The value `reg query` printed for one entry, or None when it printed none.
pub fn reg_value(stdout: &str) -> Option<String> {
    let re = Regex::new(r"REG_SZ[ \t\n\r\x0b\x0c\u{a0}\u{feff}\u{2028}\u{2029}\p{Zs}]+([^\n\r\u{2028}\u{2029}]+)")
        .expect("a fixed pattern");
    re.captures(stdout).map(|c| crate::js::trim(&c[1]).to_string())
}

/// The libraries libraryfolders.vdf lists: its "path" entries, with doubled backslashes undone.
pub fn parse_library_folders(vdf: &str) -> Vec<String> {
    let re = Regex::new(r#""path"[ \t\n\r\x0b\x0c\u{a0}\u{feff}\u{2028}\u{2029}\p{Zs}]+"([^"]+)""#)
        .expect("a fixed pattern");
    re.captures_iter(vdf).map(|c| c[1].replace("\\\\", "\\")).collect()
}

/// Where Steam lives on Linux, in the order worth trying: the symlink Steam keeps for this, the
/// files themselves (moved by XDG_DATA_HOME), and the flatpak's own home.
pub fn linux_steam_roots(home: &str, xdg_data_home: Option<&str>) -> Vec<String> {
    let xdg = xdg_data_home
        .filter(|x| !x.is_empty())
        .map_or_else(|| join(cfg!(windows), &[home, ".local", "share"]), String::from);
    vec![
        join(cfg!(windows), &[home, ".steam", "steam"]),
        join(cfg!(windows), &[home, ".steam", "root"]),
        join(cfg!(windows), &[&xdg, "Steam"]),
        join(cfg!(windows), &[home, ".var", "app", "com.valvesoftware.Steam", "data", "Steam"]),
    ]
}

/// Where Steam keeps its files on macOS: one folder, whoever installed it.
pub fn macos_steam_roots(home: &str) -> Vec<String> {
    vec![join(false, &[home, "Library", "Application Support", "Steam"])]
}

/// steamapps, or SteamApps where the disk spells it so (Linux cares, Windows does not).
pub fn steamapps_dir(windows: bool, lib: &str) -> String {
    for name in ["steamapps", "SteamApps"] {
        let dir = join(windows, &[lib, name]);
        if Path::new(&dir).exists() {
            return dir;
        }
    }
    join(windows, &[lib, "steamapps"])
}

/// The first of the places Steam may live that is there. The registry answers with either
/// slash; a POSIX path is left exactly as it is.
pub fn pick_steam_root(candidates: &[Option<String>], windows: bool) -> Option<String> {
    candidates.iter().flatten().filter(|c| !c.is_empty()).find_map(|c| {
        let c = if windows { c.replace('/', "\\") } else { c.clone() };
        Path::new(&c).exists().then_some(c)
    })
}

/// Libraries to look through when Steam did not say: on Windows the usual folders on every drive
/// letter, elsewhere this platform's roots and the one folder a second library usually ends up in.
pub fn fallback_libraries(windows: bool, home: &str, xdg_data_home: Option<&str>) -> Vec<String> {
    if !windows {
        let mut v =
            if cfg!(target_os = "macos") { macos_steam_roots(home) } else { linux_steam_roots(home, xdg_data_home) };
        v.push(join(false, &[home, "Games", "SteamLibrary"]));
        return v;
    }
    "CDEFGH"
        .chars()
        .flat_map(|d| {
            [
                format!("{d}:\\Program Files (x86)\\Steam"),
                format!("{d}:\\Program Files\\Steam"),
                format!("{d}:\\Steam"),
                format!("{d}:\\Games\\Steam"),
                format!("{d}:\\SteamLibrary"),
            ]
        })
        .collect()
}

/// Steam's own root and the libraries its libraryfolders.vdf lists.
fn libraries_of(windows: bool, steam_root: Option<&str>) -> Vec<String> {
    let Some(root) = steam_root.filter(|r| !r.is_empty()) else { return vec![] };
    let vdf = join(windows, &[&steamapps_dir(windows, root), "libraryfolders.vdf"]);
    let listed = std::fs::read_to_string(&vdf).map(|text| parse_library_folders(&text)).unwrap_or_default();
    std::iter::once(root.to_string()).chain(listed).collect()
}

/// The steamapps folder of every Steam library on this computer.
pub fn steamapps() -> Vec<std::path::PathBuf> {
    let root = steam_install_root();
    libraries_of(cfg!(windows), root.as_deref()).iter().map(|l| steamapps_dir(cfg!(windows), l).into()).collect()
}

/// The game folder of the first library that holds a real install: Steam's own root, the
/// libraries its libraryfolders.vdf lists, then the fallbacks, each looked at once.
pub fn find_dota_in(windows: bool, steam_root: Option<&str>, fallbacks: &[String]) -> Option<String> {
    let mut libs = libraries_of(windows, steam_root);
    libs.extend(fallbacks.iter().cloned());
    let mut seen = std::collections::HashSet::new();
    for lib in libs {
        if lib.is_empty() || !seen.insert(lib.to_lowercase()) {
            continue;
        }
        let game = join(windows, &[&steamapps_dir(windows, &lib), "common", "dota 2 beta", "game"]);
        // the leftovers of a moved library are not a hit
        if validate_game_path(Path::new(&game)) {
            return Some(game);
        }
    }
    None
}

#[cfg(windows)]
fn reg_query(hive: &str, key: &str, value: &str) -> Option<String> {
    reg_ask(&format!("{hive}\\{key}"), &["/v", value])
}

/// `reg query` of one value: `/v name`, or `/ve` for the key's own.
#[cfg(windows)]
fn reg_ask(key: &str, which: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", key])
        .args(which)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    reg_value(&String::from_utf8_lossy(&out.stdout))
}

fn home_dir() -> String {
    std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// Where Steam itself is installed (the folder with userdata/ and config/), as the registry or the
/// usual Linux places say. MM_STEAM_ROOT stands in for that answer (empty: no Steam), so tests and
/// the sandbox never reach the developer's own install.
pub fn steam_install_root() -> Option<String> {
    if let Ok(over) = std::env::var("MM_STEAM_ROOT") {
        return (!over.is_empty() && Path::new(&over).exists()).then_some(over);
    }
    #[cfg(windows)]
    {
        pick_steam_root(
            &[
                reg_query("HKCU", "SOFTWARE\\Valve\\Steam", "SteamPath"),
                reg_query("HKLM", "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"),
                reg_query("HKLM", "SOFTWARE\\Valve\\Steam", "InstallPath"),
            ],
            true,
        )
    }
    // macOS keeps Steam in one folder, however it was installed; Linux in one of four.
    #[cfg(target_os = "macos")]
    {
        pick_steam_root(&macos_steam_roots(&home_dir()).into_iter().map(Some).collect::<Vec<_>>(), false)
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let xdg = std::env::var("XDG_DATA_HOME").ok();
        pick_steam_root(
            &linux_steam_roots(&home_dir(), xdg.as_deref()).into_iter().map(Some).collect::<Vec<_>>(),
            false,
        )
    }
}

/// The program a link's command in the registry starts: `"c:\steam\steam.exe" -- "%1"`.
#[cfg(any(windows, test))]
fn program_of(command: &str) -> &str {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => command.split_whitespace().next().unwrap_or(""),
    }
}

/// steam.exe, when Windows itself would not open a steam:// link with it: after Steam was moved or
/// installed anew the link may belong to nobody, and Windows then offers its store instead.
#[cfg(windows)]
pub fn steam_for_a_lost_link() -> Option<std::path::PathBuf> {
    let command = reg_ask("HKCR\\steam\\Shell\\Open\\Command", &["/ve"]);
    if command.is_some_and(|c| Path::new(program_of(&c)).is_file()) {
        return None;
    }
    Some(Path::new(&steam_install_root()?).join("steam.exe")).filter(|p| p.is_file())
}

/// Where Dota is on this computer: the libraries Steam names first, then the usual places.
pub fn find_dota_game_path() -> Option<String> {
    let home = home_dir();
    let xdg = std::env::var("XDG_DATA_HOME").ok();
    let root = steam_install_root();
    find_dota_in(cfg!(windows), root.as_deref(), &fallback_libraries(cfg!(windows), &home, xdg.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_links_command_names_its_program() {
        assert_eq!(program_of(r#""c:\program files (x86)\steam\steam.exe" -- "%1""#), r"c:\program files (x86)\steam\steam.exe");
        assert_eq!(program_of(r"C:\Steam\steam.exe -- %1"), r"C:\Steam\steam.exe");
        assert_eq!(program_of("  "), "");
    }

    #[test]
    fn macos_keeps_steam_in_one_folder_under_application_support() {
        assert_eq!(macos_steam_roots("/Users/mac"), vec!["/Users/mac/Library/Application Support/Steam".to_string()]);
    }

    #[test]
    fn a_dota_under_application_support_is_found_through_the_library_steam_names() {
        let root = std::env::temp_dir().join(format!("mm-steam-{}", std::process::id()));
        let lib = root.join("Steam");
        let game = lib.join("steamapps").join("common").join("dota 2 beta").join("game");
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        std::fs::create_dir_all(lib.join("steamapps")).unwrap();
        std::fs::write(
            lib.join("steamapps").join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", lib.display()),
        )
        .unwrap();

        let found = find_dota_in(false, Some(&lib.to_string_lossy()), &[]);
        // compared as paths: on Windows the two are joined with different separators
        assert_eq!(
            found.map(std::path::PathBuf::from),
            Some(game),
            "the mac library layout resolves as it does on Linux"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_mac_fallback_is_the_application_support_folder_before_anything_else() {
        let libs = fallback_libraries(false, "/Users/mac", None);
        assert_eq!(libs[0], "/Users/mac/Library/Application Support/Steam");
        assert!(libs.iter().all(|l| !l.contains(".local")), "no Linux roots leak in on a Mac");
    }

    #[test]
    fn the_leftovers_of_a_moved_library_are_not_the_game() {
        let root = std::env::temp_dir().join(format!("mm-steam-{}", uuid::Uuid::new_v4().simple()));
        let game = |lib: &str| root.join(lib).join("steamapps").join("common").join("dota 2 beta").join("game");
        std::fs::create_dir_all(game("steam").join("dota").join("cfg")).unwrap();
        std::fs::create_dir_all(game("second").join("dota")).unwrap();
        std::fs::write(game("second").join("dota").join("pak01_dir.vpk"), b"valve").unwrap();
        let path = |lib: &str| root.join(lib).to_string_lossy().into_owned();
        let vdf = format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", path("second").replace('\\', "\\\\"));
        std::fs::write(root.join("steam").join("steamapps").join("libraryfolders.vdf"), vdf).unwrap();
        let find = |steam: Option<&str>, more: &[String]| find_dota_in(cfg!(windows), steam, more).map(std::path::PathBuf::from);
        assert_eq!(find(Some(&path("steam")), &[]), Some(game("second")));
        assert_eq!(find(None, &[path("steam"), path("second")]), Some(game("second")));
        assert_eq!(find(None, &[path("steam"), path("nowhere")]), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
