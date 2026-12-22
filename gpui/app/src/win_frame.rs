//! What GPUI leaves out of a window that draws its own bar on Windows: `start_window_move` does
//! nothing there and `zoom_window` only ever maximizes. Both are asked of Windows itself, with the
//! commands of the window's system menu, so snapping to the edges works as in any other window.

use std::ffi::c_void;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MAXIMIZE: usize = 0xF030;
const SC_RESTORE: usize = 0xF120;
/// SC_MOVE with HTCAPTION: a move by the mouse that is already down.
const SC_DRAG: usize = 0xF012;

#[link(name = "user32")]
unsafe extern "system" {
    fn ReleaseCapture() -> i32;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
}

fn command(window: &Window, what: usize) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    // SAFETY: the handle is this process's own live window; the message is posted, so Windows runs
    // it after GPUI has let go of the window's state
    unsafe { PostMessageW(h.hwnd.get() as *mut c_void, WM_SYSCOMMAND, what, 0) };
}

pub fn drag(window: &Window) {
    // SAFETY: takes nothing; a window that holds no capture is left as it is
    unsafe { ReleaseCapture() };
    command(window, SC_DRAG);
}

pub fn toggle_maximized(window: &Window) {
    command(window, if window.is_maximized() { SC_RESTORE } else { SC_MAXIMIZE });
}
