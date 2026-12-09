//! A start that fails says so. The packaged exe has no console (windows_subsystem), so a panic
//! on the main thread before the window is up (the shell failing to build, WebView2 refusing
//! to start) used to look like a white flash and nothing: people in Discord could only say
//! "it does not open". Now the reason goes to a file and, on Windows, into a plain message box
//! (user32's MessageBoxW, which every Windows has; comctl32 is delay-loaded, see build.rs).

use std::path::PathBuf;

/// The file a failed start writes, beside the system's temporary files: the data folder may be
/// the thing that failed, and a portable copy's folder may be read-only.
pub fn report_path() -> PathBuf {
    std::env::temp_dir().join("Dota 2 Mod Manager - start failed.txt")
}

/// What the person reads: both languages, since the UI language comes from settings that may
/// not have loaded. `engine` is whether the system's WebView engine is installed
/// (webview_runtime::system::engine_present): when it is, this is a start refusal (Windows logon,
/// an update of WebView2 in progress), and "install WebView2" would send the person in circles
/// reinstalling what they already have.
pub fn text(reason: &str, file: &std::path::Path, engine: bool) -> String {
    // the window is a WebView2 page: without the runtime nothing else can help
    let webview = if !needs_webview(reason) {
        String::new()
    } else if engine {
        "Microsoft Edge WebView2 установлен, но не запустился; приложение пробовало снова около минуты. \
         Обычно это проходит само: попробуй запустить ещё раз через минуту.\n\
         Microsoft Edge WebView2 is installed but did not start; the app kept trying for about a minute. \
         This usually passes on its own: try starting it again in a minute.\n\n"
            .to_string()
    } else {
        format!(
            "Нужен Microsoft Edge WebView2, установи его отсюда:\n\
             Install Microsoft Edge WebView2 from here:\n{WEBVIEW2}\n\n"
        )
    };
    let discord = if needs_webview(reason) && engine {
        "Пришли этот текст или файл в наш Discord, если позже оно тоже не запускается.\n\
         Send this text or the file to our Discord if it does not start later either."
    } else {
        "Если переустановка не помогает, пришли этот текст или файл в наш Discord.\n\
         If reinstalling does not help, send this text or the file to our Discord."
    };
    format!(
        "Dota 2 Mod Manager не запустился.\nDota 2 Mod Manager could not start.\n\n{reason}\n\n{webview}{discord}\n\n{}{}",
        file.display(),
        if needs_webview(reason) && !engine {
            "\n\nОткрыть страницу загрузки? / Open the download page now?"
        } else {
            ""
        }
    )
}

/// A start Windows made at logon (the tray's `--background`): it must not put a box on a desktop
/// nobody is at, and it goes quietly instead.
fn hidden_start() -> bool {
    mm_core::tray::started_hidden(&std::env::args().collect::<Vec<_>>())
}

/// Whether the start failed for want of the WebView2 runtime (wry's "Could not find the webview
/// runtime", or WebView2 refusing to start). The portable exe has no installer to put it in, so
/// the box then offers Microsoft's download page.
fn needs_webview(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    reason.contains("webview") || reason.contains("webkit")
}

/// Microsoft's Evergreen bootstrapper for the WebView2 runtime.
pub(crate) const WEBVIEW2: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// The panic's message, whichever way it was raised.
fn reason(info: &std::panic::PanicHookInfo) -> String {
    let msg = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into());
    match info.location() {
        Some(l) => format!("{msg}\n({}:{})", l.file(), l.line()),
        None => msg,
    }
}

/// Installed first thing in main. Only the main thread's panics: a worker's panic does not end
/// the app, and a box for it would be noise.
pub fn install() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        if std::thread::current().name() != Some("main") {
            return;
        }
        let reason = reason(info);
        let file = report_path();
        let engine = webview_runtime::system::engine_present();
        let body = text(&reason, &file, engine);
        let _ = std::fs::write(&file, &body);
        // WebView2 still held by the copy before, updating itself, or the session still coming up
        // at logon: quiet starts again, each waiting longer (src/own_webview.rs). The incident's
        // one crash record is the last try's, so this one leaves none behind.
        if crate::own_webview::retry_after_failure(&reason) {
            mm_core::crash_log::skip_next();
            return;
        }
        // the last try of a quiet chain: its crash record lists every code the incident saw
        crate::own_webview::annotate_incident(&reason);
        // a start made at logon shows nothing: it goes quietly and the crash record stays
        if hidden_start() {
            return;
        }
        // our own WebView first (src/own_webview.rs); this box with Microsoft's link when ours is
        // already in use, was refused at this start, or could not be installed - and the link
        // only while the system's engine is really missing
        if needs_webview(&reason) && crate::own_webview::after_failure() {
            return;
        }
        show(&body, needs_webview(&reason) && !engine);
    }));
}

/// The box; with `offer_webview` it asks Yes/No, and Yes opens the WebView2 download page in the
/// default browser (the shell's own open, since no Tauri app exists to ask).
#[cfg(windows)]
fn show(body: &str, offer_webview: bool) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, SW_SHOWNORMAL,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(body), wide("Dota 2 Mod Manager"));
    let buttons = if offer_webview { MB_YESNO } else { MB_OK };
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            buttons | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    if offer_webview && answer == IDYES {
        let (verb, url) = (wide("open"), wide(WEBVIEW2));
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

#[cfg(not(windows))]
fn show(_body: &str, _offer_webview: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_start_names_the_reason_and_the_file_in_both_languages() {
        let file = report_path();
        let t = text("the Tauri shell failed to build: WebView2 not found", &file, false);
        assert!(t.contains("не запустился") && t.contains("could not start"));
        assert!(t.contains("WebView2 not found"));
        assert!(t.contains(&file.display().to_string()));
        assert!(t.contains(WEBVIEW2), "a missing WebView2 says where to get it");
        assert!(!text("index out of bounds", &file, false).contains(WEBVIEW2));
        assert!(t.contains("Open the download page now?"), "and offers to open it");
        assert!(!text("index out of bounds", &file, false).contains("download page"));
    }

    #[test]
    fn an_engine_that_is_there_is_never_sent_to_be_installed() {
        let file = report_path();
        let t = text("failed to create webview: WebView2 error: HRESULT 0x80070005", &file, true);
        assert!(!t.contains(WEBVIEW2), "the engine is installed: no download link");
        assert!(!t.contains("download page"));
        assert!(t.contains("установлен, но не запустился") && t.contains("is installed but did not start"));
        assert!(t.contains("попробуй запустить ещё раз") && t.contains("try starting it again"), "retry later");
    }

    #[test]
    fn a_failure_without_a_webview_says_nothing_about_engines() {
        let file = report_path();
        for engine in [false, true] {
            let t = text("index out of bounds", &file, engine);
            assert!(!t.contains(WEBVIEW2) && !t.contains("did not start") && !t.contains("установлен"));
        }
    }
}
