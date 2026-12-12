//! Who answers the window: the Rust owner of the state (mm_core::owner), which answers every
//! channel the TypeScript main process registered, so no Node process is started at all.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use mm_core::owner::Owner;

/// The owner the window talks to.
pub struct Backend(pub Arc<Owned>);

/// An answer for the page.
pub enum Answer {
    /// no bytes inside
    Json(String),
    /// bytes inside, as {$b64}: the window decodes it
    Bytes(String),
    /// nothing but bytes
    Raw(Vec<u8>),
}

/// The owner, once its start is over: it runs off the main thread, so the window opens at once
/// and a call made while the owner is starting waits for it. The link the app was started by
/// waits for the page's first load.
#[derive(Default)]
pub struct Owned(
    OnceLock<Arc<Owner>>,
    std::sync::Mutex<Option<String>>,
    /// The page has loaded once. Until then a link or file handed over is parked with the cold one:
    /// macOS delivers the one the app was opened by as an event (RunEvent::Opened) before the page
    /// exists, and an event told to no page is lost.
    std::sync::atomic::AtomicBool,
);

impl Owned {
    pub fn get(&self) -> &Arc<Owner> {
        self.0.wait()
    }
}

/// What the owner asks of the shell and tells the window.
struct TauriShell(AppHandle);

/// The id of match mode's notification where the plugin shows it. A click on a notification of the app
/// reaches one handler (main.rs), which tells this one from the tray's hint by it.
#[cfg(not(windows))]
pub const MATCH_NOTE_ID: i32 = 0x4D4D_0001;

/// Match mode's notification, unless the player has the window in front of them: the status bar says
/// the same there. Answers whether it was shown. `args`: title, body, the button's words, the button's
/// link and the click's. All after the body are Windows' alone (toast_windows.rs): a desktop notification
/// elsewhere carries no button.
fn notify(app: &AppHandle, args: &[Value]) -> Result<bool, String> {
    let in_front = app.get_webview_window("main").is_some_and(|w| {
        w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
    });
    if in_front {
        return Ok(false);
    }
    let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default().to_string();
    #[cfg(windows)]
    let sent = crate::toast_windows::show(&app.config().identifier, &text(0), &text(1), &text(2), &text(3), &text(4));
    #[cfg(not(windows))]
    let sent = {
        use tauri_plugin_notification::NotificationExt;
        app.notification().builder().id(MATCH_NOTE_ID).title(text(0)).body(text(1)).show()
    };
    sent.map(|()| true).map_err(|e| e.to_string())
}

/// Other words on the notification that is up (`args`: the body). Only Windows can.
fn notify_update(_app: &AppHandle, _args: &[Value]) -> Result<(), String> {
    #[cfg(windows)]
    crate::toast_windows::update(&_app.config().identifier, _args.first().and_then(Value::as_str).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Take match mode's notification down. Only Windows can.
fn notify_hide(_app: &AppHandle) {
    #[cfg(windows)]
    crate::toast_windows::hide(&_app.config().identifier);
}

impl mm_core::owner::Shell for TauriShell {
    fn event(&self, channel: &str, args: Vec<Value>) {
        let _ = self.0.emit("mm", json!({ "channel": channel, "args": args }));
    }

    fn request(&self, method: &str, args: Vec<Value>) -> Result<Value, String> {
        let window = || self.0.get_webview_window("main").ok_or_else(|| "no main window".to_string());
        match method {
            "win.isMaximized" => Ok(json!(window()?.is_maximized().unwrap_or(false))),
            "win.report" => Ok(report(&self.0)),
            "app.updateInstall" => crate::update::install(&self.0),
            "app.notify" => notify(&self.0, &args).map(|shown| json!(shown)),
            "app.notifyUpdate" => notify_update(&self.0, &args).map(|()| Value::Null),
            "app.notifyHide" => {
                notify_hide(&self.0);
                Ok(Value::Null)
            }
            _ => crate::shell::request(&self.0, method, &args),
        }
    }
}

/// For the support report: the window, the screens, the updater, as crates/mm-core/src/owner/owner_support.rs
/// gathers them from Electron. The graphics card is not known here.
fn report(app: &AppHandle) -> Value {
    let windows: Vec<Value> = app
        .webview_windows()
        .values()
        .map(|w| {
            let k = w.scale_factor().unwrap_or(1.0);
            let size = w.outer_size().map(|s| s.to_logical::<f64>(k)).ok();
            json!({
                "id": w.label(),
                "width": size.map(|s| s.width.round()),
                "height": size.map(|s| s.height.round()),
                "visible": w.is_visible().unwrap_or(false),
                "focused": w.is_focused().unwrap_or(false),
                "maximized": w.is_maximized().unwrap_or(false),
                "minimized": w.is_minimized().unwrap_or(false),
                "url": w.url().map(|u| u.to_string()).unwrap_or_default(),
                "crashed": false,
            })
        })
        .collect();
    let primary = app.primary_monitor().ok().flatten().map(|m| m.name().cloned());
    let displays: Vec<Value> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let k = m.scale_factor();
            let (s, a) = (m.size().to_logical::<f64>(k), m.work_area());
            json!({
                "id": m.name(),
                "primary": primary.as_ref() == Some(&m.name().cloned()),
                "size": { "width": s.width.round(), "height": s.height.round() },
                "workArea": {
                    "x": (a.position.x as f64 / k).round(), "y": (a.position.y as f64 / k).round(),
                    "width": (a.size.width as f64 / k).round(), "height": (a.size.height as f64 / k).round(),
                },
                "scaleFactor": k,
            })
        })
        .collect();
    json!({ "windows": windows, "displays": displays, "gpu": null, "updater": { "available": false, "lastError": null } })
}

/// The system's languages, most wanted first, as Electron's app.getPreferredSystemLanguages gives
/// them; `MM_LOCALE` stands in for them in a test run.
pub fn system_languages() -> Vec<String> {
    if let Ok(l) = std::env::var("MM_LOCALE") {
        return vec![l];
    }
    let all: Vec<String> = sys_locale::get_locales().collect();
    if all.is_empty() {
        vec!["en-US".into()]
    } else {
        all
    }
}

/// How the owner starts under the shell.
pub struct Start {
    pub user_data: PathBuf,
    pub app_version: String,
    pub app_root: PathBuf,
    pub downloads: PathBuf,
    pub argv: Vec<String>,
    pub first_run: bool,
    /// whether this build looks for new versions of itself
    pub updates: bool,
}

/// The owner started on a thread of its own; the watches and the start's fetches follow once it is up.
pub fn start_owner(app: &AppHandle, s: Start) -> Arc<Owned> {
    let owned = Arc::new(Owned::default());
    *owned.1.lock().unwrap_or_else(|e| e.into_inner()) = mm_core::owner_links::first(&s.argv);
    let (cell, app, app_for_updates) = (owned.clone(), app.clone(), app.clone());
    // named as every thread that takes the core is (mm-core owner/core_watch.rs); without it the
    // window has no owner at all, so a refused thread is a failure the start hears of, not a skip
    mm_core::owner::core_watch::spawn_named("owner-start", move || {
        let opts = mm_core::owner::Options {
            user_data: s.user_data,
            app_version: s.app_version,
            app_root: s.app_root,
            downloads: s.downloads,
            uninstall: mm_core::uninstall::is_uninstall_run(&s.argv),
            system_languages: s.first_run.then(system_languages),
            find_game: Box::new(mm_core::steam::find_dota_game_path),
            dota_running: Box::new(mm_core::game_watch::dota_is_running),
            now: mm_core::net_fetch::now_ms,
        };
        let owner = Owner::start(opts, Arc::new(TauriShell(app)));
        // a jailed run says so first, as crates/mm-core/src/app/write_jail.rs does: e2e.mjs looks for it.
        // Under Tauri the jail holds the game folder (installer::validate_game_path), the user data
        // folder, checked at start (write_jail::refuse_outside), and each write into the game:
        // the patcher, the item table and the file transaction ask write_jail::guard first, so a
        // link inside the jailed game folder does not carry a write out
        let roots = mm_core::write_jail::roots();
        if !roots.is_empty() {
            owner.diag(&format!("write jail: writes held to {} (game folder)", roots.join(" | ")));
        }
        // the uninstaller's run puts the game right and asks; no catalog, no watches (crates/mm-core/src/owner/mod.rs)
        if !owner.opts.uninstall {
            mm_core::owner_watch::start(&owner);
            mm_core::owner_watch::start_patch(&owner);
            mm_core::owner_start::refresh(&owner);
            mm_core::owner_presence::start(&owner);
            // with match mode on: the listener for Dota's match reports, and its file put right
            mm_core::owner_match::start(&owner);
            if s.updates {
                crate::update::watch_idle(app_for_updates.clone(), Arc::downgrade(&owner));
                let it = crate::update::TauriUpdater::new(app_for_updates, Arc::downgrade(&owner));
                mm_core::owner_update::start(&owner, Box::new(it));
            }
        }
        let _ = cell.0.set(owner);
    })
    .expect("no thread for the owner's start");
    owned
}

/// An owner's answer as the page takes it: bytes inside go as {$b64}, which the bridge decodes.
fn answer_of(v: Value) -> Answer {
    let s = v.to_string();
    if s.contains("\"$b64\"") {
        Answer::Bytes(s)
    } else {
        Answer::Json(s)
    }
}

impl Backend {
    /// ipcRenderer.invoke, its arguments already checked.
    pub fn invoke(&self, channel: &str, args: Vec<Value>) -> Result<Answer, String> {
        match self.0.get().invoke(channel, &args) {
            Some(r) => r.map(answer_of),
            None => Err(format!("No handler registered for '{channel}'")),
        }
    }

    /// ipcRenderer.send: no answer.
    pub fn send(&self, channel: &str, args: Vec<Value>) {
        let _ = self.0.get().invoke(channel, &args);
    }

    /// The owner, for a channel the shell answers with what the owner knows.
    pub fn owner(&self) -> &Owner {
        self.0.get()
    }

    /// The page finished loading: the game watch tells it afresh, and a link the app was started
    /// by reaches it now that it exists.
    pub fn loaded(&self) {
        mm_core::owner_watch::page_loaded(self.0.get());
        // under the cold slot's lock, so a link parked by `second` meanwhile is either taken here
        // or, once the flag is up, routed by `second` itself
        let mut cold_slot = self.0 .1.lock().unwrap_or_else(|e| e.into_inner());
        self.0 .2.store(true, std::sync::atomic::Ordering::SeqCst);
        let cold = cold_slot.take();
        drop(cold_slot);
        if let Some(cold) = cold {
            mm_core::owner_links::take(self.0.get(), Some(&cold));
        }
    }

    /// The shell hid the window in the tray: the hint is not shown again.
    pub fn hidden(&self) {
        let o = self.0.get();
        let mut c = o.core();
        if !c.settings.get("trayHintSeen").is_some_and(mm_core::js::truthy) {
            let _ = c.settings.set("trayHintSeen", json!(true));
        }
        drop(c);
        o.diag("window hidden in the tray");
    }

    /// A second start handed its command line over (a d2mm:// link or a .d2mm file), or macOS
    /// handed over what the app was opened with.
    pub fn second(&self, argv: Vec<String>) {
        let Some(link) = mm_core::owner_links::first(&argv) else { return };
        {
            let mut cold = self.0 .1.lock().unwrap_or_else(|e| e.into_inner());
            if !self.0 .2.load(std::sync::atomic::Ordering::SeqCst) {
                // no page yet: `loaded` routes it, and the owner is not waited for on this thread
                *cold = Some(link);
                return;
            }
        }
        mm_core::owner_links::take(self.0.get(), Some(&link));
    }

    pub fn stop(&self) {
        if let Some(w) = self.0 .0.get().and_then(|o| o.patch_watcher.get()) {
            w.stop();
        }
    }
}
