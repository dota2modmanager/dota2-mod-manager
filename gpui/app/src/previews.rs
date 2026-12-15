//! Catalog pictures through mm-core's `PreviewStore` (mirror first, kept on disk), decoded by GPUI.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Image, ImageFormat};
use mm_core::preview_cache::PreviewStore;

pub enum Slot {
    Loading,
    Ready(Arc<Image>),
    Missing,
}

impl Slot {
    /// A picture waited for, in at last: it fades in where it is drawn.
    pub fn arrived(got: Option<Arc<Image>>) -> Slot {
        let Some(image) = got else { return Slot::Missing };
        crate::motion::picture_arrived(image.id());
        Slot::Ready(image)
    }
}

pub struct Previews {
    pub store: Arc<PreviewStore>,
    pub slots: HashMap<String, Slot>,
}

impl Previews {
    pub fn new() -> Self {
        let dir = crate::data::cache_dir().join("previews");
        let _ = std::fs::create_dir_all(&dir);
        let net = Arc::new(mm_core::net_fetch::Net::default());
        Previews { store: PreviewStore::new(&dir, net, None, None, Box::new(|_| {})), slots: HashMap::new() }
    }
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
    #[test]
    fn a_data_uri_is_read_by_its_type() {
        assert!(super::from_data_uri("data:image/png;base64,iVBORw0KGgo=").is_some());
        assert!(super::from_data_uri("data:text/plain;base64,aGk=").is_none());
        assert!(super::from_data_uri("mm-icon://x").is_none());
    }
}
