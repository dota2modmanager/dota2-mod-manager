//! A start that fails says so. The program has no console on Windows, so a panic before the window
//! is up, or a graphics card GPUI cannot draw with, would look like nothing at all: the person
//! clicks and no window comes. The reason goes into a file and a system message box. The same for a
//! panic of the window's thread later on, which closes the window. One of those is not the app's
//! doing and a new start cures it: the graphics driver went away under the window (an update of it,
//! a hang, a laptop changing cards) and GPUI gave up on it. The app then opens again by itself.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// The window came up: what goes wrong from now on is not a failed start.
static STARTED: AtomicBool = AtomicBool::new(false);
/// Nobody to read a box: a start Windows makes at sign-in, a command line run.
static QUIET: AtomicBool = AtomicBool::new(false);

/// Beside the system's temporary files: the data folder may be the thing that failed, and a
/// portable copy's folder may be read-only.
fn report_path() -> PathBuf {
    std::env::temp_dir().join("Dota 2 Mod Manager - start failed.txt")
}

/// In both languages: the interface's comes from settings that may not have been read.
fn text(reason: &str, started: bool, file: &Path) -> String {
    let head = if started {
        "Dota 2 Mod Manager закрылся из-за ошибки. Запусти его ещё раз.\nDota 2 Mod Manager closed because of an error. Start it again."
    } else {
        "Dota 2 Mod Manager не запустился.\nDota 2 Mod Manager could not start."
    };
    // the first time the app comes back without a word: said here, it was not the last
    let graphics = if (!started && about_graphics(reason)) || device_lost(reason) {
        "Похоже, дело в видеокарте: обнови её драйвер и перезагрузи компьютер.\n\
         This looks like the graphics card: update its driver and restart the computer.\n\n"
    } else {
        ""
    };
    format!(
        "{head}\n\n{reason}\n\n{graphics}\
         Если не помогает, пришли этот текст или файл в наш Discord.\n\
         If it keeps happening, send this text or the file to our Discord.\n\n{}",
        file.display()
    )
}

/// Whether the reason names what draws the window: Direct3D on Windows, Vulkan or GL on Linux,
/// Metal on macOS.
fn about_graphics(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    ["directx", "direct3d", "d3d11", "dxgi", "directcomposition", "gpu", "vulkan", "adapter", "metal"].iter().any(|w| reason.contains(w))
}

/// GPUI's words when the graphics driver went away and did not come back
/// (gpui_platform_windows, events.rs).
fn device_lost(reason: &str) -> bool {
    reason.starts_with("Device lost: ")
}

/// A driver that keeps going away must not have the app open and close for ever: some people's went
/// five times in a row.
const BETWEEN_REOPENS: Duration = Duration::from_secs(10 * 60);

/// Whether the app may open again by itself, by when it last did. A clock set back counts as long
/// ago, else it would hold the app down until the clock caught up.
fn may_reopen(last: Option<SystemTime>, now: SystemTime) -> bool {
    last.is_none_or(|last| now.duration_since(last).map_or(true, |since| since >= BETWEEN_REOPENS))
}

/// What the new copy is started with: the jail of a test run, and the tray if the window was there.
/// Not a link or a preset file: that was done already.
fn reopen_args(argv: &[String], hidden: bool) -> Vec<String> {
    let jail = argv.iter().skip(1).filter(|a| a.starts_with("--write-jail=")).cloned();
    jail.chain(hidden.then(|| mm_core::tray::BACKGROUND_ARG.to_string())).collect()
}

/// Starts the app again in place of this one, which ends by `leave`. Comes back if it may not or cannot.
fn reopen(leave: fn()) {
    let mark = std::env::temp_dir().join("Dota 2 Mod Manager - reopened.txt");
    let last = std::fs::metadata(&mark).and_then(|m| m.modified()).ok();
    // without the mark nothing would stop the next one
    if !may_reopen(last, SystemTime::now()) || !mm_core::write_jail::inside(&mark) || std::fs::write(&mark, "").is_err() {
        return;
    }
    let argv: Vec<String> = std::env::args().collect();
    let Ok(exe) = std::env::current_exe() else { return };
    if std::process::Command::new(exe).args(reopen_args(&argv, !crate::tray::on_screen())).spawn().is_ok() {
        // at once: the new copy waits five seconds for this one's lock (single.rs)
        leave();
    }
}

/// The graphics driver fell inside this process (crash_log.rs): the app opens again, as it does when
/// the driver goes away. Runs on the thread that fell.
pub fn driver_fell() {
    if STARTED.load(Ordering::Relaxed) && !QUIET.load(Ordering::Relaxed) {
        // without the goodbyes of `exit`: they wait for a driver that is in pieces
        reopen(crate::crash_context::end_now);
    }
}

fn reason_of(info: &std::panic::PanicHookInfo) -> String {
    let payload = info.payload();
    let said = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned());
    let said = said.unwrap_or_else(|| "panic".into());
    match info.location() {
        Some(at) => format!("{said}\n({}:{})", at.file(), at.line()),
        None => said,
    }
}

/// Installed after mm-core's crash_log, so the crash is on disk before the box waits for an answer.
/// Only the main thread's panics: a worker's does not end the app.
pub fn install(quiet: bool) {
    QUIET.store(quiet, Ordering::Relaxed);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        if std::thread::current().name() == Some("main") {
            let reason = reason_of(info);
            if STARTED.load(Ordering::Relaxed) && !quiet && device_lost(&reason) {
                reopen(|| std::process::exit(1));
            }
            say(&reason);
        }
    }));
}

/// The window is up.
pub fn started() {
    STARTED.store(true, Ordering::Relaxed);
}

/// No window came, without a panic: says why and ends the program.
pub fn fail(reason: &str) -> ! {
    log::error!("{reason}");
    say(reason);
    std::process::exit(1);
}

fn say(reason: &str) {
    let file = report_path();
    let body = text(reason, STARTED.load(Ordering::Relaxed), &file);
    // a run held to a jail writes nothing outside it
    if mm_core::write_jail::inside(&file) {
        let _ = std::fs::write(&file, &body);
    }
    if !QUIET.load(Ordering::Relaxed) {
        crate::system::message_box(&body, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_start_names_the_reason_and_the_file_in_both_languages() {
        let t = text("index out of bounds", false, Path::new("/tmp/failed.txt"));
        assert!(t.contains("не запустился") && t.contains("could not start"));
        assert!(t.contains("index out of bounds") && t.contains("/tmp/failed.txt"));
        assert!(!t.contains("graphics card"));
    }

    #[test]
    fn a_window_that_cannot_be_drawn_sends_to_the_driver() {
        let t = text("Creating DirectX devices: No suitable adapter", false, Path::new("f"));
        assert!(t.contains("драйвер") && t.contains("driver"));
    }

    #[test]
    fn a_window_that_was_up_is_not_said_to_have_failed_to_start() {
        let t = text("GPU device lost", true, Path::new("f"));
        assert!(t.contains("закрылся из-за ошибки") && !t.contains("не запустился") && !t.contains("driver"));
    }

    #[test]
    fn a_lost_card_reopens_the_app_once_and_then_names_the_driver() {
        let now = SystemTime::now();
        assert!(may_reopen(None, now));
        assert!(!may_reopen(Some(now - Duration::from_secs(60)), now));
        assert!(may_reopen(Some(now - BETWEEN_REOPENS), now));
        assert!(may_reopen(Some(now + Duration::from_secs(3600)), now));
        let reason = "Device lost: Failed to recover from lost DirectX device after multiple attempts";
        assert!(device_lost(reason) && text(reason, true, Path::new("f")).contains("driver"));
    }

    #[test]
    fn the_new_copy_keeps_the_jail_and_the_tray_but_not_the_link() {
        let argv = ["app.exe", "--write-jail=C:/sandbox", "d2mm://mod/1"].map(String::from);
        assert_eq!(reopen_args(&argv, false), ["--write-jail=C:/sandbox"]);
        assert_eq!(reopen_args(&argv, true), ["--write-jail=C:/sandbox", mm_core::tray::BACKGROUND_ARG]);
    }
}
