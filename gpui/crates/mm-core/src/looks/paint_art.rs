//! The player's own drawing over a recoloured part (hero_paint_service.rs): one PNG per model part,
//! under the app's data in `paint-art/<hero>/`, laid over the part's colour texture after the recipe.
//! It stays on this computer; the pak carries only the finished texture.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The largest side of a drawing; the game's hero textures are not above 2048.
const MAX_SIDE: u32 = 4096;

/// The file of a part's drawing, or None for a key that is not a model part's. A part's key is the
/// recipe's own, `body@<part>` or `itemModel:<id>@<part>`.
fn file_of(data: &Path, hero: &str, key: &str) -> Option<PathBuf> {
    let safe = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    let k = crate::paint_recipe::split_key(key).filter(|k| k.zone.is_none())?;
    let part = k.part?;
    let item = k.layer.strip_prefix("itemModel:");
    let layer_ok = k.layer == "body" || item.is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()));
    if !layer_ok || !safe(hero) || !safe(part) {
        return None;
    }
    // ':' is not a file name's on Windows
    Some(data.join("paint-art").join(hero).join(format!("{}@{part}.png", k.layer.replace(':', "-"))))
}

pub fn load(data: &Path, hero: &str, key: &str) -> Option<Vec<u8>> {
    std::fs::read(file_of(data, hero, key)?).ok()
}

/// Keeps a part's drawing, or drops it when `png` is None.
pub fn save(data: &Path, hero: &str, key: &str, png: Option<&[u8]>) -> Result<(), String> {
    let path = file_of(data, hero, key).ok_or("not a part of a hero's model")?;
    let Some(png) = png else {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    };
    let (_, w, h) = crate::png_paint::decode_rgba(png)?;
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err("the drawing is too large".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, png).map_err(|e| e.to_string())
}

/// Every drawing of a hero, by its part's key.
pub fn all(data: &Path, hero: &str) -> Map<String, Value> {
    let mut out = Map::new();
    if !hero.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
        return out;
    }
    let Ok(dir) = std::fs::read_dir(data.join("paint-art").join(hero)) else { return out };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".png") else { continue };
        let key = stem.replacen("itemModel-", "itemModel:", 1);
        if let Some(png) = load(data, hero, &key) {
            out.insert(key, Value::String(crate::vtex::data_url(&png)));
        }
    }
    out
}

/// `art` laid over `base` by its alpha; the texture keeps its own alpha, which the game reads as
/// something else. A drawing of another size (the game changed the texture) is stretched to it.
pub fn compose(base: &[u8], art: &[u8]) -> Result<Vec<u8>, String> {
    let (mut px, w, h) = crate::png_paint::decode_rgba(base)?;
    let (top, tw, th) = crate::png_paint::decode_rgba(art)?;
    if tw == 0 || th == 0 {
        return Ok(base.to_vec());
    }
    for (at, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (at % w as usize, at / w as usize);
        let from = ((y * th as usize / h as usize) * tw as usize + x * tw as usize / w as usize) * 4;
        let Some(t) = top.get(from..from + 4) else { continue };
        let a = u32::from(t[3]);
        for c in 0..3 {
            p[c] = ((u32::from(p[c]) * (255 - a) + u32::from(t[c]) * a + 127) / 255) as u8;
        }
    }
    crate::png_paint::encode_rgba(&px, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_kept_per_part_and_laid_over_the_texture() {
        let dir = std::env::temp_dir().join(format!("d2mm-art-test-{}", std::process::id()));
        // two pixels: the left one drawn on, the right one left alone
        let art = crate::png_paint::encode_rgba(&[200, 0, 0, 255, 0, 0, 0, 0], 2, 1).unwrap();
        save(&dir, "tinker", "itemModel:12@gun_color", Some(&art)).unwrap();
        assert!(load(&dir, "tinker", "itemModel:12@gun_color").is_some());
        assert_eq!(all(&dir, "tinker").keys().collect::<Vec<_>>(), ["itemModel:12@gun_color"]);
        let base = crate::png_paint::encode_rgba(&[10, 20, 30, 40, 50, 60, 70, 80], 2, 1).unwrap();
        let (px, _, _) = crate::png_paint::decode_rgba(&compose(&base, &art).unwrap()).unwrap();
        assert_eq!(px, [200, 0, 0, 40, 50, 60, 70, 80]);
        save(&dir, "tinker", "itemModel:12@gun_color", None).unwrap();
        assert!(load(&dir, "tinker", "itemModel:12@gun_color").is_none());
        for bad in ["body", "body@a~red", "body@../x", "portrait@a"] {
            assert!(save(&dir, "tinker", bad, Some(&art)).is_err(), "{bad}");
        }
        assert!(save(&dir, "../x", "body@a", Some(&art)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
