//! Finding the Dota window, checking idle time, and bringing Dota to the foreground safely.

use std::sync::Once;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindow, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, SetForegroundWindow, SetProcessDPIAware, GW_OWNER,
};

use super::super::guard::{check_interrupted, sleep_checked};
use super::elapsed_idle_seconds;
use super::input::send_alt_tap;

static DPI_ONCE: Once = Once::new();

struct SnapshotHandle(HANDLE);

impl Drop for SnapshotHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid non-null Toolhelp snapshot handle returned by CreateToolhelp32Snapshot.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub fn ensure_dpi_aware() {
    DPI_ONCE.call_once(|| {
        // SAFETY: process-wide DPI awareness flag; idempotent and requires no handles.
        unsafe {
            SetProcessDPIAware();
        }
    });
}

/// Seconds since the last mouse or keyboard input on this computer.
pub fn idle_seconds() -> Result<i64, String> {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is initialized with its exact byte size as GetLastInputInfo requires.
    let ok = unsafe { GetLastInputInfo(&mut info) };
    if ok == 0 {
        return Err("bench: GetLastInputInfo failed".into());
    }
    // SAFETY: GetTickCount takes no arguments and has no preconditions.
    let now = unsafe { GetTickCount() };
    Ok(elapsed_idle_seconds(now, info.dwTime))
}

fn dota_pids() -> Result<Vec<u32>, String> {
    // SAFETY: taking a read-only process snapshot; wrapped immediately in SnapshotHandle so it is always closed.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err("bench: CreateToolhelp32Snapshot failed".into());
    }
    let snap = SnapshotHandle(raw);
    let mut entry: PROCESSENTRY32W = unsafe {
        // SAFETY: POD struct whose size field is set before passing to Process32FirstW.
        std::mem::zeroed()
    };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut pids = Vec::new();
    // SAFETY: `snap.0` is valid and `entry.dwSize` is initialized.
    let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) } != 0;
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("dota2.exe") {
            pids.push(entry.th32ProcessID);
        }
        // SAFETY: continuing iteration on the same valid snapshot handle and entry buffer.
        ok = unsafe { Process32NextW(snap.0, &mut entry) } != 0;
    }
    Ok(pids)
}

fn find_main_window(pids: &[u32]) -> Option<HWND> {
    struct Search<'a> {
        pids: &'a [u32],
        found: HWND,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `Search` on the caller's stack for the duration of EnumWindows.
        let search = unsafe { &mut *(lparam as *mut Search<'_>) };
        let mut pid = 0u32;
        // SAFETY: querying properties of an enumerated window handle; closed windows safely return 0.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if search.pids.contains(&pid)
                && IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null()
            {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }

    let mut search = Search {
        pids,
        found: std::ptr::null_mut(),
    };
    // SAFETY: `enum_proc` runs synchronously during EnumWindows while `search` is alive.
    unsafe {
        EnumWindows(Some(enum_proc), &mut search as *mut Search<'_> as LPARAM);
    }
    (!search.found.is_null()).then_some(search.found)
}

pub fn is_foreground(hwnd: HWND) -> bool {
    // SAFETY: GetForegroundWindow takes no arguments and returns a handle or null.
    unsafe { GetForegroundWindow() == hwnd }
}

/// Bring Dota's main window to the foreground, wait `wait_ms`, and verify it is actually in front.
/// Refuses to proceed if another window stayed in front, so nothing clicks or types into a person's window.
pub fn focus_dota(wait_ms: u64) -> Result<(HWND, RECT), String> {
    check_interrupted()?;
    ensure_dpi_aware();
    let pids = dota_pids()?;
    if pids.is_empty() {
        return Err("bench: no dota".into());
    }
    let hwnd = find_main_window(&pids).ok_or_else(|| "bench: dota is not in front".to_string())?;
    // Windows hands the front only to the window that last had input; an Alt tap counts as input,
    // so Dota can come forward while somebody else's window is in front (checked below).
    if !is_foreground(hwnd) {
        send_alt_tap()?;
    }
    // SAFETY: `hwnd` is a top-level window discovered for dota2.exe.
    unsafe {
        SetForegroundWindow(hwnd);
    }
    sleep_checked(wait_ms)?;
    // Never click, press or take a picture into another window: somebody may be using the computer.
    if !is_foreground(hwnd) {
        return Err("bench: dota is not in front".into());
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `rect` is a valid mutable RECT on the stack.
    let ok = unsafe { GetWindowRect(hwnd, &mut rect) };
    if ok == 0 {
        return Err("bench: GetWindowRect failed".into());
    }
    Ok((hwnd, rect))
}
