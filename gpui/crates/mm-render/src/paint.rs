//! A hero in the colours of the recolour window. The app builds those as a mod: repainted textures,
//! masks and particles under the game's own names (`mm_core::hero_paint_service`). Here the same
//! files are made the same way as they are read, so what is drawn is what the mod will look like.

use mm_core::hero_paint_service::Painted;
use mm_core::paint_recipe::{edit_mask, paint_texture};
use mm_core::{paint_art, png_paint, recolor};

use crate::assembly::Files;
use crate::scene::{Image, Shape};
use crate::texture;

/// The longest side a painted picture is kept at: the stage is smaller than a texture up close.
const LARGEST: u32 = 1024;
/// `RGBA8888`, as the game's textures name their formats.
const PLAIN: u8 = 4;

/// A picture as plain pixels.
struct Pixels {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

/// The pixels of a flat picture, of the first level no larger than `LARGEST`.
fn pixels(file: &[u8]) -> Option<Pixels> {
    let Image { format, shape: Shape::Flat, width, height, mips } = texture::read(file, false).ok()? else {
        return None;
    };
    let level = (0..mips.len()).find(|m| (width.max(height) >> m) <= LARGEST).unwrap_or(mips.len() - 1);
    let side = |n: u32| (n >> level).max(1) as usize;
    let (width, height) = (side(width), side(height));
    let rgba = unpacked(format, &mips[level], width, height)?;
    Some(Pixels { width, height, rgba })
}

fn unpacked(format: ash::vk::Format, bytes: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    use ash::vk::Format as F;
    type Block = fn(&[u8], &mut [u8], usize);
    let (size, block): (usize, Block) = match format {
        F::R8G8B8A8_UNORM => return Some(bytes.to_vec()),
        F::B8G8R8A8_UNORM => {
            let mut out = bytes.to_vec();
            out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
            return Some(out);
        }
        F::BC1_RGBA_UNORM_BLOCK => (8, bcdec_rs::bc1),
        F::BC3_UNORM_BLOCK => (16, bcdec_rs::bc3),
        F::BC7_UNORM_BLOCK => (16, bcdec_rs::bc7),
        _ => return None,
    };
    // whole blocks first, then cut to the picture
    let across = width.div_ceil(4);
    let pitch = across * 16;
    let mut whole = vec![0; pitch * height.div_ceil(4) * 4];
    for (i, b) in bytes.chunks_exact(size).enumerate() {
        let at = (i / across) * pitch * 4 + (i % across) * 16;
        block(b, whole.get_mut(at..)?, pitch);
    }
    Some(whole.chunks_exact(pitch).take(height).flat_map(|row| &row[..width * 4]).copied().collect())
}

/// Half the size, each pixel the mean of the four it covers.
fn half(p: &Pixels) -> Pixels {
    let (width, height) = ((p.width / 2).max(1), (p.height / 2).max(1));
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let at = |dx: usize, dy: usize| {
                ((y * 2 + dy).min(p.height - 1) * p.width + (x * 2 + dx).min(p.width - 1)) * 4
            };
            let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            rgba.extend((0..4).map(|c| (four.iter().map(|i| u32::from(p.rgba[i + c])).sum::<u32>() / 4) as u8));
        }
    }
    Pixels { width, height, rgba }
}

/// The game's file with these pixels for its picture, not compressed.
fn repacked(file: &[u8], mut p: Pixels) -> Option<Vec<u8>> {
    let pixels_at = u32::from_le_bytes(file.get(..4)?.try_into().ok()?) as usize;
    let data = mm_core::resource::data_block(file).ok()?;
    let data = data.as_ptr() as usize - file.as_ptr() as usize;
    let mut out = file.get(..pixels_at)?.to_vec();
    let mut mips = vec![];
    let (width, height) = (p.width, p.height);
    while p.width > 1 || p.height > 1 {
        let next = half(&p);
        mips.push(std::mem::replace(&mut p, next).rgba);
    }
    mips.push(p.rgba);
    let head = out.get_mut(data..data + 40)?;
    head[20..22].copy_from_slice(&(width as u16).to_le_bytes());
    head[22..24].copy_from_slice(&(height as u16).to_le_bytes());
    head[26..28].copy_from_slice(&[PLAIN, mips.len() as u8]);
    // no list of packed sizes: nothing is packed
    head[36..40].fill(0);
    mips.iter().rev().for_each(|m| out.extend(m));
    Some(out)
}

/// A drawing of the player's laid over a picture.
fn drawn_on(p: Pixels, art: &[u8]) -> Option<Pixels> {
    let png = png_paint::encode_rgba(&p.rgba, p.width as u32, p.height as u32).ok()?;
    let (rgba, width, height) = png_paint::decode_rgba(&paint_art::compose(&png, art).ok()?).ok()?;
    Some(Pixels { width: width as usize, height: height as usize, rgba })
}

/// The colour texture `path` with the player's drawing, before the paint.
fn base(files: &Files, painted: &Painted, path: &str) -> Option<Pixels> {
    let p = pixels(&(files.game)(path)?)?;
    match &painted.files.get(path)?.art {
        Some(art) => drawn_on(p, art),
        None => Some(p),
    }
}

/// A file of the game as the mod would have it; None for one it leaves alone.
fn made(files: &Files, painted: &Painted, path: &str, file: &[u8]) -> Option<Vec<u8>> {
    if let Some(mask) = painted.masks.get(path) {
        let color = base(files, painted, &mask.color)?;
        let mut p = pixels(file)?;
        edit_mask(&mut p.rgba, p.width, mask.kind, &color.rgba, color.width, &painted.files.get(&mask.color)?.recipe);
        return repacked(file, p);
    }
    let paint = painted.files.get(path)?;
    if path.ends_with(".vpcf_c") {
        let o = recolor::Options { own: Some(true), ..Default::default() };
        return Some(recolor::recolor_resource(file, paint.recipe.base.color?.0, &o).ok()?.0);
    }
    if !paint.recipe.has_color() && paint.art.is_none() {
        return None;
    }
    let mut p = base(files, painted, path)?;
    paint_texture(&mut p.rgba, p.width, &paint.recipe);
    repacked(file, p)
}

/// Does something with the game's files as the paint has them.
pub fn with_paint<T>(files: &Files, painted: Option<&Painted>, then: impl FnOnce(&Files) -> T) -> T {
    let Some(painted) = painted else { return then(files) };
    let game = |path: &str| {
        let file = (files.game)(path)?;
        Some(made(files, painted, &path.to_lowercase(), &file).unwrap_or(file))
    };
    then(&Files { game: &game, shaders: files.shaders, material_system: files.material_system })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_halved_down_to_one_pixel() {
        let p = Pixels { width: 4, height: 1, rgba: [[0; 4], [100; 4], [200; 4], [100; 4]].concat() };
        let p = half(&p);
        assert_eq!((p.width, p.height, p.rgba.as_slice()), (2, 1, &[50, 50, 50, 50, 150, 150, 150, 150][..]));
        let p = half(&p);
        assert_eq!((p.width, p.height, p.rgba.as_slice()), (1, 1, &[100; 4][..]));
    }

    #[test]
    fn a_picture_narrower_than_its_blocks_is_cut_to_size() {
        // a block of one colour: pure red in 5:6:5
        let block = [0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0];
        let out = unpacked(ash::vk::Format::BC1_RGBA_UNORM_BLOCK, &block.repeat(2), 6, 2).unwrap();
        assert_eq!(out, [255, 0, 0, 255].repeat(12));
    }
}
