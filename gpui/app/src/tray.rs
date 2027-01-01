//! The app beside the game (src/tray.ts, src/background.ts): with `runInBackground` on (the
//! default) closing the window hides it in the tray, the tray icon opens, plays or quits, and
//! Windows starts the app at sign-in with `--background`, window hidden. The rules (what is on,
//! what the first close says) are mm-core's `app::tray`; this is the icon, the menu, the sign-in
//! line and the window's hiding, which only Windows has. Elsewhere closing quits, as before.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, Context, Entity, Window};
use mm_core::tray as rules;
use serde_json::Value;

use crate::Shell;

/// What the icon's menu asked for.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Play,
    Quit,
}

/// The app is leaving: a close after this really closes.
static QUITTING: AtomicBool = AtomicBool::new(false);
/// The first-hide hint was said (settings.json `trayHintSeen`).
static HINT_SEEN: AtomicBool = AtomicBool::new(false);
/// The setting as the window last read it.
static IN_BACKGROUND: AtomicBool = AtomicBool::new(true);

/// Started by Windows at sign-in, or by hand with the same argument.
pub fn started_hidden() -> bool {
    cfg!(windows) && rules::started_hidden(&std::env::args().collect::<Vec<_>>())
}

/// Whether the file's settings ask for the tray (read before the window exists).
pub fn wanted_in(settings: &Value) -> bool {
    cfg!(windows) && rules::in_background(settings)
}

/// An installed copy: the installer leaves its uninstaller beside the program
/// (%LOCALAPPDATA%\Programs\dota2-mod-manager), and a portable copy or a cargo build has none.
#[cfg(any(windows, test))]
fn looks_installed(exe: &std::path::Path) -> bool {
    !mm_core::update_install::built_by_cargo(exe) && exe.with_file_name(mm_core::portable_update::UNINSTALLER).is_file()
}

/// The app is leaving for good, whatever the setting says of closing its window.
pub fn quit(cx: &mut App) {
    QUITTING.store(true, Ordering::Relaxed);
    cx.quit();
}

/// Whether the window is on screen; one minimised is, its owner comes back to it. Only Windows
/// hides it.
pub fn on_screen() -> bool {
    #[cfg(windows)]
    return imp::on_screen();
    #[cfg(not(windows))]
    true
}

/// On the screen and not down in the taskbar, as far as the system says.
pub fn seen() -> bool {
    #[cfg(windows)]
    return imp::seen();
    #[cfg(not(windows))]
    true
}

/// The window in front of the others: up from the taskbar, out of the tray.
pub fn bring_forward(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    imp::show(window, cx);
    #[cfg(not(windows))]
    {
        cx.activate(true);
        window.activate_window();
    }
}

/// The window's settings were read: the icon and the sign-in line follow them.
pub fn settings_read(settings: &Value) {
    let on = rules::in_background(settings);
    IN_BACKGROUND.store(on, Ordering::Relaxed);
    HINT_SEEN.store(mm_core::js::truthy(settings.get("trayHintSeen").unwrap_or(&Value::Null)), Ordering::Relaxed);
    #[cfg(windows)]
    imp::sync(on);
}

/// Hooks the window to the tray: its close, and what the menu asks.
pub fn attach(shell: &Entity<Shell>, window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    {
        imp::remember(window);
        let weak = shell.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |shell, cx| !shell.close_to_tray(window, cx)).unwrap_or(true)
        });
        rest_when_hidden(shell, window, cx);
        let shell = shell.clone();
        let mut actions = imp::actions();
        window
            .spawn(cx, async move |cx| {
                use futures::StreamExt;
                while let Some(action) = actions.next().await {
                    let shell = shell.clone();
                    let _ = cx.update(|window, cx| act(action, &shell, window, cx));
                }
            })
            .detach();
        // a start with no icon to bring it back must not leave the window hidden for good
        if started_hidden() && !imp::sync(IN_BACKGROUND.load(Ordering::Relaxed)) {
            imp::show(window, cx);
        }
    }
    #[cfg(not(windows))]
    let _ = (shell, window, cx);
}

/// How often the window is looked at, and for how many looks it has to be gone: whoever closed it
/// by mistake has it back as it was.
#[cfg(windows)]
const LOOK: std::time::Duration = std::time::Duration::from_secs(15);
#[cfg(windows)]
const GONE_FOR: u32 = 2;

/// Out of sight the app lets go of what it can read again (mm-core owner_rest.rs), once each time:
/// in the tray, minimised, or left behind a running Dota, which has more use for the memory. Behind
/// the game the window may still show on a second monitor, so there it keeps its pictures.
#[cfg(windows)]
fn rest_when_hidden(shell: &Entity<Shell>, window: &mut Window, cx: &mut App) {
    let shell = shell.downgrade();
    window
        .spawn(cx, async move |cx| {
            let (mut gone, mut rested) = (0, false);
            loop {
                cx.background_executor().timer(LOOK).await;
                let seen = imp::seen();
                let behind = shell.update_in(cx, |shell, window, _| shell.dota_running && !window.is_window_active());
                let Ok(behind) = behind else { return };
                if seen && !behind {
                    (gone, rested) = (0, false);
                    continue;
                }
                gone += 1;
                if rested || gone < GONE_FOR {
                    continue;
                }
                let Ok(backend) = shell.update_in(cx, |shell, window, cx| {
                    if !seen {
                        crate::previews::let_go_all(&mut shell.previews.slots, window, cx);
                    }
                    shell.backend.clone()
                }) else {
                    return;
                };
                rested = cx.background_executor().spawn(async move { mm_core::owner_rest::rest(&backend.owner()) }).await;
            }
        })
        .detach();
}

#[cfg(windows)]
fn act(action: Action, shell: &Entity<Shell>, window: &mut Window, cx: &mut App) {
    match action {
        Action::Open => imp::show(window, cx),
        Action::Play => shell.update(cx, |shell, cx| shell.launch_game(cx)),
        Action::Quit => quit(cx),
    }
}

impl Shell {
    /// The window's close: hides it in the tray while the setting is on. False: let it close.
    pub fn close_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        #[cfg(windows)]
        {
            let seen = HINT_SEEN.load(Ordering::Relaxed);
            let state = rules::TrayKeeper { icon: imp::has_icon(), quitting: QUITTING.load(Ordering::Relaxed) };
            let settings = serde_json::json!({ "runInBackground": IN_BACKGROUND.load(Ordering::Relaxed), "trayHintSeen": seen });
            if state.icon && matches!(state.close(&settings), rules::Close::Hide { .. }) {
                imp::hide(window);
                if !seen {
                    HINT_SEEN.store(true, Ordering::Relaxed);
                    imp::hint(&rules::hint());
                    self.call("settings:set", vec![serde_json::json!("trayHintSeen"), serde_json::json!(true)], cx, |_, _, _| {});
                }
                return true;
            }
        }
        let _ = (window, cx);
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    use futures::channel::mpsc;
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::{rules, Action};

    type Hwnd = *mut c_void;

    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_REMOVE: u32 = WM_APP + 2;
    const WM_HINT: u32 = WM_APP + 3;
    const WM_LBUTTONUP: isize = 0x0202;
    const WM_RBUTTONUP: isize = 0x0205;
    const NIM_ADD: u32 = 0;
    const NIM_MODIFY: u32 = 1;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const NIF_INFO: u32 = 0x10;
    const NIIF_INFO: u32 = 1;
    const MF_SEPARATOR: u32 = 0x800;
    const TPM_RIGHTBUTTON: u32 = 2;
    const TPM_RETURNCMD: u32 = 0x100;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const HWND_MESSAGE: isize = -3;

    #[repr(C)]
    struct WndClass {
        size: u32,
        style: u32,
        proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu: *const u16,
        class: *const u16,
        icon_small: *mut c_void,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: [i32; 2],
        private: u32,
    }

    #[repr(C)]
    struct NotifyIcon {
        size: u32,
        hwnd: Hwnd,
        id: u32,
        flags: u32,
        callback: u32,
        icon: *mut c_void,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        timeout: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u8; 16],
        balloon_icon: *mut c_void,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(c: *const WndClass) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> Hwnd;
        fn DefWindowProcW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, h: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(m: *const Msg) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
        fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
        fn PostQuitMessage(code: i32);
        fn DestroyWindow(h: Hwnd) -> i32;
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(menu: *mut c_void, flags: u32, x: i32, y: i32, reserved: i32, h: Hwnd, rect: *const c_void) -> i32;
        fn DestroyMenu(menu: *mut c_void) -> i32;
        fn GetCursorPos(p: *mut [i32; 2]) -> i32;
        fn SetForegroundWindow(h: Hwnd) -> i32;
        fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        fn IsIconic(h: Hwnd) -> i32;
        fn IsWindowVisible(h: Hwnd) -> i32;
        fn CreateIconFromResourceEx(bits: *const u8, size: u32, icon: i32, ver: u32, cx: i32, cy: i32, flags: u32) -> *mut c_void;
        fn DestroyIcon(i: *mut c_void) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(msg: u32, data: *const NotifyIcon) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(key: isize, sub: *const u16, res: u32, class: *const u16, opts: u32, sam: u32, sec: *const c_void, out: *mut isize, disp: *mut u32) -> i32;
        fn RegOpenKeyExW(key: isize, sub: *const u16, opts: u32, sam: u32, out: *mut isize) -> i32;
        fn RegSetValueExW(key: isize, name: *const u16, res: u32, kind: u32, data: *const u8, len: u32) -> i32;
        fn RegQueryValueExW(key: isize, name: *const u16, res: *mut u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// What the tray thread shares with the window's: where it reports, and the menu's words.
    struct Shared {
        tx: mpsc::UnboundedSender<Action>,
        labels: Mutex<[String; 3]>,
        hint: Mutex<String>,
    }
    static SHARED: OnceLock<Shared> = OnceLock::new();
    static RX: Mutex<Option<mpsc::UnboundedReceiver<Action>>> = Mutex::new(None);
    /// The icon's message window, 0 without an icon.
    static ICON: Mutex<isize> = Mutex::new(0);

    fn shared() -> &'static Shared {
        SHARED.get_or_init(|| {
            let (tx, rx) = mpsc::unbounded();
            *RX.lock().unwrap() = Some(rx);
            Shared { tx, labels: Mutex::new(Default::default()), hint: Mutex::new(String::new()) }
        })
    }

    /// The menu's actions, once: the window's task reads them.
    pub fn actions() -> mpsc::UnboundedReceiver<Action> {
        shared();
        RX.lock().unwrap().take().unwrap_or_else(|| mpsc::unbounded().1)
    }

    pub fn has_icon() -> bool {
        *ICON.lock().unwrap() != 0
    }

    /// The icon there while the setting is on and gone when it is off, the sign-in line the same.
    /// Answers whether the icon is there.
    pub fn sync(on: bool) -> bool {
        set_labels();
        let have = has_icon();
        if on && !have {
            make_icon();
        } else if !on && have {
            let h = std::mem::take(&mut *ICON.lock().unwrap());
            // SAFETY: a message to the icon's own window, which removes the icon and ends its thread
            unsafe { PostMessageW(h as Hwnd, WM_REMOVE, 0, 0) };
        }
        login_item(on);
        has_icon()
    }

    fn set_labels() {
        *shared().labels.lock().unwrap() = [crate::L!("Открыть"), crate::L!("Играть"), crate::L!("Выйти")];
    }

    pub fn hint(text: &str) {
        *shared().hint.lock().unwrap() = text.to_string();
        let h = *ICON.lock().unwrap();
        // SAFETY: a message to the icon's own window
        unsafe { PostMessageW(h as Hwnd, WM_HINT, 0, 0) };
    }

    fn make_icon() {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<isize>();
        let spawned = std::thread::Builder::new().name("tray".into()).spawn(move || run(ready_tx));
        if spawned.is_ok()
            && let Ok(h) = ready_rx.recv_timeout(std::time::Duration::from_secs(3))
        {
            *ICON.lock().unwrap() = h;
        }
    }

    /// The icon's PNG at 32 px, which `CreateIconFromResourceEx` takes as it is.
    fn icon_png() -> Option<Vec<u8>> {
        let src = image::load_from_memory(include_bytes!("../../../build/icon.png")).ok()?;
        let small = src.resize(32, 32, image::imageops::FilterType::Lanczos3);
        let mut out = std::io::Cursor::new(Vec::new());
        small.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }

    fn icon_data(hwnd: Hwnd, icon: *mut c_void, flags: u32) -> NotifyIcon {
        // SAFETY: a struct of integers and pointers, all zero is its empty state
        let mut n: NotifyIcon = unsafe { std::mem::zeroed() };
        n.size = size_of::<NotifyIcon>() as u32;
        n.hwnd = hwnd;
        n.id = 1;
        n.flags = flags;
        n.callback = WM_TRAY;
        n.icon = icon;
        n
    }

    fn put(dst: &mut [u16], text: &str) {
        let room = dst.len() - 1;
        for (d, c) in dst.iter_mut().zip(text.encode_utf16().take(room)) {
            *d = c;
        }
    }

    /// The tray thread: a window that only takes the icon's messages, and their loop.
    fn run(ready: std::sync::mpsc::Sender<isize>) {
        let class = wide("Dota2ModManagerTray");
        // SAFETY: plain Win32 calls on this thread's own window; every pointer outlives its call
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let c = WndClass {
                size: size_of::<WndClass>() as u32,
                style: 0,
                proc_,
                cls_extra: 0,
                wnd_extra: 0,
                instance: inst,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu: std::ptr::null(),
                class: class.as_ptr(),
                icon_small: std::ptr::null_mut(),
            };
            RegisterClassExW(&c);
            let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null_mut());
            if hwnd.is_null() {
                return;
            }
            let png = icon_png().unwrap_or_default();
            let icon = CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, 32, 32, 0);
            let mut n = icon_data(hwnd, icon, NIF_MESSAGE | NIF_ICON | NIF_TIP);
            put(&mut n.tip, rules::TITLE);
            if Shell_NotifyIconW(NIM_ADD, &n) == 0 {
                DestroyWindow(hwnd);
                return;
            }
            let _ = ready.send(hwnd as isize);
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !icon.is_null() {
                DestroyIcon(icon);
            }
        }
    }

    unsafe extern "system" fn proc_(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: called by Windows on the tray thread with its window
        unsafe {
            match msg {
                WM_TRAY => match lparam {
                    WM_LBUTTONUP => {
                        let _ = shared().tx.unbounded_send(Action::Open);
                    }
                    WM_RBUTTONUP => menu(hwnd),
                    _ => {}
                },
                WM_HINT => {
                    let mut n = icon_data(hwnd, std::ptr::null_mut(), NIF_INFO);
                    put(&mut n.info, &shared().hint.lock().unwrap());
                    put(&mut n.info_title, rules::TITLE);
                    n.info_flags = NIIF_INFO;
                    Shell_NotifyIconW(NIM_MODIFY, &n);
                }
                WM_REMOVE => {
                    Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd, std::ptr::null_mut(), 0));
                    DestroyWindow(hwnd);
                }
                0x0002 => PostQuitMessage(0), // WM_DESTROY
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        0
    }

    /// The right-click menu: open, play, a line, quit (src/tray.ts `fill`).
    unsafe fn menu(hwnd: Hwnd) {
        let labels = shared().labels.lock().unwrap().clone();
        // SAFETY: a popup menu made and destroyed here; the strings live through the calls
        unsafe {
            let m = CreatePopupMenu();
            AppendMenuW(m, 0, 1, wide(&labels[0]).as_ptr());
            AppendMenuW(m, 0, 2, wide(&labels[1]).as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(m, 0, 3, wide(&labels[2]).as_ptr());
            let mut at = [0i32; 2];
            GetCursorPos(&mut at);
            // the menu closes on a click elsewhere only when its owner is the foreground window
            SetForegroundWindow(hwnd);
            let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, at[0], at[1], 0, hwnd, std::ptr::null());
            PostMessageW(hwnd, 0, 0, 0);
            DestroyMenu(m);
            let action = match picked {
                1 => Action::Open,
                2 => Action::Play,
                3 => Action::Quit,
                _ => return,
            };
            let _ = shared().tx.unbounded_send(action);
        }
    }

    fn hwnd_of(window: &Window) -> Option<Hwnd> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get() as Hwnd),
            _ => None,
        }
    }

    /// The app's window, for a thread that only asks whether it shows; 0 before it is made.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);

    pub fn remember(window: &Window) {
        WINDOW.store(hwnd_of(window).map_or(0, |h| h as isize), Ordering::Relaxed);
    }

    pub fn on_screen() -> bool {
        let h = WINDOW.load(Ordering::Relaxed);
        // SAFETY: only reads a window's state; Windows answers no for a handle whose window is gone
        h == 0 || unsafe { IsWindowVisible(h as Hwnd) } != 0
    }

    /// On the screen and not down in the taskbar.
    pub fn seen() -> bool {
        let h = WINDOW.load(Ordering::Relaxed);
        // SAFETY: only reads a window's state, as above
        on_screen() && (h == 0 || unsafe { IsIconic(h as Hwnd) } == 0)
    }

    pub fn hide(window: &Window) {
        if let Some(h) = hwnd_of(window) {
            // SAFETY: this process's own live window
            unsafe { ShowWindow(h, SW_HIDE) };
        }
    }

    /// Back from the tray, or up from the taskbar. Once GPUI is done with the update it is asked in:
    /// both calls send the window messages before they return, and GPUI drops the ones that reach it
    /// in the middle of an update, so the window would come up not knowing it is the active one.
    pub fn show(window: &Window, cx: &mut gpui::App) {
        let Some(h) = hwnd_of(window) else { return };
        cx.spawn(async move |_| {
            // SAFETY: this process's own window; Windows refuses a handle whose window is gone
            unsafe {
                ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
                SetForegroundWindow(h);
            }
        })
        .detach();
    }

    // --- the sign-in line: HKCU\...\Run, the one the Electron app writes under the same name ---

    const HKCU: isize = 0x8000_0001_u32 as i32 as isize;
    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    const KEY_QUERY: u32 = 1;
    const KEY_SET: u32 = 2;
    const REG_SZ: u32 = 1;

    /// The value is a line like Electron's `"<exe>" --background`.
    pub fn run_line(exe: &std::path::Path) -> String {
        format!("\"{}\" {}", exe.display(), rules::BACKGROUND_ARG)
    }

    fn open(sub: &str, sam: u32, create: bool) -> Option<isize> {
        let mut key = 0isize;
        let s = wide(sub);
        // SAFETY: the out pointer is a local, the key closed by the caller
        let r = unsafe {
            if create {
                RegCreateKeyExW(HKCU, s.as_ptr(), 0, std::ptr::null(), 0, sam, std::ptr::null(), &mut key, std::ptr::null_mut())
            } else {
                RegOpenKeyExW(HKCU, s.as_ptr(), 0, sam, &mut key)
            }
        };
        (r == 0).then_some(key)
    }

    fn approved_bytes() -> Option<Vec<u8>> {
        let key = open(APPROVED, KEY_QUERY, false)?;
        let name = wide(rules::LOGIN_ITEM_NAME);
        let mut buf = [0u8; 64];
        let mut len = buf.len() as u32;
        // SAFETY: the buffer and its length are locals
        let r = unsafe { RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), buf.as_mut_ptr(), &mut len) };
        // SAFETY: the key was opened above
        unsafe { RegCloseKey(key) };
        (r == 0).then(|| buf[..len as usize].to_vec())
    }

    /// Windows starts the app at sign-in, or stops. Only an installed build, never a jailed run.
    /// The first call of a run only keeps the line (a person may have switched it off in Task
    /// Manager); a change made in Settings puts it back on.
    fn login_item(on: bool) {
        static LAST: Mutex<Option<bool>> = Mutex::new(None);
        let explicit = LAST.lock().unwrap().replace(on).is_some_and(|before| before != on);
        let Ok(exe) = std::env::current_exe() else { return };
        let jailed = !mm_core::write_jail::roots().is_empty();
        let portable = mm_core::portable_update::portable_dir().is_some();
        if !rules::login_item_allowed(true, super::looks_installed(&exe), portable, jailed) {
            return;
        }
        let name = wide(rules::LOGIN_ITEM_NAME);
        if on {
            if !explicit && rules::switched_off_in_windows(approved_bytes().as_deref()) {
                return;
            }
            if explicit && let Some(k) = open(APPROVED, KEY_SET, false) {
                // SAFETY: a key opened above and a value name that outlives the call
                unsafe {
                    RegDeleteValueW(k, name.as_ptr());
                    RegCloseKey(k);
                }
            }
            let Some(key) = open(RUN, KEY_SET, true) else { return };
            let line: Vec<u8> = wide(&run_line(&exe)).iter().flat_map(|u| u.to_le_bytes()).collect();
            // SAFETY: the data and its length are one buffer
            unsafe {
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, line.as_ptr(), line.len() as u32);
                RegCloseKey(key);
            }
        } else if let Some(key) = open(RUN, KEY_SET, false) {
            // SAFETY: a key opened above
            unsafe {
                RegDeleteValueW(key, name.as_ptr());
                RegCloseKey(key);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_run_line_quotes_the_exe_and_asks_for_the_tray() {
            let line = super::run_line(std::path::Path::new("C:\\Program Files\\Mod Manager\\mm.exe"));
            assert_eq!(line, "\"C:\\Program Files\\Mod Manager\\mm.exe\" --background");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_installed_when_its_uninstaller_is_beside_it() {
        let root = std::env::temp_dir().join(format!("mm-installed-{}", std::process::id()));
        for (dir, installed) in [("dota2-mod-manager", true), ("target", false)] {
            let dir = root.join(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let exe = dir.join("mm.exe");
            assert!(!looks_installed(&exe), "bare, as the portable copy is");
            std::fs::write(dir.join("uninstall.exe"), b"").unwrap();
            assert_eq!(looks_installed(&exe), installed);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_tray_is_asked_for_unless_turned_off() {
        assert_eq!(wanted_in(&serde_json::json!({})), cfg!(windows));
        assert!(!wanted_in(&serde_json::json!({ "runInBackground": false })));
    }
}
