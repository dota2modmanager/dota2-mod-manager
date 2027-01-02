//! Dota's own words for why it stopped. A game that cannot load a file says so in a message box
//! ("FATAL ERROR: Unable to find child ... in layout file ...") and closes when the box does. The box
//! is read while it is up, the way a screen reader does, and the file it names leads to the mod that
//! brought it, or to the game's own install when it is a library of the game. Nothing of the game's
//! process is opened or read. Windows only: elsewhere there is no such box, and the watch falls back
//! to what it can tell from the time.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::overlays::files_of;

/// What the message names.
#[derive(Debug, PartialEq)]
pub enum Named {
    /// a panorama layout, as its path in a pak
    Layout(String),
    /// a file of the game's own that is gone or damaged: no mod has a say in it
    Game(String),
    /// a damaged archive, as the folder it is in and its file: "dota_russian", "pak64_dir.vpk"
    Pak(String, String),
}

/// The file in Dota's message, None when it names neither kind.
pub fn named(message: &str) -> Option<Named> {
    static LAYOUT: OnceLock<Regex> = OnceLock::new();
    static GAME: OnceLock<Regex> = OnceLock::new();
    static PAK: OnceLock<Regex> = OnceLock::new();
    let text = message.to_lowercase().replace('\\', "/");
    let layout = LAYOUT.get_or_init(|| Regex::new(r"layout file '(?:file://\{resources\}/|panorama/)([^']+)\.xml'").unwrap());
    if let Some(m) = layout.captures(&text) {
        return Some(Named::Layout(format!("panorama/{}.vxml_c", &m[1])));
    }
    let pak = PAK.get_or_init(|| {
        Regex::new(
            r#"(?:vpk directory for|loaded packed store|content file) ['"]?(?:[^'"]*/)?([^/'"]+)/([^/'"]+?)(?:_dir|_[0-9]{3})?\.vpk(?:['"]| is corrupt)"#,
        )
        .unwrap()
    });
    if let Some(m) = pak.captures(&text) {
        return Some(Named::Pak(m[1].to_string(), format!("{}_dir.vpk", &m[2])));
    }
    let game = GAME.get_or_init(|| Regex::new(r"(?:failed to load ([a-z0-9_]+\.dll)|unable to load (gameinfo\.gi) file)").unwrap());
    game.captures(&text).and_then(|m| m.get(1).or(m.get(2))).map(|m| Named::Game(m.as_str().to_string()))
}

/// The pak whose copy of `path` the game loads: the first one of the mods' folder that has it.
fn holder(lang: &Path, path: &str) -> Option<String> {
    let mut paks: Vec<String> = crate::js::read_dir(lang)
        .ok()?
        .into_iter()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let n = n.to_lowercase();
            n.starts_with("pak") && n.ends_with("_dir.vpk") && !n.starts_with("pak01_")
        })
        .collect();
    paks.sort_by_key(|n| n.to_lowercase());
    paks.into_iter().find(|n| {
        crate::vpk_shared::shared_index(&lang.join(n)).is_ok_and(|ix| ix.paths().any(|p| p.eq_ignore_ascii_case(path)))
    })
}

/// The mod of a pack whose copy of `path` the pack was built with: of several, the first one's.
fn member_with<'a>(pack: &'a Value, path: &str, file_of: &dyn Fn(&str, &str) -> PathBuf) -> Option<&'a Value> {
    let id = crate::js::string(&pack["id"]);
    pack["members"].as_array()?.iter().filter(|m| m.get("enabled").is_some_and(crate::js::truthy)).find(|m| {
        crate::vpk_shared::shared_index(&file_of(&id, &crate::js::string(&m["id"])))
            .is_ok_and(|ix| ix.paths().any(|p| p.eq_ignore_ascii_case(path)))
    })
}

/// What the window is told of the message: the words, and the mod (`suspects`, with the pack it is
/// in as its id and its own as `member`), the file of another program (`foreignPaks`) or the file of
/// the game (`broken`) they lead to. `file_of` is where a pack keeps a mod of it: pack, mod.
pub fn explain(
    message: &str,
    lang: Option<&Path>,
    mods: &[Value],
    file_of: &dyn Fn(&str, &str) -> PathBuf,
) -> Value {
    let mut out = json!({ "text": message, "broken": null, "suspects": [], "foreignPaks": [] });
    let named = named(message);
    match &named {
        Some(Named::Game(file)) => out["broken"] = json!(file),
        // the game's own archives: the ones of dota/, and the voice-over a language folder starts with
        Some(Named::Pak(folder, file)) if folder == "dota" || file == "pak01_dir.vpk" => out["broken"] = json!(file),
        Some(Named::Layout(_) | Named::Pak(..)) => {
            let pak = match &named {
                Some(Named::Layout(path)) => lang.and_then(|l| holder(l, path)),
                Some(Named::Pak(_, file)) => Some(file.clone()),
                _ => None,
            };
            let Some(pak) = pak else {
                // no mod brought this layout: it is the game's own, older than the game that reads it
                if let (Some(Named::Layout(path)), Some(lang)) = (&named, lang) {
                    if lang.is_dir() && !lang.join(path).exists() && !lang.join(path.trim_end_matches("_c")).exists() {
                        out["broken"] = json!(path.rsplit('/').next());
                    }
                }
                return out;
            };
            let of = |r: &&Value| {
                files_of(r.get("files").unwrap_or(&Value::Null))
                    .iter()
                    .any(|f| f.root == "lang" && f.rel_path.eq_ignore_ascii_case(&pak))
            };
            match mods.iter().find(of) {
                Some(r) => {
                    let member = match &named {
                        Some(Named::Layout(path)) => member_with(r, path, file_of),
                        _ => None,
                    };
                    out["suspects"] = match member {
                        Some(m) => json!([{ "id": r["id"], "name": m["name"], "member": m["id"] }]),
                        None => json!([{ "id": r["id"], "name": r["name"] }]),
                    };
                }
                None => out["foreignPaks"] = json!([pak]),
            }
        }
        None => {}
    }
    out
}

/// The message Dota is showing right now, None when it shows none.
#[cfg(not(windows))]
pub fn on_screen() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn on_screen() -> Option<String> {
    in_a_box_of(crate::game_watch::windows_pids_named(crate::game_watch::DOTA_PROCESS)?)
}

/// The fatal message in a visible message box of one of these processes.
#[cfg(windows)]
fn in_a_box_of(games: Vec<u32>) -> Option<String> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible, SendMessageTimeoutW,
        SMTO_ABORTIFHUNG, WM_GETTEXT,
    };

    struct Look {
        games: Vec<u32>,
        found: Option<String>,
    }

    fn words(w: HWND) -> String {
        let mut buf = [0u16; 1024];
        let mut n = 0usize;
        // SAFETY: the buffer outlives the call and its length goes with it; a box that does not
        // answer within the time given leaves the text empty
        let ok = unsafe {
            SendMessageTimeoutW(w, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as LPARAM, SMTO_ABORTIFHUNG, 200, &mut n)
        };
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..n.min(buf.len())]) }
    }

    unsafe extern "system" fn label(w: HWND, to: LPARAM) -> BOOL {
        // SAFETY: `to` is the Look on the stack of on_screen, alive for the whole enumeration
        let look = unsafe { &mut *(to as *mut Look) };
        let said = words(w);
        if said.starts_with("FATAL ERROR") {
            look.found = Some(said.split_whitespace().collect::<Vec<_>>().join(" "));
            return 0;
        }
        1
    }

    unsafe extern "system" fn window(w: HWND, to: LPARAM) -> BOOL {
        let mut class = [0u16; 16];
        let mut pid = 0u32;
        // SAFETY: as above; the class buffer goes with its length, and a window that is gone answers 0
        unsafe {
            let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            // "#32770" is the class of every message box
            if String::from_utf16_lossy(&class[..n]) != "#32770" || IsWindowVisible(w) == 0 {
                return 1;
            }
            GetWindowThreadProcessId(w, &mut pid);
            let look = &mut *(to as *mut Look);
            if look.games.contains(&pid) {
                EnumChildWindows(w, Some(label), to);
            }
            i32::from(look.found.is_none())
        }
    }

    let mut look = Look { games, found: None };
    if look.games.is_empty() {
        return None;
    }
    // SAFETY: the callback only runs during the call, while `look` is alive
    unsafe { EnumWindows(Some(window), &mut look as *mut Look as LPARAM) };
    look.found
}

/// The tests of windows take turns: a box one of them shows is a window of the whole test program.
#[cfg(all(test, windows))]
pub(crate) static WINDOWS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn nowhere(_: &str, _: &str) -> PathBuf {
        PathBuf::new()
    }

    const CHILD: &str = "FATAL ERROR: Unable to find child 'LeftTopBarPostGame' in layout file 'panorama\\layout\\dashboard.xml'";
    const SHOWCASE: &str = "FATAL ERROR: Unable to load layout file 'file://{resources}/layout/showcase/dashboard_page_showcase.xml'. This may indicate a problem with your local install files and validating your install through the Steam client may resolve the issue.";
    const LIBRARY: &str = "FATAL ERROR: Failed to load rendersystemdx11.dll, which is the default rendersystem and should not fail to load. Please verify the game install in Steam.";

    const GAMEINFO: &str = "FATAL ERROR: Application unable to load gameinfo.gi file from directory \"dota\" Can't read 'dota\\gameinfo.gi'";

    /// The messages of reports SN5CYE, E7SMJS, AQMJBF and QGJPFS.
    #[test]
    fn the_file_is_read_out_of_each_message() {
        assert_eq!(named(CHILD), Some(Named::Layout("panorama/layout/dashboard.vxml_c".into())));
        let showcase = "panorama/layout/showcase/dashboard_page_showcase.vxml_c";
        assert_eq!(named(SHOWCASE), Some(Named::Layout(showcase.into())));
        assert_eq!(named(LIBRARY), Some(Named::Game("rendersystemdx11.dll".into())));
        assert_eq!(named(GAMEINFO), Some(Named::Game("gameinfo.gi".into())));
        assert_eq!(named("FATAL ERROR: out of memory"), None);
    }

    /// The messages of reports JVS9K8 and F83DJD: the search for the culprit used to switch off
    /// every mod in turn, with the damaged file named in the message.
    #[test]
    fn a_damaged_pak_is_blamed_by_its_name() {
        let corrupt = |at: &str| format!("FATAL ERROR: VPK directory for 'C:\\Steam\\dota 2 beta\\game\\{at}.vpk' corrupt");
        let read = "FATAL ERROR: Error reading from loaded packed store \"C:\\game\\dota_ukrainian\\pak48_dir.vpk\"";
        assert_eq!(named(read), Some(Named::Pak("dota_ukrainian".into(), "pak48_dir.vpk".into())));
        // NJ5AXS: the data file of a pak, not its index
        let data = read.replace("_dir.vpk", "_000.vpk");
        assert_eq!(named(&data), named(read));
        let mods = [json!({ "id": "a", "name": "A", "files": [{ "root": "lang", "relPath": "pak48_dir.vpk" }] })];
        assert_eq!(explain(read, None, &mods, &nowhere)["suspects"], json!([{ "id": "a", "name": "A" }]));
        let told = explain(&corrupt("dota_russian\\pak07"), None, &mods, &nowhere);
        assert_eq!((&told["suspects"], &told["foreignPaks"]), (&json!([]), &json!(["pak07_dir.vpk"])));
        for own in ["dota\\pak01", "dota_russian\\pak01", "dota_russian\\pak01_002"] {
            let told = explain(&corrupt(own), None, &mods, &nowhere);
            assert_eq!((&told["broken"], &told["foreignPaks"]), (&json!("pak01_dir.vpk"), &json!([])));
        }
        // MPHV4B: the same of a file named with no quotes
        let content = "FATAL ERROR: Content file d:\\steamlibrary\\steamapps\\common\\dota 2 beta\\game\\dota\\pak01.vpk is corrupt. Verify integrity of game files.";
        assert_eq!(named(content), Some(Named::Pak("dota".into(), "pak01_dir.vpk".into())));
        assert_eq!(explain(content, None, &mods, &nowhere)["broken"], json!("pak01_dir.vpk"));
    }

    /// A real message box, read the way Dota's is.
    #[cfg(windows)]
    #[test]
    fn a_message_box_on_the_screen_is_read() {
        let _turn = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, MessageBoxW, PostMessageW, MB_OK, WM_CLOSE};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let title = format!("mm-fatal-{}", uuid::Uuid::new_v4().simple());
        let (text, name) = (wide(CHILD), wide(&title));
        let shown = std::thread::spawn({
            let name = name.clone();
            // SAFETY: both strings end in a zero and live until the box is closed
            move || unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), name.as_ptr(), MB_OK) }
        });
        let mut read = None;
        for _ in 0..100 {
            read = in_a_box_of(vec![std::process::id()]);
            if read.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(in_a_box_of(vec![0]), None, "another program's box is not Dota's");
        // SAFETY: the box is found by its own title and asked to close, as its cross does
        unsafe { PostMessageW(FindWindowW(std::ptr::null(), name.as_ptr()), WM_CLOSE, 0, 0) };
        shown.join().unwrap();
        assert_eq!(read.as_deref(), Some(CHILD));
    }

    #[test]
    fn the_first_pak_with_the_file_is_blamed_and_a_library_of_the_game_blames_no_mod() {
        let lang = std::env::temp_dir().join(format!("mm-fatal-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&lang).unwrap();
        let pak = |name: &str, path: &str| {
            let vpk = crate::vpk::build(&[crate::vpk::entry_at(path, b"x".to_vec().into())]);
            std::fs::write(lang.join(name), vpk).unwrap();
        };
        pak("pak01_dir.vpk", "panorama/layout/dashboard.vxml_c");
        pak("pak30_dir.vpk", "panorama/layout/play.vxml_c");
        pak("pak31_dir.vpk", "panorama/layout/dashboard.vxml_c");
        pak("pak32_dir.vpk", "panorama/layout/dashboard.vxml_c");
        let rec = |id: &str, file: &str| json!({ "id": id, "name": id, "files": [{ "root": "lang", "relPath": file }] });
        let mods = [rec("play", "pak30_dir.vpk"), rec("late", "pak32_dir.vpk"), rec("first", "pak31_dir.vpk")];
        let told = explain(CHILD, Some(&lang), &mods, &nowhere);
        assert_eq!(told["suspects"], json!([{ "id": "first", "name": "first" }]));
        assert_eq!(told["foreignPaks"], json!([]));
        assert_eq!(told["text"], json!(CHILD));
        // a pack keeps its mods apart: the one that brought the file is named, not the pack
        for (name, path) in [("a", "dashboard"), ("b", "play"), ("c", "dashboard"), ("off", "dashboard")] {
            pak(&format!("{name}.vpk"), &format!("panorama/layout/{path}.vxml_c"));
        }
        let member = |id: &str| json!({ "id": id, "name": id.to_uppercase(), "enabled": id != "off" });
        let mut pack = rec("pack", "pak31_dir.vpk");
        pack["members"] = json!([member("off"), member("b"), member("a"), member("c")]);
        let told = explain(CHILD, Some(&lang), &[pack], &|_, m| lang.join(format!("{m}.vpk")));
        assert_eq!(told["suspects"], json!([{ "id": "pack", "name": "A", "member": "a" }]));
        // the same file in a pak the app did not put there
        pak("pak02_dir.vpk", "panorama/layout/dashboard.vxml_c");
        let told = explain(CHILD, Some(&lang), &mods, &nowhere);
        assert_eq!((&told["suspects"], &told["foreignPaks"]), (&json!([]), &json!(["pak02_dir.vpk"])));
        let told = explain(LIBRARY, Some(&lang), &mods, &nowhere);
        assert_eq!((&told["broken"], &told["suspects"]), (&json!("rendersystemdx11.dll"), &json!([])));
        // QE5A5R: no mod has the layout, so the game's own is out of date, and no mod is hunted for
        let told = explain(SHOWCASE, Some(&lang), &mods, &nowhere);
        assert_eq!((&told["broken"], &told["suspects"]), (&json!("dashboard_page_showcase.vxml_c"), &json!([])));
        let _ = std::fs::remove_dir_all(lang);
    }
}
