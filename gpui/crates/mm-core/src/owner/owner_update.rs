//! Auto-update as the owner runs it (owner/mod.rs, app/updater.rs): the driver in
//! updater.rs aims the shell's updater at a feed and a channel, hears what it finds, and tells the
//! window. The channel is read on every look, from the account, the signed config's list of
//! testers and the setting, so a tester taken off the list is back on stable at the next look.
//! Only the shell starts it, and only in a packaged build that is not held to a sandbox.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Weak};

use serde_json::json;

use crate::owner::Owner;
use crate::updater::{How, Updater, UpdaterLike, EVERY};

/// The driver, around the shell's updater.
pub type Driver = Mutex<Updater<Box<dyn UpdaterLike + Send>>>;

/// The channel this copy reads now: `latest`, or `beta` for an account the config names.
pub fn channel(o: &Owner) -> String {
    let c = o.core();
    let id =
        c.settings.get("account").and_then(|a| a.get("id")).filter(|v| crate::js::truthy(v)).map(crate::js::string);
    let wanted = c.settings.get("betaChannel") == Some(&serde_json::Value::Bool(true));
    crate::beta::channel_for(id.as_deref(), &c.remote.beta(), wanted).to_string()
}

/// Starts the driver over the shell's updater, looks once, and again every four hours.
pub fn start(o: &Arc<Owner>, inner: Box<dyn UpdaterLike + Send>) {
    let (ch, tell, log) = (Arc::downgrade(o), Arc::downgrade(o), Arc::downgrade(o));
    let driver = Updater::new(
        inner,
        // a portable copy is told a version exists and fetches it beside itself on a click
        crate::portable_update::portable_dir().is_some(),
        // a mac bundle cannot install an update over itself: the window offers the release page
        cfg!(target_os = "macos"),
        Box::new(move || ch.upgrade().map(|o| channel(&o)).unwrap_or_else(|| "latest".into())),
        Box::new(move |news| {
            if let Some(o) = tell.upgrade() {
                o.shell.event("update", vec![json!(news)]);
            }
        }),
        Box::new(move |m| {
            if let Some(o) = log.upgrade() {
                o.diag(m);
            }
        }),
    );
    if o.updater.set(Mutex::new(driver)).is_err() {
        return;
    }
    with(o, |u| u.start());
    let weak = Arc::downgrade(o);
    let _ = crate::owner::core_watch::spawn_named("update-rounds", move || rounds(weak));
}

fn rounds(o: Weak<Owner>) {
    loop {
        std::thread::sleep(std::time::Duration::from_millis(EVERY));
        let Some(o) = o.upgrade() else { return };
        with(&o, |u| u.round());
    }
}

/// The driver, when the shell started one.
pub fn with<T>(o: &Owner, f: impl FnOnce(&mut Updater<Box<dyn UpdaterLike + Send>>) -> T) -> Option<T> {
    let d = o.updater.get()?;
    let mut u = d.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut u))
}

/// The channel may have changed (the beta switch, a sign-out): look now rather than in four hours.
/// Off the calling thread, which holds the state's lock.
pub fn recheck(o: &Owner) {
    if o.updater.get().is_none() {
        return;
    }
    let Some(me) = o.me() else { return };
    let _ = crate::owner::core_watch::spawn_named("update-recheck", move || {
        with(&me, |u| {
            u.recheck();
        });
    });
}

/// What the shell's updater found, heard from its own thread.
pub fn available(o: &Owner, version: &str) {
    with(o, |u| u.available(version));
    // the update check is what `minSupported` asks whether a newer version exists for this system
    o.set_newest(version);
}

pub fn downloaded(o: &Owner, version: &str) {
    with(o, |u| u.downloaded(version));
    o.set_newest(version);
}

pub fn error(o: &Owner, message: &str) {
    with(o, |u| u.error(message));
}

/// For the support report: whether this copy updates itself, and what went wrong last.
pub fn report(o: &Owner) -> Option<serde_json::Value> {
    with(o, |u| json!({ "available": true, "lastError": u.last_error() }))
}

/// The usage key of an update installing itself.
pub fn usage_key(how: How) -> &'static str {
    match how {
        How::RestartHidden => "update:idleInstall",
        How::NoRestart => "update:quitInstall",
    }
}

/// An update about to install itself without the person: logged, and counted on disk at once,
/// because the updater ends the process before any later save.
pub fn installing_alone(o: &Owner, how: How) {
    let key = usage_key(how);
    o.diag(&format!("update: installing without the window ({key})"));
    if o.telemetry_on.load(Ordering::SeqCst) {
        o.telemetry.count(key);
        o.telemetry.save_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::{Options, Shell};
    use crate::updater::Feed;
    use serde_json::Value;

    /// The window's side: what it was told on the update channel.
    #[derive(Default)]
    struct Told(Mutex<Vec<Value>>);
    impl Shell for Told {
        fn event(&self, channel: &str, args: Vec<Value>) {
            if channel == "update" {
                self.0.lock().unwrap().push(Value::Array(args));
            }
        }
        fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    /// What the shell's updater was asked to do.
    struct Seen(Arc<Mutex<Vec<String>>>);
    impl UpdaterLike for Seen {
        fn set_channel(&mut self, name: &str) {
            self.0.lock().unwrap().push(format!("channel {name}"));
        }
        fn set_allow_prerelease(&mut self, _: bool) {}
        fn set_auto_download(&mut self, on: bool) {
            self.0.lock().unwrap().push(format!("auto {on}"));
        }
        fn set_feed(&mut self, feed: Feed) -> Result<(), String> {
            self.0.lock().unwrap().push(format!("github {}", matches!(feed, Feed::Github { .. })));
            Ok(())
        }
        fn check(&mut self) {
            self.0.lock().unwrap().push("check".into());
        }
    }

    #[test]
    fn the_driver_looks_on_the_settings_channel_and_tells_the_window() {
        let ud = std::env::temp_dir().join(format!("mm-owner-update-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), r#"{"uiLang":"en"}"#).unwrap();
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
        assert!(report(&o).is_none(), "no updater until the shell starts one");
        assert!(!o.busy(), "nothing runs at start, so an update may install itself");
        let seen = Arc::new(Mutex::new(Vec::new()));
        start(&o, Box::new(Seen(seen.clone())));
        // a build that cannot install an update over itself fetches nothing either
        let auto = if cfg!(target_os = "macos") { "auto false" } else { "auto true" };
        assert_eq!(*seen.lock().unwrap(), [auto, "channel latest", "github true", "check"]);
        available(&o, "9.9.10");
        downloaded(&o, "9.9.10");
        let found = if cfg!(target_os = "macos") { "download" } else { "available" };
        assert_eq!(
            *told.0.lock().unwrap(),
            [json!([{ "type": found, "version": "9.9.10" }]), json!([{ "type": "downloaded", "version": "9.9.10" }])]
        );
        // GitHub failed: remembered for the report, and the same look goes to the mirror
        error(&o, "offline");
        assert_eq!(report(&o).unwrap()["lastError"], json!("offline"));
        assert_eq!(seen.lock().unwrap().iter().filter(|s| *s == "github false").count(), 1);
        drop(o);
        let _ = std::fs::remove_dir_all(&ud);
    }

    #[test]
    fn the_usage_keys_of_an_update_installing_itself_pass_the_services_filter() {
        // tools/ops/report-worker/worker.mjs keeps only ^[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}$
        for how in [How::RestartHidden, How::NoRestart] {
            let (head, tail) = usage_key(how).split_once(':').unwrap();
            assert!(head.starts_with(|c: char| c.is_ascii_lowercase()) && head.len() <= 31);
            assert!(head.chars().chain(tail.chars()).all(|c| c.is_ascii_alphanumeric()));
            assert!((1..=40).contains(&tail.len()));
        }
    }

    #[test]
    fn the_channels_that_write_the_game_hold_an_update_back() {
        for ch in ["mods:install", "mods:removeMany", "packs:combine", "presets:apply", "hud:install", "grid:apply"] {
            assert!(crate::owner::owner_busy::writes_game(ch), "{ch}");
        }
        for ch in ["update:install", "mods:list", "settings:get"] {
            assert!(!crate::owner::owner_busy::writes_game(ch), "{ch}");
        }
    }
}
