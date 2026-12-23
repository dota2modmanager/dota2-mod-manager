//! Catalog pictures through mm-core's `PreviewStore` (mirror first, kept on disk), decoded by GPUI.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Image, ImageFormat};
use mm_core::preview_cache::PreviewStore;

pub enum Slot {
    Loading,
    Ready(Arc<Image>),
    /// It did not come, and when: a dropped connection is no reason to go without until a restart.
    Missing(Instant),
}

/// How long a picture that did not come is left alone before it is asked for again.
const ASK_AGAIN: Duration = Duration::from_secs(60);

/// What to do about a picture a screen wants to draw.
pub enum Want {
    Draw(Arc<Image>),
    Wait,
    Fetch,
}

/// Whether the picture under `key` is there, on its way, or to be fetched now. One that is fetched
/// again stays `Missing` meanwhile, so its card keeps the glyph and does not blink.
pub fn want(slots: &mut HashMap<String, Slot>, key: &str, now: Instant) -> Want {
    match slots.get_mut(key) {
        Some(Slot::Ready(i)) => return Want::Draw(i.clone()),
        Some(Slot::Loading) => return Want::Wait,
        Some(Slot::Missing(since)) => {
            if now.duration_since(*since) < ASK_AGAIN {
                return Want::Wait;
            }
            *since = now;
        }
        None => {
            slots.insert(key.to_string(), Slot::Loading);
        }
    }
    Want::Fetch
}

impl Slot {
    /// A picture waited for, in at last: it fades in where it is drawn.
    pub fn arrived(got: Option<Arc<Image>>) -> Slot {
        let Some(image) = got else { return Slot::Missing(Instant::now()) };
        crate::motion::picture_arrived(image.id());
        Slot::Ready(image)
    }
}

pub struct Previews {
    pub store: Arc<PreviewStore>,
    pub net: Arc<mm_core::net_fetch::Net>,
    pub slots: HashMap<String, Slot>,
}

impl Previews {
    pub fn new() -> Self {
        let dir = crate::data::cache_dir().join("previews");
        let _ = std::fs::create_dir_all(&dir);
        let net = Arc::new(mm_core::net_fetch::Net::default());
        Previews { store: PreviewStore::new(&dir, Arc::clone(&net), None, None, Box::new(|_| {})), net, slots: HashMap::new() }
    }
}

/// A picture at a full https URL (e.g. an event reward's preview on the CDN), cached on disk
/// beside the catalog previews so it loads offline on the next visit.
pub fn fetch_url(store: &Arc<PreviewStore>, net: &Arc<mm_core::net_fetch::Net>, url: &str) -> Option<Arc<Image>> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let file = store.file_of(url);
    if let Ok(bytes) = std::fs::read(&file)
        && let Some(kind) = mm_core::preview_cache::picture_type(&bytes)
    {
        return decode(mm_core::preview_cache::Picture { bytes, kind });
    }
    let (status, bytes) = net.direct("GET", url, &[], None, 15_000).ok()?;
    if !(200..300).contains(&status) || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let kind = mm_core::preview_cache::picture_type(&bytes)?;
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut part = file.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    if std::fs::write(&part, &bytes).is_ok() {
        let _ = std::fs::rename(&part, &file);
    }
    decode(mm_core::preview_cache::Picture { bytes, kind })
}

/// A picture whole, for the mod window.
pub fn fetch_full(store: &Arc<PreviewStore>, rel: &str) -> Option<Arc<Image>> {
    decode(store.get(rel)?)
}

/// A picture at card size: a JPEG the store shrinks once and keeps.
pub fn fetch(store: &Arc<PreviewStore>, rel: &str) -> Option<Arc<Image>> {
    decode(store.get_small(rel, 480)?)
}

fn decode(pic: mm_core::preview_cache::Picture) -> Option<Arc<Image>> {
    let format = match pic.kind {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        _ => return None,
    };
    Some(Arc::new(Image::from_bytes(format, pic.bytes)))
}

/// A picture the core answers as a data URI (game_icons.rs `cached_uri`): item icons and hero
/// portraits out of the game.
pub fn from_data_uri(uri: &str) -> Option<Arc<Image>> {
    use base64::Engine;
    let (head, body) = uri.strip_prefix("data:")?.split_once(',')?;
    let format = match head.split(';').next()? {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        _ => return None,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(body).ok()?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_did_not_come_is_asked_for_again() {
        let mut slots = HashMap::new();
        let start = Instant::now();
        assert!(matches!(want(&mut slots, "a.webp", start), Want::Fetch));
        assert!(matches!(want(&mut slots, "a.webp", start), Want::Wait), "one request at a time");
        slots.insert("a.webp".into(), Slot::Missing(start));
        assert!(matches!(want(&mut slots, "a.webp", start + ASK_AGAIN / 2), Want::Wait), "not on every frame");
        let later = start + ASK_AGAIN;
        assert!(matches!(want(&mut slots, "a.webp", later), Want::Fetch));
        assert!(matches!(slots["a.webp"], Slot::Missing(_)), "the card keeps its glyph while it waits");
        assert!(matches!(want(&mut slots, "a.webp", later), Want::Wait), "one request at a time");
    }

    #[test]
    fn a_data_uri_is_read_by_its_type() {
        assert!(super::from_data_uri("data:image/png;base64,iVBORw0KGgo=").is_some());
        assert!(super::from_data_uri("data:text/plain;base64,aGk=").is_none());
        assert!(super::from_data_uri("mm-icon://x").is_none());
    }
}
