//! The catalog's preview of a draft's style: the author's picture as 854x480 WebP, cropped to fill,
//! the size PreMod makes and the catalog's upload page requires.
//!
//! The window used to draw this on a canvas and save it with `toBlob('image/webp')`. WebKitGTK cannot
//! encode WebP and hands back a PNG instead, so on Linux every PNG, JPG or GIF preview was refused
//! as if it were a video; and a picture over the 6 MB the form is shown was never drawn at all.
//! Made here, it is the same on every system and for every size.

use std::io::Cursor;

use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageReader};

pub const WIDTH: u32 = 854;
pub const HEIGHT: u32 = 480;

/// A clip, which the catalog cannot take as its preview: its picture is a still.
pub fn is_clip(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".mp4") || l.ends_with(".webm")
}

/// The RIFF header a WebP opens with.
#[cfg(test)]
pub(crate) fn is_webp(b: &[u8]) -> bool {
    b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP"
}

/// The picture as the catalog's preview, or None when its bytes are no picture this can read.
/// A GIF gives its first frame, as a canvas drawing it did.
pub fn preview_webp(bytes: &[u8]) -> Option<Vec<u8>> {
    // the format from the bytes, not the name: a renamed file is still what it is
    let img = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let fitted = img.resize_to_fill(WIDTH, HEIGHT, FilterType::CatmullRom);
    // lossless, the only WebP pure Rust writes: 854x480 stays well under the 8 MB the catalog allows
    let mut out = Vec::new();
    let encoder = WebPEncoder::new_lossless(&mut out);
    if fitted.color().has_alpha() {
        encoder.encode(fitted.to_rgba8().as_raw(), WIDTH, HEIGHT, ExtendedColorType::Rgba8).ok()?;
    } else {
        encoder.encode(fitted.to_rgb8().as_raw(), WIDTH, HEIGHT, ExtendedColorType::Rgb8).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

    fn encoded(img: image::DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn decoded(webp: &[u8]) -> image::DynamicImage {
        assert!(is_webp(webp), "the preview is a WebP");
        image::load_from_memory_with_format(webp, ImageFormat::WebP).unwrap()
    }

    #[test]
    fn a_png_jpeg_and_gif_each_become_an_854x480_webp() {
        let img = image::DynamicImage::ImageRgb8(RgbImage::from_pixel(960, 540, Rgb([200, 40, 40])));
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP] {
            let webp = preview_webp(&encoded(img.clone(), format)).unwrap_or_else(|| panic!("{format:?} is read"));
            let back = decoded(&webp);
            assert_eq!((back.width(), back.height()), (WIDTH, HEIGHT), "{format:?}");
        }
    }

    #[test]
    fn a_picture_of_another_shape_is_cropped_to_fill_from_its_middle() {
        // a tall picture: red above, blue below, a green band across its middle
        let mut img = RgbImage::from_pixel(400, 1200, Rgb([255, 0, 0]));
        for y in 0..1200 {
            for x in 0..400 {
                if y >= 600 {
                    img.put_pixel(x, y, Rgb([0, 0, 255]));
                }
                if (450..750).contains(&y) {
                    img.put_pixel(x, y, Rgb([0, 255, 0]));
                }
            }
        }
        let back = decoded(&preview_webp(&encoded(img.into(), ImageFormat::Png)).unwrap()).to_rgb8();
        // the width fills, so only the middle 400x225 of the picture (rows 487 to 712) is kept: all green
        assert_eq!(back.get_pixel(0, 0), &Rgb([0, 255, 0]));
        assert_eq!(back.get_pixel(WIDTH - 1, HEIGHT - 1), &Rgb([0, 255, 0]));
    }

    #[test]
    fn transparency_is_kept() {
        let img = RgbaImage::from_pixel(854, 480, Rgba([10, 20, 30, 0]));
        let back = decoded(&preview_webp(&encoded(img.into(), ImageFormat::Png)).unwrap()).to_rgba8();
        assert_eq!(back.get_pixel(100, 100)[3], 0);
    }

    #[test]
    fn bytes_that_are_no_picture_give_nothing() {
        assert!(preview_webp(b"").is_none());
        assert!(preview_webp(b"not a picture at all").is_none());
        assert!(preview_webp(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]).is_none(), "a PNG's signature alone");
    }

    /// A draft through Creator, its style's picture swapped, and what the archive answers.
    #[test]
    fn a_draft_refuses_a_clip_as_a_clip_and_a_broken_picture_as_unreadable_and_takes_a_png() {
        use crate::i18n::t;
        use crate::tools::creator::Creator;
        use serde_json::json;

        let dir = std::env::temp_dir().join(format!("mm-preview-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        let mut vpk = vec![0u8; 12];
        vpk[..4].copy_from_slice(&crate::vpk::SIGNATURE.to_le_bytes());
        let vpk = file("glow.vpk", &vpk);
        let png = encoded(RgbImage::from_pixel(1280, 720, Rgb([40, 90, 200])).into(), ImageFormat::Png);

        let creator = Creator::new(&dir.join("user"));
        let d = creator.save(None, &json!({ "name": "Blue glow", "category": "river", "author": "me" })).unwrap();
        let id = d["id"].as_str().unwrap();
        creator.attach(id, &json!(0), "vpk", &vpk).unwrap();
        let answer = |picture: std::path::PathBuf| {
            creator.attach(id, &json!(0), "picture", &picture).unwrap();
            creator.upload_bundle(id).map(|(_, styles)| styles[0].preview.clone())
        };

        let clip = answer(file("clip.mp4", b"not decoded"));
        assert_eq!(clip.unwrap_err(), t("Каталогу нужна картинка-превью, а не видео: {0}", &[json!("Blue glow")]));
        let broken = answer(file("broken.png", &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
        assert_eq!(broken.unwrap_err(), t("Не удалось прочитать картинку-превью: {0}", &[json!("Blue glow")]));
        let made = decoded(&answer(file("shot.png", &png)).unwrap());
        assert_eq!((made.width(), made.height()), (WIDTH, HEIGHT));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clip_is_known_by_its_name() {
        assert!(is_clip("picture-0.MP4") && is_clip("a.webm"));
        assert!(!is_clip("a.png") && !is_clip("a.webp") && !is_clip("a.gif"));
    }
}
