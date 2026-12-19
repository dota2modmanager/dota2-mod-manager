//! The map's grass: a lawn of cards the game draws over the ground (`.vgrass` beside the world node).
//!
//! The file keeps tiles of 256 inches, each 16 x 16 texels: the ground's height (halves, over the
//! tile's own), which way the grass leans and how shaded it is (RGB bytes), how thick each of its
//! four materials stands (BC3) and its colour (BC1, sRGB). The game's vertex shader lays the same
//! 256 cards over every tile and drops those whose threshold its material's thickness does not
//! reach. Both are read off a frame of the game (RenderDoc 2026-12-19); the cards that stand are
//! baked here into one mesh, and the window's shader sways and fades them.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::glb_embed::{read_glb, write_glb};

/// The map's grass in its archive, beside map_scene.rs WORLD_NODE.
pub const GRASS_FILE: &str = "maps/dota/worldnodes/n0.vgrass";
/// What its materials name as their shader: the window knows the cards by it.
pub const SHADER: &str = "grasstile_preview.vfx";

const INCH: f64 = 0.0254;
const NAME: usize = 260;
const TILE: usize = 1720;
const SIDE: usize = 16;
const TILE_INCHES: f64 = 256.0;
/// The kinds of card a tile mixes, one for each channel of its thickness.
pub const KINDS: usize = 4;
/// A kind's column of the cards' picture, in pixels.
const COLUMN: u32 = 256;
/// The tallest sway a corner can keep, in inches (its COLOR_0 alpha; map.vert has the same).
const SWAY: f64 = 160.0;

/// One card in four is of each kind: where it stands in the tile (of 32767; a negative x is the
/// card not mirrored), the thickness it needs and how tall it is in its material's range, of 255.
#[rustfmt::skip]
const CARDS: [(i16, i16, u8, u8); 256] = [
    (3773, 2590, 219, 125), (308, 1691, 55, 179), (2529, 608, 87, 167), (-1984, 1554, 3, 196),
    (4994, 1625, 139, 202), (-6887, 3942, 251, 121), (5923, 2126, 235, 49), (-8060, 2787, 187, 159),
    (11684, 2694, 223, 105), (10198, 1651, 203, 73), (-9745, 3490, 27, 105), (-8415, 2094, 227, 239),
    (-13996, 3592, 55, 232), (-12564, 1220, 99, 231), (-14615, 868, 179, 126), (15478, 2732, 175, 238),
    (17183, 1208, 19, 132), (-17134, 2970, 7, 69), (-18097, 1579, 95, 84), (-17933, 2067, 15, 80),
    (24118, 558, 179, 207), (-20871, 110, 11, 158), (-21507, 1772, 203, 11), (-21168, 2554, 59, 93),
    (-26657, 51, 27, 208), (25877, 761, 63, 61), (-26474, 3681, 115, 208), (25016, 3840, 43, 172),
    (29952, 1097, 251, 119), (32407, 2982, 211, 116), (31215, 294, 147, 37), (30802, 2339, 167, 131),
    (-3136, 6770, 171, 123), (-3122, 4981, 223, 205), (-1008, 6580, 119, 81), (846, 4258, 91, 178),
    (6269, 6655, 143, 74), (7378, 4749, 247, 51), (-7939, 7551, 215, 17), (-4646, 8039, 223, 62),
    (-10039, 7037, 203, 157), (-9777, 5621, 71, 187), (10717, 4169, 79, 55), (9448, 6120, 11, 124),
    (12408, 4296, 211, 124), (-15169, 5401, 19, 209), (-14489, 6964, 127, 102), (-14569, 5235, 215, 130),
    (-19796, 5053, 191, 164), (-17864, 4257, 67, 129), (-17690, 7229, 39, 36), (-19186, 5778, 107, 230),
    (-21845, 7995, 111, 212), (-21720, 5850, 79, 55), (-24223, 8018, 99, 125), (22534, 7726, 155, 13),
    (-26698, 8034, 175, 69), (26020, 5687, 215, 2), (-28626, 4985, 167, 82), (25466, 5940, 31, 247),
    (-30941, 4174, 79, 188), (-29330, 5157, 43, 57), (28789, 4792, 195, 160), (30609, 6902, 63, 136),
    (816, 8928, 187, 132), (-2722, 11992, 167, 134), (213, 10028, 15, 1), (-2261, 9685, 163, 1),
    (4312, 9766, 227, 237), (-5637, 12113, 227, 159), (5274, 8730, 75, 235), (4210, 8206, 159, 24),
    (-11447, 11642, 119, 177), (11609, 11285, 115, 239), (10557, 10868, 131, 164), (-9805, 9895, 139, 114),
    (-14407, 9112, 215, 163), (15202, 8765, 151, 143), (12545, 8562, 247, 80), (13880, 9373, 55, 254),
    (-17078, 8238, 3, 231), (18904, 10189, 187, 37), (17811, 10034, 91, 82), (-17298, 9908, 7, 219),
    (21336, 10674, 31, 79), (21487, 8380, 231, 97), (-20734, 9882, 63, 13), (22687, 9400, 243, 190),
    (-27965, 11715, 35, 96), (25970, 11062, 143, 170), (-28327, 9779, 103, 173), (28018, 8369, 39, 131),
    (-31659, 9828, 87, 186), (32650, 8936, 87, 248), (31227, 8722, 175, 128), (-28752, 8334, 111, 18),
    (-1089, 12641, 11, 205), (3948, 15780, 31, 48), (-1138, 14162, 107, 145), (1770, 15662, 75, 59),
    (6450, 13565, 59, 82), (7080, 16247, 103, 27), (-7113, 15450, 219, 190), (-6165, 15852, 103, 68),
    (-11125, 15800, 71, 16), (10484, 13680, 163, 26), (-8485, 12668, 135, 232), (11749, 14178, 135, 205),
    (12536, 15081, 195, 157), (14766, 16195, 191, 148), (-16192, 14347, 67, 34), (13903, 16328, 207, 144),
    (-16613, 14172, 243, 129), (-16416, 12886, 135, 115), (18066, 15556, 183, 77), (19269, 12905, 143, 238),
    (22288, 13657, 75, 133), (24356, 16256, 139, 100), (24506, 15346, 227, 74), (-21644, 14759, 231, 181),
    (-24791, 14010, 235, 227), (26875, 14408, 27, 22), (-27102, 14123, 83, 170), (25292, 13233, 95, 2),
    (29889, 15715, 131, 203), (32654, 15820, 155, 198), (30715, 13713, 211, 126), (-32034, 13761, 239, 57),
    (-909, 17628, 123, 153), (3861, 19781, 95, 208), (-3047, 17199, 111, 196), (-1230, 17521, 35, 97),
    (-5194, 20227, 63, 172), (-4513, 18429, 207, 101), (-4151, 18979, 71, 34), (4759, 17315, 251, 217),
    (10961, 19703, 183, 128), (11566, 17827, 131, 139), (10488, 17852, 143, 70), (11450, 17586, 211, 119),
    (-15247, 16431, 23, 25), (13492, 18561, 91, 23), (13589, 18077, 171, 36), (15579, 16479, 147, 151),
    (18699, 19492, 67, 164), (20256, 18289, 147, 163), (17124, 16691, 51, 107), (-17974, 20472, 67, 142),
    (24003, 19456, 231, 144), (23311, 16887, 3, 202), (-20651, 16613, 139, 231), (-22549, 20320, 191, 146),
    (-27258, 20196, 239, 18), (28036, 16640, 255, 159), (25575, 19165, 243, 40), (-27685, 19944, 131, 111),
    (-31858, 17629, 207, 8), (28679, 18543, 175, 163), (-28974, 18523, 163, 169), (-31407, 19219, 171, 133),
    (-938, 21959, 155, 251), (-1248, 23239, 59, 183), (-3068, 23421, 187, 87), (-2022, 23594, 83, 23),
    (7598, 23277, 51, 67), (-7537, 21547, 199, 179), (-5869, 22844, 231, 204), (7147, 23788, 115, 31),
    (-11609, 21582, 147, 182), (8445, 22645, 47, 7), (-9709, 23906, 239, 255), (-10798, 22136, 79, 148),
    (12660, 21874, 127, 6), (14151, 22041, 127, 173), (12557, 21185, 11, 184), (13441, 22942, 199, 239),
    (16811, 23691, 115, 66), (18037, 21850, 83, 20), (-16537, 20975, 155, 183), (20150, 23963, 51, 73),
    (-23850, 22124, 103, 204), (-21594, 22041, 107, 242), (20839, 24374, 123, 71), (-20938, 23269, 23, 64),
    (-26154, 24444, 163, 204), (27530, 21352, 75, 100), (-25969, 20498, 191, 80), (24689, 24188, 151, 76),
    (29732, 23719, 83, 130), (-30672, 20563, 15, 218), (-30712, 21141, 43, 202), (-28922, 24034, 119, 184),
    (-2257, 26926, 151, 126), (-1710, 26071, 195, 134), (-3135, 27389, 31, 35), (1488, 27077, 47, 3),
    (5604, 26767, 39, 177), (7621, 27922, 183, 224), (-7361, 28569, 55, 230), (5744, 25461, 123, 200),
    (-10838, 28176, 199, 4), (9414, 24660, 219, 220), (-8985, 24612, 3, 106), (-10302, 27450, 203, 160),
    (12345, 27008, 95, 8), (15019, 28016, 179, 175), (12762, 26550, 159, 25), (15604, 25026, 179, 9),
    (18603, 27395, 107, 243), (-18049, 24827, 51, 168), (19244, 26996, 47, 103), (-17625, 26009, 71, 30),
    (23044, 28215, 159, 245), (23084, 27628, 119, 29), (-22107, 26380, 199, 252), (-21376, 27595, 19, 126),
    (26193, 27540, 15, 155), (26765, 28081, 239, 94), (-27106, 25727, 59, 5), (27723, 28316, 87, 131),
    (28676, 26541, 135, 209), (30842, 27756, 159, 187), (-31607, 28261, 223, 115), (-30724, 24862, 219, 58),
    (1430, 29466, 43, 18), (864, 30659, 111, 59), (-2681, 30287, 7, 20), (-319, 32426, 183, 99),
    (7272, 30574, 247, 245), (7960, 28702, 243, 254), (5852, 31987, 35, 84), (-6864, 29334, 195, 139),
    (-9744, 32025, 47, 59), (8800, 31801, 39, 173), (8848, 29489, 251, 164), (-10679, 30486, 127, 138),
    (14738, 29264, 99, 83), (-12477, 31354, 23, 188), (15279, 30730, 151, 109), (12980, 28961, 99, 138),
    (-19663, 28902, 255, 44), (17852, 31722, 35, 199), (-17959, 31742, 19, 214), (-16890, 29885, 235, 188),
    (21622, 31853, 167, 41), (-21590, 31248, 123, 255), (23644, 31196, 23, 20), (23797, 29703, 247, 6),
    (-27882, 28795, 7, 248), (25627, 29914, 171, 137), (-27514, 31378, 207, 103), (-27104, 31439, 27, 200),
    (31177, 29521, 91, 240), (-29487, 31137, 235, 24), (29511, 30475, 255, 71), (32698, 32204, 255, 249),];

/// How one kind of card looks (its material).
#[derive(Debug, Clone)]
pub struct Kind {
    pub width: f64,
    pub shortest: f64,
    pub tallest: f64,
    pub sway: f64,
    pub tint: [f64; 3],
    pub tint2: [f64; 3],
}

impl Kind {
    pub fn of(m: &crate::loadout_material::NativeMaterial) -> Kind {
        let f = |k: &str, or: f64| m.floats.get(k).copied().unwrap_or(or);
        let v = |k: &str| {
            let v = m.vectors.get(k);
            std::array::from_fn(|i| v.and_then(|v| v.get(i)).copied().unwrap_or(1.0))
        };
        Kind {
            width: f("g_flGrassWidth", 64.0),
            shortest: f("g_flGrassHeightMin", 48.0),
            tallest: f("g_flGrassHeightMax", 64.0),
            sway: f("g_flGrassFlexibility", 0.5),
            tint: v("g_vColorTint"),
            tint2: v("g_vColorTint2"),
        }
    }
}

struct Tile {
    /// Its middle, in the game's inches.
    at: [f64; 3],
    height: [f64; SIDE * SIDE],
    /// Which way the grass leans (0.5 is upright) and how light it stands, 0..1.
    lean: Vec<[f64; 3]>,
    thick: Vec<[f64; KINDS]>,
    /// Linear.
    colour: Vec<[f64; 3]>,
}

/// The grass of a map: its materials' paths and the tiles of each of its world layers.
pub struct Grass {
    pub materials: Vec<String>,
    layers: Vec<(String, Vec<Tile>)>,
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn srgb(c: f64) -> f64 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn half(b: [u8; 2]) -> f64 {
    let v = u16::from_le_bytes(b);
    let (e, m) = (i32::from(v >> 10 & 31), f64::from(v & 1023));
    let a = if e == 0 { m * 2f64.powi(-24) } else { (1.0 + m / 1024.0) * 2f64.powi(e - 15) };
    if v >> 15 == 1 { -a } else { a }
}

/// A 16 x 16 picture of 4 x 4 blocks as RGBA bytes.
fn blocks(data: &[u8], size: usize, decode: fn(&[u8], &mut [u8], usize)) -> Vec<[u8; 4]> {
    let mut out = vec![0u8; SIDE * SIDE * 4];
    for (i, b) in data.chunks_exact(size).enumerate() {
        let at = (i / 4 * 4 * SIDE + i % 4 * 4) * 4;
        decode(b, &mut out[at..], SIDE * 4);
    }
    out.as_chunks::<4>().0.to_vec()
}

fn tile(b: &[u8]) -> Option<Tile> {
    let f = |k: usize| f64::from(f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]));
    let heights = b.get(56..568)?.as_chunks::<2>().0;
    let unit = |v: u8| f64::from(v) / 255.0;
    Some(Tile {
        at: [f(3), f(7), f(11)],
        height: std::array::from_fn(|i| half(heights[i])),
        thick: blocks(b.get(568..824)?, 16, bcdec_rs::bc3).into_iter().map(|p| p.map(unit)).collect(),
        lean: b.get(824..1592)?.as_chunks::<3>().0.iter().map(|p| p.map(unit)).collect(),
        colour: blocks(b.get(1592..1720)?, 8, bcdec_rs::bc1)
            .into_iter()
            .map(|p| [p[0], p[1], p[2]].map(|v| linear(unit(v))))
            .collect(),
    })
}

/// The map's grass; None for a file of another kind.
pub fn read(b: &[u8]) -> Option<Grass> {
    let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize);
    let name = |at: usize| {
        let s = b.get(at..at + NAME)?;
        Some(String::from_utf8_lossy(&s[..s.iter().position(|c| *c == 0)?]).to_lowercase())
    };
    if word(0)? != 2 {
        return None;
    }
    let (sets, layers) = (usize::from(*b.get(8)?), usize::from(*b.get(9)?));
    let mut at = 12;
    let mut materials = Vec::new();
    for _ in 0..sets * KINDS {
        materials.push(name(at)?);
        at += NAME;
    }
    let mut out = Vec::new();
    for _ in 0..layers {
        let layer = name(at)?;
        let n = word(at + NAME)?;
        at += NAME + 4;
        let tiles = b.get(at..at.checked_add(n.checked_mul(TILE)?)?)?;
        out.push((layer, tiles.as_chunks::<TILE>().0.iter().map(|t| tile(t)).collect::<Option<Vec<_>>>()?));
        at += n * TILE;
    }
    // only the first set: no map has had another
    materials.truncate(KINDS);
    Some(Grass { materials, layers: out })
}

/// A tile's values at 0..1 across it, between its texels.
fn at<const N: usize>(texels: impl Fn(usize) -> [f64; N], x: f64, y: f64) -> [f64; N] {
    let last = (SIDE - 1) as f64;
    let (x, y) = (x * last, y * last);
    let (x0, y0) = ((x.floor() as usize).min(SIDE - 2), (y.floor() as usize).min(SIDE - 2));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let [a, b, c, d] = [(x0, y0), (x0 + 1, y0), (x0, y0 + 1), (x0 + 1, y0 + 1)].map(|(x, y)| texels(y * SIDE + x));
    std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

/// A card that stands, in the game's inches.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The middle of its foot.
    pub foot: [f64; 3],
    /// From its middle to its right side, along the ground.
    pub side: [f64; 2],
    /// From its foot to its top, leaning.
    pub up: [f64; 3],
    /// How far the wind can take its top.
    pub sway: f64,
    pub kind: usize,
    pub mirrored: bool,
    /// Linear, under its shade.
    pub colour: [f64; 3],
}

/// The cards that stand on the layers not in `hidden`, the farthest from the camera first: it looks
/// north, and they are drawn over each other.
pub fn cards(grass: &Grass, kinds: &[Kind], hidden: &BTreeSet<String>) -> Vec<Card> {
    let mut out = Vec::new();
    for (_, tiles) in grass.layers.iter().filter(|(name, _)| !hidden.contains(name)) {
        for t in tiles {
            // each tile's own turn of the thresholds
            let turn = t.at[0] * 0.0137 + t.at[1] * 0.0052;
            for (i, &(x, y, need, tall)) in CARDS.iter().enumerate() {
                let Some(kind) = kinds.get(i % KINDS) else { continue };
                let (u, v) = (f64::from(x).abs() / 32767.0, f64::from(y) / 32767.0);
                let need = (f64::from(need) / 255.0 + turn).rem_euclid(1.0);
                if at(|k| t.thick[k], u, v)[i % KINDS] <= need {
                    continue;
                }
                let [a, b, light] = at(|k| t.lean[k], u, v);
                let (a, b) = (a * 2.0 - 1.0, b * 2.0 - 1.0);
                let lean = a.hypot(b);
                let toward = if lean > 1e-6 { [a / lean, b / lean] } else { [0.0, 1.0] };
                let lean = lean.min(1.0);
                let height = kind.shortest + (kind.tallest - kind.shortest) * f64::from(tall) / 255.0;
                out.push(Card {
                    foot: [
                        t.at[0] + (u - 0.5) * TILE_INCHES,
                        t.at[1] + (v - 0.5) * TILE_INCHES,
                        t.at[2] + at(|k| [t.height[k]], u, v)[0],
                    ],
                    side: [toward[1] * kind.width / 2.0, -toward[0] * kind.width / 2.0],
                    up: [toward[0] * lean * height, toward[1] * lean * height, (1.0 - lean) * height],
                    sway: kind.sway * (1.0 - lean) * height,
                    kind: i % KINDS,
                    mirrored: x > 0,
                    colour: at(|k| t.colour[k], u, v).map(|c| c * light),
                });
            }
        }
    }
    out.sort_by(|a, b| b.foot[1].total_cmp(&a.foot[1]));
    out
}

/// The cards' picture: a column for each kind, its colour picture between its two tints as its mask
/// has it. Each picture comes as RGBA with its size.
pub fn picture(kinds: &[(Kind, Rgba, Rgba)]) -> Result<Vec<u8>, String> {
    let wide = COLUMN * KINDS as u32;
    let mut out = vec![0u8; (wide * COLUMN * 4) as usize];
    for (k, (kind, colour, mask)) in kinds.iter().take(KINDS).enumerate() {
        for y in 0..COLUMN {
            for x in 0..COLUMN {
                let c = colour.at(x, y);
                let m = f64::from(mask.at(x, y)[1]) / 255.0;
                let to = ((y * wide + k as u32 * COLUMN + x) * 4) as usize;
                for i in 0..3 {
                    let tint = linear(kind.tint2[i]) * (1.0 - m) + linear(kind.tint[i]) * m;
                    out[to + i] = (srgb(linear(f64::from(c[i]) / 255.0) * tint).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                out[to + 3] = c[3];
            }
        }
    }
    crate::png_paint::encode_rgba(&out, wide, COLUMN)
}

/// A picture's bytes, read at a place of a column.
pub struct Rgba {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Rgba {
    /// The mean of the pixels a column's pixel covers.
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let span = |i: u32, n: u32| {
            let a = i * n / COLUMN;
            a..((i + 1) * n / COLUMN).max(a + 1).min(n.max(1))
        };
        let (mut sum, mut n) = ([0u32; 4], 0);
        for py in span(y, self.height) {
            for px in span(x, self.width) {
                let i = ((py * self.width + px) * 4) as usize;
                let Some(p) = self.data.get(i..i + 4) else { continue };
                for k in 0..4 {
                    sum[k] += u32::from(p[k]);
                }
                n += 1;
            }
        }
        sum.map(|s| (s / n.max(1)) as u8)
    }
}

/// The map's light copy with the cards in it, as one mesh in a material of its own whose vmat is
/// the first kind's (`name`). COLOR_0 is each card's colour (sRGB), its alpha how far the wind takes
/// the corner.
pub fn add(glb: &[u8], cards: &[Card], name: &str, png: &[u8]) -> Result<Vec<u8>, String> {
    if cards.is_empty() {
        return Ok(glb.to_vec());
    }
    let (mut json, mut bin) = read_glb(glb)?;
    let (mut place, mut up, mut uv, mut paint, mut index) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (i, c) in cards.iter().enumerate() {
        for (right, top) in [(false, false), (true, false), (true, true), (false, true)] {
            let s = if right { 1.0 } else { -1.0 };
            let t = if top { 1.0 } else { 0.0 };
            let p: [f64; 3] = std::array::from_fn(|k| c.foot[k] + c.side.get(k).unwrap_or(&0.0) * s + c.up[k] * t);
            // the game's north, height and east are the scene's x, y and z
            let p = [p[1], p[2], p[0]].map(|v| (v * INCH) as f32);
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            place.extend(p.iter().flat_map(|v| v.to_le_bytes()));
            up.extend([0.0f32, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()));
            let u = if right != c.mirrored { 1.0 } else { 0.0 };
            // half a pixel in, so a column's top does not take its foot's colour
            let edge = 0.5 / f64::from(COLUMN);
            let u = (c.kind as f64 + edge + u * (1.0 - 2.0 * edge)) / KINDS as f64;
            uv.extend([u as f32, (edge + (1.0 - t) * (1.0 - 2.0 * edge)) as f32].iter().flat_map(|v| v.to_le_bytes()));
            let colour = c.colour.map(|v| srgb(v) as f32);
            paint.extend(colour.iter().chain(&[(c.sway * t / SWAY) as f32]).flat_map(|v| v.to_le_bytes()));
        }
        let a = 4 * i as u32;
        index.extend([a, a + 1, a + 2, a, a + 2, a + 3].iter().flat_map(|v| v.to_le_bytes()));
    }
    let push = |json: &mut Value, key: &str, v: Value| -> usize {
        let list = json.as_object_mut().map(|o| o.entry(key).or_insert_with(|| json!([])));
        match list.and_then(Value::as_array_mut) {
            Some(l) => {
                l.push(v);
                l.len() - 1
            }
            None => 0,
        }
    };
    let mut view = |json: &mut Value, data: &[u8]| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let at = bin.len();
        bin.extend_from_slice(data);
        push(json, "bufferViews", json!({ "buffer": 0, "byteOffset": at, "byteLength": data.len() }))
    };
    let corners = cards.len() * 4;
    let v = view(&mut json, &place);
    let place = push(&mut json, "accessors", json!({ "bufferView": v, "componentType": 5126, "count": corners, "type": "VEC3", "min": lo, "max": hi }));
    let v = view(&mut json, &up);
    let up = push(&mut json, "accessors", json!({ "bufferView": v, "componentType": 5126, "count": corners, "type": "VEC3" }));
    let v = view(&mut json, &uv);
    let uv = push(&mut json, "accessors", json!({ "bufferView": v, "componentType": 5126, "count": corners, "type": "VEC2" }));
    let v = view(&mut json, &paint);
    let paint = push(&mut json, "accessors", json!({ "bufferView": v, "componentType": 5126, "count": corners, "type": "VEC4" }));
    let v = view(&mut json, &index);
    let index = push(&mut json, "accessors", json!({ "bufferView": v, "componentType": 5125, "count": cards.len() * 6, "type": "SCALAR" }));
    let v = view(&mut json, png);
    let image = push(&mut json, "images", json!({ "bufferView": v, "mimeType": "image/png" }));
    let texture = push(&mut json, "textures", json!({ "source": image, "sampler": 0 }));
    let material = push(
        &mut json,
        "materials",
        json!({
            "name": "grass",
            "alphaMode": "BLEND",
            "doubleSided": true,
            "pbrMetallicRoughness": { "baseColorTexture": { "index": texture } },
            "extras": { "vmat": { "Name": name, "ShaderName": SHADER } },
        }),
    );
    let mesh = push(
        &mut json,
        "meshes",
        json!({ "name": "grass", "primitives": [{
            "attributes": { "POSITION": place, "NORMAL": up, "TEXCOORD_0": uv, "COLOR_0": paint },
            "indices": index,
            "material": material,
        }] }),
    );
    let node = push(&mut json, "nodes", json!({ "name": "grass", "mesh": mesh }));
    let scene = json.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
    if let Some(l) = json.pointer_mut(&format!("/scenes/{scene}/nodes")).and_then(Value::as_array_mut) {
        l.push(json!(node));
    }
    bin.resize(bin.len().next_multiple_of(4), 0);
    json["buffers"][0]["byteLength"] = json!(bin.len());
    Ok(write_glb(&json, &bin))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of one tile at `at`, thick with its first kind alone.
    fn file(layer: &str, at: [f32; 3]) -> Vec<u8> {
        let name = |s: &str| {
            let mut b = s.as_bytes().to_vec();
            b.resize(NAME, 0);
            b
        };
        let mut b = [2u32, 1].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        b.extend([1, 1, 0, 0]);
        for k in 0..KINDS {
            b.extend(name(&format!("materials/grass{k}.vmat")));
        }
        b.extend(name(layer));
        b.extend(1u32.to_le_bytes());
        let m = [1.0, 0.0, 0.0, at[0], 0.0, 1.0, 0.0, at[1], 0.0, 0.0, 1.0, at[2]];
        b.extend(m.iter().flat_map(|v: &f32| v.to_le_bytes()));
        b.extend([0, 1, 0, 0, 0, 0, 0, 0]);
        b.extend([0x00, 0x48].repeat(256)); // 8.0
        // alpha 0, red full, green and blue none
        b.extend([0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0].repeat(16));
        b.extend([255, 127, 255].repeat(256));
        b.extend([0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0].repeat(16));
        b
    }

    fn kind() -> Kind {
        Kind { width: 96.0, shortest: 64.0, tallest: 96.0, sway: 0.5, tint: [1.0; 3], tint2: [1.0; 3] }
    }

    #[test]
    fn only_the_kind_that_is_thick_there_stands() {
        let g = read(&file("", [128.0, -128.0, 100.0])).expect("grass");
        assert_eq!(g.materials[1], "materials/grass1.vmat");
        let cards = cards(&g, &vec![kind(); 4], &BTreeSet::new());
        assert_eq!(cards.len(), 64);
        for c in &cards {
            assert_eq!(c.kind, 0);
            assert!((c.foot[2] - 108.0).abs() < 1e-6);
            assert!((0.0..=256.0).contains(&c.foot[0]) && (-256.0..=0.0).contains(&c.foot[1]));
            // it leans along x, so its width runs along y
            assert!(c.side[0].abs() < 1.0 && c.side[1].abs() > 47.0);
        }
        assert!(cards.windows(2).all(|w| w[0].foot[1] >= w[1].foot[1]));
    }

    #[test]
    fn a_layer_that_is_off_has_no_grass() {
        let g = read(&file("world_layer_x", [0.0; 3])).expect("grass");
        assert!(cards(&g, &vec![kind(); 4], &BTreeSet::from(["world_layer_x".to_string()])).is_empty());
    }

    #[test]
    fn a_file_cut_short_is_not_read() {
        let b = file("", [0.0; 3]);
        assert!(read(&b[..b.len() - 1]).is_none());
        assert!(read(&[]).is_none());
    }

    #[test]
    fn the_cards_go_into_the_glb_beside_what_is_there() {
        let g = read(&file("", [0.0; 3])).expect("grass");
        let cards = cards(&g, &vec![kind(); 4], &BTreeSet::new());
        let empty = json!({ "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "name": "a" }], "buffers": [{ "byteLength": 3 }] });
        let out = add(&write_glb(&empty, &[1, 2, 3]), &cards, "materials/grass0.vmat", b"png").expect("add");
        let (json, bin) = read_glb(&out).expect("glb");
        assert_eq!(json["scenes"][0]["nodes"], json!([0, 1]));
        assert_eq!(json["accessors"][0]["count"], 256);
        assert_eq!(&bin[..3], &[1, 2, 3]);
        assert_eq!(json["buffers"][0]["byteLength"], bin.len());
    }
}
