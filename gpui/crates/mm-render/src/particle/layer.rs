//! The textures of a card, one over another, and what is done to each on the way.

use serde_json::Value;

use super::sheet::Sheet;
use super::state::Scope;
use super::value::{Def, Number};

/// The most the shader takes, the first with them.
pub const MOST: usize = 5;
/// How many pixels a gradient is drawn in.
pub const GRADIENT: usize = 64;

/// What a sprite without a texture shows, one named and left empty, and what stands in for a file the
/// game does not have: a wider glow, or smoke for smoke.
const GLOW: &str = "materials/particle/particle_glow_05.vtex";
const EMPTY: &str = "materials/particle/base_sprite.vtex";
const SOFT_GLOW: &str = "materials/particle/particle_glow_01.vtex";
const SMOKE: &str = "materials/particle/smoke1/smoke1.vtex";

#[derive(Debug, Clone, PartialEq)]
pub enum Texture {
    File(String),
    /// RGBA in a row, sRGB.
    Gradient(Vec<u8>),
}

/// A number of the layer, and the field of the particle it is multiplied by, 0 for none.
struct Scaled {
    by: Number,
    source: u32,
}

pub struct Layer {
    pub texture: Texture,
    /// Its colours as they are in the file, not sRGB.
    pub raw: bool,
    pub clamp: bool,
    pub sheet: Sheet,
    /// The shader's numbers for which channels it reads, how it goes over the ones below, and what it
    /// does to the place it is read at.
    channels: u32,
    blend: u32,
    bends: u32,
    random: bool,
    amount: Scaled,
    offset: [Scaled; 2],
    scale: [Number; 2],
    scale_source: u32,
    rotation: Scaled,
    zoom: Scaled,
    distortion: Scaled,
}

pub fn stand_in(path: &str) -> &'static str {
    if path.contains("smoke") {
        SMOKE
    } else {
        SOFT_GLOW
    }
}

/// The place of a name in a list, with the list's common beginning taken off.
fn place(name: &str, start: &str, list: &[&str], or: u32) -> u32 {
    let name = name.strip_prefix(start).unwrap_or(name);
    list.iter().position(|n| *n == name).map_or(or, |i| i as u32)
}

fn source(d: &Def, key: &str) -> u32 {
    const NAMES: [&str; 14] = [
        "NONE",
        "PARTICLE_AGE",
        "ANIMATION_FRAME",
        "SHADER_EXTRA_DATA1",
        "SHADER_EXTRA_DATA2",
        "PARTICLE_ALPHA",
        "SHADER_RADIUS",
        "SHADER_ROLL",
        "SHADER_YAW",
        "SHADER_PITCH",
        "RANDOM",
        "NEG_RANDOM",
        "RANDOM_TIME",
        "NEG_RANDOM_TIME",
    ];
    place(d.text(key), "SPRITECARD_TEXTURE_PP_SCALE_", &NAMES, 0)
}

const CHANNELS: [&str; 15] = [
    "RGB",
    "RGBA",
    "A",
    "RGB_A",
    "RGB_ALPHAMASK",
    "RGB_RGBMASK",
    "RGBA_RGBALPHA",
    "A_RGBALPHA",
    "RGB_A_RGBALPHA",
    "R",
    "G",
    "B",
    "RALPHA",
    "GALPHA",
    "BALPHA",
];
const BLENDS: [&str; 7] = ["MULTIPLY", "MOD2X", "REPLACE", "ADD", "SUBTRACT", "AVERAGE", "LUMINANCE"];
const TYPES: [&str; 5] = ["DIFFUSE", "ZOOM", "1D_COLOR_LOOKUP", "UVDISTORTION", "UVDISTORTION_ZOOM"];

/// A gradient of the file, drawn out.
fn gradient(d: &Def) -> Option<Vec<u8>> {
    let mut stops = Vec::new();
    for stop in d.get("m_Stops")?.as_array()? {
        let color: Vec<f64> = stop["m_Color"].as_array()?.iter().filter_map(Value::as_f64).collect();
        let four = [0, 1, 2, 3].map(|i| color.get(i).copied().unwrap_or(255.0));
        stops.push((stop["m_flPosition"].as_f64().unwrap_or(0.0), four));
    }
    stops.sort_by(|a: &(f64, _), b| a.0.total_cmp(&b.0));
    let (first, last) = (stops.first()?, stops.last()?);
    let at = |x: f64| {
        let Some(i) = stops.iter().position(|s| s.0 >= x) else { return last.1 };
        let Some(before) = i.checked_sub(1).map(|i| &stops[i]) else { return first.1 };
        let after = &stops[i];
        let part = (x - before.0) / (after.0 - before.0);
        std::array::from_fn(|c| before.1[c] + (after.1[c] - before.1[c]) * part)
    };
    let pixels = (0..GRADIENT).flat_map(|i| at(i as f64 / (GRADIENT - 1) as f64));
    Some(pixels.map(|v| v.round().clamp(0.0, 255.0) as u8).collect())
}

fn layer(input: Option<Def>, texture: Texture, raw: bool) -> Layer {
    let controls = input.and_then(|d| d.inner("m_TextureControls"));
    let number = |d: Option<Def>, key: &str, or: f64| d.map_or_else(|| Number::fixed(or), |d| d.number(key, or));
    let from = |key: &str| controls.map_or(0, |d| source(&d, key));
    let scaled = |key: &str, or: f64, by: &str| Scaled { by: number(controls, key, or), source: from(by) };
    let text = |key: &str| input.map_or("", |d| d.text(key));
    let plain = matches!(texture, Texture::File(_));
    Layer {
        clamp: !plain || controls.is_some_and(|d| d.flag("m_bClampUVs", false)),
        texture,
        raw,
        sheet: Sheet::default(),
        channels: place(text("m_nTextureChannels"), "SPRITECARD_TEXTURE_CHANNEL_MIX_", &CHANNELS, 1),
        blend: place(text("m_nTextureBlendMode"), "SPRITECARD_TEXTURE_BLEND_", &BLENDS, 0),
        bends: place(text("m_nTextureType"), "SPRITECARD_TEXTURE_", &TYPES, 0),
        random: controls.is_some_and(|d| d.flag("m_bRandomizeOffsets", false)),
        amount: Scaled { by: number(input, "m_flTextureBlend", 1.0), source: from("m_nPerParticleBlend") },
        offset: [
            scaled("m_flFinalTextureOffsetU", 0.0, "m_nPerParticleOffsetU"),
            scaled("m_flFinalTextureOffsetV", 0.0, "m_nPerParticleOffsetV"),
        ],
        scale: ["m_flFinalTextureScaleU", "m_flFinalTextureScaleV"].map(|key| number(controls, key, 1.0)),
        scale_source: from("m_nPerParticleScale"),
        rotation: scaled("m_flFinalTextureUVRotation", 0.0, "m_nPerParticleRotation"),
        zoom: scaled("m_flZoomScale", 0.0, "m_nPerParticleZoom"),
        distortion: scaled("m_flDistortion", 0.0, "m_nPerParticleDistortion"),
    }
}

/// The textures a renderer draws with, the lowest first; none when it has them all turned off.
pub fn layers(d: &Def, raw: bool) -> Vec<Layer> {
    let listed = d.get("m_vecTexturesInput").and_then(Value::as_array).filter(|l| !l.is_empty());
    let Some(listed) = listed else {
        let name = Some(d.text("m_hTexture")).filter(|n| !n.is_empty()).unwrap_or(GLOW);
        return vec![layer(None, Texture::File(name.into()), raw)];
    };
    let inputs = listed.iter().filter_map(|v| Some(Def { map: v.as_object()?, reading: d.reading }));
    let on = inputs.filter(|l| l.flag("m_bEnabled", true)).take(MOST);
    on.map(|l| {
        let drawn = l.flag("m_bReplaceTextureWithGradient", false);
        let texture = match drawn.then(|| gradient(&l.inner("m_Gradient")?)).flatten() {
            Some(pixels) => Texture::Gradient(pixels),
            None => Texture::File(Some(l.text("m_hTexture")).filter(|n| !n.is_empty()).unwrap_or(EMPTY).into()),
        };
        layer(Some(l), texture, raw)
    })
    .collect()
}

/// Floats into a block of constants.
pub fn put(out: &mut [u8], at: usize, values: &[f32]) {
    for (to, v) in out[at..].as_chunks_mut::<4>().0.iter_mut().zip(values) {
        to.copy_from_slice(&v.to_le_bytes());
    }
}

impl Layer {
    /// What the layers say in the constants of both shaders.
    pub fn constants(layers: &[Layer], s: &Scope, tall: usize, linear: bool, pixel: &mut [u8], vertex: &mut [u8]) {
        let of = |n: &Number| n.system(s) as f32;
        let (mut mixes, mut bends, mut flags) = ([0u32; 2], 0u32, 0u32);
        let (mut across, mut down, mut blends) = (0u32, 0u32, u32::from(linear) << 8);
        let mut sources = [0u32; 3];
        let mut row = 0;
        for (i, l) in layers.iter().enumerate() {
            // one read through its sheet has the second frame where the others have what bends them
            let bent = if l.sheet.is_empty() { l.bends } else { 0 };
            mixes[i / 4] |= (l.channels | l.blend << 4) << (i % 4 * 8);
            bends |= bent << (16 + i * 3);
            flags |= u32::from(l.clamp) << i | u32::from(l.amount.source > 0) << (12 + i);
            across |= (l.offset[0].source | u32::from(l.random) << 4) << (i * 5);
            down |= l.offset[1].source << (i * 4);
            blends |= l.amount.source << (12 + i * 4);
            let turn = if l.sheet.is_empty() { l.rotation.source } else { 0 };
            let word = l.scale_source | turn << 4 | l.zoom.source << 8 | l.distortion.source << 12;
            sources[i / 2] |= word << (i % 2 * 16);

            put(pixel, 128 + i * 16 + 4, &[of(&l.amount.by), of(&l.zoom.by), of(&l.distortion.by)]);
            let [u, v] = l.offset.each_ref().map(|o| of(&o.by));
            let [wide, high] = l.scale.each_ref().map(|n| Some(of(n)).filter(|v| *v != 0.0).unwrap_or(1.0));
            put(vertex, 80 + i * 16, &[u, v, wide, high]);
            // a sheet is not turned: the number is the pace of its frames, 0 for the renderer's
            let turn = of(&l.rotation.by);
            let turn = if l.sheet.is_empty() { turn.to_radians() } else { turn };
            put(vertex, if i == 0 { 76 } else { 160 + (i - 1) * 4 }, &[turn]);
            if !l.sheet.is_empty() {
                put(vertex, 184 + i * 8, &[(row as f32 + 0.5) / tall as f32, l.sheet.len() as f32]);
                row += l.sheet.rows();
            }
        }
        put(vertex, 64, &[across as f32, down as f32, blends as f32]);
        put(pixel, 56, &[flags as f32]);
        let word = |out: &mut [u8], at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());
        word(pixel, 304, mixes[0]);
        word(pixel, 308, mixes[1] | bends);
        for (i, v) in sources.into_iter().enumerate() {
            word(vertex, 256 + i * 4, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particle::value::Reading;
    use serde_json::json;

    fn read(renderer: &Value) -> Vec<Layer> {
        let reading = Reading::default();
        layers(&Def { map: renderer.as_object().unwrap(), reading: &reading }, false)
    }

    #[test]
    fn a_picture_is_turned_and_a_sheet_is_paced_by_the_same_number() {
        let mut one = read(&json!({ "m_vecTexturesInput": [
            { "m_hTexture": "a.vtex", "m_TextureControls": { "m_flFinalTextureUVRotation": 90.0 } }] }));
        let told = |layers: &[Layer]| {
            let mut world = crate::particle::state::World::new(1);
            world.nodes.push(Default::default());
            let s = Scope { world: &mut world, me: 0, dt: 0.05, strength: 1.0 };
            let (mut pixel, mut vertex) = (vec![0; 512], vec![0; 512]);
            Layer::constants(layers, &s, 3, false, &mut pixel, &mut vertex);
            f32::from_le_bytes(vertex[76..80].try_into().unwrap())
        };
        assert_eq!(told(&one), std::f32::consts::FRAC_PI_2);
        let frame = json!({ "time": 1.0, "uv": [0.0, 0.0, 1.0, 1.0] });
        one[0].sheet = Sheet::read(&json!([{ "id": 0, "clamp": false, "frames": [frame] }]));
        assert_eq!(told(&one), 90.0);
    }

    #[test]
    fn only_the_layers_turned_on_are_drawn_and_one_without_a_texture_glows() {
        let two = json!({ "m_vecTexturesInput": [
            { "m_hTexture": "a.vtex" },
            { "m_hTexture": "b.vtex", "m_bEnabled": false },
            { "m_bReplaceTextureWithGradient": true, "m_nTextureBlendMode": "SPRITECARD_TEXTURE_BLEND_ADD",
              "m_Gradient": { "m_Stops": [
                { "m_flPosition": 0.0, "m_Color": [0, 0, 0, 255] }, { "m_flPosition": 1.0, "m_Color": [255, 255, 255, 255] }] } },
        ] });
        let two = read(&two);
        assert_eq!((two.len(), &two[0].texture), (2, &Texture::File("a.vtex".into())));
        let Texture::Gradient(pixels) = &two[1].texture else { panic!("no gradient") };
        assert_eq!((pixels.len(), pixels[0], pixels[252], two[1].blend), (GRADIENT * 4, 0, 255, 3));
        assert_eq!(read(&json!({}))[0].texture, Texture::File(GLOW.into()));
    }
}
