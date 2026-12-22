//! Small pictures the game has none of, drawn out of its models and particles by the thread of the
//! 3D stage (renderer/catalog/preview3d/model-thumb.ts, effect-thumb.ts): a pedestal by its model,
//! an effect by its id. One at a time, when the stage has asked for nothing.

use std::io::Cursor;
use std::sync::Arc;

use futures::channel::oneshot;
use gpui::{Context, Image, ImageFormat};
use image::imageops::{crop_imm, resize, FilterType};
use image::RgbaImage;
use mm_core::owner::Owner;
use serde_json::json;

use super::hero3d::{Job, Workshop};
use crate::previews::Slot;
use crate::Shell;

/// A card's picture, and how much larger it is drawn to be cut and made smaller.
const CARD: (u32, u32) = (320, 200);
const TWICE: u32 = 2;

/// A pedestal is seen three quarters on.
const QUARTER: f32 = -0.5;

/// When an effect is looked at, in seconds: later when there is nothing to see yet.
const LOOKS: [f32; 3] = [1.5, 1.5, 2.0];

/// effect-frame.ts: a channel above this counts as drawn, and fewer such pixels are a dark picture.
const DRAWN: u8 = 40;
const TOO_FEW: usize = 12;

#[derive(Clone, Debug)]
pub enum Thumb {
    Pedestal(String),
    Effect(String),
}

/// The box around what a frame drew, widened to the picture's shape with a margin; None for a dark
/// one. A material leaves anything in the alpha, so it plays no part.
fn drawn_box(picture: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (width, height) = picture.dimensions();
    let lit = picture.enumerate_pixels().filter(|(_, _, p)| p.0[..3].iter().any(|&c| c > DRAWN));
    let (mut left, mut top, mut right, mut bottom, mut count) = (width, height, 0, 0, 0);
    for (x, y, _) in lit {
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        count += 1;
    }
    if count < TOO_FEW {
        return None;
    }
    let shape = width as f32 / height as f32;
    let (wide, tall) = ((right - left + 1) as f32 * 1.3, (bottom - top + 1) as f32 * 1.3);
    let h = tall.max(wide / shape).max(height as f32 / 4.).min(height as f32);
    let (w, h) = (((h * shape) as u32).min(width), h as u32);
    let from = |a: u32, b: u32, size: u32, all: u32| ((a + b + 1).saturating_sub(size) / 2).min(all - size);
    Some((from(left, right, w, width), from(top, bottom, h, height), w, h))
}

/// Solid, the size of a card, as a WebP file.
fn kept(mut picture: RgbaImage) -> Result<Vec<u8>, String> {
    picture.pixels_mut().for_each(|p| p.0[3] = 255);
    let small = resize(&picture, CARD.0, CARD.1, FilterType::Triangle);
    let mut out = Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::WebP).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

impl Workshop {
    /// The picture as a WebP file, or None for an effect there is nothing to see of.
    pub(super) fn picture(&mut self, owner: &Owner, thumb: &Thumb) -> Result<Option<Vec<u8>>, String> {
        use mm_core::owner::owner_preview3d;
        let (models, effects, pak) = match thumb {
            Thumb::Pedestal(model) => {
                let pak = owner_preview3d::game_files(owner).ok_or("Dota 2 not found")?;
                (vec![(model.clone(), None)], vec![], pak)
            }
            Thumb::Effect(id) => {
                let Some((planned, pak)) = owner_preview3d::planned_effect(owner, id)? else { return Ok(None) };
                (vec![], vec![planned], pak)
            }
        };
        let read = |p: &str| pak.read(p).ok().flatten();
        let mut viewer = self.look_at(owner, &read, |files| mm_render::prop::dress(&models, &effects, files))?;
        let mut shot = mm_render::viewer::Shot {
            passed: 0.,
            clip: None,
            seconds: 0.,
            turn: 0.,
            camera: viewer.camera().clone(),
            width: CARD.0 * TWICE,
            height: CARD.1 * TWICE,
        };
        let frame = |viewer: &mut mm_render::viewer::Viewer, shot: &mm_render::viewer::Shot| {
            let rows = viewer.frame(shot).map_err(|e| e.to_string())?;
            RgbaImage::from_raw(shot.width, shot.height, rows).ok_or("the frame has the wrong size".to_string())
        };
        if !models.is_empty() {
            shot.turn = QUARTER;
            return kept(frame(&mut viewer, &shot)?).map(Some);
        }
        for after in LOOKS {
            viewer.run(after);
            let picture = frame(&mut viewer, &shot)?;
            if let Some((x, y, w, h)) = drawn_box(&picture) {
                return kept(crop_imm(&picture, x, y, w, h).to_image()).map(Some);
            }
        }
        Ok(None)
    }
}

impl Shell {
    /// A picture drawn out of the game: there now, or asked for and shown when it comes.
    pub fn drawn_picture(&mut self, key: String, thumb: Thumb, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        match self.previews.slots.get(&key) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        self.previews.slots.insert(key.clone(), Slot::Loading);
        self.draw_thumb(key, thumb, cx);
        None
    }

    /// The picture of an effect the builder has none of; a kinetic gem is an animation, with nothing
    /// to draw.
    pub(super) fn drawn_effect(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if id.starts_with("kinetic-") {
            return None;
        }
        self.drawn_picture(format!("effect3d:{id}"), Thumb::Effect(id.to_string()), cx)
    }

    /// Asks the stage's thread for a picture whose place in the cache is taken already.
    pub(crate) fn draw_thumb(&mut self, key: String, thumb: Thumb, cx: &mut Context<Self>) {
        let (reply, answer) = oneshot::channel();
        self.hero3d_send(Job::Picture { thumb: thumb.clone(), reply });
        cx.spawn(async move |this, cx| {
            let picture = answer.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| {
                let picture = picture.unwrap_or_else(|e| {
                    log::info!("thumb3d: {thumb:?}: {e}");
                    None
                });
                // the next opening has a pedestal's picture at once (preview3d:pedestalPicture)
                if let (Some(bytes), Thumb::Pedestal(model)) = (&picture, &thumb) {
                    use base64::Engine;
                    let bytes = json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(bytes) });
                    this.call("preview3d:keepPedestalPicture", vec![json!(model), bytes], cx, |_, _, _| {});
                }
                let picture = picture.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Webp, bytes)));
                this.previews.slots.insert(key, Slot::arrived(picture));
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cut_is_around_what_was_drawn_and_keeps_the_shape() {
        let mut picture = RgbaImage::new(640, 400);
        assert_eq!(drawn_box(&picture), None);
        for (x, y) in (0..20).flat_map(|x| (0..20).map(move |y| (x, y))) {
            picture.put_pixel(600 + x, 5 + y, image::Rgba([0, 200, 0, 0]));
        }
        let (x, y, w, h) = drawn_box(&picture).unwrap();
        assert_eq!((w, h), (160, 100));
        assert!(x <= 600 && x + w >= 620 && x + w <= 640 && y <= 5 && y + h >= 25);
    }
}
