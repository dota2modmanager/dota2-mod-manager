//! What the program says when it has no window to say it in: a system message box, and the lines of
//! the terminal it was started from.

/// A box with a text and OK, waited for. On Windows it is shown from a thread of its own: this one
/// may be in the middle of a panic inside a window's message, and a box here would keep running that
/// window's messages under it.
pub fn message_box(text: &str, error: bool) {
    #[cfg(windows)]
    {
        const MB_ICONERROR: u32 = 0x10;
        const MB_ICONINFORMATION: u32 = 0x40;
        const MB_SETFOREGROUND: u32 = 0x1_0000;
        const MB_TOPMOST: u32 = 0x4_0000;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
        }
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (text, title) = (wide(text), wide(crate::NAME));
        let kind = if error { MB_ICONERROR } else { MB_ICONINFORMATION } | MB_SETFOREGROUND | MB_TOPMOST;
        let shown = std::thread::Builder::new().name("message-box".into()).spawn(move || {
            // SAFETY: both strings end in a zero and live through the call, and there is no owner
            unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), kind) };
        });
        if let Ok(shown) = shown {
            let _ = shown.join();
        }
    }
    #[cfg(not(windows))]
    {
        let level = if error { rfd::MessageLevel::Error } else { rfd::MessageLevel::Info };
        rfd::MessageDialog::new().set_level(level).set_title(crate::NAME).set_description(text).show();
    }
}

/// A release build on Windows starts without a console: the one it was started from is taken, so
/// what it prints is seen there. Output already sent to a file or a pipe stays where it goes. Only
/// for a run that prints and ends: closing a console closes every program attached to it.
pub fn attach_console() {
    #[cfg(windows)]
    {
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        // SAFETY: takes a number; refused when there is no such console or this process has one
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}
