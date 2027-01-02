//! `modkit paint`: opened pictures in other colours, their shapes and alpha kept. A black HUD, a
//! yellow top bar, a skin in another colour are the game's own pictures painted over.

use std::path::{Path, PathBuf};

use mm_core::png_paint;

use crate::game::{read_file, resolve, write_file};
use crate::parts::{parse_color, walk_files, Opts};
use crate::Out;

/// How a picture is painted, one step after another as the fields stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    /// degrees round the colour wheel
    pub hue: f32,
    /// 0 is grey, 1 as it was
    pub saturation: f32,
    /// every colour into this one, as light as it was
    pub tint: Option<[f64; 3]>,
    pub contrast: f32,
    pub light: f32,
}

impl Paint {
    pub fn over(&self, [r, g, b]: [u8; 3]) -> [u8; 3] {
        let mut c = [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0];
        let grey = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        if self.hue != 0.0 {
            // a turn about the grey axis
            let (sin, cos) = self.hue.to_radians().sin_cos();
            let (third, root) = ((1.0 - cos) / 3.0, sin / 3f32.sqrt());
            c = std::array::from_fn(|i| {
                c[i] * (cos + third) + c[(i + 2) % 3] * (third + root) + c[(i + 1) % 3] * (third - root)
            });
        }
        let l = grey(c);
        c = c.map(|v| l + (v - l) * self.saturation);
        if let Some(t) = self.tint {
            // dark to the colour over the lower half, the colour to white over the upper
            let t = t.map(|v| (v / 255.0) as f32);
            let top = c.iter().fold(0.0f32, |a, v| a.max(*v));
            c = t.map(|v| if top < 0.5 { v * top * 2.0 } else { v + (1.0 - v) * (top * 2.0 - 1.0) });
        }
        c.map(|v| ((((v - 0.5) * self.contrast + 0.5) * self.light).clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

/// modkit paint <png or folder> --out <dir> [--tint r,g,b] [--hue 120] [--saturation 0] [--contrast 1.2] [--light 0.5]
pub fn paint(opts: &Opts, out: Out) -> Result<u8, String> {
    let from = opts.word(0).ok_or("missing a picture or a folder of them, as modkit open writes them")?;
    let dir = PathBuf::from(opts.text("out").ok_or("missing --out <folder>")?);
    let num = |k: &str, d: f32| match opts.text(k) {
        Some(v) => v.parse::<f32>().map_err(|_| format!("--{k} takes a number, not {v}")),
        None => Ok(d),
    };
    let tint = match opts.text("tint") {
        Some(t) => Some(parse_color(t).ok_or_else(|| format!("--tint takes a colour, 255,190,0 or #ffbe00, not {t}"))?),
        None => None,
    };
    let how = Paint {
        hue: num("hue", 0.0)?,
        saturation: num("saturation", 1.0)?,
        tint,
        contrast: num("contrast", 1.0)?,
        light: num("light", 1.0)?,
    };
    if how == (Paint { hue: 0.0, saturation: 1.0, tint: None, contrast: 1.0, light: 1.0 }) {
        return Err("say how: --tint r,g,b, --hue, --saturation, --contrast or --light".into());
    }
    let at = resolve(from);
    let files = if Path::new(&at).is_file() {
        vec![(Path::new(&at).file_name().unwrap_or_default().to_string_lossy().into_owned(), PathBuf::from(&at))]
    } else {
        walk_files(Path::new(&at))?
    };
    let mut n = 0;
    for (rel, abs) in files.into_iter().filter(|(r, _)| r.to_lowercase().ends_with(".png")) {
        let (mut px, w, h) = png_paint::decode_rgba(&read_file(&abs)?).map_err(|e| format!("{rel}: {e}"))?;
        for p in px.as_chunks_mut::<4>().0 {
            let c = how.over([p[0], p[1], p[2]]);
            p[..3].copy_from_slice(&c);
        }
        write_file(&dir.join(&rel), &png_paint::encode_rgba(&px, w, h)?)?;
        n += 1;
    }
    tell!(out, "{n} picture(s) painted into {}", dir.display());
    Ok(u8::from(n == 0))
}
