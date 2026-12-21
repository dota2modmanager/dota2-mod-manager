//! Texture drawing canvas without a window (renderer/catalog/paint/PaintCanvas.tsx): an RGBA
//! drawing layer over the base texture, round antialiased brush and eraser where opacity applies
//! once to the whole stroke, pipette reading the composited picture, 20-step undo, clear, own
//! picture stretched over the canvas, and PNG export.

use std::collections::VecDeque;

use base64::Engine;
use image::imageops::{FilterType, resize};

pub const UNDO_LIMIT: usize = 20;

/// Background behind any transparent pixels in the base texture (`.paint-draw-view`).
const BACK_RGB: [u8; 3] = [12, 12, 18];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DrawTool {
    #[default]
    Brush,
    Eraser,
    Pipette,
}

#[derive(Clone, Copy, Debug)]
pub struct StrokeOpts {
    pub tool: DrawTool,
    pub color: [u8; 3],
    /// Diameter in texture pixels (1..=96).
    pub size: f32,
    /// 0.0..=1.0, applied once to the whole stroke.
    pub opacity: f32,
}

/// Owned RGBA copy of the drawing layer for background PNG encoding.
#[derive(Clone)]
pub struct LayerSnapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct ActiveStroke {
    /// Max antialiased coverage (0..=255) reached at each pixel by the current stroke so far.
    mask: Vec<u8>,
    opts: StrokeOpts,
    last: (f32, f32),
    /// What it has touched: left, top, right, bottom, the last two past the end.
    touched: [usize; 4],
}

/// What was in a part of the layer before a change.
struct Step {
    /// Left, top, right, bottom, the last two past the end.
    area: [usize; 4],
    pixels: Vec<u8>,
}

/// Pure pixel state of the texture drawing canvas.
pub struct PaintCanvas {
    width: u32,
    height: u32,
    base: Vec<u8>,
    layer: Vec<u8>,
    /// `layer` composited over `base` in BGRA order for GPUI `RenderImage`, updated incrementally.
    composite_bgra: Vec<u8>,
    history: VecDeque<Step>,
    stroke: Option<ActiveStroke>,
    /// Where the previous stroke ended, for Shift straight-line continuation.
    last: Option<(f32, f32)>,
}

impl PaintCanvas {
    /// Create a canvas of `width` x `height` from RGBA `base` and an optional initial RGBA `art`.
    pub fn new(width: u32, height: u32, base: Vec<u8>, art: Option<Vec<u8>>) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        assert_eq!(base.len(), len, "base buffer size mismatch");
        let layer = match art {
            Some(a) => {
                assert_eq!(a.len(), len, "art buffer size mismatch");
                a
            }
            None => vec![0u8; len],
        };
        let mut me = Self {
            width,
            height,
            base,
            layer,
            composite_bgra: vec![0u8; len],
            history: VecDeque::new(),
            stroke: None,
            last: None,
        };
        me.rebuild_composite();
        me
    }

    /// Decode base texture bytes and optional saved art bytes into a canvas.
    pub fn from_image_bytes(base_bytes: &[u8], art_bytes: Option<&[u8]>) -> Result<Self, String> {
        let base_img = image::load_from_memory(base_bytes).map_err(|e| e.to_string())?.to_rgba8();
        let (w, h) = base_img.dimensions();
        if w == 0 || h == 0 {
            return Err("empty texture".to_string());
        }
        let art = art_bytes.and_then(|b| {
            let im = image::load_from_memory(b).ok()?.to_rgba8();
            Some(fit_rgba(&im, w, h))
        });
        Ok(Self::new(w, h, base_img.into_raw(), art))
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn undo_steps(&self) -> usize {
        self.history.len()
    }

    pub fn is_drawing(&self) -> bool {
        self.stroke.is_some()
    }

    #[cfg(test)]
    pub fn layer(&self) -> &[u8] {
        &self.layer
    }

    pub fn composite_bgra(&self) -> &[u8] {
        &self.composite_bgra
    }

    /// True when every pixel on the drawing layer is completely transparent.
    pub fn is_empty(&self) -> bool {
        self.layer.as_chunks::<4>().0.iter().all(|p| p[3] == 0)
    }

    /// Copy of the drawing layer for background PNG encoding, or `None` when nothing is left.
    pub fn snapshot_for_save(&self) -> Option<LayerSnapshot> {
        (!self.is_empty()).then(|| LayerSnapshot {
            width: self.width,
            height: self.height,
            rgba: self.layer.clone(),
        })
    }

    /// The drawing layer as a PNG, or `None` when nothing of it is left.
    #[allow(dead_code)]
    pub fn png(&self) -> Option<Vec<u8>> {
        if self.is_empty() {
            return None;
        }
        encode_png(self.width, self.height, &self.layer)
    }

    fn remember(&mut self) {
        let area = [0, 0, self.width as usize, self.height as usize];
        self.history.push_back(Step { area, pixels: self.layer.clone() });
        while self.history.len() > UNDO_LIMIT {
            self.history.pop_front();
        }
    }

    /// Begin a brush or eraser stroke at texture coordinates `(x, y)`.
    /// When `shift` is held and a previous stroke ended at `last`, draws a straight line from `last`.
    pub fn begin_stroke(&mut self, x: f32, y: f32, shift: bool, opts: StrokeOpts) {
        if opts.tool == DrawTool::Pipette {
            return;
        }
        self.remember();
        let px_count = (self.width as usize) * (self.height as usize);
        let start = if shift { self.last.unwrap_or((x, y)) } else { (x, y) };
        self.stroke = Some(ActiveStroke { mask: vec![0u8; px_count], opts, last: (x, y), touched: [usize::MAX, usize::MAX, 0, 0] });
        self.paint_segment(start, (x, y));
    }

    /// Continue the active stroke to texture coordinates `(x, y)`, updating only the touched rect.
    pub fn extend_stroke(&mut self, x: f32, y: f32) -> bool {
        let Some(prev) = self.stroke.as_ref().map(|s| s.last) else {
            return false;
        };
        if let Some(s) = &mut self.stroke {
            s.last = (x, y);
        }
        self.paint_segment(prev, (x, y));
        true
    }

    /// Finish the active stroke and remember its end point for Shift-lines.
    pub fn end_stroke(&mut self) -> bool {
        let Some(s) = self.stroke.take() else {
            return false;
        };
        self.last = Some(s.last);
        // a whole layer is 16 MB on a 2048 texture: keep only what the stroke went over
        if let Some(step) = self.history.back_mut() {
            let [x0, y0, x1, y1] = s.touched;
            let area = if x0 < x1 { s.touched } else { [0; 4] };
            let row = self.width as usize * 4;
            let lines = (y0.min(y1)..y1).flat_map(|y| &step.pixels[y * row + x0.min(x1) * 4..y * row + x1 * 4]);
            *step = Step { area, pixels: lines.copied().collect() };
        }
        true
    }

    /// Sample the visible colour at `(x, y)` (the drawing layer composited over the base texture).
    pub fn pick(&self, x: f32, y: f32) -> [u8; 3] {
        let px = (x.floor() as i32).clamp(0, self.width as i32 - 1) as u32;
        let py = (y.floor() as i32).clamp(0, self.height as i32 - 1) as u32;
        let off = ((py * self.width + px) as usize) * 4;
        let base = [self.base[off], self.base[off + 1], self.base[off + 2], self.base[off + 3]];
        let art = [self.layer[off], self.layer[off + 1], self.layer[off + 2], self.layer[off + 3]];
        let out = source_over(art, base);
        if out[3] == 0 {
            [0, 0, 0]
        } else {
            [out[0], out[1], out[2]]
        }
    }

    /// Restore the previous snapshot. Returns `true` when something was undone.
    pub fn undo(&mut self) -> bool {
        self.stroke = None;
        let Some(back) = self.history.pop_back() else {
            return false;
        };
        let [x0, y0, x1, y1] = back.area;
        let row = self.width as usize * 4;
        for (y, line) in (y0..y1).zip(back.pixels.chunks_exact((x1 - x0).max(1) * 4)) {
            self.layer[y * row + x0 * 4..y * row + x1 * 4].copy_from_slice(line);
        }
        self.last = None;
        self.rebuild_composite();
        true
    }

    /// Clear the drawing layer, recording the previous state in undo history.
    pub fn clear(&mut self) {
        self.stroke = None;
        self.remember();
        self.layer.fill(0);
        self.rebuild_composite();
    }

    /// Replace the drawing layer with `img` stretched to the canvas dimensions.
    pub fn place_image(&mut self, img: &image::RgbaImage) {
        self.stroke = None;
        self.remember();
        self.layer = fit_rgba(img, self.width, self.height);
        self.rebuild_composite();
    }

    fn paint_segment(&mut self, a: (f32, f32), b: (f32, f32)) {
        // `remember()` pushed the pre-stroke layer to the back of `history`, so it serves as
        // `before` without a second full-texture clone.
        let (Some(stroke), Some(before)) = (self.stroke.as_mut(), self.history.back()) else {
            return;
        };
        let r = (stroke.opts.size * 0.5).max(0.5);
        let outer = r + 0.5;
        let inner = (r - 0.5).max(0.0);
        let outer2 = outer * outer;
        let inner2 = inner * inner;

        let x0 = ((a.0.min(b.0) - outer).floor() as i32).max(0) as u32;
        let y0 = ((a.1.min(b.1) - outer).floor() as i32).max(0) as u32;
        let x1 = ((a.0.max(b.0) + outer).ceil() as i32).min(self.width as i32 - 1);
        let y1 = ((a.1.max(b.1) + outer).ceil() as i32).min(self.height as i32 - 1);
        if x1 < x0 as i32 || y1 < y0 as i32 {
            return;
        }
        let (x1, y1) = (x1 as u32, y1 as u32);
        let before = &before.pixels;
        let [l, t, r_, b_] = stroke.touched;
        stroke.touched = [l.min(x0 as usize), t.min(y0 as usize), r_.max(x1 as usize + 1), b_.max(y1 as usize + 1)];

        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len2 = dx * dx + dy * dy;
        let inv_len2 = if len2 > 1e-6 { 1.0 / len2 } else { 0.0 };
        let opacity = stroke.opts.opacity.clamp(0.0, 1.0);
        let [cr, cg, cb] = stroke.opts.color;
        let eraser = stroke.opts.tool == DrawTool::Eraser;
        let w = self.width as usize;

        for py in y0..=y1 {
            let cy = py as f32 + 0.5;
            let row = (py as usize) * w;
            for px in x0..=x1 {
                let cx = px as f32 + 0.5;
                let d2 = if inv_len2 == 0.0 {
                    let ex = cx - a.0;
                    let ey = cy - a.1;
                    ex * ex + ey * ey
                } else {
                    let t = (((cx - a.0) * dx + (cy - a.1) * dy) * inv_len2).clamp(0.0, 1.0);
                    let ex = cx - (a.0 + t * dx);
                    let ey = cy - (a.1 + t * dy);
                    ex * ex + ey * ey
                };
                if d2 >= outer2 {
                    continue;
                }
                let cov_u8 = if d2 <= inner2 {
                    255u8
                } else {
                    ((outer - d2.sqrt()).clamp(0.0, 1.0) * 255.0).round() as u8
                };
                let idx = row + px as usize;
                if cov_u8 <= stroke.mask[idx] {
                    continue;
                }
                stroke.mask[idx] = cov_u8;

                let off = idx * 4;
                let prev = [before[off], before[off + 1], before[off + 2], before[off + 3]];
                let eff_a = (cov_u8 as f32 / 255.0) * opacity;
                let next = if eraser {
                    dest_out(prev, eff_a)
                } else {
                    source_over_f32([cr, cg, cb], eff_a, prev)
                };
                self.layer[off..off + 4].copy_from_slice(&next);

                let base_px = [self.base[off], self.base[off + 1], self.base[off + 2], self.base[off + 3]];
                let bgra = composite_pixel_bgra(base_px, next);
                self.composite_bgra[off..off + 4].copy_from_slice(&bgra);
            }
        }
    }

    fn rebuild_composite(&mut self) {
        for ((&b, &l), out) in self
            .base
            .as_chunks::<4>()
            .0
            .iter()
            .zip(self.layer.as_chunks::<4>().0.iter())
            .zip(self.composite_bgra.as_chunks_mut::<4>().0.iter_mut())
        {
            *out = composite_pixel_bgra(b, l);
        }
    }
}

/// Encode RGBA bytes into a PNG buffer.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Encode PNG bytes as a `data:image/png;base64,...` URI.
pub fn png_data_uri(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

/// Decode a `data:image/...;base64,...` URI to raw image bytes.
pub fn decode_data_uri(uri: &str) -> Option<Vec<u8>> {
    let (_, body) = uri.strip_prefix("data:")?.split_once(',')?;
    base64::engine::general_purpose::STANDARD.decode(body).ok()
}

fn fit_rgba(img: &image::RgbaImage, w: u32, h: u32) -> Vec<u8> {
    if img.dimensions() == (w, h) {
        img.as_raw().clone()
    } else {
        resize(img, w, h, FilterType::Triangle).into_raw()
    }
}

#[inline]
fn source_over_f32(src_rgb: [u8; 3], sa: f32, dst: [u8; 4]) -> [u8; 4] {
    if sa <= 0.0 {
        return dst;
    }
    let da = dst[3] as f32 / 255.0;
    let inv = 1.0 - sa;
    let out_a = sa + da * inv;
    if out_a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let blend = |sc: u8, dc: u8| -> u8 {
        ((sc as f32 * sa + dc as f32 * da * inv) / out_a).round().clamp(0.0, 255.0) as u8
    };
    [
        blend(src_rgb[0], dst[0]),
        blend(src_rgb[1], dst[1]),
        blend(src_rgb[2], dst[2]),
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[inline]
fn source_over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    if src[3] == 0 {
        return dst;
    }
    if src[3] == 255 {
        return src;
    }
    source_over_f32([src[0], src[1], src[2]], src[3] as f32 / 255.0, dst)
}

#[inline]
fn dest_out(dst: [u8; 4], sa: f32) -> [u8; 4] {
    if dst[3] == 0 {
        return [0, 0, 0, 0];
    }
    let out_a = ((dst[3] as f32) * (1.0 - sa)).round().clamp(0.0, 255.0) as u8;
    if out_a == 0 {
        [0, 0, 0, 0]
    } else {
        [dst[0], dst[1], dst[2], out_a]
    }
}

#[inline]
fn composite_pixel_bgra(base: [u8; 4], layer: [u8; 4]) -> [u8; 4] {
    let c = source_over(layer, base);
    if c[3] == 255 {
        [c[2], c[1], c[0], 255]
    } else {
        // Composite over opaque dark backing so GPUI RenderImage stays solid like hero3d.
        let a = c[3] as f32 / 255.0;
        let inv = 1.0 - a;
        let r = (c[0] as f32 * a + BACK_RGB[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
        let g = (c[1] as f32 * a + BACK_RGB[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
        let b = (c[2] as f32 * a + BACK_RGB[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
        [b, g, r, 255]
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn solid_canvas(w: u32, h: u32, base_rgb: [u8; 3]) -> PaintCanvas {
        let mut base = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            base.extend_from_slice(&[base_rgb[0], base_rgb[1], base_rgb[2], 255]);
        }
        PaintCanvas::new(w, h, base, None)
    }

    fn pixel(c: &PaintCanvas, x: u32, y: u32) -> [u8; 4] {
        let off = ((y * c.width() + x) as usize) * 4;
        [c.layer()[off], c.layer()[off + 1], c.layer()[off + 2], c.layer()[off + 3]]
    }

    #[test]
    fn self_crossing_stroke_at_half_opacity_does_not_pile_up() {
        let mut c = solid_canvas(64, 64, [20, 30, 40]);
        let opts = StrokeOpts { tool: DrawTool::Brush, color: [200, 40, 60], size: 10.0, opacity: 0.5 };
        // Cross (32, 32) twice in one stroke: horizontally, then loop back vertically through it.
        c.begin_stroke(10.0, 32.0, false, opts);
        c.extend_stroke(54.0, 32.0);
        c.extend_stroke(54.0, 10.0);
        c.extend_stroke(32.0, 10.0);
        c.extend_stroke(32.0, 54.0);
        c.end_stroke();

        let single = pixel(&c, 16, 32);
        let crossed = pixel(&c, 32, 32);
        assert_eq!(single[3], 128);
        assert_eq!(crossed, single, "crossing pixel must keep the same 50% opacity");

        // A second stroke over the same pixel DOES layer on top (0.5 + 128/255 * 0.5 -> 192).
        c.begin_stroke(32.0, 32.0, false, opts);
        c.end_stroke();
        assert_eq!(pixel(&c, 32, 32)[3], 192);
    }

    #[test]
    fn eraser_clears_drawn_pixels() {
        let mut c = solid_canvas(32, 32, [10, 20, 30]);
        let brush = StrokeOpts { tool: DrawTool::Brush, color: [255, 0, 0], size: 8.0, opacity: 1.0 };
        c.begin_stroke(16.0, 16.0, false, brush);
        c.end_stroke();
        assert_eq!(pixel(&c, 16, 16), [255, 0, 0, 255]);

        let eraser = StrokeOpts { tool: DrawTool::Eraser, color: [0, 0, 0], size: 16.0, opacity: 1.0 };
        c.begin_stroke(16.0, 16.0, false, eraser);
        c.end_stroke();
        assert_eq!(pixel(&c, 16, 16), [0, 0, 0, 0]);
        assert!(c.png().is_none());
    }

    #[test]
    fn undo_restores_and_caps_at_twenty() {
        let mut c = solid_canvas(32, 32, [10, 20, 30]);
        for i in 0..25u8 {
            let opts = StrokeOpts { tool: DrawTool::Brush, color: [i * 10, 0, 0], size: 6.0, opacity: 1.0 };
            c.begin_stroke(16.0, 16.0, false, opts);
            c.end_stroke();
        }
        assert_eq!(c.undo_steps(), UNDO_LIMIT);
        assert_eq!(pixel(&c, 16, 16)[0], 240);

        assert!(c.undo());
        assert_eq!(pixel(&c, 16, 16)[0], 230);
        assert_eq!(c.undo_steps(), UNDO_LIMIT - 1);

        let mut count = 1;
        while c.undo() {
            count += 1;
        }
        assert_eq!(count, UNDO_LIMIT);
        assert!(!c.undo());
    }

    #[test]
    fn undo_puts_back_exactly_what_a_stroke_went_over() {
        let mut c = solid_canvas(64, 48, [10, 20, 30]);
        c.place_image(&image::RgbaImage::from_fn(64, 48, |x, y| image::Rgba([x as u8, y as u8, 7, 200])));
        let (layer, seen) = (c.layer().to_vec(), c.composite_bgra().to_vec());
        let opts = StrokeOpts { tool: DrawTool::Brush, color: [255, 0, 0], size: 9.0, opacity: 0.6 };
        c.begin_stroke(5.0, 40.0, false, opts);
        c.extend_stroke(70.0, 12.0);
        c.end_stroke();
        assert_ne!(c.layer(), layer);
        // and one that went past the texture
        c.begin_stroke(300.0, 300.0, false, opts);
        c.end_stroke();
        assert!(c.undo() && c.undo());
        assert_eq!((c.layer(), c.composite_bgra()), (&layer[..], &seen[..]));
    }

    #[test]
    fn pick_reads_base_where_clear_and_layer_where_drawn() {
        let mut c = solid_canvas(32, 32, [12, 134, 210]);
        assert_eq!(c.pick(5.0, 5.0), [12, 134, 210]);

        let brush = StrokeOpts { tool: DrawTool::Brush, color: [240, 20, 10], size: 6.0, opacity: 1.0 };
        c.begin_stroke(16.0, 16.0, false, brush);
        c.end_stroke();
        assert_eq!(c.pick(16.0, 16.0), [240, 20, 10]);
        assert_eq!(c.pick(2.0, 2.0), [12, 134, 210]);
    }

    #[test]
    fn empty_canvas_gives_none_png_and_non_empty_encodes() {
        let mut c = solid_canvas(16, 16, [50, 60, 70]);
        assert!(c.png().is_none());

        let brush = StrokeOpts { tool: DrawTool::Brush, color: [100, 150, 200], size: 4.0, opacity: 1.0 };
        c.begin_stroke(8.0, 8.0, false, brush);
        c.end_stroke();
        let bytes = c.png().expect("non-empty layer should encode PNG");
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (16, 16));
        assert_eq!(decoded.get_pixel(8, 8).0, [100, 150, 200, 255]);

        c.clear();
        assert!(c.png().is_none());
        assert!(c.undo());
        assert!(c.png().is_some());
    }

    #[test]
    fn place_image_stretches_and_shift_draws_line() {
        let mut c = solid_canvas(32, 32, [0, 0, 0]);
        let small = image::RgbaImage::from_pixel(4, 4, image::Rgba([11, 22, 33, 255]));
        c.place_image(&small);
        assert_eq!(pixel(&c, 0, 0), [11, 22, 33, 255]);
        assert_eq!(pixel(&c, 31, 31), [11, 22, 33, 255]);
        assert!(c.undo());
        assert!(c.is_empty());

        // Shift continues a straight line from where the previous stroke ended.
        let brush = StrokeOpts { tool: DrawTool::Brush, color: [255, 255, 255], size: 4.0, opacity: 1.0 };
        c.begin_stroke(4.0, 16.0, false, brush);
        c.end_stroke();
        c.begin_stroke(28.0, 16.0, true, brush);
        c.end_stroke();
        assert_eq!(pixel(&c, 16, 16), [255, 255, 255, 255]);
    }

    #[test]
    fn stroke_on_1024_texture_is_fast() {
        let mut c = solid_canvas(1024, 1024, [60, 70, 80]);
        let opts = StrokeOpts { tool: DrawTool::Brush, color: [200, 40, 60], size: 24.0, opacity: 0.7 };
        let t0 = Instant::now();
        c.begin_stroke(100.0, 100.0, false, opts);
        let begin_dur = t0.elapsed();
        let mut max_step = std::time::Duration::ZERO;
        let mut max_step_with_copy = std::time::Duration::ZERO;
        for i in 1..=20 {
            let s0 = Instant::now();
            c.extend_stroke(100.0 + i as f32 * 12.0, 100.0 + i as f32 * 8.0);
            let step = s0.elapsed();
            let frame_bytes = c.composite_bgra().to_vec();
            let step_copy = s0.elapsed();
            std::hint::black_box(&frame_bytes);
            max_step = max_step.max(step);
            max_step_with_copy = max_step_with_copy.max(step_copy);
        }
        c.end_stroke();
        let total = t0.elapsed();
        eprintln!(
            "1024x1024 stroke: begin={begin_dur:?}, 20 moves total={total:?}, max_step={max_step:?}, max_step+4MB_copy={max_step_with_copy:?}"
        );
        assert!(!c.is_empty());
    }
}
