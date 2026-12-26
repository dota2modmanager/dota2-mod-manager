//! Pure picture helpers for `dota-bench`: health-bar detection, single-pixel sampling,
//! burst luma differences, scaled crops and contact sheets.

use std::path::Path;

use image::{imageops, ImageFormat, Rgba, RgbaImage};
use mm_core::js;

use super::super::scene::Bar;

pub const DEFAULT_BAR_TOP: i32 = 60;
pub const DEFAULT_BAR_BOTTOM: i32 = 900;
pub const DEFAULT_BAR_LEFT: i32 = 290;

fn is_mana(r: u8, g: u8, b: u8) -> bool {
    b > 220 && r < 110 && g > 95 && g < 150
}

/// Health bars over units in a Dota frame, using the bench's default screen margins.
pub fn find_bars_default(img: &RgbaImage) -> Vec<Bar> {
    find_bars(img, DEFAULT_BAR_TOP, DEFAULT_BAR_BOTTOM, DEFAULT_BAR_LEFT)
}

/// Find health bars by their blue mana row and the green/red health row above it.
/// Thresholds, gap tolerance (up to 2 non-mana pixels), overlap dedup (`dy <= 4`) and health-row
/// sampling (`y - 9..=y - 3`, `x` stepping by 2, threshold `n / 6`) match `bars.ps1`.
pub fn find_bars(img: &RgbaImage, top: i32, bottom: i32, left: i32) -> Vec<Bar> {
    let width = img.width() as i32;
    let height = img.height() as i32;
    let y_start = top.max(8);
    let y_end = bottom.min(height);
    let x_start = left.max(0);
    let mut found: Vec<(i32, i32, i32)> = Vec::new();

    for y in y_start..y_end {
        let mut start = -1i32;
        let mut gap = 0i32;
        for x in x_start..=width {
            let mana = if x < width {
                let p = img.get_pixel(x as u32, y as u32);
                is_mana(p[0], p[1], p[2])
            } else {
                false
            };
            if mana {
                if start < 0 {
                    start = x;
                }
                gap = 0;
                continue;
            }
            if start >= 0 {
                gap += 1;
                if gap > 2 {
                    let end = x - gap;
                    let overlaps = found
                        .iter()
                        .any(|&(fx0, fx1, fy)| (fy - y).abs() <= 4 && fx0 < end && start < fx1);
                    if end - start >= 30 && !overlaps {
                        found.push((start, end, y));
                    }
                    start = -1;
                    gap = 0;
                }
            }
        }
    }

    found
        .into_iter()
        .map(|(x0, x1, fy)| {
            // the health row: a few pixels above the mana row, past the black line between them
            let mut red = 0i32;
            let mut green = 0i32;
            let mut n = 0i32;
            for y in (fy - 9)..=(fy - 3) {
                if y < 0 || y >= height {
                    continue;
                }
                let mut x = x0;
                while x < x1 {
                    let p = img.get_pixel(x as u32, y as u32);
                    n += 1;
                    if p[0] > 130 && p[1] < 75 && p[2] < 40 {
                        red += 1;
                    } else if p[1] > 170 && p[0] < 200 && p[2] < 130 {
                        green += 1;
                    }
                    x += 2;
                }
            }
            let kind = if red > n / 6 {
                "red"
            } else if green > n / 6 {
                "green"
            } else {
                "other"
            };
            let x = js::round(f64::from(x0 + x1) / 2.0) as i32;
            Bar {
                kind: kind.to_string(),
                x0,
                x1,
                y: fy,
                x,
            }
        })
        .collect()
}

/// RGB of one pixel at `(x, y)`.
pub fn pixel(img: &RgbaImage, x: i32, y: i32) -> Result<[u8; 3], String> {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return Err(format!(
            "bench: pixel ({x}, {y}) is outside {}x{}",
            img.width(),
            img.height()
        ));
    }
    let p = img.get_pixel(x as u32, y as u32);
    Ok([p[0], p[1], p[2]])
}

/// Brightness of every pixel, weighing channels as Pillow's "L" mode and `burst.ps1` do.
pub fn luma(img: &RgbaImage) -> Vec<f32> {
    let mut out = Vec::with_capacity((img.width() as usize) * (img.height() as usize));
    for p in img.pixels() {
        out.push(
            0.114_f32 * f32::from(p[2]) + 0.587_f32 * f32::from(p[1]) + 0.299_f32 * f32::from(p[0]),
        );
    }
    out
}

/// Mean absolute brightness difference between two same-sized luma frames.
pub fn diff(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let sum = a
        .iter()
        .zip(b.iter())
        .fold(0.0_f64, |acc, (&x, &y)| acc + f64::from((x - y).abs()));
    sum / a.len() as f64
}

/// Consecutive frame differences rounded to two decimal places, matching `burst.ps1`'s `{0:F2}`.
pub fn frame_diffs(frames: &[RgbaImage]) -> Vec<f64> {
    if frames.len() < 2 {
        return Vec::new();
    }
    let lumas: Vec<Vec<f32>> = frames.iter().map(luma).collect();
    lumas
        .windows(2)
        .map(|pair| {
            let d = diff(&pair[0], &pair[1]);
            let rounded = (d * 100.0).round() / 100.0;
            if rounded == 0.0 {
                0.0
            } else {
                rounded
            }
        })
        .collect()
}

/// Crop `(x, y, w, h)` from `src` and scale by `scale` using Catmull-Rom bicubic resampling.
pub fn crop_scaled(
    src: &RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f64,
) -> Result<RgbaImage, String> {
    if w <= 0 || h <= 0 || !scale.is_finite() || scale <= 0.0 {
        return Err(format!("bench: invalid crop {w}x{h} at scale {scale}"));
    }
    let dst_w = (f64::from(w) * scale).round_ties_even() as i64;
    let dst_h = (f64::from(h) * scale).round_ties_even() as i64;
    if dst_w <= 0 || dst_h <= 0 {
        return Err(format!("bench: crop output size {dst_w}x{dst_h} is empty"));
    }
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    if x >= 0 && y >= 0 && x + w <= sw && y + h <= sh {
        let sub = imageops::crop_imm(src, x as u32, y as u32, w as u32, h as u32);
        return Ok(imageops::resize(
            &*sub,
            dst_w as u32,
            dst_h as u32,
            imageops::FilterType::CatmullRom,
        ));
    }
    // Partial out-of-bounds crop: fill missing pixels with transparent black, as GDI+ DrawImage does.
    let mut region = RgbaImage::from_pixel(w as u32, h as u32, Rgba([0, 0, 0, 0]));
    let sx0 = x.clamp(0, sw);
    let sy0 = y.clamp(0, sh);
    let sx1 = (x + w).clamp(0, sw);
    let sy1 = (y + h).clamp(0, sh);
    for sy in sy0..sy1 {
        for sx in sx0..sx1 {
            region.put_pixel(
                (sx - x) as u32,
                (sy - y) as u32,
                *src.get_pixel(sx as u32, sy as u32),
            );
        }
    }
    Ok(imageops::resize(
        &region,
        dst_w as u32,
        dst_h as u32,
        imageops::FilterType::CatmullRom,
    ))
}

/// Arrange pictures in rows of `columns`, each scaled by `scale`, on one sheet.
pub fn make_sheet(frames: &[RgbaImage], columns: usize, scale: f64) -> Result<RgbaImage, String> {
    if frames.is_empty() {
        return Err("bench: sheet needs at least one picture".into());
    }
    if columns == 0 || !scale.is_finite() || scale <= 0.0 {
        return Err(format!(
            "bench: invalid sheet layout ({columns} columns, scale {scale})"
        ));
    }
    let max_w = frames.iter().map(RgbaImage::width).max().unwrap_or(0);
    let max_h = frames.iter().map(RgbaImage::height).max().unwrap_or(0);
    let cw = (f64::from(max_w) * scale).round_ties_even() as i64;
    let ch = (f64::from(max_h) * scale).round_ties_even() as i64;
    if cw <= 0 || ch <= 0 {
        return Err(format!("bench: sheet cell size {cw}x{ch} is empty"));
    }
    let cw = cw as u32;
    let ch = ch as u32;
    let cols = columns.min(frames.len());
    let rows = frames.len().div_ceil(cols);
    let mut dst = RgbaImage::from_pixel(cw * cols as u32, ch * rows as u32, Rgba([0, 0, 0, 0]));
    for (k, img) in frames.iter().enumerate() {
        let tw = (f64::from(img.width()) * scale).round_ties_even() as i64;
        let th = (f64::from(img.height()) * scale).round_ties_even() as i64;
        if tw <= 0 || th <= 0 {
            continue;
        }
        let tile = imageops::resize(img, tw as u32, th as u32, imageops::FilterType::CatmullRom);
        let ox = (k % cols) as i64 * i64::from(cw);
        let oy = (k / cols) as i64 * i64::from(ch);
        imageops::replace(&mut dst, &tile, ox, oy);
    }
    Ok(dst)
}

pub fn save_png(path: &Path, img: &RgbaImage) -> Result<(), String> {
    img.save_with_format(path, ImageFormat::Png)
        .map_err(|e| format!("{}: {e}", path.display()))
}
