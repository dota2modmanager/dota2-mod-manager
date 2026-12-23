//! How the map's ground lines look (`mapLineStyle` in settings.json): a colour per mark, plus one
//! opacity/brightness scale and one width scale for all map lines. The high-ground line
//! (`highground.rs`) and every ground mark (`map_marks.rs`) read it when the map is built
//! (`map_make.rs`).
//!
//! Brightness fallback, not true alpha translucency: the ribbon layers are static worldnode
//! `.vmdl_c` meshes cloning a stock opaque white material from `pak01_dir.vpk`
//! (`highground_vmdl.rs` `pick_tinted_material`, which rejects `F_TRANSLUCENT` candidates; those
//! stock opaque materials ignore drawcall `m_flAlpha`). Ward rings (`ward_rings.rs`) achieve alpha
//! blending because they are compiled `.vpcf_c` particle systems (`C_OP_RenderRopes`), not static
//! worldnode mesh materials. The `opacity` setting therefore scales the sRGB tint uniformly
//! (generalizing `LINE_TINT_SCALE`), and the UI labels the slider "Яркость".

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::highground::LINE_TINT_SCALE;

/// The settings key.
pub const SETTING: &str = "mapLineStyle";
pub const OPACITY_MIN: f64 = 0.3;
pub const OPACITY_MAX: f64 = 1.0;
pub const WIDTH_MIN: f64 = 0.5;
pub const WIDTH_MAX: f64 = 2.0;

/// Every mark a colour may be kept for: the existing `terrain:*` map names (`map_make.rs`).
pub const MARKS: [&str; 8] = [
    crate::map_make::HIGHGROUND_LINE,
    crate::map_make::CAMP_BORDERS,
    crate::map_make::WARD_SPOTS,
    crate::map_make::NO_WARD_ZONES,
    crate::map_make::RUNE_SPOTS,
    crate::map_make::WARD_VISION,
    crate::map_make::ROSHAN_PIT,
    crate::map_make::TORMENTOR_AREA,
];

#[derive(Debug, Clone, PartialEq)]
pub struct LineStyle {
    /// Uniform sRGB brightness factor (`OPACITY_MIN..=OPACITY_MAX`), `LINE_TINT_SCALE` by default.
    pub opacity: f64,
    /// Scale multiplier applied to every line's half-width (`WIDTH_MIN..=WIDTH_MAX`, default `1.0`).
    pub width: f32,
    /// Per-mark override colour (sRGB 0..1) keyed by `terrain:*` name; missing = stock constant.
    pub colors: BTreeMap<String, [f64; 3]>,
}

impl Default for LineStyle {
    fn default() -> Self {
        LineStyle { opacity: LINE_TINT_SCALE, width: 1.0, colors: BTreeMap::new() }
    }
}

/// Parse `#rrggbb` as sRGB 0..1.
pub fn parse_hex(s: &str) -> Option<[f64; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| f64::from(v) / 255.0);
    Some([c(0)?, c(2)?, c(4)?])
}

fn to_hex(c: [f64; 3]) -> String {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

impl LineStyle {
    /// Read a `mapLineStyle` JSON value, clamping out-of-range numbers and dropping invalid colours
    /// so a hand-edited `settings.json` never breaks a map build.
    pub fn of(v: Option<&Value>) -> Self {
        let mut s = LineStyle::default();
        let Some(o) = v.and_then(Value::as_object) else { return s };
        if let Some(op) = o.get("opacity").and_then(Value::as_f64).filter(|x| x.is_finite()) {
            s.opacity = op.clamp(OPACITY_MIN, OPACITY_MAX);
        }
        if let Some(w) = o.get("width").and_then(Value::as_f64).filter(|x| x.is_finite()) {
            s.width = w.clamp(WIDTH_MIN, WIDTH_MAX) as f32;
        }
        for (k, c) in o.get("colors").and_then(Value::as_object).into_iter().flatten() {
            if let Some(rgb) = MARKS.contains(&k.as_str()).then(|| c.as_str().and_then(parse_hex)).flatten() {
                s.colors.insert(k.clone(), rgb);
            }
        }
        s
    }

    /// Colour a mark is drawn in before brightness scaling: custom override, else stock constant.
    pub fn color(&self, mark: &str, stock: [f64; 3]) -> [f64; 3] {
        self.colors.get(mark).copied().unwrap_or(stock)
    }

    /// sRGB tint written into the material: the mark's colour scaled by `opacity`. With the default
    /// style this equals `dim_srgb(stock)` bit-for-bit.
    pub fn tint(&self, mark: &str, stock: [f64; 3]) -> [f64; 3] {
        self.color(mark, stock).map(|c| c * self.opacity)
    }

    /// Scale a ribbon's half-width by `width`. With default `1.0` this equals `base` bit-for-bit.
    pub fn half_width(&self, base: f32) -> f32 {
        base * self.width
    }

    /// Serialize to the `mapLineStyle` JSON shape.
    pub fn to_json(&self) -> Value {
        let colors: Map<String, Value> =
            self.colors.iter().map(|(k, c)| (k.clone(), Value::String(to_hex(*c)))).collect();
        json!({ "opacity": self.opacity, "width": f64::from(self.width), "colors": colors })
    }
}

/// Default `mapLineStyle` value in a fresh `settings.json`.
pub fn default_json() -> Value {
    json!({ "opacity": LINE_TINT_SCALE, "width": 1, "colors": {} })
}

/// IPC validation for `settings:set mapLineStyle` (`channel_args.rs`): enforces object shape,
/// value bounds (`0.3..=1.0`, `0.5..=2.0`), known `terrain:*` keys and `#rrggbb` hex strings.
pub fn check(v: Option<&Value>) -> Option<String> {
    let Some(o) = v.and_then(Value::as_object) else { return Some("expected an object".into()) };
    if let Some(k) = o.keys().find(|k| !["opacity", "width", "colors"].contains(&k.as_str())) {
        return Some(format!("unexpected key {}", crate::js::slice_utf16(k, 60)));
    }
    let in_range = |key: &str, min: f64, max: f64| match o.get(key) {
        None => None,
        Some(x) if x.as_f64().is_some_and(|n| n.is_finite() && (min..=max).contains(&n)) => None,
        Some(_) => Some(format!("{key}: expected a number from {min} to {max}")),
    };
    if let Some(bad) = in_range("opacity", OPACITY_MIN, OPACITY_MAX) {
        return Some(bad);
    }
    if let Some(bad) = in_range("width", WIDTH_MIN, WIDTH_MAX) {
        return Some(bad);
    }
    match o.get("colors") {
        None => None,
        Some(Value::Object(c)) => c.iter().find_map(|(k, hex)| {
            if !MARKS.contains(&k.as_str()) {
                return Some(format!("colors: unknown mark {}", crate::js::slice_utf16(k, 60)));
            }
            if hex.as_str().and_then(parse_hex).is_none() {
                return Some(format!("colors.{k}: expected #rrggbb"));
            }
            None
        }),
        Some(_) => Some("colors: expected an object".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_stock_look_bit_for_bit() {
        let s = LineStyle::of(Some(&default_json()));
        assert_eq!(s, LineStyle::default());
        let stock = crate::map_marks::CAMP_SRGB;
        assert_eq!(s.tint(crate::map_make::CAMP_BORDERS, stock), crate::highground::dim_srgb(stock));
        assert_eq!(s.half_width(crate::map_marks::MARK_HALF_WIDTH), crate::map_marks::MARK_HALF_WIDTH);
        assert_eq!(s.half_width(crate::highground::RIBBON_HALF_WIDTH), crate::highground::RIBBON_HALF_WIDTH);
        assert_eq!(LineStyle::of(None), LineStyle::default());
    }

    #[test]
    fn out_of_range_values_clamp_and_bad_colours_drop() {
        let s = LineStyle::of(Some(&json!({
            "opacity": 5, "width": 0.01,
            "colors": { "terrain:camp-borders": "#ff0000", "terrain:nope": "#00ff00", "terrain:rune-spots": "red" }
        })));
        assert_eq!(s.opacity, OPACITY_MAX);
        assert_eq!(s.width, WIDTH_MIN as f32);
        assert_eq!(s.colors.len(), 1);
        assert_eq!(s.color(crate::map_make::CAMP_BORDERS, [0.0; 3]), [1.0, 0.0, 0.0]);
        assert_eq!(s.color(crate::map_make::RUNE_SPOTS, [0.5; 3]), [0.5; 3]);
        assert_eq!(LineStyle::of(Some(&json!({ "opacity": -1, "width": 99 }))).opacity, OPACITY_MIN);
        assert_eq!(LineStyle::of(Some(&json!({ "opacity": -1, "width": 99 }))).width, WIDTH_MAX as f32);
    }

    #[test]
    fn ipc_check_enforces_shape_ranges_and_hex() {
        assert_eq!(check(Some(&default_json())), None);
        let good = json!({ "opacity": 0.3, "width": 2, "colors": { "terrain:highground-line": "#A0b1C2" } });
        assert_eq!(check(Some(&good)), None);
        for bad in [
            json!(null),
            json!({ "opacity": 0.2 }),
            json!({ "opacity": 1.1 }),
            json!({ "width": 0.4 }),
            json!({ "width": 2.5 }),
            json!({ "brightness": 1 }),
            json!({ "colors": { "terrain:camp-borders": "#fff" } }),
            json!({ "colors": { "terrain:camp-borders": "#gggggg" } }),
            json!({ "colors": { "terrain:camp-borders": "ff0000" } }),
            json!({ "colors": { "base:winter": "#ffffff" } }),
            json!({ "colors": [] }),
        ] {
            assert!(check(Some(&bad)).is_some(), "{bad} must be refused");
        }
    }

    #[test]
    fn round_trips_through_json() {
        let s = LineStyle::of(Some(&json!({
            "opacity": 0.5, "width": 1.5, "colors": { "terrain:roshan-pit": "#123456" }
        })));
        assert_eq!(LineStyle::of(Some(&s.to_json())), s);
        assert_eq!(s.to_json()["colors"]["terrain:roshan-pit"], "#123456");
    }

    fn make_white_pak() -> (std::path::PathBuf, crate::vpk::Index) {
        use crate::kv3::{self, Block, Node, Value as Kv};
        use crate::{resource, vpk};
        let mut mat_map = indexmap::IndexMap::new();
        mat_map.insert("m_materialName".into(), Node::new(Kv::Str("materials/dev/white.vmat".into())));
        mat_map.insert("m_shaderName".into(), Node::new(Kv::Str("global_lit_simple.vfx".into())));
        let mut vp = indexmap::IndexMap::new();
        vp.insert("m_name".into(), Node::new(Kv::Str("g_vColorTint".into())));
        let white = [1.0f32, 1.0, 1.0, 1.0]
            .into_iter()
            .map(|v| Node::new(Kv::Number { ty: 19, cell: None, type_at: None, raw: Some(v.to_le_bytes().to_vec().into()) }))
            .collect();
        vp.insert("m_value".into(), Node::new(Kv::Array { items: white, element: None, ty: 8 }));
        mat_map.insert(
            "m_vectorParams".into(),
            Node::new(Kv::Array { items: vec![Node::new(Kv::Object(vp.into()))], element: None, ty: 8 }),
        );
        let data = kv3::write(&Block::made(Node::new(Kv::Object(mat_map.into())))).unwrap();
        let vmat = resource::made(&[("DATA", data)]);
        let pak_bytes = vpk::build(&[vpk::entry_at("materials/dev/white.vmat_c", vmat.into())]);
        let tmp = std::env::temp_dir().join(format!("mm-line-style-{}.vpk", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, &pak_bytes).unwrap();
        let ix = vpk::Index::open(&tmp).unwrap();
        (tmp, ix)
    }

    fn flat_vhcg(z: f32) -> crate::highground::HeightGrid {
        let (nx, ny, sub) = (8usize, 8usize, 5usize);
        let mut raw = vec![0u8; 128 + nx * ny * 9];
        raw[0..4].copy_from_slice(b"vhcg");
        raw[4..8].copy_from_slice(&1u32.to_le_bytes());
        raw[8..12].copy_from_slice(&128u32.to_le_bytes());
        raw[12..16].copy_from_slice(&(nx as u32).to_le_bytes());
        raw[16..20].copy_from_slice(&(ny as u32).to_le_bytes());
        raw[20..24].copy_from_slice(&(sub as u32).to_le_bytes());
        raw[24..28].copy_from_slice(&128.0f32.to_le_bytes());
        raw[28..32].copy_from_slice(&(-512.0f32).to_le_bytes());
        raw[32..36].copy_from_slice(&(-512.0f32).to_le_bytes());
        for i in 0..nx * ny {
            let off = 128 + i * 9;
            raw[off..off + 4].copy_from_slice(&z.to_le_bytes());
            raw[off + 4..off + 8].copy_from_slice(&z.to_le_bytes());
            raw[off + 8] = 0;
        }
        crate::highground::HeightGrid::parse(&raw).unwrap()
    }

    #[test]
    fn custom_colour_opacity_and_width_reach_materials_and_ribbons() {
        let (tmp, pak) = make_white_pak();
        let custom = LineStyle::of(Some(&json!({
            "opacity": 0.5,
            "width": 2.0,
            "colors": {
                "terrain:highground-line": "#1080ff",
                "terrain:camp-borders": "#40c020"
            }
        })));

        // Material tint reflects custom colour * opacity
        let hg = crate::highground::pick_line_material(&pak, &custom).unwrap();
        let hg_mat = crate::loadout_material::read_loadout_material(hg.bytes.as_deref()).unwrap();
        let hg_tint = hg_mat.vectors.get("g_vColorTint").unwrap();
        let want_hg = [0x10 as f64 / 255.0 * 0.5, 0x80 as f64 / 255.0 * 0.5, 0xff as f64 / 255.0 * 0.5];
        for c in 0..3 {
            assert!((hg_tint[c] - want_hg[c]).abs() < 1e-4, "hg ch {c}: {} vs {}", hg_tint[c], want_hg[c]);
        }

        let flags = crate::map_marks::MapMarksFlags { camp_borders: true, rune_spots: true, ..Default::default() };
        let mats = crate::map_marks::pick_mark_materials(&pak, flags, &custom);
        let camp_mat =
            crate::loadout_material::read_loadout_material(mats.camp_borders.unwrap().bytes.as_deref()).unwrap();
        let camp_tint = camp_mat.vectors.get("g_vColorTint").unwrap();
        let want_camp = [0x40 as f64 / 255.0 * 0.5, 0xc0 as f64 / 255.0 * 0.5, 0x20 as f64 / 255.0 * 0.5];
        for (c, (got, want)) in camp_tint.iter().zip(want_camp).enumerate() {
            assert!((got - want).abs() < 1e-4, "camp ch {c}: {got} vs {want}");
        }
        // Unspecified mark keeps stock colour scaled by custom opacity
        let rune_mat =
            crate::loadout_material::read_loadout_material(mats.rune_spots.unwrap().bytes.as_deref()).unwrap();
        let rune_tint = rune_mat.vectors.get("g_vColorTint").unwrap();
        for (c, (got, stock)) in rune_tint.iter().zip(crate::map_marks::RUNE_SRGB).enumerate() {
            let want = stock * 0.5;
            assert!((got - want).abs() < 1e-4, "rune ch {c}: {got} vs {want}");
        }

        // Ribbon vertex widths double at width = 2.0
        let vhcg = flat_vhcg(128.0);
        let edge =
            vec![crate::highground::EdgeLine { z_threshold: 96.0, points: vec![[0.0, 0.0, 96.0], [0.0, 200.0, 96.0]] }];
        let wide_hg =
            crate::highground::build_ribbon_mesh(&edge, &vhcg, custom.half_width(crate::highground::RIBBON_HALF_WIDTH));
        assert!((wide_hg.max[0] - wide_hg.min[0] - crate::highground::RIBBON_HALF_WIDTH * 4.0).abs() < 1e-3);

        let rect = crate::highground::RibbonPolyline {
            points: vec![[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]],
            fallback_z: 128.0,
            closed: true,
        };
        let wide_style = crate::highground::RibbonStyle {
            half_width: custom.half_width(crate::map_marks::CAMP_STYLE.half_width),
            ..crate::map_marks::CAMP_STYLE
        };
        let wide_camp = crate::highground::build_polylines_ribbon(&[rect], &vhcg, wide_style);
        assert!((wide_camp.min[0] - (-crate::map_marks::MARK_HALF_WIDTH * 2.0)).abs() < 1e-3);
        assert!((wide_camp.max[0] - (200.0 + crate::map_marks::MARK_HALF_WIDTH * 2.0)).abs() < 1e-3);

        // channel_args allows valid mapLineStyle and rejects invalid
        let chk = crate::channel_args::window_settings().get(SETTING).expect("mapLineStyle registered");
        assert_eq!(chk(Some(&custom.to_json())), None);
        assert!(chk(Some(&json!({ "opacity": 0.1 }))).is_some());
        assert!(chk(Some(&json!({ "colors": { "terrain:camp-borders": "not-hex" } }))).is_some());

        let _ = std::fs::remove_file(&tmp);
    }
}
