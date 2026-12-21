//! The effects that ship with a picture (renderer/catalog/builder/logic.ts EFFECT_PICTURES), the web
//! window's own files. The web window draws any other effect out of the game's particles; here it
//! keeps a tile coloured by its name until mm-render's frames reach the window.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use gpui::{Image, ImageFormat};

macro_rules! pictures {
    ($($id:literal),+ $(,)?) => {
        [$(($id, include_bytes!(concat!("../../../renderer/public/assets/effects/", $id, ".webp")).as_slice())),+]
    };
}

static PICTURES: LazyLock<HashMap<&'static str, Arc<Image>>> = LazyLock::new(|| {
    pictures![
        "bubbles",
        "fire",
        "frostbloom",
        "ghost",
        "lightnings",
        "sand-storm",
        "snow",
        "unusual-109",
        "unusual-129",
        "unusual-138",
        "unusual-15",
        "unusual-155",
        "unusual-156",
        "unusual-157",
        "unusual-158",
        "unusual-159",
        "unusual-185",
        "unusual-196",
        "unusual-205",
        "unusual-206",
        "unusual-21",
        "unusual-22",
        "unusual-268",
        "unusual-32",
        "unusual-46",
        "unusual-47",
        "unusual-57",
        "unusual-61",
        "unusual-68",
        "unusual-73",
        "unusual-74",
        "unusual-76",
        "unusual-827",
        "unusual-833",
        "unusual-834",
        "unusual-835",
        "unusual-836",
        "unusual-837",
    ]
    .into_iter()
    .map(|(id, bytes)| (id, Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))))
    .collect()
});

pub fn effect_picture(id: &str) -> Option<Arc<Image>> {
    PICTURES.get(id).cloned()
}
