//! GDI screen capture for `shot` and `burst`, with RAII handle cleanup on every path.

use std::ffi::c_void;
use std::path::Path;
use std::time::Instant;

use image::RgbaImage;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};

use super::super::guard::{check_interrupted, sleep_checked};
use super::focus::{focus_dota, is_foreground};
use super::picture::{frame_diffs, save_png};

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: `self.0` was obtained from `GetDC(null_mut())`.
        unsafe {
            ReleaseDC(std::ptr::null_mut(), self.0);
        }
    }
}

struct MemDc(HDC);

impl Drop for MemDc {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `CreateCompatibleDC` and has no selected bitmap on drop.
        unsafe {
            DeleteDC(self.0);
        }
    }
}

struct GdiBitmap(HBITMAP);

impl Drop for GdiBitmap {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `CreateCompatibleBitmap` and is unselected before drop.
        unsafe {
            DeleteObject(self.0 as HGDIOBJ);
        }
    }
}

struct SelectedObj {
    dc: HDC,
    prev: HGDIOBJ,
}

impl Drop for SelectedObj {
    fn drop(&mut self) {
        // SAFETY: restores the original bitmap into `self.dc` before the bitmap or DC is destroyed.
        unsafe {
            SelectObject(self.dc, self.prev);
        }
    }
}

/// Capture screen rectangle `(x, y, w, h)` into an opaque RGBA image.
fn capture_rect(x: i32, y: i32, w: i32, h: i32) -> Result<RgbaImage, String> {
    if w <= 0 || h <= 0 {
        return Err(format!("bench: invalid capture size {w}x{h}"));
    }
    // SAFETY: acquires the virtual screen DC; wrapped immediately in ScreenDc for ReleaseDC.
    let screen_raw = unsafe { GetDC(std::ptr::null_mut()) };
    if screen_raw.is_null() {
        return Err("bench: GetDC failed".into());
    }
    let screen = ScreenDc(screen_raw);

    // SAFETY: creates a compatible memory DC; wrapped immediately in MemDc for DeleteDC.
    let mem_raw = unsafe { CreateCompatibleDC(screen.0) };
    if mem_raw.is_null() {
        return Err("bench: CreateCompatibleDC failed".into());
    }
    let mem = MemDc(mem_raw);

    // SAFETY: creates a bitmap matching the screen DC; wrapped in GdiBitmap for DeleteObject.
    let bmp_raw = unsafe { CreateCompatibleBitmap(screen.0, w, h) };
    if bmp_raw.is_null() {
        return Err("bench: CreateCompatibleBitmap failed".into());
    }
    let bmp = GdiBitmap(bmp_raw);

    {
        // SAFETY: selects `bmp` into `mem`; `SelectedObj` restores `prev` when this block ends.
        let prev = unsafe { SelectObject(mem.0, bmp.0 as HGDIOBJ) };
        if prev.is_null() {
            return Err("bench: SelectObject failed".into());
        }
        let _selected = SelectedObj { dc: mem.0, prev };

        // SAFETY: both DCs are valid and `(w, h)` matches the selected bitmap dimensions.
        let ok = unsafe { BitBlt(mem.0, 0, 0, w, h, screen.0, x, y, SRCCOPY) };
        if ok == 0 {
            return Err("bench: BitBlt failed".into());
        }
    }

    // `bmp` is now unselected, as GetDIBits requires.
    let mut bmi: BITMAPINFO = unsafe {
        // SAFETY: POD struct populated explicitly below.
        std::mem::zeroed()
    };
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        // Negative height requests a top-down 32-bpp BGRA buffer.
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    // SAFETY: `bgra` has room for `w * h * 4` bytes matching the 32-bpp top-down BITMAPINFO.
    let lines = unsafe {
        GetDIBits(
            mem.0,
            bmp.0,
            0,
            h as u32,
            bgra.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return Err("bench: GetDIBits failed".into());
    }

    // Convert BGRA to opaque RGBA (desktop BitBlt may leave the fourth byte as 0).
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    RgbaImage::from_raw(w as u32, h as u32, bgra)
        .ok_or_else(|| "bench: capture buffer size mismatch".into())
}

/// Capture the full Dota window and optionally save it to `out`.
pub fn shot(out: Option<&Path>) -> Result<RgbaImage, String> {
    let (_hwnd, rect) = focus_dota(300)?;
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let img = capture_rect(rect.left, rect.top, w, h)?;
    if let Some(path) = out {
        save_png(path, &img)?;
    }
    Ok(img)
}

/// Capture `count` frames of `rect` inside the Dota window spaced `every_ms` apart.
pub fn burst_capture(
    rect: [i32; 4],
    count: usize,
    every_ms: u64,
) -> Result<(Vec<RgbaImage>, Vec<f64>), String> {
    let (hwnd, win_rect) = focus_dota(200)?;
    let [x, y, w, h] = rect;
    let mut frames = Vec::with_capacity(count);
    let clock = Instant::now();
    for i in 0..count {
        check_interrupted()?;
        if !is_foreground(hwnd) {
            return Err("bench: dota is not in front".into());
        }
        frames.push(capture_rect(win_rect.left + x, win_rect.top + y, w, h)?);
        let next_ms = (i as u64 + 1) * every_ms;
        let elapsed_ms = clock.elapsed().as_millis() as u64;
        if let Some(wait) = next_ms.checked_sub(elapsed_ms).filter(|&ms| ms > 0) {
            sleep_checked(wait)?;
        }
    }
    let diffs = frame_diffs(&frames);
    Ok((frames, diffs))
}
