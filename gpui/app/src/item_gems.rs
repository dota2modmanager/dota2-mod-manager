//! The gems of the items that have one (renderer/catalog/builder/gems.ts and arcana/tint.ts): which
//! item carries which set, the colour it shows now, and the game's socket art in that colour.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::Image;
use serde_json::Value;

use crate::previews::from_data_uri;

pub type Rgb = [u8; 3];

/// The arcana whose colour Terrorblade's other two items take after.
const LEADER: &str = "terrorblade-arcana";
pub const FOLLOWERS: [&str; 2] = ["terrorblade-span", "terrorblade-scythes"];

/// The set an item's name belongs to: the two arcanas' bases and the Workshop's three wearables.
pub fn gem_set_of(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "fractal horns of inner abysm" => LEADER,
        "swine of the sunken galley" => "techies-arcana",
        "span of sorrow" => "terrorblade-span",
        "scythes of sorrow" => "terrorblade-scythes",
        "severing crest" => "razor-crest",
        _ => return None,
    })
}

/// The gem a set comes with. The immortals have none: the commonest colour of their effects
/// stands in for one.
pub fn gem_of(set: &str) -> Rgb {
    match set {
        "techies-arcana" => [255, 175, 0],
        "terrorblade-span" => [64, 192, 255],
        "terrorblade-scythes" => [160, 224, 255],
        "razor-crest" => [192, 192, 255],
        _ => [255, 60, 40],
    }
}

/// One set as `arcana:state` answers it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct GemItem {
    pub set: String,
    pub available: bool,
    /// the colour installed, how it was built, and whether that is on
    pub installed: Option<(Rgb, String, bool)>,
    /// the library's record of it
    pub record: Option<String>,
}

#[derive(Clone)]
pub struct Gem {
    pub key: String,
    pub name: String,
    pub rgb: Rgb,
    pub picture: Option<Arc<Image>>,
}

#[derive(Clone, Default)]
pub struct Palette {
    pub items: Vec<GemItem>,
    pub gems: Vec<Gem>,
    /// the art in each set's own colour, for the card that stands in when no gem has it
    pub own: HashMap<Rgb, Arc<Image>>,
}

fn rgb_in(v: &Value) -> Option<Rgb> {
    let n = |i: usize| v.get(i).and_then(Value::as_f64).map(|n| n.round().clamp(0., 255.) as u8);
    Some([n(0)?, n(1)?, n(2)?])
}

fn items_from(v: &Value) -> Vec<GemItem> {
    let list = v["arcanas"].as_array().into_iter().flatten();
    list.filter_map(|a| {
        let on = &a["installed"];
        Some(GemItem {
            set: a["set"].as_str()?.to_string(),
            available: a["available"] == true,
            record: on["id"].as_str().map(str::to_string),
            installed: rgb_in(&on["color"])
                .map(|c| (c, on["mode"].as_str().unwrap_or("recolor").to_string(), on["enabled"] != false)),
        })
    })
    .collect()
}

/// `arcana:state` read, every gem's picture drawn: decoding, so off the window's thread.
pub fn palette_from(v: &Value) -> Palette {
    let items = items_from(v);
    let art = Art::read(&v["gemArt"]);
    let drawn = |rgb: Rgb| art.as_ref().and_then(|a| a.in_colour(rgb));
    let gems = v["gems"].as_array().into_iter().flatten().filter_map(|g| {
        let rgb = rgb_in(&g["rgb"])?;
        Some(Gem {
            key: g["key"].as_str()?.to_string(),
            name: g["name"].as_str().unwrap_or("").to_string(),
            rgb,
            picture: g["picture"].as_str().and_then(from_data_uri).or_else(|| drawn(rgb)),
        })
    });
    let gems = gems.collect();
    let own = items.iter().map(|i| gem_of(&i.set)).filter_map(|c| Some((c, drawn(c)?))).collect();
    Palette { items, gems, own }
}

/// The colour a set shows: the one being chosen, else the one saved and on, else, for the two items
/// worn with Terrorblade's arcana, the arcana's once that is not its own, else the gem it came with.
pub fn gem_color(set: &str, items: &[GemItem], drafts: &HashMap<String, Rgb>, leader_worn: bool) -> Rgb {
    let saved = |set: &str| {
        let i = items.iter().find(|i| i.set == set)?;
        i.installed.as_ref().filter(|(_, _, on)| *on).map(|(c, _, _)| *c)
    };
    let explicit = |set: &str| drafts.get(set).copied().or_else(|| saved(set));
    if let Some(c) = explicit(set) {
        return c;
    }
    let follows = FOLLOWERS.contains(&set) && leader_worn && items.iter().any(|i| i.set == LEADER);
    follows.then(|| explicit(LEADER)).flatten().filter(|c| *c != gem_of(LEADER)).unwrap_or_else(|| gem_of(set))
}

/// What saving a set's colour builds, one after another: the set, and with Terrorblade's arcana those
/// of its two items that are `worn` and have no colour of their own, since the preview shows them in
/// the arcana's. One saved in the arcana's last colour followed it, and follows it again.
pub fn built_with(set: &'static str, color: Rgb, items: &[GemItem], worn: &[&str]) -> Vec<(&'static str, Rgb)> {
    let mut out = vec![(set, color)];
    if set != LEADER {
        return out;
    }
    let saved = |set: &str| {
        let i = items.iter().find(|i| i.set == set)?;
        i.installed.as_ref().filter(|(_, _, on)| *on).map(|(c, _, _)| *c)
    };
    for follower in FOLLOWERS {
        let there = worn.contains(&follower) && items.iter().any(|i| i.set == follower && i.available);
        let own = saved(follower);
        if there && (own.is_none() || own == saved(LEADER)) {
            let plain = color == gem_of(LEADER);
            if plain && own.is_none() {
                continue;
            }
            out.push((follower, if plain { gem_of(follower) } else { color }));
        }
    }
    out
}

/// The `worn` items the preview shows in the arcana's colour while the game has no pack of theirs: put
/// on after that colour was saved. One switched off in My mods is left to the player.
pub fn left_behind(items: &[GemItem], worn: &[&str]) -> Vec<(&'static str, Rgb)> {
    let at = |set: &str| items.iter().find(|i| i.set == set);
    let Some((color, _, true)) = at(LEADER).filter(|_| worn.contains(&LEADER)).and_then(|i| i.installed.clone()) else {
        return vec![];
    };
    let new = |set: &str| at(set).is_some_and(|i| i.available && i.installed.is_none());
    let list = FOLLOWERS.into_iter().filter(|f| color != gem_of(LEADER) && worn.contains(f) && new(f));
    list.map(|f| (f, color)).collect()
}

pub fn to_hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn from_hex(text: &str) -> Option<Rgb> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some([n(0)?, n(2)?, n(4)?])
}

/// Hue in degrees, saturation and value from 0 to 1.
pub fn hsv([r, g, b]: Rgb) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|n| n as f32 / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    if d == 0. {
        return [0., 0., max];
    }
    let h = if max == r {
        (g - b) / d
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [(h * 60.).rem_euclid(360.), d / max, max]
}

pub fn rgb_of([h, s, v]: [f32; 3]) -> Rgb {
    let h = h.rem_euclid(360.);
    let c = v * s;
    let x = c * (1. - ((h / 60.) % 2. - 1.).abs());
    let m = v - c;
    let rgb = match (h / 60.) as u32 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    };
    rgb.map(|n| ((n + m) * 255.).round() as u8)
}

/// The game's prismatic socket and the mask of what its gem colours.
struct Art {
    image: image::RgbaImage,
    mask: Option<image::RgbaImage>,
}

impl Art {
    fn read(v: &Value) -> Option<Art> {
        let decode = |v: &Value| {
            let pic = from_data_uri(v.as_str()?)?;
            Some(image::load_from_memory(pic.bytes()).ok()?.to_rgba8())
        };
        Some(Art { image: decode(&v["image"])?, mask: decode(&v["mask"]) })
    }

    /// builder.css `.ward-gem-art`: the colour multiplied in through the mask, then the mask's own
    /// light and dark over it (mix-blend-mode luminosity, 72%), which are the gem's facets.
    fn in_colour(&self, rgb: Rgb) -> Option<Arc<Image>> {
        let mut out = self.image.clone();
        let tint = rgb.map(|n| n as f32 / 255.);
        let (w, h) = out.dimensions();
        if let Some(mask) = &self.mask {
            let (mw, mh) = mask.dimensions();
            for (x, y, p) in out.enumerate_pixels_mut() {
                let m = mask.get_pixel(x * mw / w, y * mh / h).0;
                let a = m[3] as f32 / 255.;
                if a == 0. {
                    continue;
                }
                let base = [0, 1, 2].map(|c| p.0[c] as f32 / 255.);
                let dyed = [0, 1, 2].map(|c| base[c] * (1. - a + tint[c] * a));
                let lit = with_light(dyed, light([0, 1, 2].map(|c| m[c] as f32 / 255.)));
                for c in 0..3 {
                    let n = dyed[c] + (lit[c] - dyed[c]) * 0.72 * a;
                    p.0[c] = (n * 255.).round().clamp(0., 255.) as u8;
                }
            }
        }
        let mut png = std::io::Cursor::new(vec![]);
        out.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some(Arc::new(Image::from_bytes(gpui::ImageFormat::Png, png.into_inner())))
    }
}

fn light([r, g, b]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

/// The W3C compositing spec's SetLum: the colour moved to this light, pulled back into range.
fn with_light(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - light(c);
    let c = c.map(|n| n + d);
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|n| {
        let n = if low < 0. { l + (n - l) * l / (l - low) } else { n };
        if high > 1. { l + (n - l) * (1. - l) / (high - l) } else { n }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(set: &str, installed: Option<(Rgb, bool)>) -> GemItem {
        GemItem {
            set: set.into(),
            available: true,
            record: None,
            installed: installed.map(|(c, on)| (c, "recolor".into(), on)),
        }
    }

    #[test]
    fn only_the_five_items_have_a_gem() {
        assert_eq!(gem_set_of(" Severing Crest "), Some("razor-crest"));
        assert_eq!(gem_set_of("Golden Severing Crest"), None);
        assert_eq!(gem_set_of("Fractal Horns of Inner Abysm - Horns"), None);
    }

    #[test]
    fn a_choice_beats_what_is_saved_and_a_switched_off_one_is_not_shown() {
        let items = [item("razor-crest", Some(([1, 2, 3], true)))];
        let mut drafts = HashMap::new();
        assert_eq!(gem_color("razor-crest", &items, &drafts, false), [1, 2, 3]);
        drafts.insert("razor-crest".to_string(), [9, 9, 9]);
        assert_eq!(gem_color("razor-crest", &items, &drafts, false), [9, 9, 9]);
        let off = [item("razor-crest", Some(([1, 2, 3], false)))];
        assert_eq!(gem_color("razor-crest", &off, &HashMap::new(), false), gem_of("razor-crest"));
    }

    #[test]
    fn the_sorrow_items_follow_a_recoloured_arcana_that_is_worn() {
        let items = [item(LEADER, Some(([0, 255, 0], true))), item("terrorblade-span", None)];
        let none = HashMap::new();
        assert_eq!(gem_color("terrorblade-span", &items, &none, true), [0, 255, 0]);
        assert_eq!(gem_color("terrorblade-span", &items, &none, false), gem_of("terrorblade-span"));
        // the arcana in its own colour leaves them theirs
        let plain = [item(LEADER, None), item("terrorblade-span", None)];
        assert_eq!(gem_color("terrorblade-span", &plain, &none, true), gem_of("terrorblade-span"));
    }

    /// Reported 2026-12-25: the wings were pink in the preview and stayed blue in Dota.
    #[test]
    fn saving_the_arcana_saves_the_items_that_follow_it() {
        let both = ["terrorblade-arcana", "terrorblade-span"];
        let pink = [255, 90, 170];
        let state = |leader, span| {
            [item(LEADER, leader), item("terrorblade-span", span), item("terrorblade-scythes", None)]
        };
        let new = state(None, None);
        assert_eq!(built_with(LEADER, pink, &new, &both), [(LEADER, pink), ("terrorblade-span", pink)]);
        assert_eq!(built_with("terrorblade-span", pink, &new, &both), [("terrorblade-span", pink)]);
        assert_eq!(built_with(LEADER, gem_of(LEADER), &new, &both), [(LEADER, gem_of(LEADER))]);
        // one that followed goes on, one with a colour of its own keeps it
        let green = [0, 255, 0];
        let followed = state(Some((green, true)), Some((green, true)));
        assert_eq!(built_with(LEADER, pink, &followed, &both)[1], ("terrorblade-span", pink));
        assert_eq!(built_with(LEADER, gem_of(LEADER), &followed, &both)[1].1, gem_of("terrorblade-span"));
        let own = state(Some((green, true)), Some(([1, 2, 3], true)));
        assert_eq!(built_with(LEADER, pink, &own, &both).len(), 1);
    }

    /// Reported 2026-12-26: wings put on after the colour was saved stayed blue in Dota, pink here.
    #[test]
    fn an_item_put_on_after_the_colour_gets_it_too() {
        let pink = [255, 90, 170];
        let both = [LEADER, "terrorblade-span"];
        let state = |leader, span| [item(LEADER, leader), item("terrorblade-span", span)];
        assert_eq!(left_behind(&state(Some((pink, true)), None), &both), [("terrorblade-span", pink)]);
        for (items, worn) in [
            (state(Some((pink, true)), None), &both[..1]),
            (state(Some((pink, true)), None), &both[1..]),
            (state(Some((pink, false)), None), &both[..]),
            (state(Some((gem_of(LEADER), true)), None), &both[..]),
            (state(None, None), &both[..]),
            (state(Some((pink, true)), Some(([1, 2, 3], true))), &both[..]),
            (state(Some((pink, true)), Some((pink, false))), &both[..]),
        ] {
            assert_eq!(left_behind(&items, worn), [], "{items:?} {worn:?}");
        }
    }

    #[test]
    fn a_hex_is_six_digits_with_or_without_its_sign() {
        assert_eq!(from_hex(" #ffAF00 "), Some([255, 175, 0]));
        assert_eq!(from_hex("ffaf00"), Some([255, 175, 0]));
        assert_eq!(from_hex("#fff"), None);
        assert_eq!(from_hex("+12345"), None);
        assert_eq!(from_hex("ыыы"), None);
        assert_eq!(to_hex([255, 175, 0]), "#FFAF00");
    }

    #[test]
    fn a_colour_comes_back_from_its_hue() {
        for c in [[255, 60, 40], [64, 192, 255], [0, 0, 0], [255, 255, 255], [255, 0, 255], [12, 200, 13]] {
            assert_eq!(rgb_of(hsv(c)), c);
        }
        assert_eq!(rgb_of([360., 1., 1.]), [255, 0, 0]);
    }

    #[test]
    fn the_state_is_read_with_the_art_dyed() {
        let png = |p: [u8; 4]| {
            let mut out = std::io::Cursor::new(vec![]);
            image::RgbaImage::from_pixel(2, 2, image::Rgba(p)).write_to(&mut out, image::ImageFormat::Png).unwrap();
            use base64::Engine;
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner()))
        };
        let p = palette_from(&json!({
            "arcanas": [{ "set": "razor-crest", "available": true,
                "installed": { "color": [1, 2, 3], "mode": "mod", "enabled": false } }],
            "gems": [{ "key": "a", "name": "A", "rgb": [255, 0, 0] }],
            "gemArt": { "image": png([200, 200, 200, 255]), "mask": png([80, 80, 80, 255]) },
        }));
        assert_eq!(p.items[0].installed, Some(([1, 2, 3], "mod".into(), false)));
        let dyed = image::load_from_memory(p.gems[0].picture.as_ref().unwrap().bytes()).unwrap().to_rgba8();
        let [r, g, b, a] = dyed.get_pixel(0, 0).0;
        assert!(r > 150 && g < 40 && b < 40 && a == 255, "{r} {g} {b} {a}");
        assert!(p.own.contains_key(&gem_of("razor-crest")));
    }
}
