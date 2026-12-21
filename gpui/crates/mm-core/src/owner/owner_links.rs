//! d2mm:// links under the owner (owner/mod.rs, catalog/deep_links.rs): the one
//! the app was started by, told to the page once it has loaded, and one a second start hands over.
//! A .d2mm file the system opens the app with comes the same road. A preset parks in the Presets
//! tab, a mod opens its window in the catalog; nothing installs.

use serde_json::{json, Value};

use crate::owner::Owner;

/// Route a link to the window: the importer's answer for a preset, the mod it names for a mod
/// link (or null, which the window says it could not read). Anything that is neither a d2mm://
/// link nor a preset file is dropped.
pub fn take(o: &Owner, url: Option<&str>) {
    // match mode's notification (owner_match_notify.rs): forward, and Restart & play pressed or only put
    // in focus. Any page may open these links, and the most they do is ask: the app confirms a restart
    use crate::owner_match::notify::{RESTART_LINK, SHOW_LINK};
    let link = url.map(|u| u.trim_end_matches('/'));
    if link == Some(RESTART_LINK) || link == Some(SHOW_LINK) {
        let press = link == Some(RESTART_LINK);
        o.diag(if press { "link handed over: restart and play" } else { "link handed over: show restart" });
        let _ = o.shell.request("win.show", vec![]);
        let _ = o.shell.request("win.focus", vec![]);
        o.shell.event("match:focus-restart", vec![json!(press)]);
        return;
    }
    let routed = {
        let mut c = o.core();
        match url.filter(|u| is_preset_file(u)) {
            // a .d2mm opened from the file manager: the same import a drop onto the window runs,
            // answered on the channel a preset link answers on, so the window treats it alike
            Some(file) => {
                let ud = c.user_data.clone();
                let res = crate::presets_service::import_preset_file(&mut c.library, &ud, std::path::Path::new(file));
                Some(("preset-link", res))
            }
            None => crate::deep_links::route(url, &mut |code| {
                crate::presets_service::import_preset_link(&mut c.library, &json!(code))
            }),
        }
    };
    let Some((channel, payload)) = routed else { return };
    // which way it came, for a report about a link or a file that "did nothing"; not its contents
    o.diag(&format!("link handed over: {}", if url.is_some_and(is_preset_file) { "a .d2mm file" } else { channel }));
    let _ = o.shell.request("win.show", vec![]);
    let _ = o.shell.request("win.focus", vec![]);
    o.shell.event(channel, vec![payload]);
}

/// A preset file the system handed over: an absolute path to an existing `.d2mm`. The file type
/// is registered with Windows, Linux and macOS (tauri.conf.json's fileAssociations), and the system
/// opens one by passing its path, not a d2mm:// link; until 2026-11-29 that path was dropped here.
pub fn is_preset_file(arg: &str) -> bool {
    let p = std::path::Path::new(arg);
    p.is_absolute()
        && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("d2mm"))
        && std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// The first d2mm:// link on a command line, or else the first .d2mm file on it.
pub fn first(argv: &[String]) -> Option<String> {
    crate::deep_links::first_link(&argv.iter().map(|a| Value::String(a.clone())).collect::<Vec<_>>())
        // argv[0] is the program itself and never a preset
        .or_else(|| argv.iter().skip(1).map(|a| local_path(a)).find(|a| is_preset_file(a)))
}

/// A file:// address as the path it names, anything else as it stands. The Linux .desktop entry
/// asks for %u (the d2mm:// links need it), and a desktop may hand a local file over as its URL.
fn local_path(arg: &str) -> String {
    url::Url::parse(arg)
        .ok()
        .filter(|u| u.scheme() == "file")
        .and_then(|u| u.to_file_path().ok())
        .map_or_else(|| arg.to_string(), |p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Told(Mutex<Vec<String>>);
    impl Shell for Told {
        fn event(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push(format!("{channel} {}", args.first().unwrap_or(&Value::Null)));
        }
        fn request(&self, method: &str, _args: Vec<Value>) -> Result<Value, String> {
            self.0.lock().unwrap().push(method.to_string());
            Ok(Value::Null)
        }
    }

    #[test]
    fn a_mod_link_opens_its_window_and_anything_else_is_dropped() {
        let ud = std::env::temp_dir().join(format!("mm-owner-links-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), "{}").unwrap();
        let told = Arc::new(Told::default());
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud.clone(),
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            told.clone(),
        );
        told.0.lock().unwrap().clear();
        let argv = vec!["app.exe".to_string(), "--x".into(), "d2mm://mod/heroes/Some%20Mod".into()];
        assert_eq!(first(&argv).as_deref(), Some("d2mm://mod/heroes/Some%20Mod"));
        take(&o, first(&argv).as_deref());
        take(&o, Some("https://example.com/"));
        take(&o, None);
        let got = told.0.lock().unwrap().clone();
        assert_eq!(got[..2], ["win.show".to_string(), "win.focus".to_string()]);
        assert_eq!(got[2], r#"mod-link {"cat":"heroes","name":"Some Mod","style":null}"#);
        assert_eq!(got.len(), 3, "{got:?}");
        // a preset link the importer cannot read still reaches the window, which says so
        take(&o, Some("d2mm://preset/garbage"));
        assert!(told.0.lock().unwrap().last().unwrap().starts_with("preset-link "));

        // a .d2mm the file manager opened: its path, not a link, and it reaches the window too
        let file = ud.join("Shared Setup.D2MM");
        std::fs::write(&file, b"not a zip").unwrap();
        let path = file.to_string_lossy().into_owned();
        let argv = vec!["/Applications/App".to_string(), "-psn_0_1".into(), path.clone()];
        assert_eq!(first(&argv).as_deref(), Some(path.as_str()));
        // the same file as a desktop may hand it over, its space escaped
        let address = url::Url::from_file_path(&file).unwrap().to_string();
        assert!(address.contains("%20"), "{address}");
        assert_eq!(first(&["app".to_string(), address]).as_deref(), Some(path.as_str()));
        told.0.lock().unwrap().clear();
        take(&o, Some(&path));
        let got = told.0.lock().unwrap().clone();
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[2].starts_with("preset-link "), "{got:?}");
        assert!(got[2].contains("error"), "an unreadable file is answered with the importer's error: {got:?}");
        // a link still wins over a file, and what is not an existing absolute .d2mm is no preset
        let both = vec!["app".to_string(), path.clone(), "d2mm://preset/x".into()];
        assert_eq!(first(&both).as_deref(), Some("d2mm://preset/x"));
        assert_eq!(first(&["app".to_string(), ud.join("gone.d2mm").to_string_lossy().into()]), None);
        assert_eq!(first(&["app".to_string(), "relative.d2mm".into()]), None);
        assert_eq!(first(std::slice::from_ref(&path)), None, "argv[0] is the program");
        drop(o);
        let _ = std::fs::remove_dir_all(ud);
    }
}
