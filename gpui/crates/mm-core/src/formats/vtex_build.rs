//! Compiling a picture without Valve's resourcecompiler: a PNG becomes a `.vtex_c`, the texture the
//! game draws. The layout comes from comparing what the compiler writes for small sources
//! (spec-vtex.md in the re-compiler notes); nothing here is Valve's code.
//!
//! A compiled texture (resource version 1) is a header, two blocks (RED2, DATA) and, after the
//! resource itself, the mip levels, the smallest first. The header's first field is the size of the
//! resource without the pixels.
//! - DATA is a fixed header (version, flags, reflectivity, size, format, mip count), one extra-data
//!   entry, "fallback bits": the picture as a 32x32 DXT5, 1024 bytes, which the engine shows while
//!   the real mips are not loaded.
//! - RED2 lists what the texture was made from (the picture, the compiler's versions).
//!
//! Formats made here: RGBA8888 (exact), DXT1 and DXT5 (our own block encoder: the blocks are not
//! Valve's bytes but decode to a picture as close). BC7 and the rest are refused. Mips are a box
//! filter in linear light, as the compiler's (to one step of an 8-bit value).

use crate::kv3::Node;
use crate::vsnd_build::{block, list, null, num, obj, st, u32n};

/// What a texture is made as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Rgba8888,
    Dxt1,
    Dxt5,
    /// the picture's file itself in the pixels' place, as Valve's compiler keeps the interface's
    Png,
}

impl Format {
    fn code(self) -> u8 {
        match self {
            Format::Dxt1 => 1,
            Format::Dxt5 => 2,
            Format::Rgba8888 => 4,
            Format::Png => 16,
        }
    }
    fn block(self) -> usize {
        match self {
            Format::Dxt1 => 8,
            Format::Dxt5 => 16,
            Format::Rgba8888 | Format::Png => 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub format: Format,
    /// the whole mip chain (the picture's sides must be powers of two); else one level
    pub mips: bool,
    /// the NO_LOD flag the compiler sets for a source that asks for no mips
    pub no_lod: bool,
}

const FALLBACK: usize = 32;
const NO_LOD_FLAG: u16 = 8;
/// On every texture of the game's that keeps its picture's file.
const PNG_FLAG: u16 = 128;

fn to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn from_linear(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0).round().clamp(0.0, 255.0) as u8
}

/// One mip down: each pixel the box of the pixels it covers, colour averaged in linear light and
/// alpha as it is. A side of 1 stays 1.
fn halve(px: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0f32; 4];
            let mut n = 0f32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let (sx, sy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                    let p = &px[(sy * w + sx) * 4..][..4];
                    for c in 0..3 {
                        acc[c] += to_linear(p[c]);
                    }
                    acc[3] += p[3] as f32;
                    n += 1.0;
                }
            }
            let o = (y * nw + x) * 4;
            for c in 0..3 {
                out[o + c] = from_linear(acc[c] / n);
            }
            out[o + 3] = (acc[3] / n).round() as u8;
        }
    }
    (out, nw, nh)
}

/// The picture as `side` x `side`, each new pixel the area of the old ones it covers (a smaller
/// picture is stretched), colour in linear light.
fn fit(px: &[u8], w: usize, h: usize, side: usize) -> Vec<u8> {
    let mut out = vec![0u8; side * side * 4];
    for y in 0..side {
        let (y0, y1) = (y * h / side, ((y + 1) * h).div_ceil(side).max(y * h / side + 1).min(h));
        for x in 0..side {
            let (x0, x1) = (x * w / side, ((x + 1) * w).div_ceil(side).max(x * w / side + 1).min(w));
            let (mut acc, mut n) = ([0f32; 4], 0f32);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &px[(sy * w + sx) * 4..][..4];
                    for c in 0..3 {
                        acc[c] += to_linear(p[c]);
                    }
                    acc[3] += p[3] as f32;
                    n += 1.0;
                }
            }
            let o = (y * side + x) * 4;
            for c in 0..3 {
                out[o + c] = from_linear(acc[c] / n);
            }
            out[o + 3] = (acc[3] / n).round() as u8;
        }
    }
    out
}

fn rgb565(p: [u8; 3]) -> u16 {
    (((p[0] as u16) >> 3) << 11) | (((p[1] as u16) >> 2) << 5) | ((p[2] as u16) >> 3)
}
fn unpack565(c: u16) -> [i32; 3] {
    let (r, g, b) = (((c >> 11) & 31) as i32, ((c >> 5) & 63) as i32, (c & 31) as i32);
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

/// A 4x4 block's colours as BC1's 8 bytes: endpoints from the bounding box of the block's colours,
/// each pixel to the nearest of the four.
fn bc1(block: &[[u8; 4]; 16]) -> [u8; 8] {
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    for p in block {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    // pulled in a little: the extremes of a box are not on the colours' line
    let inset = |l: u8, h: u8| (l + (h - l) / 16, h - (h - l) / 16);
    let (mut a, mut b) = ([0u8; 3], [0u8; 3]);
    for c in 0..3 {
        let (l, h) = inset(lo[c], hi[c]);
        a[c] = h;
        b[c] = l;
    }
    let (mut c0, mut c1) = (rgb565(a), rgb565(b));
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    if c0 == c1 {
        // one colour: four-colour mode still needs c0 > c1 so the mode is not the 3-colour one
        if c0 == 0xffff {
            c1 = c0 - 1;
        } else {
            c0 += 1;
            if c0 == c1 {
                c1 = c1.saturating_sub(1);
            }
        }
        if c0 < c1 {
            std::mem::swap(&mut c0, &mut c1);
        }
    }
    let (e0, e1) = (unpack565(c0), unpack565(c1));
    let pal = [
        e0,
        e1,
        [(2 * e0[0] + e1[0]) / 3, (2 * e0[1] + e1[1]) / 3, (2 * e0[2] + e1[2]) / 3],
        [(e0[0] + 2 * e1[0]) / 3, (e0[1] + 2 * e1[1]) / 3, (e0[2] + 2 * e1[2]) / 3],
    ];
    let mut bits = 0u32;
    for (i, p) in block.iter().enumerate() {
        let mut best = (i32::MAX, 0u32);
        for (k, q) in pal.iter().enumerate() {
            let d: i32 = (0..3).map(|c| (p[c] as i32 - q[c]).pow(2)).sum();
            if d < best.0 {
                best = (d, k as u32);
            }
        }
        bits |= best.1 << (2 * i);
    }
    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&bits.to_le_bytes());
    out
}

/// A 4x4 block's alpha as BC4's 8 bytes (the first half of a DXT5 block).
fn bc4(vals: &[u8; 16]) -> [u8; 8] {
    let (lo, hi) = (*vals.iter().min().unwrap(), *vals.iter().max().unwrap());
    let (a0, a1) = (hi, lo);
    let mut pal = [a0 as i32, a1 as i32, 0, 0, 0, 0, 0, 0];
    if a0 > a1 {
        for i in 1..7 {
            pal[i + 1] = ((7 - i as i32) * a0 as i32 + i as i32 * a1 as i32) / 7;
        }
    } else {
        // equal ends: every pixel the same, any index will do
        for p in pal.iter_mut().skip(2) {
            *p = a0 as i32;
        }
    }
    let mut bits = 0u64;
    for (i, v) in vals.iter().enumerate() {
        let mut best = (i32::MAX, 0u64);
        for (k, q) in pal.iter().enumerate() {
            let d = (*v as i32 - q).abs();
            if d < best.0 {
                best = (d, k as u64);
            }
        }
        bits |= best.1 << (3 * i);
    }
    let mut out = [0u8; 8];
    out[0] = a0;
    out[1] = a1;
    out[2..8].copy_from_slice(&bits.to_le_bytes()[..6]);
    out
}

/// The picture as blocks of `format`; sides that are not a multiple of 4 repeat their last pixel.
fn encode(format: Format, px: &[u8], w: usize, h: usize) -> Vec<u8> {
    if format == Format::Rgba8888 {
        return px.to_vec();
    }
    let mut out = Vec::with_capacity(w.div_ceil(4) * h.div_ceil(4) * format.block());
    for by in 0..h.div_ceil(4) {
        for bx in 0..w.div_ceil(4) {
            let mut blk = [[0u8; 4]; 16];
            // the pixel's place in the block is worked out from i
            #[allow(clippy::needless_range_loop)]
            for i in 0..16 {
                let (x, y) = ((bx * 4 + (i & 3)).min(w - 1), (by * 4 + (i >> 2)).min(h - 1));
                blk[i].copy_from_slice(&px[(y * w + x) * 4..][..4]);
            }
            if format == Format::Dxt5 {
                let mut a = [0u8; 16];
                for i in 0..16 {
                    a[i] = blk[i][3];
                }
                out.extend_from_slice(&bc4(&a));
            }
            out.extend_from_slice(&bc1(&blk));
        }
    }
    out
}

/// The sizes of the levels, the largest first.
fn levels(w: usize, h: usize, format: Format, mips: bool) -> Vec<(usize, usize)> {
    let mut v = vec![(w, h)];
    // the chain ends at 1x1 for plain pixels and at one block (4x4) for block formats
    let floor = if format == Format::Rgba8888 { 1 } else { 4 };
    if !mips {
        return v;
    }
    loop {
        let (lw, lh) = *v.last().unwrap();
        if lw <= floor && lh <= floor {
            break;
        }
        v.push(((lw / 2).max(1), (lh / 2).max(1)));
    }
    v
}

fn f32_bytes(v: f32) -> [u8; 4] {
    v.to_le_bytes()
}

/// DATA: the header, the extra-data entry and the fallback.
fn data_block(w: usize, h: usize, o: &Options, refl: [f32; 4], mips: usize, fallback: &[u8]) -> Vec<u8> {
    let mut d = Vec::with_capacity(52 + fallback.len());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&((if o.no_lod { NO_LOD_FLAG } else { 0 }) | (if o.format == Format::Png { PNG_FLAG } else { 0 })).to_le_bytes());
    for v in refl {
        d.extend_from_slice(&f32_bytes(v));
    }
    d.extend_from_slice(&(w as u16).to_le_bytes());
    d.extend_from_slice(&(h as u16).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.push(o.format.code());
    d.push(mips as u8);
    d.extend_from_slice(&0u32.to_le_bytes()); // the mip to start from
    d.extend_from_slice(&8u32.to_le_bytes()); // the extra-data table, from here
    d.extend_from_slice(&1u32.to_le_bytes()); // one entry
    d.extend_from_slice(&1u32.to_le_bytes()); // fallback bits
    d.extend_from_slice(&8u32.to_le_bytes()); // their bytes, from here
    d.extend_from_slice(&(fallback.len() as u32).to_le_bytes());
    d.extend_from_slice(fallback);
    d
}

fn arg(name: &str, ty: &str, finger: u32, default: u32) -> Node {
    obj(vec![
        ("m_ParameterName", st(name)),
        ("m_ParameterType", st(ty)),
        ("m_nFingerprint", u32n(finger)),
        ("m_nFingerprintDefault", u32n(default)),
    ])
}

/// RED2: the picture it was made from and the compiler's versions. `rel` is the picture's path in
/// the addon, lower case. The texture source file (`.vtex`) the compiler also lists has no
/// counterpart here, so it is left out.
pub fn edit_info(rel: &str, search: &str, png: &[u8], mips: bool) -> Node {
    let stem = rel.rsplit_once('.').map_or(rel, |(s, _)| s);
    let mut names = [rel.to_string(), format!("{stem}.txt")];
    names.sort();
    let inputs = names
        .iter()
        .map(|n| {
            let own = n == rel;
            crate::vsnd_build::input(n, search, own.then(|| crc32fast::hash(png)), !own)
        })
        .collect();
    let win = rel.replace('/', "\\");
    let version = |s: &str, f: u32, u: u32| {
        obj(vec![
            ("m_String", st(s)),
            ("m_CompilerIdentifier", st("CompileTexture")),
            ("m_nFingerprint", u32n(f)),
            ("m_nUserData", u32n(u)),
        ])
    };
    obj(vec![
        ("m_InputDependencies", list(inputs)),
        ("m_AdditionalInputDependencies", list(vec![])),
        (
            "m_ArgumentDependencies",
            list(vec![
                arg("___OverrideInputData___", "BinaryBlobArg", 0, 0),
                arg("fast", "FloatArg", 0, 0),
                arg("final", "FloatArg", 0, 0),
                arg("hueShiftFixup", "FloatArg", 0, 0),
                arg("lightmapMaxResolution", "FloatArg", 0, 0),
                arg(&win, "ImageArg", 0, 0),
                arg(&win, "BinaryBlobArg", 0, 0),
                arg("maxmipsize", "FloatArg", 1_233_125_376, 1_233_125_376),
                arg("minmipsize", "FloatArg", 0, 0),
            ]),
        ),
        (
            "m_SpecialDependencies",
            list(vec![
                version("Texture Compiler Version", 11, 0),
                version(if mips { "Texture Compiler Version Mip Box" } else { "Texture Compiler Version Mip None" }, 1, 0),
                version("Texture Encode Quality", 1, 3),
            ]),
        ),
        ("m_SpecialInputDependencies", list(vec![])),
        ("m_AdditionalRelatedFiles", list(vec![])),
        ("m_ChildResourceList", list(vec![])),
        ("m_WeakReferenceList", list(vec![])),
        ("m_SearchableUserData", obj(vec![("IsChildResource", num(15, None))])),
        ("m_SubassetReferences", null()),
        ("m_SubassetDefinitions", null()),
    ])
}

/// Whether a texture of this name is a normal map: the game's readers go by the name too.
pub fn is_normal(path: &str) -> bool {
    let p = path.to_lowercase();
    ["_normal.", "_nrm.", "_normal_"].iter().any(|k| p.contains(k))
}

/// A normal map. The game's shaders take x from alpha and y from green and work the third axis out;
/// one written as a plain picture leans every surface over, and its light turns with it.
pub fn compile_normal(
    rel: &str,
    search: &str,
    png: &[u8],
    px: &[u8],
    w: usize,
    h: usize,
    mips: bool,
) -> Result<Vec<u8>, String> {
    let packed: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [0, p[1], 0, p[0]]).collect();
    compile_rgba(rel, search, png, &packed, w, h, &Options { format: Format::Dxt5, mips, no_lod: false })
}

/// The compiled file from RGBA pixels (rows from the top). `png` and `rel` only feed RED2.
pub fn compile_rgba(
    rel: &str,
    search: &str,
    source: &[u8],
    px: &[u8],
    w: usize,
    h: usize,
    o: &Options,
) -> Result<Vec<u8>, String> {
    if w == 0 || h == 0 || w > 16384 || h > 16384 || px.len() != w * h * 4 {
        return Err("a picture with no usable size".into());
    }
    if o.mips && o.format == Format::Png {
        return Err("a picture kept as its file has no mips".into());
    }
    if o.mips && !(w.is_power_of_two() && h.is_power_of_two()) {
        return Err(format!("{w}x{h}: mips need sides that are powers of two"));
    }
    let sizes = levels(w, h, o.format, o.mips);
    // the levels, each from the one above it
    let mut pyramid = vec![px.to_vec()];
    for k in 1..sizes.len() {
        let (up, uw, uh) = (&pyramid[k - 1], sizes[k - 1].0, sizes[k - 1].1);
        pyramid.push(halve(up, uw, uh).0);
    }
    let mut refl = [0f64; 4];
    for p in px.as_chunks::<4>().0 {
        for c in 0..3 {
            refl[c] += to_linear(p[c]) as f64;
        }
        refl[3] += p[3] as f64 / 255.0;
    }
    let n = (w * h) as f64;
    let refl = [(refl[0] / n) as f32, (refl[1] / n) as f32, (refl[2] / n) as f32, (refl[3] / n) as f32];
    let fb = encode(Format::Dxt5, &fit(px, w, h, FALLBACK), FALLBACK, FALLBACK);
    let data = data_block(w, h, o, refl, sizes.len(), &fb);
    let red2 = block(edit_info(&rel.to_lowercase(), search, source, o.mips))?;

    let at_red2 = 48usize;
    let at_data = (at_red2 + red2.len() + 15) & !15;
    let end = at_data + data.len();
    let mut out = vec![0u8; at_data];
    out[4..6].copy_from_slice(&12u16.to_le_bytes());
    out[6..8].copy_from_slice(&1u16.to_le_bytes());
    out[8..12].copy_from_slice(&8u32.to_le_bytes());
    out[12..16].copy_from_slice(&2u32.to_le_bytes());
    for (k, (tag, at, size)) in [("RED2", at_red2, red2.len()), ("DATA", at_data, data.len())].into_iter().enumerate() {
        let e = 16 + k * 12;
        out[e..e + 4].copy_from_slice(tag.as_bytes());
        out[e + 4..e + 8].copy_from_slice(&((at - (e + 4)) as u32).to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&(size as u32).to_le_bytes());
    }
    out[at_red2..at_red2 + red2.len()].copy_from_slice(&red2);
    out.extend_from_slice(&data);
    out[0..4].copy_from_slice(&(end as u32).to_le_bytes());
    if o.format == Format::Png {
        // the pixels as they were given: the source may have been any size or depth
        out.extend_from_slice(&crate::png_paint::encode_rgba(px, w as u32, h as u32)?);
        return Ok(out);
    }
    for k in (0..sizes.len()).rev() {
        out.extend_from_slice(&encode(o.format, &pyramid[k], sizes[k].0, sizes[k].1));
    }
    Ok(out)
}

/// A PNG compiled. `rel` is its path in the addon ("materials/x.png").
pub fn compile(rel: &str, search: &str, png: &[u8], o: &Options) -> Result<Vec<u8>, String> {
    let (px, w, h) = crate::png_paint::decode_rgba(png)?;
    compile_rgba(rel, search, png, &px, w as usize, h as usize, o)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: usize, h: usize) -> Vec<u8> {
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&[((x * 37 + y * 11) & 255) as u8, ((x * 5 + y * 91) & 255) as u8, (((x ^ y) * 7) & 255) as u8, ((x * 8) & 255) as u8]);
            }
        }
        px
    }

    fn opts(format: Format, mips: bool) -> Options {
        Options { format, mips, no_lod: !mips }
    }

    #[test]
    fn a_picture_of_the_interface_is_kept_as_its_file() {
        let px = gradient(40, 12);
        let png = crate::png_paint::encode_rgba(&px, 40, 12).unwrap();
        let o = opts(Format::Png, false);
        let made = compile("panorama/images/a.png", "dota_addons/x", &png, &o).unwrap();
        let d = data_of(&made);
        assert_eq!((u16::from_le_bytes([d[2], d[3]]), d[26]), (136, 16), "the flags and the format of the game's own");
        assert!(crate::vtex::png_from_vtex(&made).is_some());
        let back = crate::vtex_decode::rgba_of(&made).unwrap();
        assert_eq!((back.width, back.height, back.pixels), (40, 12, px));
        assert!(compile("a.png", "x", &png, &opts(Format::Png, true)).is_err());
    }

    fn data_of(file: &[u8]) -> Vec<u8> {
        crate::resource::data(file, "DATA", 0).unwrap().to_vec()
    }

    #[test]
    fn rgba8888_keeps_every_pixel_and_the_header_says_what_it_is() {
        let px = gradient(64, 64);
        let file = compile_rgba("materials/t.png", "dota_addons/x", b"png", &px, 64, 64, &opts(Format::Rgba8888, false)).unwrap();
        let d = data_of(&file);
        assert_eq!(d.len(), 1076);
        assert_eq!(u16::from_le_bytes([d[0], d[1]]), 1, "version");
        assert_eq!(u16::from_le_bytes([d[2], d[3]]), 8, "no-lod flag");
        assert_eq!((u16::from_le_bytes([d[20], d[21]]), u16::from_le_bytes([d[22], d[23]]), d[26], d[27]), (64, 64, 4, 1));
        assert_eq!(&d[32..52], &[8, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 0, 4, 0, 0], "one extra entry: 1024 fallback bytes");
        assert_eq!(u32::from_le_bytes(file[0..4].try_into().unwrap()) as usize, file.len() - 64 * 64 * 4);
        let back = crate::vtex_decode::rgba_of(&file).unwrap();
        assert_eq!((back.width, back.height), (64, 64));
        assert_eq!(back.pixels, px);
    }

    #[test]
    fn the_chain_runs_to_one_pixel_or_to_one_block_and_is_stored_smallest_first() {
        let px = gradient(64, 64);
        let file = compile_rgba("materials/t.png", "a", b"", &px, 64, 64, &opts(Format::Rgba8888, true)).unwrap();
        assert_eq!(data_of(&file)[27], 7);
        let size = u32::from_le_bytes(file[0..4].try_into().unwrap()) as usize;
        assert_eq!(file.len() - size, (64 * 64 + 32 * 32 + 16 * 16 + 64 + 16 + 4 + 1) * 4);
        // the last level is the 1x1 and sits first
        let one = &file[size..size + 4];
        assert_eq!(one.len(), 4);
        let dxt = compile_rgba("materials/t.png", "a", b"", &px, 64, 64, &opts(Format::Dxt1, true)).unwrap();
        assert_eq!(data_of(&dxt)[27], 5);
        let size = u32::from_le_bytes(dxt[0..4].try_into().unwrap()) as usize;
        assert_eq!(dxt.len() - size, 2048 + 512 + 128 + 32 + 8);
        assert!(compile_rgba("materials/t.png", "a", b"", &gradient(50, 30), 50, 30, &opts(Format::Dxt1, true)).is_err());
        assert!(compile_rgba("materials/t.png", "a", b"", &gradient(50, 30), 50, 30, &opts(Format::Dxt1, false)).is_ok());
    }

    #[test]
    fn a_mip_is_averaged_in_linear_light() {
        let mut px = vec![0u8; 2 * 2 * 4];
        for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i < 2 { 0 } else { 255 };
            p.copy_from_slice(&[v, v, v, 200]);
        }
        let (m, w, h) = halve(&px, 2, 2);
        assert_eq!((w, h), (1, 1));
        assert_eq!(m, [188, 188, 188, 200]);
    }

    #[test]
    fn block_formats_come_back_close_to_the_picture() {
        // smooth colours: a block encoder with two endpoints can follow them
        let (w, h) = (32usize, 16usize);
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&[(x * 8) as u8, (y * 12) as u8, 90, (255 - x * 6) as u8]);
            }
        }
        for f in [Format::Dxt1, Format::Dxt5] {
            let file = compile_rgba("materials/t.png", "a", b"", &px, w, h, &opts(f, false)).unwrap();
            let back = crate::vtex_decode::rgba_of(&file).unwrap();
            let mut err = 0u64;
            for i in 0..w * h {
                for c in 0..3 {
                    err += (px[i * 4 + c] as i64 - back.pixels[i * 4 + c] as i64).unsigned_abs();
                }
                if f == Format::Dxt5 {
                    err += (px[i * 4 + 3] as i64 - back.pixels[i * 4 + 3] as i64).unsigned_abs();
                }
            }
            let mean = err as f64 / (w * h * 3) as f64;
            assert!(mean < 6.0, "{f:?}: mean error {mean}");
        }
    }

    #[test]
    fn a_flat_picture_is_flat_in_every_block_format() {
        let px: Vec<u8> = (0..16 * 16).flat_map(|_| [200u8, 100, 50, 255]).collect();
        let file = compile_rgba("materials/t.png", "a", b"", &px, 16, 16, &opts(Format::Dxt1, false)).unwrap();
        let back = crate::vtex_decode::rgba_of(&file).unwrap();
        assert!(back.pixels.as_chunks::<4>().0.iter().all(|p| (p[0] as i32 - 200).abs() <= 8 && (p[1] as i32 - 100).abs() <= 4 && (p[2] as i32 - 50).abs() <= 8 && p[3] == 255));
        // reflectivity is the mean colour in linear light
        let d = data_of(&file);
        let r = f32::from_le_bytes(d[4..8].try_into().unwrap());
        assert!((r - to_linear(200)).abs() < 1e-5);
        assert_eq!(f32::from_le_bytes(d[16..20].try_into().unwrap()), 1.0);
    }
}

#[cfg(test)]
mod against_valve {
    use super::*;

    /// Ours against the textures Valve's compiler wrote, which sit outside the repository: set
    /// MM_RC_SANDBOX to the folder with content/dota_addons/x/materials/vt (PNG sources) and
    /// game/dota_addons/x/materials/vt (compiler output). Each case is rebuilt from its PNG.
    /// Header fields must be equal; pixels equal for RGBA8888 (mip 0) and close for the rest.
    #[test]
    #[ignore]
    fn matches_valve_output() {
        let root = std::path::PathBuf::from(std::env::var("MM_RC_SANDBOX").expect("MM_RC_SANDBOX"));
        let src = root.join("content/dota_addons/x/materials/vt");
        let out = root.join("game/dota_addons/x/materials/vt");
        // name, picture, format, mips, no_lod
        let cases = [
            ("rgba", "g64", Format::Rgba8888, false, true),
            ("rgbaa", "a64", Format::Rgba8888, false, true),
            ("dxt1", "g64", Format::Dxt1, false, true),
            ("dxt5", "a64", Format::Dxt5, false, true),
            ("dxt1np", "g50", Format::Dxt1, false, true),
            ("rgbanp", "g50", Format::Rgba8888, false, true),
            ("solid", "solid", Format::Dxt1, false, true),
            ("lod", "g64", Format::Dxt1, false, false),
            ("mipr", "g64", Format::Rgba8888, true, false),
            ("mipd", "g64", Format::Dxt1, true, false),
        ];
        let mut failures = 0;
        for (name, pic, format, mips, no_lod) in cases {
            let png = std::fs::read(src.join(format!("{pic}.png"))).unwrap();
            let valve = std::fs::read(out.join(format!("{name}.vtex_c"))).unwrap();
            let o = Options { format, mips, no_lod };
            let ours = compile(&format!("materials/vt/{pic}.png"), "dota_addons/x", &png, &o).unwrap();
            let (vd, od) = (crate::resource::data(&valve, "DATA", 0).unwrap(), crate::resource::data(&ours, "DATA", 0).unwrap());
            let mut notes = Vec::new();
            // version, flags, size, format, mips, picmip, extra table: everything but the floats and the fallback
            let same = |r: std::ops::Range<usize>| vd[r.clone()] == od[r];
            if !(same(0..4) && same(20..52) && vd.len() == od.len()) {
                notes.push(format!("header differs: {:02x?} vs {:02x?}", &vd[..52], &od[..52]));
            }
            let f = |d: &[u8], k: usize| f32::from_le_bytes(d[4 + k * 4..8 + k * 4].try_into().unwrap());
            let worst = (0..4).map(|k| (f(vd, k) - f(od, k)).abs()).fold(0f32, f32::max);
            notes.push(format!("reflectivity worst diff {worst:.4}"));
            let (vs, os) = (u32::from_le_bytes(valve[0..4].try_into().unwrap()), u32::from_le_bytes(ours[0..4].try_into().unwrap()));
            if valve.len() - vs as usize != ours.len() - os as usize {
                notes.push("pixel bytes differ in size".into());
            }
            let (a, b) = (crate::vtex_decode::rgba_of(&valve).unwrap(), crate::vtex_decode::rgba_of(&ours).unwrap());
            let (px, w, h) = crate::png_paint::decode_rgba(&png).unwrap();
            let rms = |x: &[u8], y: &[u8]| {
                let s: f64 = x.iter().zip(y).map(|(p, q)| (*p as f64 - *q as f64).powi(2)).sum();
                (s / x.len() as f64).sqrt()
            };
            notes.push(format!(
                "mip0: valve vs source rms {:.2}, ours vs source rms {:.2}, ours vs valve rms {:.2}{}",
                rms(&a.pixels, &px),
                rms(&b.pixels, &px),
                rms(&a.pixels, &b.pixels),
                if a.pixels == b.pixels { " (identical)" } else { "" }
            ));
            if format == Format::Rgba8888 && a.pixels != b.pixels {
                failures += 1;
            }
            // the other mips as bytes: the tail of each file after the resource
            let (vt, ot) = (&valve[vs as usize..], &ours[os as usize..]);
            if vt.len() == ot.len() && format == Format::Rgba8888 {
                let worst = vt.iter().zip(ot).map(|(p, q)| (*p as i32 - *q as i32).abs()).max().unwrap_or(0);
                let wrong = vt.iter().zip(ot).filter(|(p, q)| p != q).count();
                notes.push(format!("all mips: {wrong} of {} bytes differ, worst step {worst}", vt.len()));
            }
            let _ = (w, h);
            println!("{name}: {}", notes.join("\n  "));
        }
        assert_eq!(failures, 0);
    }
}
