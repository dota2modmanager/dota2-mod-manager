//! A compiled texture (`.vtex_c`) as the GPU stores it: the blocks untouched, the largest mip first.

use ash::vk;
use mm_core::{lz4, resource};

use crate::scene::{Image, Shape};
use crate::{Error, Result};

const CUBE: u16 = 0x10;
const VOLUME: u16 = 0x20;
/// A whole PNG in place of the pixels.
const PNG: u8 = 16;
/// The extra data that gives each mip's packed size.
const PACKED_SIZES: u32 = 4;

fn err<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Texture(m.into()))
}

fn bytes<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N]> {
    match b.get(at..at.saturating_add(N)).and_then(|s| s.try_into().ok()) {
        Some(x) => Ok(x),
        None => err("read past the end"),
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes(b, at)?))
}

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(bytes(b, at)?))
}

/// The format read as plain numbers and as sRGB colour, the side of its block and the block's bytes.
fn layout(format: u8) -> Result<([vk::Format; 2], usize, usize)> {
    use vk::Format as F;
    let same = |f| [f, f];
    Ok(match format {
        1 => ([F::BC1_RGBA_UNORM_BLOCK, F::BC1_RGBA_SRGB_BLOCK], 4, 8),
        2 => ([F::BC3_UNORM_BLOCK, F::BC3_SRGB_BLOCK], 4, 16),
        3 => (same(F::R8_UNORM), 1, 1),
        4 => ([F::R8G8B8A8_UNORM, F::R8G8B8A8_SRGB], 1, 4),
        PNG => ([F::R8G8B8A8_UNORM, F::R8G8B8A8_SRGB], 1, 4),
        10 => (same(F::R16G16B16A16_SFLOAT), 1, 8),
        19 => (same(F::BC6H_UFLOAT_BLOCK), 4, 16),
        20 => ([F::BC7_UNORM_BLOCK, F::BC7_SRGB_BLOCK], 4, 16),
        21 => (same(F::BC5_UNORM_BLOCK), 4, 16),
        27 => (same(F::BC4_UNORM_BLOCK), 4, 8),
        28 => ([F::B8G8R8A8_UNORM, F::B8G8R8A8_SRGB], 1, 4),
        _ => return err(format!("format {format} is not known here yet")),
    })
}

/// The pixels of a PNG that is as large as the texture says.
fn png(file: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(file), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(width), Some(height));
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    (picture.dimensions() == (width, height)).then(|| picture.into_raw())
}

/// The picture, its format the plain or the sRGB one.
pub fn read(file: &[u8], srgb: bool) -> Result<Image> {
    let head = resource::data_block(file).map_err(|e| Error::Texture(e.to_string()))?;
    let (flags, width, height) = (u16_at(head, 2)?, u16_at(head, 20)?, u16_at(head, 22)?);
    let [format, mips] = bytes(head, 26)?;
    let depth = u32::from(u16_at(head, 24)?);
    let shape = match flags & (CUBE | VOLUME) {
        CUBE => Shape::Cube,
        VOLUME => Shape::Volume(depth.max(1)),
        0 if depth <= 1 => Shape::Flat,
        _ => return err("an array of pictures, which is not read here yet"),
    };
    let (formats, side, block) = layout(format)?;
    let (width, height, mips) = (u32::from(width), u32::from(height), usize::from(mips.max(1)));
    if width == 0 || height == 0 || mips > 16 {
        return err("a picture with no size");
    }
    if format == PNG {
        let pixels = file.get(u32_at(file, 0)? as usize..).and_then(|b| png(b, width, height));
        let Some(pixels) = pixels.filter(|_| mips == 1 && shape == Shape::Flat) else { return err("a PNG that does not read") };
        return Ok(Image { format: formats[usize::from(srgb)], shape, width, height, mips: vec![pixels] });
    }
    let full: Vec<usize> = (0..mips)
        .map(|m| {
            let blocks = |n: u32| ((n >> m).max(1) as usize).div_ceil(side);
            blocks(width) * blocks(height) * block * (shape.layers() * shape.depth(m)) as usize
        })
        .collect();

    let mut packed = full.clone();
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
        let sizes = at + 4 + u32_at(head, at + 4)? as usize;
        for (m, p) in packed.iter_mut().enumerate() {
            *p = u32_at(head, sizes + m * 4)? as usize;
        }
    }

    // the pixels lie after the resource, the smallest mip first
    let mut at = u32_at(file, 0)? as usize;
    let mut out = Vec::with_capacity(mips);
    for (&full, &packed) in full.iter().zip(&packed).rev() {
        let Some(b) = file.get(at..at.saturating_add(packed)) else { return err("the picture is cut short") };
        at += packed;
        if packed >= full {
            out.push(b[..full].to_vec());
        } else {
            let whole = lz4::decode(b, full).map_err(|e| Error::Texture(e.to_string()))?;
            if whole.len() != full {
                return err("a mip of another size than its header says");
            }
            out.push(whole);
        }
    }
    out.reverse();
    Ok(Image { format: formats[usize::from(srgb)], shape, width, height, mips: out })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_png_is_read_only_at_the_size_the_texture_says() {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&[1, 2, 3, 4, 5, 6]).unwrap();
        assert_eq!(super::png(&file, 2, 1).unwrap(), [1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(super::png(&file, 1, 1), None);
        assert_eq!(super::png(&file, 4, 4), None);
        assert_eq!(super::png(&file[..20], 2, 1), None);
    }
}
