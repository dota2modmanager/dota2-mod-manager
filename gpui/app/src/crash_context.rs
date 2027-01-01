//! What a crash report says about the moment of the crash: the graphics driver's version, how long the
//! app was up and how long the computer slept meanwhile, where the window was. A crash in a graphics
//! driver has none of our code on its stack, so these lines are all there is to tell one cause from
//! another by. The card's model stays out: PRIVACY.md promises that no hardware is sent. Everything slow is asked for ahead; at the crash it is only put into words.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use gpui::Window;

static GRAPHICS: OnceLock<String> = OnceLock::new();
static DOTA: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Clock> = OnceLock::new();

/// The computer's time since it was switched on, with its sleep and without.
#[derive(Clone, Copy)]
struct Clock {
    all: Duration,
    awake: Duration,
}

/// From the start of the program.
pub fn install() {
    let _ = START.set(now());
    mm_core::crash_log::around(mm_core::crash_log::Around {
        describe,
        driver_fell: crate::startup_failure::driver_fell,
    });
}

/// The window is made, and with it the device it is drawn on.
pub fn graphics(window: &Window) {
    if let Some(gpu) = window.gpu_specs() {
        let maker = if gpu.is_software_emulated { "no card, drawn by the processor" } else { &gpu.driver_name };
        let _ = GRAPHICS.set(format!("{maker}, {}", gpu.driver_info));
    }
}

/// Dota came up or went: it wants the card for itself.
pub fn dota(running: bool) {
    DOTA.store(running, Ordering::Relaxed);
}

fn describe() -> String {
    let place = if !crate::tray::on_screen() {
        "in the tray"
    } else if !crate::tray::seen() {
        "in the taskbar"
    } else {
        "on the screen"
    };
    words(GRAPHICS.get().map(String::as_str), START.get().copied(), now(), place, DOTA.load(Ordering::Relaxed))
}

fn words(graphics: Option<&str>, start: Option<Clock>, now: Clock, place: &str, dota: bool) -> String {
    let mut out = format!("\n  graphics driver: {}", graphics.unwrap_or("no window yet"));
    if let Some(start) = start {
        let up = now.all.saturating_sub(start.all);
        let slept = up.saturating_sub(now.awake.saturating_sub(start.awake));
        out += &format!("\n  up {} min", up.as_secs() / 60);
        // the two clocks are read one after the other and may differ by a tick
        if slept.as_secs() > 1 {
            out += &format!(", the computer slept {} min of them", slept.as_secs().div_ceil(60));
        }
    }
    out + &format!("\n  window: {place}, Dota {}", if dota { "running" } else { "closed" })
}

#[cfg(windows)]
fn now() -> Clock {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
        fn QueryUnbiasedInterruptTime(time: *mut u64) -> i32;
    }
    let mut awake = 0;
    // SAFETY: the one writes a number into the variable it is given, the other takes nothing
    let all = unsafe {
        QueryUnbiasedInterruptTime(&mut awake);
        GetTickCount64()
    };
    Clock { all: Duration::from_millis(all), awake: Duration::from_nanos(awake * 100) }
}

#[cfg(not(windows))]
fn now() -> Clock {
    static ZERO: OnceLock<std::time::Instant> = OnceLock::new();
    let up = ZERO.get_or_init(std::time::Instant::now).elapsed();
    Clock { all: up, awake: up }
}

/// Ends the program where it stands.
pub fn end_now() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(process: isize, code: u32) -> i32;
        }
        // SAFETY: this process's own handle, which needs no closing
        unsafe { TerminateProcess(GetCurrentProcess(), 1) };
    }
    std::process::abort();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_says_the_driver_the_hours_and_where_the_window_was() {
        let at = |all, awake| Clock { all: Duration::from_secs(all), awake: Duration::from_secs(awake) };
        let driver = Some("NVIDIA Corporation, 32.0.16.1088");
        assert_eq!(
            words(driver, Some(at(100, 90)), at(100 + 7200, 90 + 1800), "in the tray", true),
            "\n  graphics driver: NVIDIA Corporation, 32.0.16.1088\n  up 120 min, the computer slept 90 min of them\n  window: in the tray, Dota running"
        );
        assert_eq!(words(None, None, at(5, 5), "on the screen", false), "\n  graphics driver: no window yet\n  window: on the screen, Dota closed");
    }

    #[cfg(windows)]
    #[test]
    fn the_two_clocks_count_in_the_same_units() {
        let from = now();
        std::thread::sleep(Duration::from_millis(300));
        let to = now();
        let (all, awake) = (to.all - from.all, to.awake - from.awake);
        assert!(all.as_millis().abs_diff(awake.as_millis()) < 100, "{all:?} {awake:?}");
    }
}
