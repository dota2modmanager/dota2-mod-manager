//! `<span class="ms">name</span>`: an icon of Material Symbols Rounded, the web window's icon
//! font, drawn as text in the same font (assets/fonts, cut by gpui/tools/fonts.py). GPUI does not
//! run the font's ligatures, so the name is looked up as its codepoint instead.

use std::collections::HashMap;
use std::sync::LazyLock;

use gpui::{div, prelude::*, px, Div, Rgba};

use crate::icon_names::ICONS;

static BY_NAME: LazyLock<HashMap<&'static str, char>> = LazyLock::new(|| ICONS.iter().copied().collect());

pub const ICON_FONT: &str = "Material Symbols Rounded";
pub const ICON_FONT_FILLED: &str = "Material Symbols Rounded Filled";

/// The icon at a size, in the colour around it.
pub fn icon(name: &str, size: f32) -> Div {
    let glyph = BY_NAME.get(name).copied().unwrap_or('\u{fffd}');
    if !BY_NAME.contains_key(name) {
        log::debug!("no icon named {name}");
    }
    div()
        .flex_none()
        .font_family(ICON_FONT)
        .font_weight(gpui::FontWeight::NORMAL)
        .text_size(px(size))
        .line_height(px(size))
        .child(glyph.to_string())
}

/// The filled form (`font-variation-settings: 'FILL' 1`).
pub fn icon_filled(name: &str, size: f32) -> Div {
    icon(name, size).font_family(ICON_FONT_FILLED)
}

/// The icon in a colour of its own.
pub fn icon_c(name: &str, size: f32, colour: Rgba) -> Div {
    icon(name, size).text_color(colour)
}
