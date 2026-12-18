//! The map lit as Dota lights its own (5.x catalog/decor/map-light.ts and map-zones.ts), by the
//! light of the map's zones (ent_dota_lightinfo, mm_core map_build.rs weather_lights):
//!
//!   sun   = saturate(N · -lightDir) × clouds
//!   light = sun × colour × light_scale
//!         + saturate(N · ambientDir) × ambient_colour × ambient_scale × mix(1, clouds, ambient_shadow_amount)
//!         + (1 - sun) × mix(shadow_secondary_colour, shadow_colour, N.up × 0.5 + 0.5) × shadow_scale
//!   pixel = tonemap(mix(albedo × light, fog colour, min(pow(saturate((d - start) / (end - start)), exponent), max)))
//!
//! the shader's half lives in shaders/light.glsl. The default map has four zones a look, each
//! standing somewhere with an inner and an outer radius; the game weighs those that reach the point
//! its camera stands at (567 inches south of what it looks at), r = 1 - (d - inner) / (outer - inner)
//! not held to 0..1, each r_i × Π(1 - r_j) over the others, over their sum, and blends every number
//! of the light by those shares. Colours are the zone's sRGB bytes in linear light, directions its
//! pitch and yaw. It is always day here: the window has no clock.

use serde_json::{Map, Value};

use crate::map::INCH;

/// How far south of the point it looks at the game's camera stands, in inches.
const CAMERA_BACK: f64 = 567.0;
/// What the game gives the world's sky and shadow light over the zone's scales (RenderDoc frames:
/// an ambient scale of 5 came out 7.5).
const WORLD_SHADE: f32 = 1.5;

/// The light one frame of the map takes, in the scene's axes (+x north, +y up, +z east).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lit {
    /// Toward the sun.
    pub sun_dir: [f32; 3],
    pub sun: [f32; 3],
    pub ambient_dir: [f32; 3],
    pub ambient: [f32; 3],
    /// How much the clouds take of the sky's light too.
    pub ambient_shadow: f32,
    /// The shadow's light on what faces up, and on what faces down.
    pub shade_up: [f32; 3],
    pub shade_down: [f32; 3],
    pub fog_color: [f32; 3],
    /// Start and end in metres, the exponent, the most it covers.
    pub fog: [f32; 4],
    /// How many metres one picture of the clouds covers.
    pub cloud_scale: f32,
    /// Each layer of clouds' way (yaw, radians) and speed (inches a second).
    pub drift: [[f32; 2]; 2],
    /// The zone's shadow colour as it stands, without its scale (m_AmbientColor2): the river's
    /// murk takes it.
    pub shadow: [f32; 3],
    /// The zone's specular colour, and how little of it the sun's colour takes (0: all).
    pub spec: [f32; 3],
    pub spec_alone: f32,
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn nums(v: &Value) -> Option<Vec<f64>> {
    match v {
        Value::Array(a) => Some(a.iter().filter_map(num).collect()),
        Value::String(s) => Some(s.split_whitespace().filter_map(|x| x.parse().ok()).collect()),
        _ => None,
    }
}

/// Each zone's share at (east, north) in the map's inches, summing to 1, as the game weighs them.
pub fn shares(zones: &[Value], east: f64, north: f64) -> Vec<f64> {
    let field = |z: &Value, k: &str| z.get(k).and_then(num).unwrap_or(0.0);
    let far: Vec<f64> = zones
        .iter()
        .map(|z| {
            let at = z.get("at").and_then(nums).unwrap_or_default();
            (east - at.first().copied().unwrap_or(0.0)).hypot(north - at.get(1).copied().unwrap_or(0.0))
        })
        .collect();
    let near: Vec<bool> = zones.iter().zip(&far).map(|(z, d)| *d < field(z, "outer")).collect();
    let r: Vec<f64> = zones
        .iter()
        .zip(&far)
        .map(|(z, d)| 1.0 - (d - field(z, "inner")) / (field(z, "outer") - field(z, "inner")).max(1.0))
        .collect();
    let w: Vec<f64> = (0..zones.len())
        .map(|i| if near[i] { (0..zones.len()).filter(|&j| j != i && near[j]).fold(r[i], |acc, j| acc * (1.0 - r[j])) } else { 0.0 })
        .collect();
    let sum: f64 = w.iter().sum();
    if sum != 0.0 {
        return w.iter().map(|v| v / sum).collect();
    }
    let nearest = far.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i);
    (0..zones.len()).map(|i| if i == nearest { 1.0 } else { 0.0 }).collect()
}

/// The zones' light blended by their shares over the look's own: numbers and lists of numbers by
/// share, anything else from the zone of the largest share.
pub fn blend(base: &Value, zones: &[Value], w: &[f64]) -> Map<String, Value> {
    let mut out = base.as_object().cloned().unwrap_or_default();
    if zones.is_empty() {
        return out;
    }
    let (mut top, mut best) = (0, 0.0);
    for (i, &v) in w.iter().enumerate() {
        if v > best {
            (top, best) = (i, v);
        }
    }
    let lights: Vec<Option<&Map<String, Value>>> = zones.iter().map(|z| z.get("light").and_then(Value::as_object)).collect();
    let keys: std::collections::BTreeSet<&String> = lights.iter().flatten().flat_map(|l| l.keys()).collect();
    for key in keys {
        let vals: Vec<Option<&Value>> = lights.iter().map(|l| l.and_then(|l| l.get(key))).collect();
        let Some(first) = vals[top].or_else(|| vals.iter().flatten().next().copied()) else { continue };
        if let Some(f) = num(first).filter(|_| !first.is_array()) {
            let (mut sum, mut weight) = (0.0, 0.0);
            for (i, v) in vals.iter().enumerate() {
                if let Some(x) = v.and_then(num) {
                    sum += x * w[i];
                    weight += w[i];
                }
            }
            out.insert(key.clone(), Value::from(if weight != 0.0 { sum / weight } else { f }));
        } else if let Some(f) = nums(first).filter(|_| first.is_array()) {
            let mut acc = vec![0.0; f.len()];
            let mut weight = 0.0;
            for (i, v) in vals.iter().enumerate() {
                let Some(v) = v.filter(|v| v.is_array()).and_then(nums) else { continue };
                if w[i] == 0.0 {
                    continue;
                }
                weight += w[i];
                for (j, a) in acc.iter_mut().enumerate() {
                    *a += v.get(j).copied().unwrap_or(f[j]) * w[i];
                }
            }
            let list = if weight != 0.0 { acc.iter().map(|a| a / weight).collect() } else { f };
            out.insert(key.clone(), Value::from(list));
        } else {
            out.insert(key.clone(), first.clone());
        }
    }
    out
}

/// A look without what the light does not read (the map's small lights and effects, thousands
/// of them), so a frame blends a few dozen numbers.
pub fn cut(look: &Value) -> Value {
    let mut out = look.clone();
    if let Some(m) = out.as_object_mut() {
        m.retain(|k, _| !matches!(k.as_str(), "local_lights" | "world_effects"));
    }
    out
}

/// A zone's colour (0-255, sRGB) in linear light, times its scale.
fn linear(c: Option<Vec<f64>>, scale: f32) -> [f32; 3] {
    let c = c.unwrap_or_default();
    std::array::from_fn(|i| {
        let v = (c.get(i).copied().unwrap_or(0.0) / 255.0) as f32;
        let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        l * scale
    })
}

/// A Source angle (pitch, yaw) as the way it points, in the scene's axes.
fn pointing(a: Option<Vec<f64>>) -> [f32; 3] {
    let a = a.unwrap_or_default();
    let p = (a.first().copied().unwrap_or(90.0) as f32).to_radians();
    let y = (a.get(1).copied().unwrap_or(0.0) as f32).to_radians();
    let (east, north, up) = (p.cos() * y.cos(), p.cos() * y.sin(), -p.sin());
    let l = (east * east + north * north + up * up).sqrt().max(1e-6);
    [north / l, up / l, east / l]
}

/// The Radiant forest's everyday zone, for a map whose light could not be read.
fn radiant() -> Value {
    serde_json::json!({
        "color_day": [216, 208, 207], "light_scale_day": 5, "light_direction_day": [66, 0, 0],
        "ambient_color_day": [63, 144, 169], "ambient_scale_day": 5, "ambient_direction_day": [0, 23, 0],
        "shadow_color_day": [230, 175, 177], "shadow_secondary_color_day": [230, 175, 177], "shadow_scale_day": 1,
        "shadow_ground_scale_day": 1, "fog_color_day": [149, 239, 255], "fog_start_day": 1250, "fog_end_day": 4500,
    })
}

/// The light of a look (weather_lights' "plain" or a weather's, with its zones) where the game's
/// camera stands over `target` (the scene's metres), at `k` of Dota's light (the dusk and the
/// dark), its fog moved by the camera's zoom.
pub fn lit(look: &Value, target: [f32; 3], zoom: f32, k: f32) -> Lit {
    let fallback;
    let look = if look.is_object() {
        look
    } else {
        fallback = radiant();
        &fallback
    };
    let zones = look.get("zones").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let (east, north) = (f64::from(target[2] / INCH), f64::from(target[0] / INCH) - CAMERA_BACK);
    let z = blend(look, zones, &shares(zones, east, north));
    let n = |key: &str| z.get(key).and_then(num);
    let list = |key: &str| z.get(key).and_then(nums);
    let scale = |key: &str, or: f64| n(key).unwrap_or(or) as f32;
    // the dark map: the sun falls and the light left turns bluer, as the game's night
    let cool = linear(Some(vec![0xb8 as f64, 0xc8 as f64, 0xff as f64]), 1.0);
    let sun = linear(list("color_day"), scale("light_scale_day", 5.0));
    let sun = std::array::from_fn(|i| (sun[i] + (cool[i] - sun[i]) * (1.0 - k) * 0.5) * k);
    let sky = (0.4 + 0.6 * k) * WORLD_SHADE;
    let times = |c: [f32; 3], s: f32| c.map(|v| v * s);
    let shadow = list("shadow_color_day");
    let murk = linear(shadow.clone(), 0.4 + 0.6 * k);
    let shadow_scale = scale("shadow_scale_day", 1.0);
    let [start, end] = crate::map::fog_at(zoom, n("fog_start_day").unwrap_or(1250.0) as f32, n("fog_end_day").unwrap_or(4500.0) as f32);
    let dir = |key: &str| list(key).map_or(0.0, |d| d.get(1).copied().unwrap_or(0.0) as f32).to_radians();
    let to_sun = pointing(list("light_direction_day")).map(|v| -v);
    Lit {
        sun_dir: to_sun,
        sun,
        ambient_dir: pointing(list("ambient_direction_day")),
        ambient: times(linear(list("ambient_color_day"), scale("ambient_scale_day", 5.0)), sky),
        ambient_shadow: scale("ambient_shadow_amount", 0.0),
        shade_up: times(linear(shadow.clone(), shadow_scale), sky),
        shade_down: times(
            linear(list("shadow_secondary_color_day").or(shadow), n("shadow_ground_scale_day").map_or(shadow_scale, |v| v as f32)),
            sky,
        ),
        fog_color: times(linear(list("fog_color_day").or_else(|| nums(&radiant()["fog_color_day"])), 1.0), 0.4 + 0.6 * k),
        fog: [start * INCH, end * INCH, scale("fog_exponent", 2.0), scale("fog_max_density", 1.0)],
        cloud_scale: scale("cloud_scale", 6500.0) * INCH,
        drift: [[dir("cloud1_direction"), scale("cloud1_speed", 0.0)], [dir("cloud2_direction"), scale("cloud2_speed", 0.0)]],
        shadow: murk,
        spec: linear(list("specular_color_day").or_else(|| Some(vec![81.0, 196.0, 232.0])), 1.0),
        spec_alone: scale("specular_independence_day", 0.0),
    }
}

impl Lit {
    /// The two layers of clouds' offsets after `seconds`, in pictures.
    pub fn clouds(&self, seconds: f32) -> [f32; 4] {
        let at = |[yaw, speed]: [f32; 2]| {
            let d = -(speed * seconds) / (self.cloud_scale / INCH);
            [yaw.cos() * d, yaw.sin() * d]
        };
        let (a, b) = (at(self.drift[0]), at(self.drift[1]));
        // a picture's offset is all that matters: kept small for the shader's floats
        [a[0].fract(), a[1].fract(), b[0].fract(), b[1].fract()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn zone(at: [f64; 2], scale: f64) -> Value {
        json!({ "at": at, "inner": 1000, "outer": 3000, "light": { "light_scale_day": scale, "color_day": [255, 255, 255] } })
    }

    #[test]
    fn inside_a_zones_inner_radius_its_light_is_whole() {
        let zones = [zone([0.0, 0.0], 5.0), zone([10000.0, 0.0], 1.0)];
        let w = shares(&zones, 0.0, 0.0);
        assert!((w[0] - 1.0).abs() < 1e-9 && w[1].abs() < 1e-9);
        // halfway the two reach alike
        let zones = [zone([0.0, 0.0], 5.0), zone([4000.0, 0.0], 1.0)];
        let w = shares(&zones, 2000.0, 0.0);
        assert!((w[0] - 0.5).abs() < 1e-9);
        let z = blend(&json!({}), &zones, &w);
        assert!((z["light_scale_day"].as_f64().unwrap() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_radiant_sun_shines_from_above_and_the_numbers_may_be_words() {
        let l = lit(&Value::Null, [0.0; 3], 0.5, 1.0);
        assert!(l.sun_dir[1] > 0.8, "{:?}", l.sun_dir);
        assert!(l.sun[0] > 3.0 && l.sun[0] < 5.0);
        let worded = lit(&json!({ "light_scale_day": "2", "color_day": "255 255 255" }), [0.0; 3], 0.5, 1.0);
        assert!((worded.sun[0] - 2.0).abs() < 1e-5);
        // the dark: less sun
        assert!(lit(&Value::Null, [0.0; 3], 0.5, 0.5).sun[0] < l.sun[0] * 0.6);
    }
}
