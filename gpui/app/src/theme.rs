//! The window's colours and scales: renderer/styles/themes.css and tokens.css. The palettes are
//! read out of themes.css itself, so a theme there is a theme here; the tokens that css works out
//! with `color-mix` are worked out the same way below. GPUI has no CSS variables, so the theme the
//! window wears sits in one place (`set_theme`) and every token reads it.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use gpui::{div, point, prelude::*, px, rgb, BoxShadow, Div, Rgba, SharedString};

/// Material 3's roles, as themes.css names them (`--md-*`).
#[derive(Clone, Copy)]
pub struct Palette {
    pub primary: Rgba,
    pub accent: Rgba,
    pub on_primary: Rgba,
    pub primary_container: Rgba,
    pub on_primary_container: Rgba,
    pub secondary: Rgba,
    pub surface: Rgba,
    pub surface_low: Rgba,
    pub surface_container: Rgba,
    pub surface_high: Rgba,
    pub surface_highest: Rgba,
    pub on_surface: Rgba,
    pub on_surface_variant: Rgba,
    pub outline: Rgba,
    pub error: Rgba,
    /// `--theme-trim`: the gradient along the title bar of the app's own themes
    pub trim: Option<(Rgba, Rgba)>,
}

fn hex(v: &str) -> Option<Rgba> {
    let v = v.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(v, 16).ok()?;
    match v.len() {
        6 => Some(rgb(n)),
        3 => {
            let (r, g, b) = ((n >> 8) & 0xf, (n >> 4) & 0xf, n & 0xf);
            Some(rgb((r * 17) << 16 | (g * 17) << 8 | b * 17))
        }
        _ => None,
    }
}

/// Every `[data-theme='x'] { --md-…: #hex; }` block of themes.css, by theme.
static THEMES: LazyLock<HashMap<String, Palette>> = LazyLock::new(|| {
    let css = include_str!("../../../renderer/styles/themes.css");
    let mut vars: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut rest = css;
    while let Some(at) = rest.find("[data-theme='") {
        rest = &rest[at + 13..];
        let Some(end) = rest.find('\'') else { break };
        let name = rest[..end].to_string();
        let after = &rest[end..];
        // only a block of its own: `[data-theme='x'] {`, not a rule under a theme
        let Some(open) = after.find('{') else { break };
        let head = &after[..open];
        if head.trim() != "']" {
            continue;
        }
        let Some(close) = after[open..].find('}') else { break };
        let body = &after[open + 1..open + close];
        let entry = vars.entry(name).or_default();
        for decl in body.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                entry.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    let base = vars.get("ursa").cloned().unwrap_or_default();
    vars.iter()
        .filter_map(|(name, v)| {
            let get = |k: &str| v.get(k).or_else(|| base.get(k)).and_then(|s| hex(s));
            let trim = v.get("--theme-trim").and_then(|t| {
                let colours: Vec<Rgba> = t.split(|c| c == '(' || c == ',' || c == ')').filter_map(hex).collect();
                Some((*colours.first()?, *colours.get(colours.len() / 2)?))
            });
            Some((
                name.clone(),
                Palette {
                    primary: get("--md-primary")?,
                    accent: get("--md-accent")?,
                    on_primary: get("--md-on-primary")?,
                    primary_container: get("--md-primary-container")?,
                    on_primary_container: get("--md-on-primary-container")?,
                    secondary: get("--md-secondary")?,
                    surface: get("--md-surface")?,
                    surface_low: get("--md-surface-low")?,
                    surface_container: get("--md-surface-container")?,
                    surface_high: get("--md-surface-high")?,
                    surface_highest: get("--md-surface-highest")?,
                    on_surface: get("--md-on-surface")?,
                    on_surface_variant: get("--md-on-surface-variant")?,
                    outline: get("--md-outline")?,
                    error: get("--md-error").unwrap_or(rgb(0xffb4ab)),
                    trim,
                },
            ))
        })
        .collect()
});

static CURRENT: LazyLock<RwLock<Palette>> = LazyLock::new(|| RwLock::new(THEMES["ursa"]));

/// Wears a theme by its id in settings.json (`theme`); one themes.css lacks keeps the current.
pub fn set_theme(id: &str) {
    if let Some(p) = THEMES.get(id) {
        *CURRENT.write().unwrap() = *p;
    }
}

pub fn palette() -> Palette {
    *CURRENT.read().unwrap()
}

/// The palette of any theme themes.css has, for a card drawn in its own colours (ThemesBlock.tsx).
pub fn palette_of(id: &str) -> Option<Palette> {
    THEMES.get(id).copied()
}

/// `color-mix(in srgb, a p%, b)`
pub fn mix(a: Rgba, p: f32, b: Rgba) -> Rgba {
    Rgba { r: a.r * p + b.r * (1. - p), g: a.g * p + b.g * (1. - p), b: a.b * p + b.b * (1. - p), a: a.a * p + b.a * (1. - p) }
}

/// `color-mix(in srgb, a p%, transparent)`: the colour kept, its alpha scaled
pub fn alpha(a: Rgba, p: f32) -> Rgba {
    Rgba { a: a.a * p, ..a }
}

const BLACK: Rgba = Rgba { r: 0., g: 0., b: 0., a: 1. };
const WHITE: Rgba = Rgba { r: 1., g: 1., b: 1., a: 1. };

pub fn bg_base() -> Rgba { palette().surface }
pub fn bg_deep() -> Rgba { mix(palette().surface, 0.78, BLACK) }
pub fn bg_elev() -> Rgba { palette().surface_low }
pub fn surface() -> Rgba { alpha(palette().on_surface, 0.06) }
pub fn surface_hover() -> Rgba { alpha(palette().on_surface, 0.11) }
pub fn surface_solid() -> Rgba { palette().surface_container }
pub fn border() -> Rgba { alpha(palette().outline, 0.26) }
pub fn border_strong() -> Rgba { alpha(palette().outline, 0.45) }
pub fn primary() -> Rgba { palette().primary }
pub fn on_primary() -> Rgba { palette().on_primary }
pub fn primary_glow() -> Rgba { alpha(palette().primary, 0.30) }
pub fn primary_dim() -> Rgba { alpha(palette().primary, 0.16) }
pub fn accent() -> Rgba { palette().accent }
pub fn text() -> Rgba { palette().on_surface }
pub fn muted() -> Rgba { palette().on_surface_variant }
pub fn faint() -> Rgba { alpha(palette().on_surface_variant, 0.70) }
pub fn success() -> Rgba { rgb(0x4ade80) }
pub fn installed() -> Rgba { rgb(0x2bffa3) }
pub fn danger() -> Rgba { palette().error }
pub fn warning() -> Rgba { rgb(0xfcd34d) }
pub fn state_hover() -> Rgba { alpha(WHITE, 0.06) }
pub fn state_active() -> Rgba { alpha(WHITE, 0.10) }
pub fn white() -> Rgba { WHITE }
/// `rgba(5, 3, 12, a)`: the shadows' ink
pub fn shadow_ink(a: f32) -> Rgba { Rgba { r: 5. / 255., g: 3. / 255., b: 12. / 255., a } }

/// The game's colours for a hero's attribute and an item's rarity (tokens.css).
pub fn attr_colour(attr: &str) -> Rgba {
    match attr {
        "str" | "strength" => rgb(0xe5533d),
        "agi" | "agility" => rgb(0x3fcf54),
        "int" | "intellect" | "intelligence" => rgb(0x34b4e6),
        _ => rgb(0xb98cf3),
    }
}

pub fn rarity_colour(rarity: &str) -> Option<Rgba> {
    Some(rgb(match rarity {
        "common" => 0xb0c3d9,
        "uncommon" => 0x5e98d9,
        "rare" => 0x4b69ff,
        "mythical" => 0x8847ff,
        "legendary" => 0xd32ce6,
        "ancient" => 0xeb4b4b,
        "immortal" => 0xe4ae39,
        "arcana" => 0xade55c,
        "seasonal" => 0xfff34f,
        _ => return None,
    }))
}

/// tokens.css: type, radii, spacing
pub const TEXT_XS: f32 = 11.;
pub const TEXT_SM: f32 = 13.;
pub const TEXT_BASE: f32 = 15.;
pub const TEXT_MD: f32 = 17.;
pub const TEXT_LG: f32 = 20.;
pub const TEXT_XL: f32 = 26.;
pub const RADIUS_XS: f32 = 6.;
pub const RADIUS_SM: f32 = 10.;
pub const RADIUS_MD: f32 = 14.;
pub const RADIUS_LG: f32 = 18.;

/// `--font-body` and `--font-head`: the app's own Inter and Exo 2, loaded at start from
/// assets/fonts (gpui/tools/fonts.py cut them from renderer/fonts).
pub const FONT: &str = "Inter";
pub const HEAD: &str = "Exo 2";
pub const MONO: &str = if cfg!(windows) { "Consolas" } else { "DejaVu Sans Mono" };

/// `.mods-switch-track`: the on/off pill of the status bar and the library rows (green on, red off).
pub fn switch(on: bool) -> Div {
    div()
        .w(px(30.))
        .h(px(16.))
        .flex_none()
        .rounded_full()
        .relative()
        .bg(if on { success() } else { danger() })
        .child(div().absolute().top(px(2.)).left(px(if on { 16. } else { 2. })).size(px(12.)).rounded_full().bg(WHITE))
}

/// The grey-when-off switch of match mode and the settings rows.
pub fn toggle(on: bool) -> Div {
    div()
        .w(px(30.))
        .h(px(16.))
        .flex_none()
        .rounded_full()
        .relative()
        .bg(if on { success() } else { border_strong() })
        .child(div().absolute().top(px(2.)).left(px(if on { 16. } else { 2. })).size(px(12.)).rounded_full().bg(WHITE))
}

/// `.btn`: a quiet pill with a border.
pub fn pill_button(label: impl Into<SharedString>) -> Div {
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
        .text_size(px(TEXT_SM))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(muted())
        .cursor_pointer()
        .hover(|s| s.bg(surface_hover()).text_color(text()).border_color(border_strong()))
        .child(label.into())
}

/// `.btn.btn-primary`: the one filled button of a place.
pub fn primary_button(label: impl Into<SharedString>) -> Div {
    div()
        .h(px(34.))
        .px_4()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded_full()
        .bg(primary())
        .text_color(on_primary())
        .text_size(px(TEXT_SM))
        .font_weight(gpui::FontWeight::BOLD)
        .cursor_pointer()
        .hover(|s| s.opacity(0.92))
        .child(label.into())
}

/// `.section-title`: a heading with a hairline running to the right edge.
pub fn section_title(label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(gpui::FontWeight::BOLD).child(label.into()))
        .child(div().flex_1().h(px(1.)).bg(border()))
}

/// `box-shadow: x y blur colour`
pub fn shadow_of(colour: impl Into<gpui::Hsla>, x: f32, y: f32, blur: f32) -> BoxShadow {
    BoxShadow { color: colour.into(), offset: point(px(x), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false }
}
