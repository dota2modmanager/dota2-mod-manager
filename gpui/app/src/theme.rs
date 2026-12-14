//! The 4.x default theme (renderer/styles/themes.css + tokens.css), with the `color-mix` values
//! worked out: GPUI has no CSS variables, so each token is a constant here.

use gpui::{div, prelude::*, px, rgb, rgba, Div, Rgba};

pub fn bg_base() -> Rgba { rgb(0x141218) } // --md-surface
pub fn bg_deep() -> Rgba { rgb(0x0f0e13) } // surface 78% + black
pub fn surface() -> Rgba { rgba(0xe6e0e90f) } // on-surface 6%
pub fn surface_hover() -> Rgba { rgba(0xe6e0e91c) } // on-surface 11%
pub fn surface_solid() -> Rgba { rgb(0x211f26) }
pub fn border() -> Rgba { rgba(0x938f9942) } // outline 26%
pub fn border_strong() -> Rgba { rgba(0x938f9973) } // outline 45%
pub fn primary() -> Rgba { rgb(0xd0bcff) }
pub fn on_primary() -> Rgba { rgb(0x220a32) }
pub fn primary_dim() -> Rgba { rgba(0xd0bcff29) } // primary 16%
pub fn text() -> Rgba { rgb(0xe6e0e9) }
pub fn muted() -> Rgba { rgb(0xcac4d0) }
pub fn faint() -> Rgba { rgba(0xcac4d0b3) }
pub fn success() -> Rgba { rgb(0x4ade80) }
pub fn danger() -> Rgba { rgb(0xffb4ab) }

/// The app's Inter and Exo 2 ship as split WOFF2, which GPUI cannot load; Noto Sans is close.
pub const FONT: &str = "Noto Sans";
pub const MONO: &str = "DejaVu Sans Mono";

/// The on/off pill of `.mods-switch` and the library rows.
pub fn switch(on: bool) -> Div {
    div()
        .w(px(36.))
        .h(px(20.))
        .flex_none()
        .rounded_full()
        .px(px(3.))
        .flex()
        .items_center()
        .when(on, |d| d.justify_end().bg(primary()))
        .when(!on, |d| d.justify_start().bg(surface_hover()).border_1().border_color(border_strong()))
        .child(div().size(px(14.)).rounded_full().bg(if on { on_primary() } else { muted() }))
}

/// `.btn`: a quiet pill with a border.
pub fn pill_button(label: impl Into<gpui::SharedString>) -> Div {
    div()
        .h(px(32.))
        .px_3()
        .flex()
        .items_center()
        .gap_2()
        .rounded_full()
        .bg(surface())
        .border_1()
        .border_color(border())
        .text_size(px(13.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.bg(surface_hover()))
        .child(label.into())
}

/// `.section-title`: a heading with a hairline running to the right edge.
pub fn section_title(label: impl Into<gpui::SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(div().text_size(px(17.)).font_weight(gpui::FontWeight::BOLD).child(label.into()))
        .child(div().flex_1().h(px(1.)).bg(border()))
}
