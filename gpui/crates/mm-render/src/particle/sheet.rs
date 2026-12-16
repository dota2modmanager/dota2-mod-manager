//! The frames of a particle texture, and the picture the game's `spritecard` shader reads them from.
//!
//! The shader looks a moment of a sequence up in a float picture: a sequence is three rows of it, a
//! moment two pixels. The first row says how far one frame has gone into the next, the second and the
//! third where the two frames lie in the texture and what part of the card they cover.

use serde_json::Value;

/// How many moments of a sequence the picture has, and its width.
const MOMENTS: usize = 256;
pub const WIDTH: u32 = MOMENTS as u32 * 2;
/// The rows of one sequence.
const ROWS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
struct Frame {
    time: f32,
    /// Where the whole frame lies in the texture, and where the part of it that is kept: left, top,
    /// right, bottom.
    whole: [f32; 4],
    kept: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
struct Sequence {
    clamp: bool,
    frames: Vec<Frame>,
}

/// What a texture's file says of its frames; no sequences for a plain picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet(Vec<Sequence>);

impl Sheet {
    /// From what `mm_core::loadout_sheet` makes of the file.
    pub fn read(sheet: &Value) -> Sheet {
        let four = |v: &Value| {
            let v: Vec<f32> = v.as_array()?.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
            <[f32; 4]>::try_from(v).ok()
        };
        let frame = |f: &Value| {
            let whole = four(&f["uv"])?;
            Some(Frame { time: f["time"].as_f64()? as f32, whole, kept: four(&f["crop"]).unwrap_or(whole) })
        };
        let sequence = |s: &Value| Sequence {
            clamp: s["clamp"].as_bool().unwrap_or(false),
            frames: s["frames"].as_array().into_iter().flatten().filter_map(frame).collect(),
        };
        let all: Vec<_> = sheet.as_array().into_iter().flatten().map(sequence).collect();
        // one without frames has no place in the picture, and the numbers of the others must hold
        Sheet(if all.iter().any(|s| s.frames.is_empty()) { Vec::new() } else { all })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How long each sequence lasts, in its own measure.
    pub fn lengths(&self) -> Vec<f64> {
        self.0.iter().map(|s| s.frames.iter().map(|f| f64::from(f.time)).sum()).collect()
    }

    pub fn rows(&self) -> usize {
        self.0.len() * ROWS
    }

    /// Its rows of the picture, four floats to a pixel.
    pub fn picture(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.rows() * WIDTH as usize * 4);
        for sequence in &self.0 {
            let moments: Vec<_> = (0..MOMENTS).map(|m| sequence.at(m as f32 / MOMENTS as f32)).collect();
            let clamp = if sequence.clamp { 1.0 } else { 0.0 };
            for (_, _, [from, to]) in &moments {
                out.extend([*from, *to, clamp, 0.0].repeat(2));
            }
            for second in [false, true] {
                for (a, b, _) in &moments {
                    let seen = covers(a, b);
                    out.extend(within(if second { b } else { a }, &seen));
                    out.extend(seen);
                }
            }
        }
        out
    }
}

impl Sequence {
    /// The frame at a part of the sequence, the one after it, and how far it is into that one when the
    /// moment begins and when it ends.
    fn at(&self, part: f32) -> (&Frame, &Frame, [f32; 2]) {
        let total: f32 = self.frames.iter().map(|f| f.time).sum();
        let last = self.frames.len() - 1;
        let mut left = part * total;
        let mut i = 0;
        while i < last && left >= self.frames[i].time {
            left -= self.frames[i].time;
            i += 1;
        }
        let next = if self.clamp { (i + 1).min(last) } else { (i + 1) % self.frames.len() };
        let frame = &self.frames[i];
        // the last frame of a sheet may last no time at all
        let into = |t: f32| if frame.time > 0.0 { (t / frame.time).clamp(0.0, 1.0) } else { 0.0 };
        (frame, &self.frames[next], [into(left), into(left + total / MOMENTS as f32)])
    }
}

/// The part of the card two frames cover between them.
fn covers(a: &Frame, b: &Frame) -> [f32; 4] {
    let part = |f: &Frame| {
        let [left, top, right, bottom] = f.whole;
        let size = |v: f32| if v == 0.0 { 1.0 } else { v };
        let (wide, tall) = (size(right - left), size(bottom - top));
        [(f.kept[0] - left) / wide, (f.kept[1] - top) / tall, (f.kept[2] - left) / wide, (f.kept[3] - top) / tall]
    };
    let (a, b) = (part(a), part(b));
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// That part of a frame, in the texture.
fn within(f: &Frame, part: &[f32; 4]) -> [f32; 4] {
    let [left, top, right, bottom] = f.whole;
    let (wide, tall) = (right - left, bottom - top);
    [left + part[0] * wide, top + part[1] * tall, left + part[2] * wide, top + part[3] * tall]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_moment_names_its_frame_and_how_far_the_next_one_is() {
        let frame = |left: f32, time: f32| json!({ "time": time, "uv": [left, 0.0, left + 0.5, 1.0], "crop": [left + 0.125, 0.0, left + 0.5, 1.0] });
        let sheet = Sheet::read(&json!([{ "id": 0, "clamp": true, "frames": [frame(0.0, 1.0), frame(0.5, 0.0)] }]));
        assert_eq!((sheet.len(), sheet.rows(), sheet.lengths()), (1, 3, vec![1.0]));
        let picture = sheet.picture();
        let pixel = |x: usize, y: usize| &picture[(y * WIDTH as usize + x) * 4..][..4];
        assert_eq!(picture.len(), 3 * WIDTH as usize * 4);
        // half way through the first frame, and it is half the second
        assert_eq!(pixel(256, 0), [0.5, 0.5 + 1.0 / 256.0, 1.0, 0.0]);
        assert_eq!(pixel(256, 1), [0.125, 0.0, 0.5, 1.0]);
        assert_eq!(pixel(257, 1), [0.25, 0.0, 1.0, 1.0]);
        assert_eq!(pixel(256, 2), [0.625, 0.0, 1.0, 1.0]);
    }
}
