//! Pictures out of the game (renderer/ui/cosmetic-icons.ts): item icons by name through
//! `cosmetics:icons`, hero portraits by id through `cosmetics:heroPortraits`. Only what is drawn
//! is asked for, gathered over one frame and sent in small batches side by side: a slot can hold
//! two thousand items, and each picture is read out of the game the first time.

use std::sync::Arc;

use gpui::{Context, Image};
use serde_json::{json, Value};

use crate::pages::Thumb;
use crate::previews::{from_data_uri, Slot};
use crate::Shell;

/// Names in one call: smaller batches side by side put the first pictures up sooner.
const BATCH: usize = 12;
const PORTRAIT: &str = "portrait:";
const NAMED: &str = "named:";
const SPELL: &str = "spell:";

/// The square frames of a strip, four times as large with their pixels kept sharp.
fn frames_of(strip: &[u8]) -> Vec<Arc<Image>> {
    let Ok(strip) = image::load_from_memory(strip) else { return Vec::new() };
    let side = strip.height().max(1);
    (0..strip.width() / side)
        .filter_map(|i| {
            let frame = strip.crop_imm(i * side, 0, side, side).resize_exact(side * 4, side * 4, image::imageops::FilterType::Nearest);
            let mut out = std::io::Cursor::new(Vec::new());
            frame.write_to(&mut out, image::ImageFormat::Png).ok()?;
            Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Png, out.into_inner())))
        })
        .collect()
}

impl Shell {
    /// An item's icon by its name: there now, or asked for and drawn when it comes.
    pub fn item_icon(&mut self, name: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.game_picture(format!("icon:{name}"), cx)
    }

    /// A hero's upright portrait by id ("antimage").
    pub fn portrait(&mut self, hero: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.game_picture(format!("{PORTRAIT}{hero}"), cx)
    }

    /// An ability's icon by its name ("pudge_rot").
    pub fn spell_icon(&mut self, ability: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.game_picture(format!("{SPELL}{ability}"), cx)
    }

    /// Any other picture of the game's interface, by its path without the ending.
    pub fn interface_picture(&mut self, path: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.game_picture(format!("{SPELL}images/{path}"), cx)
    }

    /// An emoticon of the game's chat, frame by frame: its picture is a strip of them, 32 pixels
    /// each. Empty until it is read.
    pub fn emoticon(&mut self, name: &str, cx: &mut Context<Self>) -> Vec<Arc<Image>> {
        if let Some(frames) = self.emoticons.get(name) {
            return frames.clone();
        }
        self.emoticons.insert(name.to_string(), Vec::new());
        let (backend, name) = (self.backend.clone(), name.to_string());
        cx.spawn(async move |this, cx| {
            let path = format!("images/emoticons/{name}");
            let frames = cx
                .background_executor()
                .spawn(async move {
                    let answer = backend.call("icons:pictures", vec![json!([path])]).unwrap_or(Value::Null);
                    answer[&path].as_str().and_then(from_data_uri).map(|strip| frames_of(strip.bytes())).unwrap_or_default()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.emoticons.insert(name, frames);
                cx.notify();
            });
        })
        .detach();
        Vec::new()
    }

    /// A hero's landscape portrait by the name the catalog prints, for one the item table does not
    /// know (views/hero-grid.ts loadHeroArt); None as well once the game turned out to have none.
    pub fn portrait_by_name(&mut self, hero: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.game_picture(format!("{NAMED}{hero}"), cx)
    }

    /// A pedestal's picture: the one kept in the app's folder, else drawn out of its model and kept
    /// there (pages/thumb3d.rs).
    pub fn pedestal_picture(&mut self, model: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let key = format!("pedestal:{model}");
        match self.previews.slots.get(&key) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        self.previews.slots.insert(key.clone(), Slot::Loading);
        let thumb = Thumb::Pedestal(model.to_string());
        self.call("preview3d:pedestalPicture", vec![json!(model)], cx, move |this, r, cx| {
            match r.ok().and_then(|v| from_data_uri(v.as_str()?)) {
                Some(pic) => {
                    this.previews.slots.insert(key, Slot::Ready(pic));
                }
                None => this.draw_thumb(key, thumb, cx),
            }
        });
        None
    }

    fn game_picture(&mut self, key: String, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        match self.previews.slots.get(&key) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        self.previews.slots.insert(key.clone(), Slot::Loading);
        if self.picture_queue.is_empty() {
            // after this frame, with everything it asked for
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |this, cx| this.send_picture_queue(cx));
            })
            .detach();
        }
        self.picture_queue.push(key);
        None
    }

    fn send_picture_queue(&mut self, cx: &mut Context<Self>) {
        let queue = std::mem::take(&mut self.picture_queue);
        let (portraits, rest): (Vec<String>, Vec<String>) = queue.into_iter().partition(|k| k.starts_with(PORTRAIT));
        let (named, rest): (Vec<String>, Vec<String>) = rest.into_iter().partition(|k| k.starts_with(NAMED));
        let (spells, icons): (Vec<String>, Vec<String>) = rest.into_iter().partition(|k| k.starts_with(SPELL));
        for chunk in spells.chunks(BATCH) {
            let names: Vec<String> = chunk.iter().map(|k| k[SPELL.len()..].to_string()).collect();
            self.fetch_pictures("icons:pictures", chunk.to_vec(), names, None, cx);
        }
        for chunk in named.chunks(BATCH * 2) {
            let names: Vec<String> = chunk.iter().map(|k| k[NAMED.len()..].to_string()).collect();
            self.fetch_pictures("cosmetics:heroPortraitsByName", chunk.to_vec(), names, None, cx);
        }
        for chunk in portraits.chunks(BATCH * 2) {
            let ids: Vec<String> = chunk.iter().map(|k| k[PORTRAIT.len()..].to_string()).collect();
            self.fetch_pictures("cosmetics:heroPortraits", chunk.to_vec(), ids, Some(json!(true)), cx);
        }
        for chunk in icons.chunks(BATCH) {
            let names: Vec<String> = chunk.iter().map(|k| k["icon:".len()..].to_string()).collect();
            self.fetch_pictures("cosmetics:icons", chunk.to_vec(), names, Some(json!(true)), cx);
        }
    }

    fn fetch_pictures(
        &mut self,
        channel: &'static str,
        keys: Vec<String>,
        names: Vec<String>,
        flag: Option<Value>,
        cx: &mut Context<Self>,
    ) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            // read and decoded off the window's thread
            let got: Vec<Option<Arc<Image>>> = cx
                .background_executor()
                .spawn(async move {
                    let answer = backend.call(channel, std::iter::once(json!(names)).chain(flag).collect()).unwrap_or(Value::Null);
                    // icons answer {pictures: {name: uri}}, portraits {id: uri}
                    let map = if answer["pictures"].is_object() { &answer["pictures"] } else { &answer };
                    names.iter().map(|n| map[n].as_str().and_then(from_data_uri)).collect()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                for (key, pic) in keys.into_iter().zip(got) {
                    this.previews.slots.insert(key, Slot::arrived(pic));
                }
                cx.notify();
            });
        })
        .detach();
    }
}
