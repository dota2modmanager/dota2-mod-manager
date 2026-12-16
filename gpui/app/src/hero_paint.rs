//! The recolour window's decisions without drawing (renderer/views/hero-paint-model.ts,
//! renderer/catalog/paint/paint-recipe.ts, renderer/catalog/paint/paint-mode.ts): which layers are
//! pictures and so take a mode, what a layer, part or zone is called, how keys and values read and
//! write, what each key sends to `paint:install`, and what the editor shows.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use crate::item_gems::{Rgb, from_hex};
use crate::L;

/// The ways a picture or texture takes its layer's colour (paint-mode.ts).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PaintMode {
    #[default]
    Tint,
    Keep,
    Full,
    Rgb,
    Grad,
    Trio,
}

#[cfg_attr(not(test), allow(dead_code))]
pub const PAINT_MODES: [PaintMode; 6] = [
    PaintMode::Tint,
    PaintMode::Keep,
    PaintMode::Full,
    PaintMode::Rgb,
    PaintMode::Grad,
    PaintMode::Trio,
];

impl PaintMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            PaintMode::Tint => "tint",
            PaintMode::Keep => "keep",
            PaintMode::Full => "full",
            PaintMode::Rgb => "rgb",
            PaintMode::Grad => "grad",
            PaintMode::Trio => "trio",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<PaintMode> {
        match s.to_ascii_lowercase().as_str() {
            "tint" => Some(PaintMode::Tint),
            "keep" => Some(PaintMode::Keep),
            "full" => Some(PaintMode::Full),
            "rgb" => Some(PaintMode::Rgb),
            "grad" => Some(PaintMode::Grad),
            "trio" => Some(PaintMode::Trio),
            _ => None,
        }
    }

    /// The shader's number for a mode: 0 is off.
    #[cfg_attr(not(test), allow(dead_code))]
    pub const fn mode_number(self) -> u8 {
        match self {
            PaintMode::Tint => 1,
            PaintMode::Keep => 2,
            PaintMode::Full => 3,
            PaintMode::Rgb => 4,
            PaintMode::Grad => 5,
            PaintMode::Trio => 6,
        }
    }
}

/// A stored colour split into its colour and mode; a plain or unknown one is tint.
#[cfg_attr(not(test), allow(dead_code))]
pub fn split_paint(value: &str) -> (String, PaintMode) {
    match value.split_once(':') {
        Some((hex, mode)) => (hex.to_ascii_lowercase(), PaintMode::from_str_opt(mode).unwrap_or(PaintMode::Tint)),
        None => (value.to_ascii_lowercase(), PaintMode::Tint),
    }
}

pub fn paint_value(hex: &str, mode: PaintMode) -> String {
    let lower = hex.to_ascii_lowercase();
    if mode == PaintMode::Tint { lower } else { format!("{lower}:{}", mode.as_str()) }
}

/// h in [0, 1), s and v in [0, 1].
pub fn hsv01([r, g, b]: Rgb) -> [f64; 3] {
    let (r, g, b) = (r as f64 / 255., g as f64 / 255., b as f64 / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let mut h = 0.;
    if d != 0. {
        h = if max == r {
            ((g - b) / d + 6.) % 6.
        } else if max == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
    }
    [h / 6., if max != 0. { d / max } else { 0. }, max]
}

pub fn rgb01([h, s, v]: [f64; 3]) -> Rgb {
    let k = |n: f64| (n + h * 6.).rem_euclid(6.);
    let f = |n: f64| v - v * s * (k(n).min(4. - k(n))).clamp(0., 1.);
    [f(5.), f(3.), f(1.)].map(|x| (x * 255.).round().clamp(0., 255.) as u8)
}

/// One pixel in the colour (as `hsv01`), by the mode; None where it stays. u, v: where it is on the picture.
pub fn paint_pixel(from: Rgb, target: [f64; 3], mode: PaintMode, u: f64, v: f64) -> Option<Rgb> {
    let [_, s, val] = hsv01(from);
    let [th, ts, tv] = target;
    if matches!(mode, PaintMode::Full | PaintMode::Grad) {
        return Some(rgb01([th, ts, 1f64.min(val * tv)]));
    }
    if s < 0.1 {
        return None;
    }
    Some(match mode {
        PaintMode::Keep => rgb01([th, s, val]),
        PaintMode::Rgb => {
            rgb01([(th + (u.rem_euclid(1.) + v.rem_euclid(1.)) * 0.5).rem_euclid(1.), s.max(0.6), 1f64.min(val * tv.max(0.5) * 1.2)])
        }
        _ => rgb01([th, 1f64.min(s * ts), 1f64.min(val * tv)]),
    })
}

/// Shade a decoded RGBA image in `rgb` by `mode` (shade.ts), returning PNG bytes.
pub fn shade_png(src: &image::RgbaImage, rgb: Rgb, mode: PaintMode) -> Option<Vec<u8>> {
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let target = hsv01(rgb);
    let mut out = src.clone();
    for (x, y, p) in out.enumerate_pixels_mut() {
        if p.0[3] == 0 {
            continue;
        }
        let u = (x as f64 + 0.5) / w as f64;
        let v = (y as f64 + 0.5) / h as f64;
        if let Some([r, g, b]) = paint_pixel([p.0[0], p.0[1], p.0[2]], target, mode, u, v) {
            p.0[0] = r;
            p.0[1] = g;
            p.0[2] = b;
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    out.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// Near black, grey (metal, bone, white), and seven hues: the zones a texture's own colours fall in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Zone {
    Dark,
    Light,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
}

pub const ZONES: [Zone; 9] = [
    Zone::Dark,
    Zone::Light,
    Zone::Red,
    Zone::Orange,
    Zone::Yellow,
    Zone::Green,
    Zone::Cyan,
    Zone::Blue,
    Zone::Purple,
];

impl Zone {
    pub const fn as_str(self) -> &'static str {
        match self {
            Zone::Dark => "dark",
            Zone::Light => "light",
            Zone::Red => "red",
            Zone::Orange => "orange",
            Zone::Yellow => "yellow",
            Zone::Green => "green",
            Zone::Cyan => "cyan",
            Zone::Blue => "blue",
            Zone::Purple => "purple",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Zone> {
        match s {
            "dark" => Some(Zone::Dark),
            "light" => Some(Zone::Light),
            "red" => Some(Zone::Red),
            "orange" => Some(Zone::Orange),
            "yellow" => Some(Zone::Yellow),
            "green" => Some(Zone::Green),
            "cyan" => Some(Zone::Cyan),
            "blue" => Some(Zone::Blue),
            "purple" => Some(Zone::Purple),
            _ => None,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub const fn index(self) -> usize {
        match self {
            Zone::Dark => 0,
            Zone::Light => 1,
            Zone::Red => 2,
            Zone::Orange => 3,
            Zone::Yellow => 4,
            Zone::Green => 5,
            Zone::Cyan => 6,
            Zone::Blue => 7,
            Zone::Purple => 8,
        }
    }
}

/// The material's channels, in the order a value names them and the shader reads them.
pub const MATS: [char; 5] = ['m', 'g', 's', 'r', 'd'];
pub type Mats = [Option<u8>; 5];
pub const NO_MATS: Mats = [None; 5];

/// The ends of a trio look's neutrals when none are picked (paint_recipe.rs).
pub const TRIO_DARK: &str = "#17171d";
pub const TRIO_LIGHT: &str = "#e8e4e0";
pub const GRAD_LIGHT_DEFAULT: &str = "#ffb020";
pub const START_COLOR: &str = "#7f5af0";
pub const GREY: &str = "#8a8a8a";

/// The ready colour swatches in the editor (PaintEditor.tsx READY).
pub const READY_COLORS: [&str; 12] = [
    "#e53935", "#ff7a1a", "#ffd23f", "#7bd64a", "#1fbf8f", "#22c3e6", "#3a7bff", "#7f5af0", "#c04bf2", "#ff4fa3",
    "#f5f5f5", "#2b2b2b",
];

/// Ready three-colour sets: an accent for what has a colour, and the light and dark the metals go between.
pub struct SetTheme {
    pub key: &'static str,
    pub accent: &'static str,
    pub light: &'static str,
    pub dark: &'static str,
}

pub const SET_THEMES: [SetTheme; 4] = [
    SetTheme { key: "blood", accent: "#c40f2c", light: "#e8e4e0", dark: TRIO_DARK },
    SetTheme { key: "gold", accent: "#ffb020", light: "#fff1d0", dark: "#15130f" },
    SetTheme { key: "ice", accent: "#2b8cff", light: "#f4f8ff", dark: "#47536a" },
    SetTheme { key: "toxic", accent: "#6dff3a", light: "#c9d6c4", dark: "#101612" },
];

/// Ready materials: the masks a look sets, None where the game's own stays.
pub struct MaterialPreset {
    pub key: &'static str,
    pub icon: &'static str,
    pub mats: Mats,
}

pub const MATERIAL_PRESETS: [MaterialPreset; 5] = [
    MaterialPreset { key: "game", icon: "restart_alt", mats: [None, None, None, None, None] },
    MaterialPreset { key: "matte", icon: "texture", mats: [Some(0), Some(5), Some(5), None, None] },
    MaterialPreset { key: "gloss", icon: "auto_awesome", mats: [Some(0), Some(80), Some(90), None, None] },
    MaterialPreset { key: "metal", icon: "hardware", mats: [Some(100), Some(60), Some(70), None, None] },
    MaterialPreset { key: "chrome", icon: "diamond", mats: [Some(100), Some(100), Some(100), Some(60), Some(0)] },
];

/// What one key gives: a colour (None: the texture's own) and its mode, the light end of a
/// gradient map (mode grad: dark to `hex`, light to `to`), and the material.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    pub hex: Option<String>,
    pub mode: PaintMode,
    pub mats: Mats,
    pub to: Option<String>,
    pub at: Option<u8>,
    pub dark: Option<String>,
}

impl Default for Look {
    fn default() -> Self {
        Look { hex: None, mode: PaintMode::Tint, mats: NO_MATS, to: None, at: None, dark: None }
    }
}

/// The zone a pixel's own colour (0-255) is in, by the build's thresholds.
#[cfg_attr(not(test), allow(dead_code))]
pub fn zone_of(rgb: Rgb) -> usize {
    let [h, s, v] = hsv01(rgb);
    if v < 0.2 {
        return 0;
    }
    if s < 0.18 {
        return 1;
    }
    if !(0.042..0.92).contains(&h) {
        return 2;
    }
    if h < 0.11 {
        return 3;
    }
    if h < 0.19 {
        return 4;
    }
    if h < 0.45 {
        return 5;
    }
    if h < 0.53 {
        return 6;
    }
    if h < 0.72 {
        return 7;
    }
    8
}

fn is_hex6(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A value read; None for one that is not one or changes nothing.
pub fn parse_look(value: &str) -> Option<Look> {
    let mut parts = value.split(';');
    let head = parts.next()?;
    let mut look = Look::default();
    if head != "keep" {
        let (hex_part, mode_part) = match head.split_once(':') {
            Some((h, m)) => (h, Some(m)),
            None => (head, None),
        };
        let digits = hex_part.strip_prefix('#')?;
        if !is_hex6(digits) {
            return None;
        }
        look.hex = Some(format!("#{}", digits.to_ascii_lowercase()));
        look.mode = match mode_part {
            Some(m) => PaintMode::from_str_opt(m)?,
            None => PaintMode::Tint,
        };
    }
    for p in parts {
        let (k, v) = p.split_once('=')?;
        match k {
            "t" => {
                if !is_hex6(v) {
                    return None;
                }
                look.to = Some(format!("#{}", v.to_ascii_lowercase()));
            }
            "k" => {
                if !is_hex6(v) {
                    return None;
                }
                look.dark = Some(format!("#{}", v.to_ascii_lowercase()));
            }
            "b" => {
                if v.is_empty() || v.len() > 3 || !v.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: u8 = v.parse().ok()?;
                if n > 100 {
                    return None;
                }
                look.at = Some(n);
            }
            _ => {
                let mut chars = k.chars();
                let ch = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                let idx = MATS.iter().position(|&c| c == ch)?;
                if v.is_empty() || v.len() > 3 || !v.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: u8 = v.parse().ok()?;
                if n > 100 {
                    return None;
                }
                look.mats[idx] = Some(n);
            }
        }
    }
    (look.hex.is_some() || look.mats.iter().any(Option::is_some)).then_some(look)
}

/// A look as the window sends it; None when it changes nothing.
pub fn look_value(look: &Look) -> Option<String> {
    let mats: Vec<String> = look
        .mats
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n.map(|v| format!("{}={}", MATS[i], v.min(100))))
        .collect();
    if look.hex.is_none() && mats.is_empty() {
        return None;
    }
    let head = match &look.hex {
        Some(hex) => paint_value(hex, look.mode),
        None => "keep".to_string(),
    };
    let grad = look.hex.is_some() && matches!(look.mode, PaintMode::Grad | PaintMode::Trio);
    let mut parts = vec![head];
    if grad {
        if let Some(to) = &look.to {
            parts.push(format!("t={}", to.trim_start_matches('#').to_ascii_lowercase()));
        }
        if look.mode == PaintMode::Trio
            && let Some(dark) = &look.dark
        {
            parts.push(format!("k={}", dark.trim_start_matches('#').to_ascii_lowercase()));
        }
        if let Some(at) = look.at {
            parts.push(format!("b={}", at.min(100)));
        }
    }
    parts.extend(mats);
    Some(parts.join(";"))
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Key {
    pub layer: String,
    pub part: Option<String>,
    pub zone: Option<Zone>,
}

pub fn split_key(key: &str) -> Key {
    let (rest, zone) = match key.split_once('~') {
        Some((r, z)) => (r, Zone::from_str_opt(z)),
        None => (key, None),
    };
    let (layer, part) = match rest.split_once('@') {
        Some((l, p)) => (l, Some(p.to_string())),
        None => (rest, None),
    };
    Key { layer: layer.to_string(), part, zone }
}

pub fn key_of(layer: &str, part: Option<&str>, zone: Option<Zone>) -> String {
    let mut out = layer.to_string();
    if let Some(p) = part {
        out.push('@');
        out.push_str(p);
    }
    if let Some(z) = zone {
        out.push('~');
        out.push_str(z.as_str());
    }
    out
}

/// The part a colour texture is, out of its compiled name, as the build has it.
#[cfg_attr(not(test), allow(dead_code))]
pub fn part_of(texture: &str) -> String {
    let base = texture.rsplit('/').next().unwrap_or(texture).to_ascii_lowercase();
    let base = strip_compiled_suffix(&base);
    let base = base.strip_suffix(".vtex_c").unwrap_or(base);
    let clean: String =
        base.chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' { c } else { '_' }).collect();
    clean.chars().take(80).collect()
}

#[cfg_attr(not(test), allow(dead_code))]
fn strip_compiled_suffix(s: &str) -> &str {
    let Some(stem) = s.strip_suffix(".vtex_c") else { return s };
    let Some((before_hash, hash)) = stem.rsplit_once('_') else { return s };
    if hash.is_empty() || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return s;
    }
    for ext in ["_psd", "_tga", "_png", "_jpg"] {
        if let Some(prefix) = before_hash.strip_suffix(ext) {
            return prefix;
        }
    }
    s
}

/// A part's name for people: helmet for helmet_color.
pub fn part_name(part: &str) -> String {
    let stripped = ["_color", "_colour", "_diffuse", "_albedo"]
        .iter()
        .find_map(|s| part.strip_suffix(s))
        .unwrap_or(part);
    let nice = stripped.replace('_', " ");
    let nice = nice.trim();
    if nice.is_empty() { part.to_string() } else { nice.to_string() }
}

/// `b` over `a`: what it sets wins.
#[cfg_attr(not(test), allow(dead_code))]
pub fn over(a: Option<&Look>, b: &Look) -> Look {
    let Some(a) = a else { return b.clone() };
    let mut mats = a.mats;
    for (dst, src) in mats.iter_mut().zip(b.mats) {
        if src.is_some() {
            *dst = src;
        }
    }
    Look {
        hex: b.hex.clone().or_else(|| a.hex.clone()),
        mode: if b.hex.is_some() { b.mode } else { a.mode },
        to: if b.hex.is_some() { b.to.clone() } else { a.to.clone() },
        at: if b.hex.is_some() { b.at } else { a.at },
        dark: if b.hex.is_some() { b.dark.clone() } else { a.dark.clone() },
        mats,
    }
}

/// What one texture gets: its layer's and part's look, and each zone's over it.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Recipe {
    pub base: Option<Look>,
    pub zones: [Option<Look>; 9],
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn recipe_of(values: &BTreeMap<String, String>, layer: &str, part: &str) -> Recipe {
    let mut base: Option<Look> = None;
    let mut own: Option<Look> = None;
    let mut zones: [Option<Look>; 9] = Default::default();
    let mut own_zones: [Option<Look>; 9] = Default::default();
    for (k, v) in values {
        let key = split_key(k);
        if key.layer != layer || key.part.as_deref().is_some_and(|p| p != part) {
            continue;
        }
        let Some(look) = parse_look(v) else { continue };
        match key.zone {
            None => {
                if key.part.is_some() {
                    own = Some(look);
                } else {
                    base = Some(look);
                }
            }
            Some(z) => {
                let idx = z.index();
                if key.part.is_some() {
                    own_zones[idx] = Some(look);
                } else {
                    zones[idx] = Some(look);
                }
            }
        }
    }
    let merged_zones = std::array::from_fn(|i| match (&zones[i], &own_zones[i]) {
        (z, Some(oz)) => Some(over(z.as_ref(), oz)),
        (z, None) => z.clone(),
    });
    Recipe { base: own.as_ref().map_or(base.clone(), |o| Some(over(base.as_ref(), o))), zones: merged_zones }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn empty_recipe(r: &Recipe) -> bool {
    r.base.is_none() && r.zones.iter().all(Option::is_none)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerKind {
    Ability,
    AbilityIcon,
    Effects,
    Portrait,
    Body,
    Item,
    ItemModel,
}

impl LayerKind {
    pub fn from_str_opt(s: &str) -> Option<LayerKind> {
        match s {
            "ability" => Some(LayerKind::Ability),
            "abilityIcon" => Some(LayerKind::AbilityIcon),
            "effects" => Some(LayerKind::Effects),
            "portrait" => Some(LayerKind::Portrait),
            "body" => Some(LayerKind::Body),
            "item" => Some(LayerKind::Item),
            "itemModel" => Some(LayerKind::ItemModel),
            _ => None,
        }
    }

    /// A layer drawn from a picture or a texture: the modes apply to it. Particles take the colour alone.
    pub const fn is_picture(self) -> bool {
        matches!(self, LayerKind::AbilityIcon | LayerKind::Portrait | LayerKind::Body | LayerKind::ItemModel)
    }

    /// A layer drawn from a model's textures: it has parts, zones and a material.
    pub const fn is_model(self) -> bool {
        matches!(self, LayerKind::Body | LayerKind::ItemModel)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintPart {
    pub id: String,
    pub file: String,
    pub materials: Vec<String>,
    pub masks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintLayer {
    pub id: String,
    pub kind: LayerKind,
    pub name: Option<String>,
    pub files: usize,
    pub particles: Vec<String>,
    pub shares: Vec<String>,
    pub parts: Vec<PaintPart>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaintPartPicture {
    pub picture: Option<String>,
    pub zones: Vec<(Zone, f64, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaintGem {
    pub key: String,
    pub name: String,
    pub hex: String,
}

pub fn parse_layers(v: &Value) -> Vec<PaintLayer> {
    let str_vec = |arr: &Value| {
        arr.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()
    };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let kind = LayerKind::from_str_opt(l["kind"].as_str()?)?;
            let parts = l["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| {
                    Some(PaintPart {
                        id: p["id"].as_str()?.to_string(),
                        file: p["file"].as_str()?.to_string(),
                        materials: str_vec(&p["materials"]),
                        masks: p["masks"].as_bool().unwrap_or(false),
                    })
                })
                .collect();
            Some(PaintLayer {
                id: l["id"].as_str()?.to_string(),
                kind,
                name: l["name"].as_str().map(str::to_string),
                files: l["files"].as_u64().unwrap_or(0) as usize,
                particles: str_vec(&l["particles"]),
                shares: str_vec(&l["shares"]),
                parts,
            })
        })
        .collect()
}

pub fn parse_installed(v: &Value) -> Option<BTreeMap<String, String>> {
    let obj = v["layers"].as_object()?;
    Some(obj.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
}

pub fn parse_part_picture(v: &Value) -> PaintPartPicture {
    let picture = v["picture"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let zones = v["zones"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|z| {
            let zone = Zone::from_str_opt(z.get(0)?.as_str()?)?;
            let share = z.get(1)?.as_f64().unwrap_or(0.);
            let hex = z.get(2)?.as_str()?.to_string();
            Some((zone, share, hex))
        })
        .collect();
    PaintPartPicture { picture, zones }
}

pub fn layer_label(l: &PaintLayer) -> String {
    let name = l.name.as_deref().unwrap_or("");
    match l.kind {
        LayerKind::Effects => L!("атака и прочее"),
        LayerKind::Portrait => L!("портрет"),
        LayerKind::Body => L!("тело"),
        LayerKind::AbilityIcon => L!("иконка {0}", name),
        LayerKind::ItemModel => L!("цвет {0}", name),
        LayerKind::Item => L!("эффект {0}", name),
        LayerKind::Ability => l.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| l.id.clone()),
    }
}

/// A colour zone's name.
pub fn zone_label(z: Zone) -> String {
    match z {
        Zone::Dark => L!("Тёмное"),
        Zone::Light => L!("Серое и металл"),
        Zone::Red => L!("Красное"),
        Zone::Orange => L!("Оранжевое и кожа"),
        Zone::Yellow => L!("Жёлтое и золото"),
        Zone::Green => L!("Зелёное"),
        Zone::Cyan => L!("Бирюзовое"),
        Zone::Blue => L!("Синее"),
        Zone::Purple => L!("Фиолетовое"),
    }
}

/// A key's name: its layer's, then its part and zone.
pub fn key_label(layers: &[PaintLayer], key: &str) -> String {
    let k = split_key(key);
    let layer = layers.iter().find(|l| l.id == k.layer);
    let mut parts = vec![layer.map(layer_label).unwrap_or(k.layer)];
    if let Some(p) = k.part {
        let name = part_name(&p);
        if !name.is_empty() {
            parts.push(name);
        }
    }
    if let Some(z) = k.zone {
        parts.push(zone_label(z).to_lowercase());
    }
    parts.join(" · ")
}

/// The layers on, by name, for the line at the foot: four, then how many more.
pub fn paint_summary(named: &[String]) -> String {
    if named.is_empty() {
        return String::new();
    }
    let head = named.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
    if named.len() > 4 { format!("{head} +{}", named.len() - 4) } else { head }
}

/// The key the editor moves to when a part or a zone is picked in it (None: the whole).
pub fn move_key(selected: &str, part: Option<Option<&str>>, zone: Option<Option<Zone>>) -> String {
    let k = split_key(selected);
    let next_part = match part {
        Some(p) => p,
        None => k.part.as_deref(),
    };
    let next_zone = match zone {
        Some(z) => z,
        None => k.zone,
    };
    key_of(&k.layer, next_part, next_zone)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintPartView {
    pub id: String,
    pub name: String,
    pub file: String,
    pub picture: Option<String>,
    pub painted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintZoneView {
    pub zone: Zone,
    pub name: String,
    pub hex: String,
    pub share: f64,
    pub painted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintModelEditor {
    pub part: Option<String>,
    pub zone: Option<Zone>,
    pub parts: Vec<PaintPartView>,
    pub zones: Vec<PaintZoneView>,
    pub loading: bool,
    pub mats: Mats,
    pub masks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintEditorModel {
    pub id: Option<String>,
    pub title: String,
    pub color: String,
    pub mode: PaintMode,
    pub picture: bool,
    pub on: bool,
    pub shared: Option<String>,
    pub keep: bool,
    pub to: Option<String>,
    pub dark: Option<String>,
    pub at: Option<u8>,
    pub sub: bool,
    pub model: Option<PaintModelEditor>,
}

/// One switch and colour, for one layer (PaintTiles.tsx PaintCell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaintCell {
    pub id: String,
    pub on: bool,
    pub color: String,
    pub mode: PaintMode,
    pub selected: bool,
}

/// One ability or item row in the tiles grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedGroup {
    pub key: String,
    pub name: String,
}

/// The foot button's state (PaintModal.tsx BuilderAction).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaintAction {
    pub label: String,
    pub icon: &'static str,
    pub off: bool,
}

/// Pure state of the recolour window (hero-paint.ts PaintState, without GPUI handles or decoded textures).
#[derive(Clone, Debug)]
pub struct PaintModel {
    pub layers: Vec<PaintLayer>,
    /// the keys on: layers, and parts and zones of model layers
    pub on: BTreeSet<String>,
    /// by key; a layer without one takes `all` and `all_mode`
    pub looks: BTreeMap<String, Look>,
    /// what is in the game now, to say whether the button changes anything
    pub installed: Option<BTreeMap<String, String>>,
    pub all: String,
    pub all_mode: PaintMode,
    /// the light and dark ends of a `trio` over every model
    pub all_to: Option<String>,
    pub all_dark: Option<String>,
    /// the key the editor works on; None: all layers that are on
    pub selected: Option<String>,
    pub gems: Vec<PaintGem>,
    /// the model's textures as pictures with their zones, by file, as they come
    pub pictures: HashMap<String, PaintPartPicture>,
    /// part keys that already have saved drawings on disk (paint:art), read-only here
    pub art_keys: Vec<String>,
}

impl Default for PaintModel {
    fn default() -> Self {
        PaintModel {
            layers: vec![],
            on: BTreeSet::new(),
            looks: BTreeMap::new(),
            installed: None,
            all: START_COLOR.to_string(),
            all_mode: PaintMode::Tint,
            all_to: None,
            all_dark: None,
            selected: None,
            gems: vec![],
            pictures: HashMap::new(),
            art_keys: vec![],
        }
    }
}

impl PaintModel {
    /// Initialise from `paint:state`'s layers and installed map.
    pub fn from_state(layers: Vec<PaintLayer>, installed: Option<BTreeMap<String, String>>) -> Self {
        let mut looks = BTreeMap::new();
        let mut on = BTreeSet::new();
        if let Some(inst) = &installed {
            for (k, v) in inst {
                if let Some(look) = parse_look(v) {
                    on.insert(k.clone());
                    looks.insert(k.clone(), look);
                }
            }
        }
        let all = looks
            .values()
            .find_map(|l| l.hex.clone())
            .unwrap_or_else(|| START_COLOR.to_string());
        PaintModel { layers, on, looks, installed, all, ..Default::default() }
    }

    /// What a key gives now: its own look, or for a layer the window's colour. A part or zone has
    /// no colour of its own until one is picked.
    pub fn look_of(&self, key: &str) -> Look {
        if let Some(own) = self.looks.get(key) {
            return own.clone();
        }
        let k = split_key(key);
        if k.part.is_some() || k.zone.is_some() {
            return Look { hex: None, mode: PaintMode::Full, mats: NO_MATS, to: None, at: None, dark: None };
        }
        let layer = self.layers.iter().find(|l| l.id == key);
        // three colours are a model's; an effect, an icon and a portrait take the accent alone
        if self.all_mode == PaintMode::Trio && layer.is_some_and(|l| l.kind.is_model()) {
            return Look {
                hex: Some(self.all.clone()),
                mode: PaintMode::Trio,
                mats: NO_MATS,
                to: self.all_to.clone(),
                at: None,
                dark: self.all_dark.clone(),
            };
        }
        let mode = if layer.is_some_and(|l| l.kind.is_picture()) && self.all_mode != PaintMode::Trio {
            self.all_mode
        } else {
            PaintMode::Tint
        };
        Look { hex: Some(self.all.clone()), mode, mats: NO_MATS, to: None, at: None, dark: None }
    }

    /// The values the button would put on: one per key that is on, of a layer the hero has.
    pub fn values(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for key in &self.on {
            let k = split_key(key);
            let Some(layer) = self.layers.iter().find(|l| l.id == k.layer) else { continue };
            if (k.part.is_some() || k.zone.is_some()) && !layer.kind.is_model() {
                continue;
            }
            let look = self.look_of(key);
            let eff = if layer.kind.is_picture() {
                look
            } else {
                Look { hex: look.hex, mode: PaintMode::Tint, mats: NO_MATS, to: None, at: None, dark: None }
            };
            if let Some(v) = look_value(&eff) {
                out.insert(key.clone(), v);
            }
        }
        out
    }

    /// Items drawn from one texture take one colour in the game: their layers move together.
    pub fn linked(&self, id: &str) -> Vec<String> {
        let mut out = vec![id.to_string()];
        let k = split_key(id);
        if k.part.is_none() && k.zone.is_none()
            && let Some(layer) = self.layers.iter().find(|l| l.id == id)
        {
            out.extend(layer.shares.iter().cloned());
        }
        out
    }

    /// A key's look changed by `f`, and the key switched on.
    pub fn change_look(&mut self, id: &str, f: impl Fn(&mut Look)) {
        for x in self.linked(id) {
            let mut look = self.look_of(&x);
            f(&mut look);
            self.looks.insert(x.clone(), look);
            self.on.insert(x);
        }
    }

    /// Toggle a key on/off (and its linked shared-texture layers). Returns true when switched on.
    pub fn toggle(&mut self, id: &str) -> bool {
        let was_on = self.on.contains(id);
        for x in self.linked(id) {
            if was_on {
                self.on.remove(&x);
            } else {
                self.on.insert(x);
            }
        }
        if !was_on {
            self.selected = Some(id.to_string());
            true
        } else {
            false
        }
    }

    pub fn set_color(&mut self, id: &str, hex: &str) {
        let hex = hex.to_ascii_lowercase();
        self.change_look(id, |l| l.hex = Some(hex.clone()));
    }

    pub fn editor_color(&mut self, hex: &str) {
        let hex = hex.to_ascii_lowercase();
        if let Some(sel) = self.selected.clone() {
            self.change_look(&sel, |l| l.hex = Some(hex.clone()));
            return;
        }
        self.all = hex.clone();
        let on_layers: Vec<String> = self
            .on
            .iter()
            .filter(|id| {
                let k = split_key(id);
                k.part.is_none() && k.zone.is_none()
            })
            .cloned()
            .collect();
        for id in on_layers {
            let mut look = self.look_of(&id);
            look.hex = Some(hex.clone());
            self.looks.insert(id, look);
        }
    }

    pub fn editor_mode(&mut self, mode: PaintMode) {
        if let Some(sel) = self.selected.clone() {
            let all = self.all.clone();
            self.change_look(&sel, |l| {
                l.mode = mode;
                if l.hex.is_none() {
                    l.hex = Some(all.clone());
                }
                if mode == PaintMode::Grad && l.to.is_none() {
                    l.to = Some(GRAD_LIGHT_DEFAULT.to_string());
                }
            });
            return;
        }
        self.all_mode = mode;
        // a layer with a look of its own takes the mode too; a layer's three colours are a model's
        let on_ids: Vec<String> = self.on.iter().cloned().collect();
        for id in on_ids {
            let k = split_key(&id);
            if k.part.is_some() || k.zone.is_some() {
                continue;
            }
            let Some(layer) = self.layers.iter().find(|l| l.id == k.layer) else { continue };
            let is_model = layer.kind.is_model();
            if let Some(own) = self.looks.get_mut(&id) {
                own.mode = if mode == PaintMode::Trio && !is_model { PaintMode::Tint } else { mode };
            }
        }
    }

    pub fn editor_keep(&mut self) {
        if let Some(sel) = self.selected.clone() {
            self.change_look(&sel, |l| l.hex = None);
        }
    }

    pub fn editor_at(&mut self, n: u8) {
        if let Some(sel) = self.selected.clone() {
            let all = self.all.clone();
            let n = n.min(100);
            self.change_look(&sel, |l| {
                l.at = Some(n);
                l.mode = if l.mode == PaintMode::Trio { PaintMode::Trio } else { PaintMode::Grad };
                if l.hex.is_none() {
                    l.hex = Some(all.clone());
                }
            });
        }
    }

    pub fn editor_to(&mut self, hex: &str) {
        let hex = hex.to_ascii_lowercase();
        if let Some(sel) = self.selected.clone() {
            let all = self.all.clone();
            self.change_look(&sel, |l| {
                l.to = Some(hex.clone());
                l.mode = if l.mode == PaintMode::Trio { PaintMode::Trio } else { PaintMode::Grad };
                if l.hex.is_none() {
                    l.hex = Some(all.clone());
                }
            });
            return;
        }
        self.all_to = Some(hex.clone());
        for l in self.looks.values_mut() {
            if l.mode == PaintMode::Trio {
                l.to = Some(hex.clone());
            }
        }
    }

    pub fn editor_dark(&mut self, hex: &str) {
        let hex = hex.to_ascii_lowercase();
        if let Some(sel) = self.selected.clone() {
            let all = self.all.clone();
            self.change_look(&sel, |l| {
                l.dark = Some(hex.clone());
                l.mode = PaintMode::Trio;
                if l.hex.is_none() {
                    l.hex = Some(all.clone());
                }
            });
            return;
        }
        self.all_dark = Some(hex.clone());
        for l in self.looks.values_mut() {
            if l.mode == PaintMode::Trio {
                l.dark = Some(hex.clone());
            }
        }
    }

    /// A ready set: every layer on, in these three colours and nothing of its own.
    pub fn editor_theme(&mut self, key: &str) {
        let Some(t) = SET_THEMES.iter().find(|x| x.key == key) else { return };
        self.selected = None;
        self.looks.clear();
        self.on = self.layers.iter().map(|l| l.id.clone()).collect();
        self.all = t.accent.to_string();
        self.all_mode = PaintMode::Trio;
        self.all_to = Some(t.light.to_string());
        self.all_dark = Some(t.dark.to_string());
    }

    pub fn editor_mat(&mut self, i: usize, n: Option<u8>) {
        if i >= MATS.len() {
            return;
        }
        if let Some(sel) = self.selected.clone() {
            self.change_look(&sel, |l| l.mats[i] = n.map(|v| v.min(100)));
        }
    }

    pub fn editor_preset(&mut self, key: &str) {
        let Some(p) = MATERIAL_PRESETS.iter().find(|x| x.key == key) else { return };
        if let Some(sel) = self.selected.clone() {
            let mats = p.mats;
            self.change_look(&sel, |l| l.mats = mats);
        }
    }

    pub fn editor_part(&mut self, part: Option<&str>) {
        if let Some(sel) = &self.selected {
            self.selected = Some(move_key(sel, Some(part), None));
        }
    }

    pub fn editor_zone(&mut self, zone: Option<Zone>) {
        if let Some(sel) = &self.selected {
            self.selected = Some(move_key(sel, None, Some(zone)));
        }
    }

    pub fn every(&mut self, on: bool) {
        if on {
            let mut next: BTreeSet<String> = self.layers.iter().map(|l| l.id.clone()).collect();
            for k in self.looks.keys() {
                if k.contains('@') || k.contains('~') {
                    next.insert(k.clone());
                }
            }
            self.on = next;
        } else {
            self.on.clear();
        }
    }

    /// The editor for the key picked, or for every layer that is on when none is (or the one picked is gone).
    pub fn editor_of(&self) -> PaintEditorModel {
        let sel = self.selected.as_deref();
        let key = sel.map(split_key);
        let layer = key.as_ref().and_then(|k| self.layers.iter().find(|l| l.id == k.layer));
        let (Some(sel), Some(key), Some(layer)) = (sel, key, layer) else {
            return PaintEditorModel {
                id: None,
                title: L!("Все включённые"),
                color: self.all.clone(),
                mode: self.all_mode,
                picture: true,
                on: !self.on.is_empty(),
                shared: None,
                keep: false,
                to: self.all_to.clone(),
                dark: self.all_dark.clone(),
                at: None,
                sub: false,
                model: None,
            };
        };
        let picture = layer.kind.is_picture();
        let own = match layer.kind {
            LayerKind::Body => Some(L!("Тело")),
            LayerKind::Portrait => Some(L!("Иконка и портрет")),
            LayerKind::Effects => Some(L!("Атака и прочее")),
            _ => None,
        };
        let part_word = match layer.kind {
            LayerKind::ItemModel => Some(L!("цвет")),
            LayerKind::AbilityIcon => Some(L!("иконка")),
            LayerKind::Item | LayerKind::Ability => Some(L!("эффект")),
            _ => None,
        };
        let look = self.look_of(sel);
        let sub = key.part.is_some() || key.zone.is_some();
        let base_title = own.unwrap_or_else(|| {
            let n = layer.name.as_deref().filter(|s| !s.is_empty()).unwrap_or(&layer.id);
            match part_word {
                Some(pw) => format!("{n} · {pw}"),
                None => n.to_string(),
            }
        });
        let mut title_parts = vec![base_title];
        if let Some(p) = &key.part {
            let pn = part_name(p);
            if !pn.is_empty() {
                title_parts.push(pn);
            }
        }
        if let Some(z) = key.zone {
            title_parts.push(zone_label(z));
        }
        let shared = (!sub && !layer.shares.is_empty()).then(|| {
            layer
                .shares
                .iter()
                .map(|id| self.layers.iter().find(|l| &l.id == id).and_then(|l| l.name.clone()).unwrap_or_else(|| id.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        });
        let model = layer.kind.is_model().then(|| {
            let painted = |pred: &dyn Fn(&Key) -> bool| {
                self.on.iter().any(|x| {
                    let k = split_key(x);
                    k.layer == layer.id && pred(&k)
                })
            };
            let files: Vec<&str> = match &key.part {
                Some(p) => layer.parts.iter().filter(|x| &x.id == p).map(|x| x.file.as_str()).collect(),
                None => layer.parts.iter().map(|x| x.file.as_str()).collect(),
            };
            // the zones of the textures in view: the largest share each has in any of them
            let mut zones_map: HashMap<Zone, (f64, String)> = HashMap::new();
            for f in &files {
                if let Some(pic) = self.pictures.get(*f) {
                    for (z, share, hex) in &pic.zones {
                        if zones_map.get(z).map_or(-1., |(s, _)| *s) < *share {
                            zones_map.insert(*z, (*share, hex.clone()));
                        }
                    }
                }
            }
            let parts = layer
                .parts
                .iter()
                .map(|p| PaintPartView {
                    id: p.id.clone(),
                    name: part_name(&p.id),
                    file: p.file.clone(),
                    picture: self.pictures.get(&p.file).and_then(|pic| pic.picture.clone()),
                    painted: painted(&|k| k.part.as_deref() == Some(p.id.as_str())),
                })
                .collect();
            let zones = ZONES
                .iter()
                .copied()
                .filter(|z| zones_map.contains_key(z) || key.zone == Some(*z))
                .map(|z| {
                    let (share, hex) = zones_map.get(&z).cloned().unwrap_or_else(|| (0., GREY.to_string()));
                    PaintZoneView {
                        zone: z,
                        name: zone_label(z),
                        hex,
                        share,
                        painted: painted(&|k| k.zone == Some(z) && k.part == key.part),
                    }
                })
                .collect();
            let loading = files.iter().any(|f| !self.pictures.contains_key(*f));
            let masks = layer.parts.is_empty()
                || layer.parts.iter().any(|p| p.masks && key.part.as_deref().is_none_or(|kp| kp == p.id));
            PaintModelEditor { part: key.part.clone(), zone: key.zone, parts, zones, loading, mats: look.mats, masks }
        });
        PaintEditorModel {
            id: Some(sel.to_string()),
            title: title_parts.join(" · "),
            color: look.hex.clone().unwrap_or_else(|| GREY.to_string()),
            mode: if picture { look.mode } else { PaintMode::Tint },
            picture,
            on: self.on.contains(sel),
            shared,
            keep: look.hex.is_none(),
            to: look.to,
            dark: look.dark,
            at: look.at,
            sub,
            model,
        }
    }

    pub fn cell(&self, id: &str) -> Option<PaintCell> {
        if !self.layers.iter().any(|l| l.id == id) {
            return None;
        }
        let c = self.look_of(id);
        let selected = self.selected.as_deref().is_some_and(|s| split_key(s).layer == id);
        Some(PaintCell {
            id: id.to_string(),
            on: self.on.contains(id),
            color: c.hex.unwrap_or_else(|| self.all.clone()),
            mode: c.mode,
            selected,
        })
    }

    fn named(&self, kinds: &[LayerKind]) -> Vec<NamedGroup> {
        let mut out: Vec<NamedGroup> = Vec::new();
        for l in &self.layers {
            if !kinds.contains(&l.kind) {
                continue;
            }
            let k = l.id.split_once(':').map_or(l.id.as_str(), |(_, rest)| rest);
            if !out.iter().any(|g| g.key == k) {
                out.push(NamedGroup {
                    key: k.to_string(),
                    name: l.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| k.to_string()),
                });
            }
        }
        out
    }

    pub fn abilities(&self) -> Vec<NamedGroup> {
        self.named(&[LayerKind::Ability, LayerKind::AbilityIcon])
    }

    pub fn items(&self) -> Vec<NamedGroup> {
        self.named(&[LayerKind::Item, LayerKind::ItemModel])
    }

    /// Layers with anything on: a part or zone counts for its layer, not as one more.
    pub fn on_layer_count(&self, want: &BTreeMap<String, String>) -> usize {
        want.keys().map(|k| split_key(k).layer).collect::<BTreeSet<_>>().len()
    }

    pub fn summary(&self, want: &BTreeMap<String, String>) -> String {
        let mut keys: Vec<String> = want.keys().cloned().collect();
        for k in &self.art_keys {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
        let named: Vec<String> = keys.iter().map(|k| key_label(&self.layers, k)).collect();
        paint_summary(&named)
    }

    pub fn same_as_installed(&self, want: &BTreeMap<String, String>) -> bool {
        let Some(inst) = &self.installed else { return false };
        want.len() == inst.len()
            && want.iter().all(|(k, v)| inst.get(k).is_some_and(|iv| iv.eq_ignore_ascii_case(v)))
    }

    pub fn action(&self, want: &BTreeMap<String, String>, busy: bool) -> PaintAction {
        if busy {
            return PaintAction { label: L!("Собираю…"), icon: "progress_activity", off: true };
        }
        if want.is_empty() && self.art_keys.is_empty() {
            return PaintAction {
                label: if self.installed.is_some() { L!("Включи хотя бы один слой") } else { L!("Поставить") },
                icon: "format_paint",
                off: true,
            };
        }
        if self.same_as_installed(want) && self.art_keys.is_empty() {
            return PaintAction { label: L!("Стоит"), icon: "check", off: true };
        }
        PaintAction {
            label: if self.installed.is_some() { L!("Обновить") } else { L!("Поставить") },
            icon: "format_paint",
            off: false,
        }
    }
}

/// Convert `#rrggbb` to `gpui::Rgba`, falling back to `fallback` when invalid.
pub fn rgba_hex(hex: &str, fallback: gpui::Rgba) -> gpui::Rgba {
    match from_hex(hex) {
        Some([r, g, b]) => gpui::rgb(u32::from_be_bytes([0, r, g, b])),
        None => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_layers() -> Vec<PaintLayer> {
        vec![
            PaintLayer {
                id: "body".into(),
                kind: LayerKind::Body,
                name: None,
                files: 2,
                particles: vec![],
                shares: vec![],
                parts: vec![
                    PaintPart {
                        id: "helmet_color".into(),
                        file: "materials/models/heroes/knight/helmet_color_tga_1.vtex_c".into(),
                        materials: vec!["materials/models/heroes/knight/helmet_color.vmat".into()],
                        masks: true,
                    },
                    PaintPart {
                        id: "belt_color".into(),
                        file: "materials/models/heroes/knight/belt_color_tga_2.vtex_c".into(),
                        materials: vec!["materials/models/heroes/knight/belt_color.vmat".into()],
                        masks: false,
                    },
                ],
            },
            PaintLayer {
                id: "effects".into(),
                kind: LayerKind::Effects,
                name: None,
                files: 3,
                particles: vec!["particles/a.vpcf_c".into()],
                shares: vec![],
                parts: vec![],
            },
        ]
    }

    #[test]
    fn value_carries_colour_mode_and_material_and_goes_back_the_same() {
        let look = parse_look("#FF0000:full;m=100;g=80").unwrap();
        assert_eq!(
            look,
            Look {
                hex: Some("#ff0000".into()),
                mode: PaintMode::Full,
                mats: [Some(100), Some(80), None, None, None],
                to: None,
                at: None,
                dark: None,
            }
        );
        assert_eq!(parse_look("keep;d=0").unwrap().mats[4], Some(0));
        assert_eq!(look_value(&look).as_deref(), Some("#ff0000:full;m=100;g=80"));
        assert_eq!(
            look_value(&Look {
                hex: None,
                mode: PaintMode::Tint,
                mats: [None, None, Some(0), None, None],
                to: None,
                at: None,
                dark: None,
            })
            .as_deref(),
            Some("keep;s=0")
        );
        assert_eq!(parse_look("keep"), None);
        assert_eq!(parse_look("#ff0000;m=101"), None);
        assert_eq!(parse_look("#00ff00").unwrap().mode, PaintMode::Tint);
    }

    #[test]
    fn gradient_and_trio_carry_their_ends_and_threshold() {
        let look = parse_look("#101014:grad;t=FFB020;m=0").unwrap();
        assert_eq!(look.to.as_deref(), Some("#ffb020"));
        assert_eq!(look_value(&look).as_deref(), Some("#101014:grad;t=ffb020;m=0"));
        let with_at = Look { at: Some(70), ..look };
        assert_eq!(look_value(&with_at).as_deref(), Some("#101014:grad;t=ffb020;b=70;m=0"));
        assert_eq!(parse_look("#101014:grad;t=xyz"), None);

        let trio = parse_look("#c40f2c:trio;t=e8e4e0;k=17171d;b=55").unwrap();
        assert_eq!(trio.mode, PaintMode::Trio);
        assert_eq!(trio.dark.as_deref(), Some("#17171d"));
        assert_eq!(look_value(&trio).as_deref(), Some("#c40f2c:trio;t=e8e4e0;k=17171d;b=55"));
    }

    #[test]
    fn zones_and_parts_are_named_as_the_build_names_them() {
        assert_eq!(ZONES[zone_of([10, 10, 12])], Zone::Dark);
        assert_eq!(ZONES[zone_of([180, 180, 185])], Zone::Light);
        assert_eq!(ZONES[zone_of([210, 170, 40])], Zone::Yellow);
        assert_eq!(ZONES[zone_of([200, 20, 20])], Zone::Red);
        assert_eq!(ZONES[zone_of([40, 60, 200])], Zone::Blue);
        assert_eq!(part_of("materials/models/heroes/knight/helmet_color_tga_72202aee.vtex_c"), "helmet_color");
        assert_eq!(part_name("helmet_color"), "helmet");
        assert_eq!(
            split_key("itemModel:12@blade_color~light"),
            Key { layer: "itemModel:12".into(), part: Some("blade_color".into()), zone: Some(Zone::Light) }
        );
        assert_eq!(key_of("body", None, Some(Zone::Red)), "body~red");
    }

    #[test]
    fn precise_key_wins_zone_over_part_over_layer() {
        let values: BTreeMap<String, String> = [
            ("body", "#ff0000;m=10"),
            ("body@helmet_color", "#00ff00"),
            ("body~light", "#0000ff:full;g=90"),
            ("body@blade_color~light", "keep;m=100"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        let helmet = recipe_of(&values, "body", "helmet_color");
        assert_eq!(helmet.base.as_ref().unwrap().hex.as_deref(), Some("#00ff00"));
        assert_eq!(helmet.base.as_ref().unwrap().mats[0], Some(10));
        let blade = recipe_of(&values, "body", "blade_color");
        assert_eq!(blade.zones[1].as_ref().unwrap().mats[0], Some(100));
        assert_eq!(blade.zones[1].as_ref().unwrap().hex.as_deref(), Some("#0000ff"));
        assert!(empty_recipe(&recipe_of(&values, "itemModel:1", "x")));
    }

    #[test]
    fn wanted_values_sends_one_per_key_that_is_on_part_without_colour_as_keep() {
        let mut st = PaintModel {
            layers: sample_layers(),
            all: START_COLOR.into(),
            all_mode: PaintMode::Tint,
            on: ["body@helmet_color", "effects", "body~light"].into_iter().map(String::from).collect(),
            ..Default::default()
        };
        st.looks.insert(
            "body@helmet_color".into(),
            Look { hex: None, mode: PaintMode::Full, mats: [Some(100), Some(90), Some(100), None, None], ..Default::default() },
        );
        st.looks.insert(
            "body~light".into(),
            Look { hex: Some("#222222".into()), mode: PaintMode::Full, mats: NO_MATS, ..Default::default() },
        );
        let expected: BTreeMap<String, String> = [
            ("body@helmet_color", "keep;m=100;g=90;s=100"),
            ("effects", "#7f5af0"),
            ("body~light", "#222222:full"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        assert_eq!(st.values(), expected);
    }

    #[test]
    fn editor_of_a_part_lists_parts_zones_and_material() {
        let mut st = PaintModel {
            layers: sample_layers(),
            all: START_COLOR.into(),
            all_mode: PaintMode::Tint,
            selected: Some("body@belt_color".into()),
            on: ["body@belt_color~red"].into_iter().map(String::from).collect(),
            ..Default::default()
        };
        st.pictures.insert(
            "materials/models/heroes/knight/belt_color_tga_2.vtex_c".into(),
            PaintPartPicture {
                picture: Some("data:x".into()),
                zones: vec![(Zone::Red, 0.5, "#aa2222".into()), (Zone::Dark, 0.3, "#111111".into())],
            },
        );
        let e = st.editor_of();
        assert!(e.keep);
        let m = e.model.as_ref().unwrap();
        let zones: Vec<(Zone, bool)> = m.zones.iter().map(|z| (z.zone, z.painted)).collect();
        assert_eq!(zones, vec![(Zone::Dark, false), (Zone::Red, true)]);
        assert_eq!(m.parts[1].picture.as_deref(), Some("data:x"));
        assert!(!m.loading);
        assert!(!m.masks);
        assert_eq!(move_key("body@belt_color", None, Some(Some(Zone::Red))), "body@belt_color~red");
        assert_eq!(move_key("body@belt_color~red", Some(None), None), "body~red");
    }

    #[test]
    fn shared_texture_items_move_together_and_themes_set_trio_on_models() {
        let layers = vec![
            PaintLayer {
                id: "itemModel:1".into(),
                kind: LayerKind::ItemModel,
                name: Some("Sword".into()),
                files: 1,
                particles: vec![],
                shares: vec!["itemModel:2".into()],
                parts: vec![],
            },
            PaintLayer {
                id: "itemModel:2".into(),
                kind: LayerKind::ItemModel,
                name: Some("Shield".into()),
                files: 1,
                particles: vec![],
                shares: vec!["itemModel:1".into()],
                parts: vec![],
            },
            PaintLayer {
                id: "effects".into(),
                kind: LayerKind::Effects,
                name: None,
                files: 1,
                particles: vec![],
                shares: vec![],
                parts: vec![],
            },
        ];
        let mut st = PaintModel::from_state(layers, None);
        assert!(st.toggle("itemModel:1"));
        assert!(st.on.contains("itemModel:1") && st.on.contains("itemModel:2"));
        st.set_color("itemModel:1", "#00ff00");
        assert_eq!(st.values().get("itemModel:2").map(String::as_str), Some("#00ff00"));

        st.editor_theme("blood");
        let vals = st.values();
        assert_eq!(vals.get("itemModel:1").map(String::as_str), Some("#c40f2c:trio;t=e8e4e0;k=17171d"));
        assert_eq!(vals.get("effects").map(String::as_str), Some("#c40f2c"));
    }

    #[test]
    fn paint_pixel_and_split_paint_match_modes() {
        assert_eq!(split_paint("#FF0000"), ("#ff0000".into(), PaintMode::Tint));
        assert_eq!(split_paint("#FF0000:rgb"), ("#ff0000".into(), PaintMode::Rgb));
        assert_eq!(split_paint("#FF0000:bogus"), ("#ff0000".into(), PaintMode::Tint));
        assert_eq!(paint_value("#FF0000", PaintMode::Tint), "#ff0000");
        assert_eq!(paint_value("#FF0000", PaintMode::Keep), "#ff0000:keep");
        // grey pixel stays in tint, takes colour in full
        let blue = hsv01([0, 0, 255]);
        assert_eq!(paint_pixel([128, 128, 128], blue, PaintMode::Tint, 0., 0.), None);
        let full = paint_pixel([128, 128, 128], blue, PaintMode::Full, 0., 0.).unwrap();
        assert!(full[2] > full[0] && full[2] > full[1]);
    }

    #[test]
    fn summary_lists_four_then_counts_rest() {
        let five: Vec<String> = ["a", "b", "c", "d", "e"].into_iter().map(String::from).collect();
        assert_eq!(paint_summary(&five), "a, b, c, d +1");
        assert_eq!(paint_summary(&five[..3]), "a, b, c");
        assert_eq!(paint_summary(&[]), "");
    }

    #[test]
    fn mode_numbers_and_editor_actions_cover_all_controls() {
        for (i, m) in PAINT_MODES.iter().enumerate() {
            assert_eq!(m.mode_number() as usize, i + 1);
            assert_eq!(PaintMode::from_str_opt(m.as_str()), Some(*m));
        }

        let mut st = PaintModel::from_state(sample_layers(), None);
        assert!(st.action(&st.values(), false).off);

        st.every(true);
        assert_eq!(st.on_layer_count(&st.values()), 2);
        assert!(!st.action(&st.values(), false).off);

        st.editor_color("#112233");
        assert_eq!(st.values().get("effects").map(String::as_str), Some("#112233"));

        // select body, switch to grad, tweak threshold and material preset
        st.selected = Some("body".into());
        st.editor_mode(PaintMode::Grad);
        st.editor_to("#ffcc00");
        st.editor_at(65);
        st.editor_preset("chrome");
        assert_eq!(
            st.values().get("body").map(String::as_str),
            Some("#112233:grad;t=ffcc00;b=65;m=100;g=100;s=100;r=60;d=0")
        );

        // keep game colour drops hex while preserving material
        st.editor_keep();
        assert_eq!(
            st.values().get("body").map(String::as_str),
            Some("keep;m=100;g=100;s=100;r=60;d=0")
        );

        // once installed matches wanted values, action shows installed/disabled
        let installed = st.values();
        st.installed = Some(installed.clone());
        let act = st.action(&installed, false);
        assert!(act.off);
        assert_eq!(act.icon, "check");

        // editing a channel marks dirty again
        st.editor_mat(0, Some(50));
        let act = st.action(&st.values(), false);
        assert!(!act.off);
        assert_eq!(act.icon, "format_paint");

        // turning everything off clears wanted values
        st.every(false);
        assert!(st.values().is_empty());
        assert!(st.action(&st.values(), false).off);
    }

    #[test]
    fn parse_layers_and_shade_png_work() {
        let json = serde_json::json!([
            {
                "id": "ability:juggernaut_blade_fury",
                "kind": "ability",
                "name": "Blade Fury",
                "files": 4,
                "particles": ["particles/a.vpcf_c"]
            },
            {
                "id": "abilityIcon:juggernaut_blade_fury",
                "kind": "abilityIcon",
                "name": "Blade Fury",
                "files": 1
            }
        ]);
        let layers = parse_layers(&json);
        assert_eq!(layers.len(), 2);
        let st = PaintModel::from_state(layers, None);
        assert_eq!(st.abilities().len(), 1);
        assert_eq!(st.abilities()[0].name, "Blade Fury");

        let img = image::RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 { image::Rgba([200, 30, 30, 255]) } else { image::Rgba([128, 128, 128, 255]) }
        });
        let png = shade_png(&img, [0, 0, 255], PaintMode::Tint).unwrap();
        let out = image::load_from_memory(&png).unwrap().to_rgba8();
        assert!(out.get_pixel(0, 0).0[2] > out.get_pixel(0, 0).0[0]);
        assert_eq!(out.get_pixel(1, 0).0, [128, 128, 128, 255]);
    }
}
