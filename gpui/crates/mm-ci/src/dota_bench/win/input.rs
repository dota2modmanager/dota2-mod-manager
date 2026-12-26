//! Keyboard, mouse and console input into the Dota window via `SendInput`.
//!
//! Pure scan-code and drag-coordinate helpers compile everywhere; the Win32 `SendInput` calls live
//! behind `#[cfg(windows)]` with RAII guards so no key or mouse button is ever left held down on
//! error, interruption or unwind.

/// Scan code for each key name `input.ps1` accepted.
pub fn key_scan_code(name: &str) -> Option<u16> {
    match name.to_ascii_lowercase().as_str() {
        "q" => Some(0x10),
        "w" => Some(0x11),
        "e" => Some(0x12),
        "r" => Some(0x13),
        "t" => Some(0x14),
        "i" => Some(0x17),
        "a" => Some(0x1E),
        "s" => Some(0x1F),
        "d" => Some(0x20),
        "f" => Some(0x21),
        "g" => Some(0x22),
        "z" => Some(0x2C),
        "x" => Some(0x2D),
        "c" => Some(0x2E),
        "v" => Some(0x2F),
        "b" => Some(0x30),
        "space" => Some(0x39),
        "esc" => Some(0x01),
        "f1" => Some(0x3B),
        _ => None,
    }
}

/// Parse `"x1,y1,x2,y2"` drag coordinates.
pub fn parse_drag_coords(coords: &str) -> Result<[i32; 4], String> {
    let vals: Vec<i32> = coords
        .split(',')
        .map(|s| s.trim().parse::<i32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| format!("bench: invalid drag coordinates \"{coords}\""))?;
    if vals.len() != 4 {
        return Err(format!("bench: invalid drag coordinates \"{coords}\""));
    }
    Ok([vals[0], vals[1], vals[2], vals[3]])
}

/// Intermediate drag position matching PowerShell's `a + [int]((b - a) * k / steps)`.
pub fn drag_step(a: i32, b: i32, k: i32, steps: i32) -> i32 {
    a + (f64::from((b - a) * k) / f64::from(steps)).round_ties_even() as i32
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
        MOUSE_EVENT_FLAGS, VK_MENU,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos;

    use super::super::super::guard::sleep_checked;
    use super::super::focus::{focus_dota, is_foreground};
    use super::{drag_step, key_scan_code, parse_drag_coords};

    const SCAN_ENTER: u16 = 0x1C;

    fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn mouse_input(flags: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_inputs(inputs: &[INPUT]) -> Result<(), String> {
        let size = std::mem::size_of::<INPUT>() as i32;
        // SAFETY: `inputs` is a contiguous initialized slice of `INPUT` structs with exact `size`.
        let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size) };
        if sent != inputs.len() as u32 {
            return Err("bench: SendInput failed".into());
        }
        Ok(())
    }

    /// Releases a pressed scan-code key on drop so no key stays stuck on error or interruption.
    struct ScanKeyGuard(u16);

    impl ScanKeyGuard {
        fn press(scan: u16) -> Result<Self, String> {
            send_inputs(&[key_input(0, scan, KEYEVENTF_SCANCODE)])?;
            Ok(Self(scan))
        }
    }

    impl Drop for ScanKeyGuard {
        fn drop(&mut self) {
            let _ = send_inputs(&[key_input(0, self.0, KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)]);
        }
    }

    /// Releases a held mouse button on drop so no button stays stuck on error or interruption.
    struct MouseButtonGuard(MOUSE_EVENT_FLAGS);

    impl MouseButtonGuard {
        fn press(down: MOUSE_EVENT_FLAGS, up: MOUSE_EVENT_FLAGS) -> Result<Self, String> {
            send_inputs(&[mouse_input(down)])?;
            Ok(Self(up))
        }
    }

    impl Drop for MouseButtonGuard {
        fn drop(&mut self) {
            let _ = send_inputs(&[mouse_input(self.0)]);
        }
    }

    /// Atomic Alt down+up so Windows permits SetForegroundWindow without ever leaving Alt held.
    pub fn send_alt_tap() -> Result<(), String> {
        send_inputs(&[
            key_input(VK_MENU, 0, 0),
            key_input(VK_MENU, 0, KEYEVENTF_KEYUP),
        ])
    }

    fn set_cursor(x: i32, y: i32) {
        // SAFETY: plain screen-coordinate cursor move; requires no handles.
        unsafe {
            SetCursorPos(x, y);
        }
    }

    fn tap_scan(scan: u16, hold_ms: u64) -> Result<(), String> {
        let _held = ScanKeyGuard::press(scan)?;
        sleep_checked(hold_ms)?;
        Ok(())
    }

    fn click_button(
        at: [i32; 2],
        down: MOUSE_EVENT_FLAGS,
        up: MOUSE_EVENT_FLAGS,
    ) -> Result<(), String> {
        let (hwnd, rect) = focus_dota(150)?;
        set_cursor(rect.left + at[0], rect.top + at[1]);
        sleep_checked(80)?;
        if !is_foreground(hwnd) {
            return Err("bench: dota is not in front".into());
        }
        let _held = MouseButtonGuard::press(down, up)?;
        sleep_checked(60)?;
        Ok(())
    }

    pub fn click(at: [i32; 2]) -> Result<(), String> {
        click_button(at, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    }

    pub fn rclick(at: [i32; 2]) -> Result<(), String> {
        click_button(at, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    }

    pub fn hover(at: [i32; 2]) -> Result<(), String> {
        let (_hwnd, rect) = focus_dota(150)?;
        set_cursor(rect.left + at[0], rect.top + at[1]);
        Ok(())
    }

    pub fn drag(coords: &str, button: &str) -> Result<(), String> {
        let [x1, y1, x2, y2] = parse_drag_coords(coords)?;
        let (down, up) = if button == "right" {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let (hwnd, rect) = focus_dota(150)?;
        set_cursor(rect.left + x1, rect.top + y1);
        sleep_checked(80)?;
        if !is_foreground(hwnd) {
            return Err("bench: dota is not in front".into());
        }
        let _held = MouseButtonGuard::press(down, up)?;
        for k in 1..=30 {
            if !is_foreground(hwnd) {
                return Err("bench: dota is not in front".into());
            }
            set_cursor(
                rect.left + drag_step(x1, x2, k, 30),
                rect.top + drag_step(y1, y2, k, 30),
            );
            sleep_checked(25)?;
        }
        Ok(())
    }

    pub fn key(name: &str) -> Result<(), String> {
        let scan = key_scan_code(name).ok_or_else(|| format!("bench: no scan code for {name}"))?;
        let (_hwnd, _rect) = focus_dota(150)?;
        tap_scan(scan, 60)
    }

    /// Open the game's console, type each command as Unicode events with Enter, and close it again.
    pub fn console(key_scan: u16, commands: &[&str]) -> Result<(), String> {
        let (hwnd, _rect) = focus_dota(150)?;
        tap_scan(key_scan, 40)?;
        sleep_checked(400)?;
        for cmd in commands {
            for unit in cmd.encode_utf16() {
                if !is_foreground(hwnd) {
                    return Err("bench: dota is not in front".into());
                }
                send_inputs(&[
                    key_input(0, unit, KEYEVENTF_UNICODE),
                    key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ])?;
                sleep_checked(8)?;
            }
            sleep_checked(60)?;
            if !is_foreground(hwnd) {
                return Err("bench: dota is not in front".into());
            }
            tap_scan(SCAN_ENTER, 40)?;
            sleep_checked(150)?;
        }
        if !is_foreground(hwnd) {
            return Err("bench: dota is not in front".into());
        }
        tap_scan(key_scan, 40)
    }
}

#[cfg(windows)]
pub use os::{click, console, drag, hover, key, rclick, send_alt_tap};
