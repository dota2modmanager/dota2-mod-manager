//! A start that fails says so. The program has no console on Windows, so a panic before the window
//! is up, or a graphics card GPUI cannot draw with, would look like nothing at all: the person
//! clicks and no window comes. The reason goes into a file and a system message box. The same for a
//! panic of the window's thread later on, which closes the window.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
    let graphics = if !started && about_graphics(reason) {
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
            say(&reason_of(info));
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
}
