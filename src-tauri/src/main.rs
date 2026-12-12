//! Dota 2 Mod Manager under Tauri.
//!
//! The window is the React page in renderer/, built to out/renderer-tauri, with window.api:
//! src/page/api.js on top of src/page/bridge.js. The title bar's buttons are the shell's
//! (src/native.rs); every other call is the Rust owner's (src/backend.rs, mm_core::owner).

// no console window behind the app in a release build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod command_line;
mod harness;
mod host_open;
mod icons;
mod native;
mod own_webview;
mod ported;
mod render3d;
mod shell;
mod startup_failure;
#[cfg(windows)]
mod toast_windows;
mod uninstall;
mod update;
mod window;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::Manager;

use backend::{Answer, Backend};

/// The owner, as the commands reach it.
struct Owner(Arc<Backend>);

fn args_of(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// An answer for the page. One that is only bytes (a 3D preview's slice, a video) goes back raw,
/// as an ArrayBuffer instead of base64 inside JSON. Any other answer goes as the owner wrote it,
/// unparsed; one with bytes deeper inside is wrapped as {"$mmb": ...} so the bridge knows to
/// decode it, and the rest is not walked again at all.
fn answer(a: Answer) -> Result<tauri::ipc::Response, String> {
    match a {
        Answer::Json(s) => Ok(tauri::ipc::Response::new(s)),
        Answer::Raw(bytes) => Ok(tauri::ipc::Response::new(bytes)),
        Answer::Bytes(s) => {
            // JSON.stringify writes base64 without escapes, so the whole answer {"$b64":"..."} is plain
            if let Some(b64) = s.strip_prefix("{\"$b64\":\"").and_then(|r| r.strip_suffix("\"}")) {
                if !b64.contains('"') {
                    use base64::Engine;
                    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
                    return Ok(tauri::ipc::Response::new(bytes));
                }
            }
            Ok(tauri::ipc::Response::new(format!("{{\"$mmb\":{s}}}")))
        }
    }
}

fn trace_ipc() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MM_IPC_TRACE").is_some_and(|v| v == "1"))
}

/// The bound on the pool every IPC call lands on. One `spawn_blocking` per call, and a channel of
/// the owner's can hold its thread for seconds while the page keeps asking; tokio's default bound
/// is 512 threads, each reserving 2 MB of stack, and under memory pressure Windows refuses that
/// commit — which made tokio panic with "OS can't spawn worker thread: the paging file is too
/// small" on the runtime's own worker (report WJFD9P). 64 threads (128 MB reserved, and only the
/// busiest seconds use a fraction of them) is above anything the page asks at once; past the bound
/// a call waits in the pool's queue instead of asking for a thread. The stack stays the default:
/// this pool runs the owner's heavy work, items_game.txt's parse among it.
const MAX_BLOCKING_THREADS: usize = 64;

/// The runtime the shell hands to tauri: its own default shape (multi-thread, every driver the
/// updater's requests need), with the bounded blocking pool.
fn build_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .max_blocking_threads(MAX_BLOCKING_THREADS)
        .build()
        .expect("no tokio runtime for the shell")
}

/// Gives tauri the bounded runtime before anything can ask it for one. tauri keeps the handle
/// only, so the runtime must not be dropped while the app lives — forgotten, as its own docs say.
fn install_runtime() {
    let runtime = build_runtime();
    tauri::async_runtime::set(runtime.handle().clone());
    std::mem::forget(runtime);
}

/// What the page hears when the system refused a thread for its call.
const NO_THREAD: &str = "the system refused a thread for this call: out of memory";

/// `spawn_blocking` that answers instead of crashing the app. tokio panics on the calling thread
/// when Windows refuses the new pool thread's stack (report WJFD9P) — here that thread is the
/// runtime's own worker, and a panic on it took the process down mid-call. The panic is raised
/// while scheduling, before the task exists, so there is nothing half-done behind it: catching it
/// turns the one refused call into an error the page shows.
fn spawn_ipc<R: Send + 'static>(
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<tauri::async_runtime::JoinHandle<R>, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tauri::async_runtime::spawn_blocking(work)))
        .map_err(|_| NO_THREAD.to_string())
}

/// ipcRenderer.invoke: the title bar's buttons answered here, everything else by the owner.
#[tauri::command]
async fn mm_invoke(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    owner: tauri::State<'_, Owner>,
    channel: String,
    args: Value,
) -> Result<tauri::ipc::Response, String> {
    if !uninstall::allowed(window.label(), &channel) {
        mm_core::say!("[mm-shell] ipc: refused {channel} from the removal window");
        return Err("refused: not the removal's".into());
    }
    let owner = owner.0.clone();
    spawn_ipc(move || {
        let started = std::time::Instant::now();
        let list = args_of(args);
        // what the channel may be handed, before anything acts on it (mm-core's channel_args.rs)
        if let Some(why) = mm_core::channel_args::check_args(&channel, &list) {
            mm_core::say!("[mm-shell] ipc: refused {channel}: {why}");
            return Err(format!("refused: {why}"));
        }
        let res = match native::window(&app, &channel) {
            Some(res) => res.map(|v| Answer::Json(v.to_string())),
            None if channel.starts_with("render3d:") => {
                render3d::answer(&app, owner.owner(), &channel, &list).unwrap_or_else(|| Err("no such channel".into()))
            }
            None => owner.invoke(&channel, list.clone()),
        };
        // item pictures go to the page as mm-icon addresses, not as data URIs (src/icons.rs)
        let res = res.map(|a| match a {
            Answer::Json(s) => Answer::Json(app.state::<icons::Icons>().rewrite(&channel, s)),
            other => other,
        });
        after(&app, &channel, &list, res.is_ok());
        // MM_IPC_TRACE=1: every channel's time on stderr, for measuring the window's waits
        if trace_ipc() {
            mm_core::say!("[mm-ipc] {channel} {:.1}ms", started.elapsed().as_secs_f64() * 1000.0);
        }
        answer(res?)
    })?
    .await
    .map_err(|e| e.to_string())?
}

/// What the shell does after the owner answered a channel it also cares about: the scale the page
/// set, and the tray after its switch or the language changed.
fn after(app: &tauri::AppHandle, channel: &str, args: &[Value], ok: bool) {
    let Some(shell) = app.try_state::<Arc<window::Shell>>() else { return };
    match channel {
        "ui:setZoom" if ok => shell.set_zoom(mm_core::main_window::clamp_zoom(args.first().unwrap_or(&Value::Null))),
        "settings:set" if ok && matches!(args.first().and_then(Value::as_str), Some("runInBackground" | "uiLang")) => {
            shell.sync(app)
        }
        _ => {}
    }
}

/// ipcRenderer.send: no answer.
#[tauri::command]
fn mm_send(window: tauri::WebviewWindow, owner: tauri::State<'_, Owner>, channel: String, args: Value) {
    if !uninstall::allowed(window.label(), &channel) {
        return;
    }
    let list = args_of(args);
    if let Some(why) = mm_core::channel_args::check_args(&channel, &list) {
        mm_core::say!("[mm-shell] ipc: refused {channel}: {why}");
        return;
    }
    owner.0.send(&channel, list);
}

/// The page has loaded: Electron's 'did-finish-load' (the game watch, a cold link).
#[tauri::command]
fn mm_loaded(owner: tauri::State<'_, Owner>, window: tauri::WebviewWindow, harness: tauri::State<'_, Harnessed>) {
    // the start reached its page: the WebView engine works (src/own_webview.rs)
    own_webview::ready();
    owner.0.loaded();
    if let Some(h) = &harness.0 {
        harness::loaded(h, &window);
    }
}

/// MM_SHOT's run, when this is one (src-tauri/src/harness.rs).
struct Harnessed(Option<harness::Harness>);

/// The harness script's answer, written beside MM_SHOT.
#[tauri::command]
fn mm_shot_done(harness: tauri::State<'_, Harnessed>, result: Option<String>, error: Option<String>) {
    if let Some(h) = &harness.0 {
        harness::done(h, result, error);
    }
}

/// A Ctrl key the page passed on: Electron's before-input-event, which scales the content.
#[tauri::command]
fn mm_key(app: tauri::AppHandle, key: String, control: bool, alt: bool) {
    // the removal's window has no scale to keep, and no shell state behind it
    if let Some(shell) = app.try_state::<Arc<window::Shell>>() {
        shell.key(&app, &key, control, alt);
    }
}

/// A press on the title bar (src-tauri/src/page/bridge.js): the window follows the mouse, or a second
/// press in a row maximizes or restores it. Synchronous, so it runs on the window's own thread
/// while the button is still down.
#[tauri::command]
fn mm_drag(window: tauri::WebviewWindow, toggle: bool) -> Result<(), String> {
    let res = if !toggle {
        // The press reaches here after the page has handled it. A page busy drawing can hand it
        // over after the button is already up, and Windows' move loop then waits for a release
        // that has happened: the window followed the mouse with nothing to let go of and every
        // other window ignored clicks until one more press. A move asked for with the button up
        // is dropped.
        if !primary_down() {
            return Ok(());
        }
        window.start_dragging()
    } else if window.is_maximized().unwrap_or(false) {
        window.unmaximize()
    } else {
        window.maximize()
    };
    res.map_err(|e| e.to_string())
}

/// Whether the primary mouse button is down right now (the left one, or the right one when the
/// user swapped them).
#[cfg(windows)]
fn primary_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // SAFETY: both read global input state and take no pointers
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        (GetAsyncKeyState(key as i32) as u16 & 0x8000) != 0
    }
}
/// Elsewhere the window system starts a move only while the button is held: nothing to check.
#[cfg(not(windows))]
fn primary_down() -> bool {
    true
}

/// `--name=value` from the command line.
fn flag(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("--{name}=");
    args.iter().find_map(|a| a.strip_prefix(&prefix).map(String::from))
}

/// Where the build's own files are (the changelogs, the counter's token): a checkout's repository
/// in a debug build, the bundled copy in an install.
/// A file beside the app's resources that a distribution's package leaves: its package manager
/// updates the app, and the app's own updater would install a .deb over a pacman package.
const PACKAGE_MANAGER_MARK: &str = "package-manager";

fn app_root(app: &tauri::App) -> PathBuf {
    if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
    } else {
        app.path().resource_dir().map(|d| d.join("app")).unwrap_or_default()
    }
}

/// What a window's page runs before its own scripts: the bridge, then the api built on it.
pub(crate) fn page_script(api: &str) -> String {
    format!("{}\n;{}", include_str!("page/bridge.js"), api)
}

fn init_script() -> String {
    page_script(include_str!("page/api.js"))
}

/// WebView2 takes switches from the environment: WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS opens a
/// DevTools port, WEBVIEW2_BROWSER_EXECUTABLE_FOLDER loads another browser, and
/// WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER attaches a debugger. Any of them lets another program on the
/// machine run its own code in the window, and the window can write the game. A release build
/// drops them all; a checkout's build keeps them for tools/dev/tauri-shot.mjs.
fn webview_switch(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.to_ascii_uppercase().starts_with("WEBVIEW2_"))
}

/// From the AppImage, start once more with the host's libraries ahead of the image's
/// (mm_core::host_env::host_libs_plan, #761, #797). Replaces this process, so the AppImage
/// runtime keeps its image mounted for the same pid; if that fails, the app runs on the bundle.
#[cfg(target_os = "linux")]
fn host_libs_once() {
    use std::os::unix::process::CommandExt;
    let vars = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
    let Some(plan) = mm_core::host_env::host_libs_plan(vars, |p| std::path::Path::new(p).exists()) else { return };
    let mut args = std::env::args_os();
    let mut cmd = std::process::Command::new("/proc/self/exe");
    if let Some(arg0) = args.next() {
        cmd.arg0(arg0);
    }
    cmd.args(args);
    for (key, value) in plan {
        match value {
            Some(v) => cmd.env(key, v),
            None => cmd.env_remove(key),
        };
    }
    let err = cmd.exec();
    mm_core::say!("could not start again on the host's libraries, staying on the AppImage's: {err}");
}

/// What macOS opened the app with before setup made the owner (RunEvent::Opened, main below).
#[cfg(target_os = "macos")]
static OPENED_EARLY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn main() {
    startup_failure::install();
    // before anything else: the second start is the one that runs. Our own WebView engine first
    // (src/own_webview.rs), when the system's is missing or broken: the app then starts again on
    // its bundle, which must not take the host's libraries in
    #[cfg(target_os = "linux")]
    if !own_webview::at_start() {
        host_libs_once();
    }
    // The window's class (X11 WM_CLASS, Wayland app id) comes from GLib's program name, which is
    // otherwise the binary's: dota-2-mod-manager in the AppImage and the packages. The menu
    // entries say StartupWMClass=dota2-mod-manager (linux/main.desktop, deep_links.rs), so the
    // taskbar could not tie the window to its entry and showed it without the icon. Before GTK
    // starts, which reads it once.
    #[cfg(target_os = "linux")]
    webkit2gtk::glib::set_prgname(Some("dota2-mod-manager"));
    if !cfg!(debug_assertions) {
        // before any thread starts, so nothing reads the environment while it changes
        let switches: Vec<_> = std::env::vars_os().map(|(k, _)| k).filter(|k| webview_switch(k)).collect();
        for name in switches {
            std::env::remove_var(name);
        }
    }
    // after the cleanup: the one WEBVIEW2_* variable the app sets itself is its own engine's folder
    #[cfg(windows)]
    own_webview::at_start();
    // before anything can ask tauri for a runtime: every IPC call and the updater's requests then
    // land on the bounded pool, not on tauri's default of 512 threads (report WJFD9P)
    install_runtime();
    let argv: Vec<String> = std::env::args().collect();
    // The bare exe is the portable build: its data lives beside it and it fetches a new version
    // beside itself rather than installing one (src/portable_update.rs). A checkout's build is not.
    let portable = std::env::current_exe()
        .ok()
        .filter(|_| !cfg!(debug_assertions))
        .and_then(|exe| mm_core::portable_update::portable_dir_of(&exe, cfg!(windows)));
    mm_core::portable_update::set_portable_dir(portable.clone());

    let context = tauri::generate_context!();
    // --apply, --list, --disable-all: run to an exit code before any window or tray exists, and
    // before the single-instance plugin would hand the line to an open copy (src/command_line.rs)
    if let Some(code) = command_line::run(&argv, portable.as_deref(), &context) {
        std::process::exit(code);
    }
    // no engine that works and none of ours yet: the box offers ours before the window fails (a
    // start at logon fetches ours quietly instead); then this start counts as one that may fail
    // until its page is up
    own_webview::offer_at_start(&argv, portable.as_deref(), &context.config().identifier);
    own_webview::begin();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // this callback runs inside tao's message dispatch (the plugin's hidden window's
            // wndproc): showing the window from here pumps messages that re-enter the dispatch and
            // panic with "event handler is re-entrant" (report 4AAZQH). Nothing here may touch the
            // window; all of it goes to the next turn of the loop (src/window.rs).
            window::defer_window_work(app, move |app| {
                // the uninstaller's run: a copy in the tray gives way to it (crates/mm-core/src/app/tray.rs)
                if argv.iter().any(|a| a == "--uninstall") {
                    if let Some(shell) = app.try_state::<Arc<window::Shell>>() {
                        shell.quitting();
                    }
                    app.exit(0);
                    return;
                }
                window::Shell::show(app);
                // a preset or mod link clicked while the app runs (crates/mm-core/src/catalog/deep_links.rs)
                if let Some(owner) = app.try_state::<Owner>() {
                    owner.0.second(argv);
                }
                // the second start counted itself as one that may fail, and only handed its line here
                own_webview::ready();
            });
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![mm_core::tray::BACKGROUND_ARG]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .manage(render3d::Render3d::default())
        .manage(Harnessed(harness::wanted(flag(&argv, "write-jail").is_some(), |k| std::env::var(k).ok())))
        .invoke_handler(tauri::generate_handler![mm_invoke, mm_send, mm_loaded, mm_key, mm_drag, mm_shot_done])
        // the catalog's pictures, which bridge.js points the page's images at
        .register_asynchronous_uri_scheme_protocol(mm_core::preview_cache::SCHEME, |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            let path = req.uri().path().to_string();
            let query = req.uri().query().map(str::to_string);
            // named as every background thread is (mm-core owner/core_watch.rs)
            let _ = mm_core::owner::core_watch::spawn_named("scheme-picture", move || {
                let ud = app.state::<ported::UserData>().0.clone();
                responder.respond(app.state::<ported::Shared>().picture(&ud, &path, query.as_deref()));
            });
        })
        // the pictures src/icons.rs took out of the picture channels' answers
        .register_asynchronous_uri_scheme_protocol(icons::SCHEME, |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            let path = req.uri().path().to_string();
            let _ = mm_core::owner::core_watch::spawn_named("scheme-icon", move || {
                responder.respond(app.state::<icons::Icons>().respond(&path));
            });
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            // a click on match mode's notification brings the window forward (on Windows its own link does,
            // toast_windows.rs). Registered before anything is shown: the plugin reports a click only for
            // notifications shown after a handler exists
            #[cfg(not(windows))]
            {
                use tauri_plugin_notification::NotificationExt;
                let shown = handle.clone();
                let _ = app.notification().on_action(move |a| {
                    if a.action_id() == "tap" && a.notification().is_some_and(|n| n.id() == backend::MATCH_NOTE_ID) {
                        window::Shell::show(&shown);
                    }
                });
            }
            // the same folder the command line finds (src/command_line.rs)
            let user_data = command_line::user_data_dir(&argv, portable.as_deref(), &app.config().identifier);
            app.manage(ported::UserData(user_data.clone()));
            app.manage(ported::Shared::new());
            app.manage(icons::Icons::default());
            let first_run = !user_data.join("settings.json").exists();
            let area = window::work_area(app);
            // the shell's process writes the game itself, so a sandbox run holds it to the folder
            mm_core::write_jail::install(&mm_core::write_jail::from_argv(&argv));
            // its own settings and library too: outside the jail they are the installed app's
            mm_core::write_jail::refuse_outside("user data", &user_data)?;
            // from here a panic on any thread is kept for the next start (crates/mm-core/src/app/crash_log.rs)
            mm_core::crash_log::install(user_data.clone(), app.package_info().version.to_string());
            let owner = Arc::new(Backend(backend::start_owner(
                &handle,
                backend::Start {
                    user_data: user_data.clone(),
                    app_version: app.package_info().version.to_string(),
                    app_root: app_root(app),
                    downloads: app.path().download_dir().unwrap_or_default(),
                    argv: argv.clone(),
                    first_run,
                    // a packaged build updates itself; a checkout's build and a sandbox run do not
                    // (crates/mm-core/src/owner/mod.rs: the updater keeps its cache outside any sandbox)
                    // and a copy a distribution's package manager installed (the AUR package
                    // leaves the mark) is updated by that manager
                    updates: !cfg!(debug_assertions)
                        && flag(&argv, "write-jail").is_none()
                        && !app_root(app).join(PACKAGE_MANAGER_MARK).exists(),
                },
            )));
            app.manage(Owner(owner.clone()));
            // a document macOS opened the app with, handed over before this point (RunEvent::Opened)
            #[cfg(target_os = "macos")]
            {
                let early = std::mem::take(&mut *OPENED_EARLY.lock().unwrap_or_else(|e| e.into_inner()));
                if !early.is_empty() {
                    owner.second(std::iter::once(String::from("dota2-mod-manager")).chain(early).collect());
                }
            }
            // Linux: the .desktop entry that tells the desktop this program opens d2mm:// links and
            // presets, pointing at the AppImage the person ran (crates/mm-core/src/catalog/deep_links.rs). A jailed run
            // writes nothing outside its folder.
            if cfg!(target_os = "linux") && flag(&argv, "write-jail").is_none() {
                let exe = std::env::var("APPIMAGE")
                    .ok()
                    .filter(|v| !v.is_empty())
                    .or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()));
                if mm_core::host_env::inside_appimage() {
                    let on = if std::env::var_os(mm_core::host_env::HOST_LIBS_MARK).is_some() {
                        "the host's, the AppImage's for what it lacks"
                    } else {
                        "the AppImage's"
                    };
                    owner.0.get().diag(&format!("libraries: {on}"));
                }
                // a .deb or .rpm brings its own entry in /usr/share/applications (linux/main.desktop),
                // and a second one in the home folder would show the app twice in the menu
                use tauri::utils::config::BundleType;
                let packaged = matches!(tauri::utils::platform::bundle_type(), Some(BundleType::Deb | BundleType::Rpm));
                if packaged {
                    owner.0.get().diag("installed from a system package, the menu entry is the package's");
                }
                if let (false, Some(exe), Some(home)) = (packaged, exe, std::env::var_os("HOME")) {
                    let icon = app_root(app).join("build").join("icon.png");
                    let o = owner.0.get().clone();
                    mm_core::deep_links::install_desktop_entry(
                        std::env::consts::OS,
                        &exe,
                        &PathBuf::from(home),
                        icon.exists().then_some(icon.as_path()),
                        &|m| o.diag(m),
                        &mm_core::deep_links::refresh_desktop_database,
                    );
                }
            }
            // the uninstaller's run: its one window and nothing else, no tray (crates/mm-core/src/owner/mod.rs)
            if mm_core::uninstall::is_uninstall_run(&argv) {
                uninstall::open(app, std::env::var_os("MM_QUIET").is_some())?;
                return Ok(());
            }
            let jailed = flag(&argv, "write-jail").is_some();
            let user_data_for_webview = user_data.clone();
            // Linux: without GStreamer's plugins WebKit's page process aborts at the first video or
            // sound, and the window freezes black (crates/mm-core/src/app/media_plugins.rs, #797)
            let media_off: Vec<&str> = if cfg!(target_os = "linux") {
                mm_core::media_plugins::missing_packages(
                    |k| std::env::var(k).ok(),
                    |p| std::path::Path::new(p).exists(),
                )
            } else {
                Vec::new()
            };
            let mut script = init_script();
            if !media_off.is_empty() {
                owner
                    .0
                    .get()
                    .diag(&format!("media: no {} for WebKit, videos and sounds are off", media_off.join(", ")));
                script.push('\n');
                script.push_str(&mm_core::media_plugins::page_script(&media_off));
            }
            window::open(
                app,
                owner,
                window::Open {
                    user_data,
                    area,
                    first_run,
                    quiet: std::env::var_os("MM_QUIET").is_some() || mm_core::tray::started_hidden(&argv),
                    login_allowed: mm_core::tray::login_item_allowed(
                        cfg!(windows),
                        !cfg!(debug_assertions),
                        portable.is_some(),
                        jailed,
                    ),
                    init_script: script,
                    media_off: !media_off.is_empty(),
                    // WebView2 keeps its cache beside the data too, not in %LOCALAPPDATA%
                    // or the app's own folder when WebView2's default one kept refusing (src/own_webview.rs)
                    webview_data: match portable {
                        Some(_) => Some(user_data_for_webview.join("webview")),
                        None => own_webview::data_folder(&app.config().identifier),
                    },
                },
            )?;
            Ok(())
        })
        .build(context)
        .expect("the Tauri shell failed to build")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => {
                // the person quit for real: a fetched version installs on the way out
                if app.try_state::<std::sync::Arc<window::Shell>>().is_some_and(|s| s.is_quitting()) {
                    update::at_quit(app);
                }
                if let Some(owner) = app.try_state::<Owner>() {
                    owner.0.stop();
                }
            }
            // macOS hands a d2mm:// link or an opened preset to the running copy as an event, never
            // as a command line, so it takes the road a second start's arguments take
            // (src/command_line.rs's lock and the single-instance plugin cannot see it at all).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                let args: Vec<String> = urls
                    .iter()
                    .filter_map(|url| match url.scheme() {
                        "d2mm" => Some(url.to_string()),
                        "file" => url.to_file_path().ok().map(|p| p.to_string_lossy().into_owned()),
                        _ => None,
                    })
                    .collect();
                if !args.is_empty() {
                    // an opened event arrives inside the loop's own dispatch: the window is raised
                    // on the next turn, not from here (src/window.rs, report 4AAZQH)
                    window::defer_window_work(app, move |app| {
                        window::Shell::show(app);
                        match app.try_state::<Owner>() {
                            // shaped as a command line, whose first word is the program and never a link
                            Some(owner) => {
                                owner.0.second(std::iter::once(String::from("dota2-mod-manager")).chain(args).collect())
                            }
                            // A file the app is started by arrives before setup has made the owner (a
                            // link arrives after); setup hands it over once the owner exists.
                            None => OPENED_EARLY.lock().unwrap_or_else(|e| e.into_inner()).extend(args),
                        }
                    });
                }
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::ipc::{InvokeResponseBody, IpcResponse};

    #[test]
    fn every_webview_switch_is_dropped_and_nothing_else() {
        for name in [
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "webview2_browser_executable_folder",
            "WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER",
        ] {
            assert!(webview_switch(std::ffi::OsStr::new(name)), "{name}");
        }
        for name in ["PATH", "MM_SHOT", "XWEBVIEW2_X", "WEBVIEW2"] {
            assert!(!webview_switch(std::ffi::OsStr::new(name)), "{name}");
        }
    }

    fn body(a: Answer) -> InvokeResponseBody {
        answer(a).unwrap().body().unwrap()
    }

    #[test]
    fn bytes_alone_go_back_raw_and_the_rest_as_written() {
        assert!(
            matches!(body(Answer::Bytes(r#"{"$b64":"AQID"}"#.into())), InvokeResponseBody::Raw(ref b) if b == &[1, 2, 3])
        );
        let nested = body(Answer::Bytes(r#"{"ok":true,"data":{"$b64":"AQID"}}"#.into()));
        assert!(
            matches!(nested, InvokeResponseBody::Json(ref s) if s == r#"{"$mmb":{"ok":true,"data":{"$b64":"AQID"}}}"#)
        );
        assert!(matches!(body(Answer::Json("[1,2]".into())), InvokeResponseBody::Json(ref s) if s == "[1,2]"));
        assert!(answer(Answer::Bytes(r#"{"$b64":"not base64!"}"#.into())).is_err());
    }

    /// Report WJFD9P's fix as behaviour: past MAX_BLOCKING_THREADS busy calls the pool queues the
    /// next one instead of asking the system for another thread — tokio's default bound is 512,
    /// and the ask is what Windows refused.
    #[test]
    fn the_blocking_pool_queues_instead_of_growing_past_its_bound() {
        let rt = build_runtime();
        let park = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        for _ in 0..MAX_BLOCKING_THREADS {
            let park = Arc::clone(&park);
            rt.spawn_blocking(move || {
                let (done, cv) = &*park;
                let mut done = done.lock().unwrap_or_else(|e| e.into_inner());
                while !*done {
                    done = cv.wait(done).unwrap_or_else(|e| e.into_inner());
                }
            });
        }
        // let the pool fill: every thread started from here would be one past the bound
        std::thread::sleep(std::time::Duration::from_millis(500));
        let (tx, rx) = std::sync::mpsc::channel();
        rt.spawn_blocking(move || {
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(std::time::Duration::from_millis(500)).is_err(), "the pool grew past its bound");
        let (done, cv) = &*park;
        *done.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cv.notify_all();
        assert!(
            rx.recv_timeout(std::time::Duration::from_secs(60)).is_ok(),
            "a queued call never ran after the pool drained"
        );
    }

    /// The wrapper keeps the ordinary road ordinary: the work runs on the pool and its answer
    /// comes back through the await.
    #[test]
    fn an_ipc_call_still_runs_and_answers() {
        let got = tauri::async_runtime::block_on(async { spawn_ipc(|| 41 + 1).unwrap().await.unwrap() });
        assert_eq!(got, 42);
    }

    /// The class's guard: no shipped file of this crate starts an unnamed thread. The name is what
    /// the watchdog's line shows when a thread holds the owner's core for long (mm-core
    /// owner/core_watch.rs), and the lines reports sent in read "on thread unnamed".
    #[test]
    fn no_shell_file_starts_an_unnamed_thread() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            // tests may spawn as they like; shipped code goes through spawn_named. What ships is
            // what stands before the file's first test gate, #[cfg(test)] or #[cfg(all(test, ..))]
            let gate = ["#[cfg(test)]", "#[cfg(all(test"].iter().filter_map(|m| text.find(m)).min();
            let shipped = gate.map_or(text.as_str(), |i| &text[..i]);
            checked += 1;
            assert!(!shipped.contains("thread::spawn"), "{} starts an unnamed thread", p.display());
        }
        assert!(checked > 10, "the walk found {checked} files, not the crate's sources");
    }
}
