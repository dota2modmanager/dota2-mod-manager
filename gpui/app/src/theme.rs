//! The window's colours and scales: renderer/styles/themes.css and tokens.css. The palettes are
//! read out of themes.css itself, so a theme there is a theme here; the tokens that css works out
//! with `color-mix` are worked out the same way below. GPUI has no CSS variables, so the theme the
//! window wears sits in one place (`set_theme`) and every token reads it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use gpui::{div, point, prelude::*, px, rgb, BoxShadow, Div, Rgba};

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
    /// every stop of `--theme-trim`, for the line that pans along the bar
    pub trim_stops: Option<Stops>,
    /// how long the trim takes to pan once round: themes.css `rainbowPan`, 14 s, 9 s for the rainbow
    pub trim_pan: f32,
    /// `--theme-btn`: the gradient on primary buttons of the app's own themes
    pub btn: Option<(Rgba, Rgba)>,
    /// every stop of it
    pub btn_stops: Option<Stops>,
    /// the gradient's angle: 135 as `--theme-btn`, 180 for the event themes' own buttons
    pub btn_angle: f32,
    /// `--glow-a`, `--glow-b` and `--glow-dur`: the backlight of RGB, Plasma and Toxic
    pub glow: Option<Glow>,
    /// `--theme-glow`: the two soft patches of colour in the corners of the app's own themes
    /// (top right, bottom left)
    pub bg_glow: Option<(Rgba, Rgba)>,
}

/// The stops of a gradient, in order (a gradient is drawn in pairs, GPUI has two to a stop).
#[derive(Clone, Copy)]
pub struct Stops {
    pub n: usize,
    pub c: [Rgba; 10],
}

/// `--glow-a`, `--glow-b`, `--glow-dur`: the two colours a backlight pulses between, and how long
/// one round takes.
#[derive(Clone, Copy)]
pub struct Glow {
    pub a: Rgba,
    pub b: Rgba,
    pub secs: f32,
}

/// Parses `#rgb` or `#rrggbb` into an opaque colour.
pub fn parse_hex(v: &str) -> Option<Rgba> {
    let v = v.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(v, 16).ok()?;
    match v.len() {
        6 => Some(rgb(n)),
        3 => {
            let (r, g, b) = ((n >> 8) & 0xf, (n >> 4) & 0xf, n & 0xf);
            Some(rgb(((r * 17) << 16) | ((g * 17) << 8) | (b * 17)))
        }
        _ => None,
    }
}

/// Formats an RGB colour as lowercase `#rrggbb` (custom-theme.ts).
pub fn format_hex(c: Rgba) -> String {
    let ch = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c.r), ch(c.g), ch(c.b))
}

fn hex(v: &str) -> Option<Rgba> {
    parse_hex(v)
}

/// A glow's colour: `#rrggbb`, or `rgb(143 107 255 / 0.7)` as themes.css writes the pulsing ones.
fn colour(v: &str) -> Option<Rgba> {
    let v = v.trim();
    if v.starts_with('#') {
        return hex(v);
    }
    let inner = v.strip_prefix("rgb(")?.strip_suffix(')')?;
    let (channels, a) = inner.split_once('/').map_or((inner, 1.), |(c, a)| (c, a.trim().parse().unwrap_or(1.)));
    let mut ch = channels.split_whitespace().map(|n| n.parse::<f32>().map(|n| n / 255.));
    Some(Rgba { r: ch.next()?.ok()?, g: ch.next()?.ok()?, b: ch.next()?.ok()?, a })
}

/// `--theme-glow`: the colour of each `rgb(r g b / a)` in it, in order.
fn glow_stops(v: &str) -> Vec<Rgba> {
    v.split("rgb(").skip(1).filter_map(|t| colour(&format!("rgb({})", t.split(')').next()?))).collect()
}

/// Every colour of a gradient, up to ten.
fn gradient_all(t: &str) -> Option<Stops> {
    let colours: Vec<Rgba> = t.split(|c: char| matches!(c, '(' | ',' | ')') || c.is_whitespace()).filter_map(hex).take(10).collect();
    if colours.len() < 2 {
        return None;
    }
    let mut c = [colours[0]; 10];
    c[..colours.len()].copy_from_slice(&colours);
    Some(Stops { n: colours.len(), c })
}

fn gradient_pair(t: &str) -> Option<(Rgba, Rgba)> {
    // `--theme-btn` stops carry percentages (`#ff9e8f 55%`), so scan whitespace tokens too
    let colours: Vec<Rgba> = t.split(|c: char| matches!(c, '(' | ',' | ')') || c.is_whitespace()).filter_map(hex).collect();
    Some((*colours.first()?, *colours.get(colours.len() / 2)?))
}

/// Every `[data-theme='x'] { --md-…: #hex; }` block of themes.css, by theme.
static THEMES: LazyLock<HashMap<String, Palette>> = LazyLock::new(|| read_themes(include_str!("../assets/themes.css")));

pub fn read_themes(css: &str) -> HashMap<String, Palette> {
    let mut vars: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut rest = css;
    while let Some(at) = rest.find("[data-theme='") {
        rest = &rest[at + 13..];
        let Some(end) = rest.find('\'') else { break };
        let name = rest[..end].to_string();
        let after = &rest[end..];
        // only a block of its own: `[data-theme='x'] {`, not a rule under a theme
        let Some(open) = after.find('{') else { break };
        let head = after[..open].trim();
        // `[data-theme='rainbow'][data-hue='ursa']` is the rainbow while it wears that hero
        let name = match head.strip_prefix("'][data-hue='").and_then(|h| h.strip_suffix("']")) {
            Some(hue) => format!("{name}:{hue}"),
            None if head == "']" => name,
            None => continue,
        };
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
            // a hue of the rainbow keeps the whole rainbow's own variables
            let own = |k: &str| v.get(k).or_else(|| name.split_once(':').and_then(|(whole, _)| vars.get(whole)).and_then(|w| w.get(k)));
            let trim = own("--theme-trim").or_else(|| own("--rainbow")).and_then(|t| gradient_pair(t));
            let btn = own("--theme-btn").or_else(|| own("--rainbow")).and_then(|t| gradient_pair(t)).or_else(|| {
                // themes.css: the event themes set `.btn-primary` itself, top to bottom
                match name.as_str() {
                    "winter" => Some((rgb(0xc4e6ff), rgb(0x6cbcff))),
                    "halloween" => Some((rgb(0xffb35c), rgb(0xff7a1a))),
                    _ => None,
                }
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
                    trim_stops: own("--theme-trim").or_else(|| own("--rainbow")).and_then(|t| gradient_all(t)),
                    trim_pan: if name.starts_with("rainbow") { 9. } else { 14. },
                    btn,
                    btn_stops: own("--theme-btn").or_else(|| own("--rainbow")).and_then(|t| gradient_all(t)),
                    btn_angle: if matches!(name.as_str(), "winter" | "halloween") { 180. } else { 135. },
                    glow: match (own("--glow-a").and_then(|c| colour(c)), own("--glow-b").and_then(|c| colour(c))) {
                        (Some(a), Some(b)) => Some(Glow { a, b, secs: own("--glow-dur").and_then(|d| d.trim_end_matches('s').parse().ok()).unwrap_or(3.) }),
                        _ => None,
                    },
                    bg_glow: own("--theme-glow").map(|g| glow_stops(g)).and_then(|s| Some((*s.first()?, *s.get(1)?))),
                },
            ))
        })
        .collect()
}

static CURRENT: LazyLock<RwLock<Palette>> = LazyLock::new(|| RwLock::new(THEMES["ursa"]));
/// the colours on their way from one theme to another: from, to, since when
static TURN: RwLock<Option<(Palette, Palette, Instant)>> = RwLock::new(None);
/// whether a window has been drawn: before that a theme is simply worn
static DRAWN: AtomicBool = AtomicBool::new(false);
/// how long the window takes to change its colours
const TURN_TAKES: Duration = Duration::from_millis(320);

fn turn_to(p: Palette) {
    let mut turn = TURN.write().unwrap();
    let headed = turn.as_ref().map_or_else(palette, |t| t.1);
    if !DRAWN.load(Ordering::Relaxed) {
        *CURRENT.write().unwrap() = p;
    } else if headed.colours() != p.colours() {
        *turn = Some((palette(), p, Instant::now()));
    } else if turn.is_none() {
        *CURRENT.write().unwrap() = p;
    }
}

/// The colours of this frame: called once before the window draws itself.
pub fn frame() {
    DRAWN.store(true, Ordering::Relaxed);
    let mut turn = TURN.write().unwrap();
    let Some((from, to, since)) = *turn else { return };
    let t = crate::motion::part(since, TURN_TAKES);
    *CURRENT.write().unwrap() = if t < 1. { to.mixed(&from, crate::motion::ease_in_out(t)) } else { to };
    if t >= 1. {
        *turn = None;
    }
}

/// Whether the window is changing its colours.
pub fn turning() -> bool {
    TURN.read().unwrap().is_some()
}

impl Palette {
    fn colours(&self) -> [Rgba; 15] {
        let p = self;
        [
            p.primary,
            p.accent,
            p.on_primary,
            p.primary_container,
            p.on_primary_container,
            p.secondary,
            p.surface,
            p.surface_low,
            p.surface_container,
            p.surface_high,
            p.surface_highest,
            p.on_surface,
            p.on_surface_variant,
            p.outline,
            p.error,
        ]
    }

    /// `t` of this theme and the rest of `other`; what is not a plain colour is this one's at once.
    fn mixed(&self, other: &Palette, t: f32) -> Palette {
        let (a, b) = (self.colours(), other.colours());
        let c = |i: usize| mix(a[i], t, b[i]);
        Palette {
            primary: c(0),
            accent: c(1),
            on_primary: c(2),
            primary_container: c(3),
            on_primary_container: c(4),
            secondary: c(5),
            surface: c(6),
            surface_low: c(7),
            surface_container: c(8),
            surface_high: c(9),
            surface_highest: c(10),
            on_surface: c(11),
            on_surface_variant: c(12),
            outline: c(13),
            error: c(14),
            ..*self
        }
    }
}
static CUSTOM_PALETTE: LazyLock<RwLock<Option<Palette>>> = LazyLock::new(|| RwLock::new(None));
/// the theme worn, by its id in settings.json: the rainbow's hue is told from it
static WORN: LazyLock<RwLock<String>> = LazyLock::new(|| RwLock::new("ursa".into()));
/// which of the eight heroes the rainbow wears now (`data-hue`)
static HUE: AtomicUsize = AtomicUsize::new(0);

/// ui/theme.ts HUE_MS: how long the rainbow wears each hero.
pub const HUE_MS: u64 = 6000;

/// The hero the rainbow wears `ms` after it was put on: each in turn, round and round (ui/theme.ts startHues).
pub fn hue_at(ms: u64) -> usize {
    (ms / HUE_MS) as usize % crate::data::THEME_HEROES.len()
}

/// What the secret theme looks like today (ui/season.ts lookOn): the event's own look while one
/// runs, the rainbow the rest of the year. Halloween is put away (`off`), so only winter is left.
pub fn secret_look() -> &'static str {
    if crate::pages::event_season_on() { "winter" } else { "rainbow" }
}

/// Stores or clears the user's loaded custom theme palette (ThemesBlock.tsx).
pub fn set_custom_palette(p: Option<Palette>) {
    *CUSTOM_PALETTE.write().unwrap() = p;
}

/// Wears a theme by its id in settings.json (`theme`); one themes.css lacks keeps the current.
pub fn set_theme(id: &str) {
    let look = if id == "secret" { secret_look() } else { id };
    let found = if look == "rainbow" { palette_of(&format!("rainbow:{}", crate::data::THEME_HEROES[HUE.load(Ordering::Relaxed)])) } else { palette_of(look) };
    if let Some(p) = found {
        turn_to(p);
        *WORN.write().unwrap() = id.to_string();
    }
}

/// Wears the current theme again, after its colours were read anew (ui_live.rs).
#[cfg(feature = "ui-live")]
pub fn wear_again() {
    let id = WORN.read().unwrap().clone();
    set_theme(&id);
}

/// Whether the window wears the rainbow now: the secret theme, outside an event.
pub fn rainbow_worn() -> bool {
    let worn = WORN.read().unwrap();
    matches!(worn.as_str(), "rainbow") || (worn.as_str() == "secret" && secret_look() == "rainbow")
}

/// The hero the rainbow wears now.
pub fn hue() -> usize {
    HUE.load(Ordering::Relaxed)
}

/// Moves the rainbow to a hero's colours (`data-hue`); a window not wearing it only remembers.
pub fn set_hue(i: usize) {
    HUE.store(i % crate::data::THEME_HEROES.len(), Ordering::Relaxed);
    if rainbow_worn() {
        let worn = WORN.read().unwrap().clone();
        set_theme(&worn);
    }
}

pub fn palette() -> Palette {
    *CURRENT.read().unwrap()
}

/// The palette of any theme themes.css has (or the loaded custom theme), for a card drawn in its own colours (ThemesBlock.tsx).
pub fn palette_of(id: &str) -> Option<Palette> {
    if id == "custom" {
        return *CUSTOM_PALETTE.read().unwrap();
    }
    #[cfg(feature = "ui-live")]
    if let Some(p) = crate::ui_live::palette(id) {
        return Some(p);
    }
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

/// `a` laid over `b`, `b` having no hole in it: the colour the eye sees.
pub fn laid(a: Rgba, b: Rgba) -> Rgba {
    mix(Rgba { a: 1., ..a }, a.a, b)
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
/// a favourite's heart, the same in every theme
pub fn heart() -> Rgba { rgb(0xff6b8a) }
pub fn warning() -> Rgba { rgb(0xfcd34d) }
pub fn state_hover() -> Rgba { alpha(WHITE, 0.06) }
pub fn state_active() -> Rgba { alpha(WHITE, 0.10) }
pub fn white() -> Rgba { WHITE }
/// `rgba(5, 3, 12, a)`: the shadows' ink
pub fn shadow_ink(a: f32) -> Rgba { Rgba { r: 5. / 255., g: 3. / 255., b: 12. / 255., a } }

/// The game's colours for a hero's attribute (tokens.css).
pub fn attr_colour(attr: &str) -> Rgba {
    match attr {
        "str" | "strength" => rgb(0xe5533d),
        "agi" | "agility" => rgb(0x3fcf54),
        "int" | "intellect" | "intelligence" => rgb(0x34b4e6),
        _ => rgb(0xb98cf3),
    }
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
/// assets/fonts (gpui/tools/fonts.py cut them from gpui/tools/fonts).
pub const FONT: &str = "Inter";
pub const HEAD: &str = "Exo 2";
/// The fixed-width fonts to look for, the first one there is taken.
const MONOS: &[&str] = if cfg!(windows) {
    &["Consolas"]
} else if cfg!(target_os = "macos") {
    &["Menlo"]
} else {
    &["DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "Ubuntu Mono", "Adwaita Mono", "Hack"]
};

static MONO: std::sync::OnceLock<&str> = std::sync::OnceLock::new();

/// The first of `MONOS` among the computer's fonts, else the app's own: a Linux without any of them
/// has none of GPUI's fallbacks either, and GPUI ends the app on a font it cannot find (report X67EAS).
fn mono_of(there: &[String]) -> &'static str {
    MONOS.iter().copied().find(|m| there.iter().any(|t| t == m)).unwrap_or(FONT)
}

/// Settles the fixed-width font, once the app's own fonts are in.
pub fn find_mono(there: &[String]) {
    let _ = MONO.set(mono_of(there));
}

/// File names, paths and addresses are set in it.
pub fn mono() -> &'static str {
    MONO.get().copied().unwrap_or(FONT)
}

/// `.mods-switch-track`: the on/off pill of the status bar and the library rows (green on, red off).
pub fn switch(on: bool) -> Div {
    div()
        .w(px(30.))
        .h(px(16.))
        .flex_none()
        .rounded_full()
        .relative()
        .child(crate::feel::slid("knob", f32::from(u8::from(on)), |t| knob(t, 30., 12., mix(success(), t, danger()), WHITE)))
}

/// The grey-when-off switch of match mode and the settings rows.
pub fn toggle(on: bool) -> Div {
    div()
        .w(px(30.))
        .h(px(16.))
        .flex_none()
        .rounded_full()
        .relative()
        .child(crate::feel::slid("knob", f32::from(u8::from(on)), |t| knob(t, 30., 12., mix(success(), t, border_strong()), WHITE)))
}

/// A switch's inside, `t` of the way on: its track's colour, and the knob `size` px wide on it.
pub fn knob(t: f32, width: f32, size: f32, track: Rgba, colour: Rgba) -> gpui::AnyElement {
    div()
        .size_full()
        .rounded_full()
        .bg(track)
        .child(div().absolute().top(px(2.)).left(px(2. + (width - size - 4.) * t)).size(px(size)).rounded_full().bg(colour))
        .into_any_element()
}

/// `box-shadow: x y blur colour`. CSS fades over `blur`, GPUI over three times its radius: the
/// radius is half the CSS one, or the light runs into the edges of what cuts it.
pub fn shadow_of(colour: impl Into<gpui::Hsla>, x: f32, y: f32, blur: f32) -> BoxShadow {
    light_of(colour, x, y, blur / 2.)
}

/// The wide light of a window or of the page's back, by GPUI's own radius.
pub fn light_of(colour: impl Into<gpui::Hsla>, x: f32, y: f32, blur: f32) -> BoxShadow {
    BoxShadow { color: colour.into(), offset: point(px(x), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false }
}

/// The edge of a window over the page: the theme's colour, as on the frame of `widgets::framed`.
pub fn win_edge() -> Rgba {
    alpha(primary(), 0.55)
}

/// The dark a window casts, and the theme's light round it.
pub fn win_light() -> Vec<BoxShadow> {
    vec![light_of(gpui::rgba(0x00000099), 0., 24., 60.), light_of(alpha(primary(), 0.22), 0., 0., 70.)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_without_a_fixed_width_font_gets_the_apps_own() {
        assert_eq!(mono_of(&["Papyrus".into()]), FONT);
        assert_eq!(mono_of(&["Papyrus".into(), MONOS[0].into()]), MONOS[0]);
    }

    #[test]
    fn the_rainbow_has_a_palette_for_each_hero() {
        for hero in crate::data::THEME_HEROES {
            let p = palette_of(&format!("rainbow:{hero}")).unwrap_or_else(|| panic!("no rainbow:{hero}"));
            assert!(p.trim_stops.is_some_and(|s| s.n == 9), "the whole rainbow rides on every hue");
        }
        // brew's hue is brew's accent, not ursa's
        assert_ne!(format_hex(palette_of("rainbow:brew").unwrap().primary), format_hex(palette_of("rainbow:ursa").unwrap().primary));
    }

    #[test]
    fn the_backlit_themes_carry_their_glow_and_the_rest_none() {
        let plasma = palette_of("plasma").unwrap().glow.expect("plasma glows");
        assert_eq!(plasma.secs, 3.2);
        assert!((plasma.a.a - 0.7).abs() < 1e-3);
        assert!(palette_of("rgb").unwrap().glow.is_some() && palette_of("toxic").unwrap().glow.is_some());
        assert!(palette_of("ursa").unwrap().glow.is_none() && palette_of("neon").unwrap().glow.is_none());
        assert!(palette_of("neon").unwrap().bg_glow.is_some());
    }

    #[test]
    fn a_colour_reads_hex_and_css_rgb() {
        assert_eq!(format_hex(colour("#ff3b9a").unwrap()), "#ff3b9a");
        let c = colour("rgb(140 255 46 / 0.4)").unwrap();
        assert_eq!((format_hex(c), c.a), ("#8cff2e".to_string(), 0.4));
    }
}
