//! The largest mip of a compiled texture (`.vtex_c`) as 8-bit RGBA, for what used to be one
//! ValveResourceFormat launch per picture: the game's icons, the rank medals, the textures hero
//! paint recolours. The block formats are read by `bcdec_rs` (pure Rust, MIT); a PNG kept inside
//! the file is read by the png crate. A cube, an array or a volume gives its first layer. A format
//! this does not know answers an error, and the caller falls back on the tool.

use crate::resource;

const CUBE: u16 = 0x10;
const VOLUME: u16 = 0x20;
/// The extra data that gives each mip's packed size.
const PACKED_SIZES: u32 = 4;

const DXT1: u8 = 1;
const DXT5: u8 = 2;
const I8: u8 = 3;
const RGBA8888: u8 = 4;
const JPEG_RGBA8888: u8 = 15;
const PNG_RGBA8888: u8 = 16;
const JPEG_DXT5: u8 = 17;
const PNG_DXT5: u8 = 18;
const RGBA16161616F: u8 = 10;
const BC6H: u8 = 19;
const BC7: u8 = 20;
const ATI2N: u8 = 21;
const IA88: u8 = 22;
const ATI1N: u8 = 27;
const BGRA8888: u8 = 28;

/// A decoded picture: its size and its RGBA bytes, rows from the top.
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| "texture header cut short".to_string())
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "texture header cut short".to_string())
}

/// The block's side in pixels and its size in bytes; 1 and the pixel's bytes for the plain formats.
fn layout(format: u8) -> Result<(usize, usize), String> {
    Ok(match format {
        DXT1 | ATI1N => (4, 8),
        DXT5 | BC6H | BC7 | ATI2N => (4, 16),
        I8 => (1, 1),
        IA88 => (1, 2),
        RGBA8888 | BGRA8888 => (1, 4),
        RGBA16161616F => (1, 8),
        _ => return Err(format!("texture format {format} is not read here")),
    })
}

/// Where the first mip's bytes lie in `file` and what they are: (offset, packed size, full size, layer size).
fn first_mip(file: &[u8], head: &[u8]) -> Result<(usize, usize, usize, usize), String> {
    let flags = u16_at(head, 2)?;
    let (width, height) = (u16_at(head, 20)? as usize, u16_at(head, 22)? as usize);
    let depth = (u16_at(head, 24)? as usize).max(1);
    let (format, mips) = (head[26], (head[27] as usize).max(1));
    let (side, block) = layout(format)?;
    if width == 0 || height == 0 || mips > 16 {
        return Err("a picture with no size".into());
    }
    let layers = if flags & CUBE != 0 { 6 } else { 1 };
    let sizes = |m: usize| {
        let blocks = |n: usize| (n >> m).max(1).div_ceil(side);
        let flat = blocks(width) * blocks(height) * block;
        let count = if flags & VOLUME != 0 { (depth >> m).max(1) } else if flags & CUBE != 0 { layers } else { depth };
        (flat, flat * count)
    };
    let mut packed: Vec<usize> = (0..mips).map(|m| sizes(m).1).collect();
    let list = 32 + u32_at(head, 32)? as usize;
    for i in 0..u32_at(head, 36)?.min(16) as usize {
        let entry = list + i * 12;
        if u32_at(head, entry)? != PACKED_SIZES {
            continue;
        }
        // each offset counts from where it is written
        let at = entry + 4 + u32_at(head, entry + 4)? as usize;
        if u32_at(head, at)? != 1 || u32_at(head, at + 8)? as usize != mips {
            continue;
        }
        let from = at + 4 + u32_at(head, at + 4)? as usize;
        for (m, p) in packed.iter_mut().enumerate() {
            *p = u32_at(head, from + m * 4)? as usize;
        }
    }
    // the pixels lie after the resource, the smallest mip first: the largest is the last
    let start = u32_at(file, 0)? as usize + packed[1..].iter().sum::<usize>();
    let (flat, full) = sizes(0);
    Ok((start, packed[0], full, flat))
}

/// One block of RGBA from the compressed one.
fn block_rgba(format: u8, src: &[u8], out: &mut [u8; 64]) {
    match format {
        DXT1 => bcdec_rs::bc1(src, out, 16),
        DXT5 => bcdec_rs::bc3(src, out, 16),
        BC7 => bcdec_rs::bc7(src, out, 16),
        ATI1N => {
            let mut r = [0u8; 16];
            bcdec_rs::bc4(src, &mut r, 4, false);
            for (i, v) in r.iter().enumerate() {
                out[i * 4..i * 4 + 4].copy_from_slice(&[*v, *v, *v, 255]);
            }
        }
        ATI2N => {
            let mut rg = [0u8; 32];
            bcdec_rs::bc5(src, &mut rg, 8, false);
            for i in 0..16 {
                out[i * 4..i * 4 + 4].copy_from_slice(&[rg[i * 2], rg[i * 2 + 1], 0, 255]);
            }
        }
        _ => {
            let mut rgb = [0u16; 48];
            bcdec_rs::bc6h_half(src, &mut rgb, 12, false);
            for i in 0..16 {
                let c = |k: usize| {
                    let v = half(rgb[i * 3 + k]).clamp(0.0, 1.0);
                    (v * 255.0 + 0.5) as u8
                };
                out[i * 4..i * 4 + 4].copy_from_slice(&[c(0), c(1), c(2), 255]);
            }
        }
    }
}

/// An IEEE half as a float.
fn half(h: u16) -> f32 {
    let (sign, exp, frac) = ((h >> 15) as i32, ((h >> 10) & 31) as i32, (h & 1023) as f32);
    let v = match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    };
    if sign == 1 { -v } else { v }
}

/// A PNG or a JPEG kept whole in the place of the pixels, at the size the header says.
fn picture_inside(bytes: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    let picture = image::load_from_memory(bytes).map_err(|e| e.to_string())?.into_rgba8();
    if picture.dimensions() != (width as u32, height as u32) {
        return Err("a picture inside of another size than the header says".into());
    }
    Ok(picture.into_raw())
}

/// The largest mip of the texture as RGBA.
pub fn rgba_of(file: &[u8]) -> Result<Rgba, String> {
    layer_of(file, 0)
}

/// The six faces of a cube map, the largest mip of each, in the order the file keeps them (the
/// order of png_strip::CUBE_FACES); an error for a texture that is not a cube.
pub fn cube_faces(file: &[u8]) -> Result<Vec<Rgba>, String> {
    let head = resource::data_block(file).map_err(|e| e.to_string())?;
    if u16_at(head, 2)? & CUBE == 0 {
        return Err("not a cube map".into());
    }
    (0..6).map(|face| layer_of(file, face)).collect()
}

/// One layer (a cube's face) of the largest mip.
fn layer_of(file: &[u8], layer: usize) -> Result<Rgba, String> {
    let head = resource::data_block(file).map_err(|e| e.to_string())?;
    if head.len() < 40 {
        return Err("texture header cut short".into());
    }
    let (width, height) = (u16_at(head, 20)? as usize, u16_at(head, 22)? as usize);
    let format = head[26];
    let at = u32_at(file, 0)? as usize;
    if matches!(format, PNG_RGBA8888 | JPEG_RGBA8888 | PNG_DXT5 | JPEG_DXT5) {
        let pixels = picture_inside(file.get(at..).ok_or("texture cut short")?, width, height)?;
        return Ok(Rgba { width: width as u32, height: height as u32, pixels });
    }
    let (start, packed, full, flat) = first_mip(file, head)?;
    let bytes = file.get(start..start.saturating_add(packed)).ok_or("the picture is cut short")?;
    let whole;
    let bytes = if packed < full {
        whole = crate::lz4::decode(bytes, full).map_err(|e| e.to_string())?;
        &whole[..]
    } else {
        &bytes[..full]
    };
    let bytes = bytes.get(layer * flat..(layer + 1) * flat).ok_or("the layer is cut short")?;
    let (side, block) = layout(format)?;
    let mut pixels = vec![0u8; width * height * 4];
    if side == 1 {
        for (px, out) in bytes.chunks_exact(block).zip(pixels.as_chunks_mut::<4>().0.iter_mut()) {
            out.copy_from_slice(&match format {
                I8 => [px[0], px[0], px[0], 255],
                IA88 => [px[0], px[0], px[0], px[1]],
                BGRA8888 => [px[2], px[1], px[0], px[3]],
                RGBA16161616F => {
                    let c = |k: usize| (half(u16::from_le_bytes([px[k * 2], px[k * 2 + 1]])).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    [c(0), c(1), c(2), c(3)]
                }
                _ => [px[0], px[1], px[2], px[3]],
            });
        }
        return Ok(Rgba { width: width as u32, height: height as u32, pixels });
    }
    let across = width.div_ceil(4);
    let mut cell = [0u8; 64];
    for (i, src) in bytes.chunks_exact(block).enumerate() {
        block_rgba(format, src, &mut cell);
        let (bx, by) = (i % across * 4, i / across * 4);
        for y in 0..4.min(height.saturating_sub(by)) {
            let n = 4.min(width - bx);
            let to = ((by + y) * width + bx) * 4;
            pixels[to..to + n * 4].copy_from_slice(&cell[y * 16..y * 16 + n * 4]);
        }
    }
    let source = String::from_utf8_lossy(&file[..(at).min(file.len())]).into_owned();
    if format == DXT5 && source.contains("YCoCg Conv") {
        // the compiler's "Image YCoCg Conversion" step: brightness in alpha, colour scaled into RGB
        crate::vtex::ycocg(&mut pixels);
    } else if matches!(format, DXT5 | ATI2N) && is_normal_map(&source) {
        normal_map(format, &mut pixels);
    }
    // the compiler filled the picture out to a power of two: the picture is the part it names (an
    // item icon is two thirds of its texture; a smaller part is a texture that is not a picture)
    if let Some((fw, fh)) = crate::vtex::fill_size(file).filter(|&(fw, fh)| fw <= width && fh <= height && fw * fh * 2 >= width * height) {
        let mut cut = Vec::with_capacity(fw * fh * 4);
        for y in 0..fh {
            cut.extend_from_slice(&pixels[y * width * 4..(y * width + fw) * 4]);
        }
        return Ok(Rgba { width: fw as u32, height: fh as u32, pixels: cut });
    }
    Ok(Rgba { width: width as u32, height: height as u32, pixels })
}

/// Whether the compiler took the texture for a normal map: its source file is named so, or the
/// header names the steps that only a normal map gets.
fn is_normal_map(source: &str) -> bool {
    let text = source.to_ascii_lowercase();
    ["_normal.", "_nrm.", "_normal_", "normalizenormals", "mip normals", "invertnormals"].iter().any(|k| text.contains(k))
}

/// A DXT5nm picture (the x axis in alpha, y in green) or a BC5 one (x and y in red and green) as the
/// ValveResourceFormat writes it: x and y in red and green, the third axis worked out into blue.
fn normal_map(format: u8, pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let (x, y) = if format == DXT5 { (px[3], px[1]) } else { (px[0], px[1]) };
        let (fx, fy) = (x as f32 / 255.0 * 2.0 - 1.0, y as f32 / 255.0 * 2.0 - 1.0);
        let z = (1.0 - fx * fx - fy * fy).max(0.0).sqrt();
        px.copy_from_slice(&[x, y, ((z * 0.5 + 0.5) * 255.0 + 0.5) as u8, NORMAL_ALPHA]);
    }
}

const NORMAL_ALPHA: u8 = 0;

/// The picture of a texture as a PNG file: the one kept inside when it is a PNG, else the pixels
/// of the largest mip written out.
pub fn png_of(file: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(png) = crate::vtex::png_from_vtex(file) {
        return Ok(png.to_vec());
    }
    let Rgba { width, height, pixels } = rgba_of(file)?;
    Ok(crate::png_strip::encode_png(width, height, &pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A texture file of one 4x4 BGRA mip under a 2x2 one, with nothing else in it.
    fn made(format: u8, width: u16, height: u16, mips: &[&[u8]]) -> Vec<u8> {
        let mut buf = vec![0u8; 80];
        buf[8..12].copy_from_slice(&8u32.to_le_bytes());
        buf[12..16].copy_from_slice(&1u32.to_le_bytes());
        buf[16..20].copy_from_slice(b"DATA");
        buf[20..24].copy_from_slice(&16u32.to_le_bytes());
        buf[24..28].copy_from_slice(&40u32.to_le_bytes());
        let data = 36;
        buf[data + 20..data + 22].copy_from_slice(&width.to_le_bytes());
        buf[data + 22..data + 24].copy_from_slice(&height.to_le_bytes());
        buf[data + 24..data + 26].copy_from_slice(&1u16.to_le_bytes());
        buf[data + 26] = format;
        buf[data + 27] = mips.len() as u8;
        buf[0..4].copy_from_slice(&80u32.to_le_bytes());
        // smallest first
        for m in mips.iter().rev() {
            buf.extend_from_slice(m);
        }
        buf
    }

    #[test]
    fn the_largest_mip_is_the_one_read() {
        let big: Vec<u8> = (0..16).flat_map(|i| [i, 0, 0, 255]).collect();
        let file = made(BGRA8888, 4, 4, &[&big, &[9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9], &[1, 2, 3, 4]]);
        let got = rgba_of(&file).unwrap();
        assert_eq!((got.width, got.height), (4, 4));
        assert_eq!(&got.pixels[..8], &[0, 0, 0, 255, 0, 0, 1, 255]);
    }

    #[test]
    fn a_block_texture_is_cut_to_its_size() {
        // BC1 block: both colours white, every index 0
        let block = [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];
        let file = made(DXT1, 3, 2, &[&block]);
        let got = rgba_of(&file).unwrap();
        assert_eq!((got.width, got.height, got.pixels.len()), (3, 2, 24));
        assert!(got.pixels.iter().all(|&v| v == 255));
    }

    #[test]
    fn a_format_not_known_is_an_error_not_a_guess() {
        assert!(rgba_of(&made(5, 1, 1, &[&[0, 0]])).is_err());
        assert!(rgba_of(&[0u8; 8]).is_err());
    }

    #[test]
    fn a_half_float_reads_as_one() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0), 0.0);
        assert_eq!(half(0x3800), 0.5);
    }

    fn game_pak() -> Option<crate::vpk::Index> {
        let game = std::env::var("MM_GAME_DIR").ok()?;
        crate::vpk::Index::open(&std::path::Path::new(&game).join("dota").join("pak01_dir.vpk")).ok()
    }

    /// Which texture formats the game's pak01 holds, and how many of each. With MM_GAME_DIR.
    #[test]
    #[ignore]
    fn survey_of_the_game_textures() {
        let Some(ix) = game_pak() else { return };
        let mut seen: std::collections::BTreeMap<(u8, u8, u16), (usize, String)> = Default::default();
        for p in ix.paths().filter(|p| p.ends_with(".vtex_c")).map(String::from).collect::<Vec<_>>() {
            let Ok(Some(buf)) = ix.read(&p) else { continue };
            let Ok(head) = resource::data_block(&buf) else { continue };
            if head.len() < 28 {
                continue;
            }
            let k = (head[26], head[27].min(2), head[2] as u16 & 0x70);
            seen.entry(k).or_insert((0, p.clone())).0 += 1;
        }
        for (k, (n, p)) in seen {
            eprintln!("format {} mips {} flags {:#x}: {n} files, e.g. {p}", k.0, k.1, k.2);
        }
    }

    /// The decoder against ValveResourceFormat on the game's own files: up to MM_VRF_PER (3)
    /// textures of each format and mip count, every channel within 2. With MM_GAME_DIR and
    /// MM_VRF_EXE; VRF writes into a folder under the system temp.
    #[test]
    #[ignore]
    fn the_pictures_match_what_vrf_writes() {
        let (Some(ix), Ok(exe)) = (game_pak(), std::env::var("MM_VRF_EXE")) else { return };
        let per: usize = std::env::var("MM_VRF_PER").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        let mut picked: std::collections::BTreeMap<(u8, bool, u16), Vec<String>> = Default::default();
        let mut paths: Vec<String> = ix.paths().filter(|p| p.ends_with(".vtex_c")).map(String::from).collect();
        paths.sort();
        if let Ok(only) = std::env::var("MM_VRF_ONLY") {
            paths.retain(|p| p.contains(&only));
        }
        for p in paths.iter().step_by(std::env::var("MM_VRF_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(7)) {
            let Ok(Some(buf)) = ix.read(p) else { continue };
            let Ok(head) = resource::data_block(&buf) else { continue };
            if head.len() < 40 || (head[22] as usize | (head[23] as usize) << 8) > 1024 {
                continue;
            }
            let k = (head[26], head[27] > 1, head[2] as u16 & 0x70);
            let list = picked.entry(k).or_default();
            if list.len() < per {
                list.push(p.clone());
            }
        }
        let out = std::env::temp_dir().join(format!("mm-vtex-vrf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let all: Vec<&String> = picked.values().flatten().collect();
        let args: Vec<String> = [
            "-i",
            &game_dir_pak(),
            "-o",
            &out.to_string_lossy(),
            "-d",
            "-f",
            &all.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","),
        ]
        .map(String::from)
        .to_vec();
        crate::vrf::run(&exe, &args).unwrap();
        let mut bad = 0;
        for ((format, mips, flags), list) in &picked {
            for p in list {
                let ours = rgba_of(&ix.read(p).unwrap().unwrap());
                let png = out.join(p.replace(".vtex_c", ".png"));
                let theirs = image::open(if png.exists() { png } else { out.join(p.replace(".vtex_c", ".jpg")) }).map(|i| i.into_rgba8());
                let line = match (ours, theirs) {
                    (Ok(o), Ok(t)) if t.dimensions() == (o.width, o.height) => {
                        let mut per = [0u8; 4];
                        for (i, (a, b)) in o.pixels.iter().zip(t.as_raw()).enumerate() {
                            per[i % 4] = per[i % 4].max(a.abs_diff(*b));
                        }
                        // a normal map's blue is worked out of the other two, so a step in them is
                        // taken far up where the map is steep; its alpha is not a picture's
                        let allowed = if p.contains("normal") { [2, 2, 14, 255] } else { [2; 4] };
                        let worst = (0..4).map(|c| per[c].saturating_sub(allowed[c] - 2)).max().unwrap();
                        eprintln!("  per channel {per:?}");
                        let mut shown = 0;
                        for (i, (a, b)) in o.pixels.chunks(4).zip(t.as_raw().chunks(4)).enumerate() {
                            if a[2].abs_diff(b[2]) > 3 && shown < 8 {
                                eprintln!("    px {i}: ours {a:?} vrf {b:?}");
                                shown += 1;
                            }
                        }
                        if worst > 2 {
                            bad += 1;
                            let n = 4000.min(o.pixels.len() - 4);
                            let tags: Vec<String> = ix.read(p).unwrap().unwrap().windows(6).enumerate().filter(|(_, w)| *w == b"Image ").map(|(i, _)| i).take(4).map(|i| String::from_utf8_lossy(&ix.read(p).unwrap().unwrap()[i..i + 40]).into_owned()).collect();
                            eprintln!("  ours {:?} vrf {:?} tags {tags:?}", &o.pixels[n..n + 4], &t.as_raw()[n..n + 4]);
                        }
                        format!("max diff {worst}")
                    }
                    (Ok(o), Ok(t)) => {
                        bad += 1;
                        format!("size {}x{} against VRF's {:?}", o.width, o.height, t.dimensions())
                    }
                    (Err(e), _) => format!("ours: {e}"),
                    (_, Err(e)) => format!("VRF: {e}"),
                };
                eprintln!("format {format} mips>1 {mips} flags {flags:#x} {p}: {line}");
            }
        }
        let _ = std::fs::remove_dir_all(&out);
        assert_eq!(bad, 0);
    }

    fn game_dir_pak() -> String {
        let game = std::env::var("MM_GAME_DIR").unwrap();
        std::path::Path::new(&game).join("dota").join("pak01_dir.vpk").to_string_lossy().into_owned()
    }
    /// Seconds for one picture by ValveResourceFormat and by the own decoder, and for the first and
    /// the second ask for pak01's index. With MM_GAME_DIR and MM_VRF_EXE.
    #[test]
    #[ignore]
    fn timing_of_a_picture_by_the_tool_and_by_the_decoder() {
        use std::time::Instant;
        let (Ok(_), Ok(exe)) = (std::env::var("MM_GAME_DIR"), std::env::var("MM_VRF_EXE")) else { return };
        let pak = std::path::PathBuf::from(game_dir_pak());
        let t = Instant::now();
        let ix = crate::vpk_shared::shared_index(&pak).unwrap();
        eprintln!("timing: index first ask {:?}", t.elapsed());
        let t = Instant::now();
        let _ = crate::vpk_shared::shared_index(&pak).unwrap();
        eprintln!("timing: index second ask {:?}", t.elapsed());
        let find = |pre: &str, has: &str| {
            let mut v: Vec<&str> = ix.paths().filter(|p| p.starts_with(pre) && p.contains(has) && p.ends_with(".vtex_c")).collect();
            v.sort();
            v.into_iter()
                .find(|p| {
                    let b = ix.read(p).unwrap().unwrap();
                    crate::vtex::png_from_vtex(&b).is_none() && png_of(&b).is_ok()
                })
                .map(String::from)
        };
        let picks = [
            ("icon", find("panorama/images/", "_png")),
            ("medal", find("panorama/images/rank_tier_icons/", "_psd")),
            ("paint texture", find("materials/models/heroes/axe/", "color")),
        ];
        let tmp = std::env::temp_dir();
        for (what, path) in picks {
            let Some(path) = path else { continue };
            let buf = ix.read(&path).unwrap().unwrap();
            let t = Instant::now();
            let own = png_of(&buf).unwrap();
            let own_time = t.elapsed();
            let t = Instant::now();
            let src = tmp.join("mm-timing.vtex_c");
            std::fs::write(&src, &buf).unwrap();
            let out = tmp.join("mm-timing.png");
            let args = ["-i", &src.to_string_lossy(), "-o", &out.to_string_lossy(), "-d"].map(String::from).to_vec();
            crate::vrf::run(&exe, &args).unwrap();
            let vrf = std::fs::read(&out).unwrap();
            eprintln!("timing: {what} {path}: tool {:?}, own {own_time:?} ({} and {} bytes)", t.elapsed(), vrf.len(), own.len());
        }
    }
    /// Prints the texts in the header of the normal maps of pak01 (for finding what marks one).
    #[test]
    #[ignore]
    fn strings_in_normal_map_headers() {
        let Some(ix) = game_pak() else { return };
        let mut paths: Vec<String> = ix.paths().filter(|p| p.ends_with(".vtex_c") && (p.contains("normal") || p.contains("_nrm"))).map(String::from).collect();
        paths.sort();
        for p in paths.iter().step_by((paths.len() / 12).max(1)).take(12) {
            let b = ix.read(p).unwrap().unwrap();
            let head = &b[..u32_at(&b, 0).unwrap() as usize];
            let mut texts = vec![];
            let mut cur = String::new();
            for &c in head {
                if (32..127).contains(&c) { cur.push(c as char) } else { if cur.len() >= 6 { texts.push(cur.clone()) } cur.clear() }
            }
            let d = resource::data_block(&b).unwrap();
            eprintln!("normal {p} fmt {} flags {:#x} {}x{}: {texts:?}", d[26], u16_at(d, 2).unwrap(), u16_at(d, 20).unwrap(), u16_at(d, 22).unwrap());
        }
    }
}
