//! Native Windows and picture helpers for `dota-bench`, replacing `tools/dota-bench/*.ps1`.
//!
//! Pure picture, input-table and WAV helpers live here for every platform so unit tests run
//! anywhere without touching the display, mouse, keyboard or sound device. The Windows-only
//! screen capture, SendInput, idle check and WASAPI loopback sit behind `#[cfg(windows)]`.

// the helpers are built and tested everywhere, but only the Windows code calls them
#![cfg_attr(not(any(windows, test)), allow(dead_code))]

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod focus;
pub mod input;
pub mod picture;
pub mod record;
#[cfg(test)]
mod tests;

pub use picture::{crop_scaled, find_bars_default, make_sheet, pixel, save_png};
pub use record::Recorder;

#[cfg(not(windows))]
const WIN_ONLY: &str = "bench: dota-bench is only supported on Windows";

/// Fail early on systems that cannot drive a Windows Dota window.
pub fn ensure_supported() -> Result<(), String> {
    #[cfg(windows)]
    {
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(WIN_ONLY.into())
    }
}

/// Seconds since anybody last touched the mouse or keyboard of this computer.
pub fn idle_seconds() -> Result<i64, String> {
    #[cfg(windows)]
    {
        focus::idle_seconds()
    }
    #[cfg(not(windows))]
    {
        Err(WIN_ONLY.into())
    }
}

/// Elapsed whole seconds between two 32-bit tick counts (`GetTickCount` / `LASTINPUTINFO.dwTime`).
pub fn elapsed_idle_seconds(now_tick: u32, last_input_tick: u32) -> i64 {
    i64::from(now_tick.wrapping_sub(last_input_tick) / 1000)
}

/// Capture the Dota window, optionally saving it as a PNG.
pub fn shot(out: Option<&std::path::Path>) -> Result<image::RgbaImage, String> {
    #[cfg(windows)]
    {
        capture::shot(out)
    }
    #[cfg(not(windows))]
    {
        let _ = out;
        Err(WIN_ONLY.into())
    }
}

/// Capture `count` frames of `rect` (`[x, y, w, h]` inside the Dota window), `every_ms` apart,
/// returning the captured frames and their consecutive mean-luma differences.
pub fn burst_capture(
    rect: [i32; 4],
    count: usize,
    every_ms: u64,
) -> Result<(Vec<image::RgbaImage>, Vec<f64>), String> {
    #[cfg(windows)]
    {
        capture::burst_capture(rect, count, every_ms)
    }
    #[cfg(not(windows))]
    {
        let _ = (rect, count, every_ms);
        Err(WIN_ONLY.into())
    }
}

pub fn click(at: [i32; 2]) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::click(at)
    }
    #[cfg(not(windows))]
    {
        let _ = at;
        Err(WIN_ONLY.into())
    }
}

pub fn rclick(at: [i32; 2]) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::rclick(at)
    }
    #[cfg(not(windows))]
    {
        let _ = at;
        Err(WIN_ONLY.into())
    }
}

pub fn hover(at: [i32; 2]) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::hover(at)
    }
    #[cfg(not(windows))]
    {
        let _ = at;
        Err(WIN_ONLY.into())
    }
}

pub fn drag(coords: &str, button: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::drag(coords, button)
    }
    #[cfg(not(windows))]
    {
        let _ = (coords, button);
        Err(WIN_ONLY.into())
    }
}

pub fn key(name: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::key(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        Err(WIN_ONLY.into())
    }
}

pub fn console(key_scan: u16, commands: &[&str]) -> Result<(), String> {
    #[cfg(windows)]
    {
        input::console(key_scan, commands)
    }
    #[cfg(not(windows))]
    {
        let _ = (key_scan, commands);
        Err(WIN_ONLY.into())
    }
}

pub fn start_recording(out: std::path::PathBuf, max_seconds: f64) -> Result<Recorder, String> {
    #[cfg(windows)]
    {
        record::start_recording(out, max_seconds)
    }
    #[cfg(not(windows))]
    {
        let _ = (out, max_seconds);
        Err(WIN_ONLY.into())
    }
}
