//! What is behind a hero on the game's hero page (mm_core::hero_backdrop): the hero's gradient; over
//! it the hero's painting, blurred, less coloured, tinted by its wash and seen through a mask bright at
//! the top; dark edges; all of it blurred, more coloured and a little larger than the page. The game mixes them in linear light, so they are
//! mixed here and drawn behind the hero in the same scene, where particles blend with them.

use ash::vk;
use mm_core::hero_backdrop::jpeg_from_vtex;
use mm_core::vtex_decode::rgba_of;
use serde_json::Value;

use crate::assembly::{Assembly, FADE_BUFFER, PIXEL};
use crate::scene::{Attribute, Binding, Blend, Draw, Image, Resource, Sampler, Shader, Shape, State, Stream};
use crate::stage::Camera;

/// The page is made at a quarter of its size.
const WIDE: usize = 480;
const TALL: usize = 270;
/// Its lines under the top bar, those the hero's window shows.
const SHOWN: usize = 255;
/// A page that is not blurred is made this many times larger.
const SHARP: usize = 3;
/// The page's blur of the painting and of the whole, in its pixels at 1080 lines.
const BLUR: f32 = 6.0;
/// How coloured it leaves the painting, and then all of it.
const COLORS: [f32; 2] = [0.4, 1.3];
/// How much larger than the page it is drawn, from the middle.
const LARGER: f32 = 1.04;
/// Where the painting is seen.
const PAINT_MASK: &str = "panorama/images/loadout_backgrounds/loadout_background_image_mask_psd.vtex_c";

/// The page the hero's window is on, and the window in it: as wide, below the page's top bar.
const PAGE: [f32; 2] = [1920.0, 1080.0];
const WINDOW: f32 = 1020.0;
/// How much of the window the page lets be seen, over all of the page.
const MASK: &str = "panorama/images/masks/hero_model_preview_mask_loadout_psd.vtex";

#[derive(Debug, Clone, PartialEq)]
pub struct Backdrop {
    /// The finished picture, RGB in linear light, `WIDE` by `SHOWN`, each this many `times`.
    picture: Vec<[f32; 3]>,
    times: usize,
    /// The scene goes into it toward the sides and the bottom, as on the game's page.
    pub(crate) soft: bool,
}

/// The turn of the camera, in degrees, up to which the page's mask stays whole, and the one from which
/// it hides nothing: it is made for the game's own view, and from above it covers the pedestal.
const OPENS: [f32; 2] = [4.0, 20.0];

/// Where a point of a picture of `size` is on the game's page, whose mask stays with the hero when the
/// camera leaves `home` and opens as the camera turns: how many times, then how far.
pub(crate) fn fade(home: &Camera, now: &Camera, size: [f32; 2]) -> Vec<u8> {
    // where the hero stands and how large he is there, in heights of the picture from its middle
    let seen = |camera: &Camera| {
        let [front, right, up] = camera.axes();
        let along = |axis: [f32; 3]| -> f32 { axis.iter().zip(camera.position).map(|(a, p)| -a * p).sum() };
        let large = 0.5 / ((camera.fov.to_radians() / 2.0).tan() * along(front).max(1.0));
        (along(right) * large, -along(up) * large, large)
    };
    let (x, y, large) = seen(home);
    let (now_x, now_y, now_large) = seen(now);
    let times = large / now_large;
    let wide = size[0] / size[1];
    let by = [times * wide * WINDOW / PAGE[0], times * WINDOW / PAGE[1]];
    let middle = [(x - now_x * times) * WINDOW / PAGE[0] + 0.5, ((y - now_y * times + 0.5) * WINDOW + PAGE[1] - WINDOW) / PAGE[1]];
    let cos: f32 = home.axes()[0].iter().zip(now.axes()[0]).map(|(a, b)| a * b).sum();
    let turned = ((cos.clamp(-1.0, 1.0).acos().to_degrees() - OPENS[0]) / (OPENS[1] - OPENS[0])).clamp(0.0, 1.0);
    let open = turned * turned * (3.0 - 2.0 * turned);
    // every point goes toward the middle of the mask, where the page shows all of the scene
    let far = [0, 1].map(|k| (middle[k] - by[k] / 2.0) * (1.0 - open) + 0.5 * open);
    let by = by.map(|v| v * (1.0 - open));
    by.into_iter().chain(far).flat_map(f32::to_le_bytes).collect()
}

fn linear(v: f32) -> f32 {
    let c = v / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// How bright a colour looks.
fn light(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn saturated(c: [f32; 3], by: f32) -> [f32; 3] {
    let l = light(c);
    c.map(|v| (l + (v - l) * by).max(0.0))
}

fn color(v: &Value) -> Option<[f32; 3]> {
    let list: Vec<f32> = v.as_array()?.iter().take(3).filter_map(Value::as_f64).map(|n| n as f32).collect();
    list.try_into().ok()
}

/// A picture blurred along its rows and turned on its side.
fn blurred(from: &[[f32; 3]], width: usize, blur: f32) -> Vec<[f32; 3]> {
    let reach = (blur * 3.0).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-0.5 * (i as f32 / blur).powi(2)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let height = from.len() / width;
    let mut out = vec![[0.0; 3]; from.len()];
    for (y, row) in from.chunks_exact(width).enumerate() {
        for x in 0..width {
            let mut sum = [0.0; 3];
            for (i, w) in weights.iter().enumerate() {
                let at = (x as isize + i as isize - reach).clamp(0, width as isize - 1) as usize;
                sum.iter_mut().zip(row[at]).for_each(|(s, v)| *s += v * w / total);
            }
            out[x * height + y] = sum;
        }
    }
    out
}

/// Blurred both ways, by the page's pixels at 1080 lines.
fn soften(from: Vec<[f32; 3]>, times: usize, blur: f32) -> Vec<[f32; 3]> {
    let blur = blur * (TALL * times) as f32 / 1080.0;
    if blur < 0.1 {
        return from;
    }
    blurred(&blurred(&from, WIDE * times, blur), TALL * times, blur)
}

/// A picture of the page's as large as the page is made.
fn sized(file: &[u8], times: usize) -> Option<image::RgbaImage> {
    let big = match jpeg_from_vtex(file) {
        Some(jpeg) => image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).ok()?.into_rgba8(),
        None => {
            let own = rgba_of(file).ok()?;
            image::RgbaImage::from_raw(own.width, own.height, own.pixels)?
        }
    };
    Some(image::imageops::thumbnail(&big, (WIDE * times) as u32, (TALL * times) as u32))
}

/// The painting as the page shows it before its wash, in linear light. `look` is what the page
/// says of this one.
fn painting(file: &[u8], times: usize, look: &Value) -> Option<Vec<[f32; 3]>> {
    let of = |k: &str, or: f32| look[k].as_f64().map_or(or, |v| v as f32);
    let pixels = sized(file, times)?.pixels().map(|p| [0, 1, 2].map(|k| linear(p.0[k].into()))).collect();
    let (colors, bright) = (of("saturation", COLORS[0]), of("brightness", 1.0));
    Some(soften(pixels, times, of("blur", BLUR)).into_iter().map(|c| saturated(c, colors).map(|v| v * bright)).collect())
}

/// How much of the painting each point of the page shows, 0 to 1.
fn paint_mask(file: &[u8], times: usize) -> Option<Vec<f32>> {
    Some(sized(file, times)?.pixels().map(|p| f32::from(p.0[0]) / 255.0).collect())
}

/// The lines the window shows of the page, larger by `LARGER`.
fn shown(page: &[[f32; 3]], times: usize) -> Vec<[f32; 3]> {
    let (wide, tall) = (WIDE * times, TALL * times);
    let from = |at: f32, all: usize| ((at / all as f32 - 0.5) / LARGER + 0.5) * all as f32 - 0.5;
    let at = |x: f32, y: f32| {
        let (left, top) = (x.floor(), y.floor());
        let pick = |x: f32, y: f32| page[y.clamp(0.0, tall as f32 - 1.0) as usize * wide + x.clamp(0.0, wide as f32 - 1.0) as usize];
        let mix = |a: [f32; 3], b: [f32; 3], by: f32| -> [f32; 3] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * by) };
        let row = |y: f32| mix(pick(left, y), pick(left + 1.0, y), x - left);
        mix(row(top), row(top + 1.0), y - top)
    };
    let lines = ((TALL - SHOWN) * times..tall).flat_map(|y| (0..wide).map(move |x| (x, y)));
    lines.map(|(x, y)| at(from(x as f32 + 0.5, wide), from(y as f32 + 0.5, tall))).collect()
}

impl Backdrop {
    /// `stage` is what the plan says of it; a hero with none gets a plain dark one.
    pub fn read(stage: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>, soft: bool) -> Backdrop {
        let top = color(&stage["top"]).unwrap_or([38.0, 40.0, 50.0]);
        let bottom = color(&stage["bottom"]).unwrap_or(if stage.is_null() { [12.0, 13.0, 18.0] } else { top });
        let (top, bottom) = (top.map(linear), bottom.map(linear));
        let of = |k: &str, or: f32| stage["page"][k].as_f64().map_or(or, |v| v as f32);
        let (blur, colors) = (of("blur", BLUR), of("saturation", COLORS[1]));
        let times = if blur > 0.0 { 1 } else { SHARP };
        let paint = stage["image"].as_str().and_then(read).and_then(|f| painting(&f, times, &stage["paint"]));
        let mask = paint.as_ref().and_then(|_| read(PAINT_MASK)).and_then(|f| paint_mask(&f, times));
        let masked = stage["paint"]["mask"].as_f64().unwrap_or(1.0) as f32;
        let (wide, tall) = (WIDE * times, TALL * times);
        let wash = color(&stage["wash"]).map(|c| c.map(linear));
        let wash_alpha = stage["wash"][3].as_f64().unwrap_or(0.0) as f32;
        let opacity = stage["opacity"].as_f64().unwrap_or(0.0) as f32;
        let mut page = Vec::with_capacity(wide * tall);
        for i in 0..wide * tall {
            let (x, y) = ((i % wide) as f32 / (wide - 1) as f32, (i / wide) as f32 / (tall - 1) as f32);
            let mut c: [f32; 3] = std::array::from_fn(|k| top[k] + (bottom[k] - top[k]) * y);
            if let Some(paint) = &paint {
                // gone toward the sides and the bottom
                let mask = mask.as_ref().map_or_else(|| (1.0 - ((x - 0.5) / 0.75).hypot(y / 0.8)).clamp(0.0, 1.0), |m| m[i]);
                let mask = 1.0 + (mask - 1.0) * masked;
                for k in 0..3 {
                    let tint = wash.map_or(1.0, |w| 1.0 + (w[k] - 1.0) * wash_alpha);
                    c[k] += (paint[i][k] * tint - c[k]) * opacity * mask;
                }
            }
            let edge = ((((x - 0.5) / 0.8).hypot(y - 0.5) - 0.2) / 0.8).clamp(0.0, 1.0);
            page.push(c.map(|v| v * (1.0 - edge)));
        }
        let page: Vec<_> = soften(page, times, blur).into_iter().map(|c| saturated(c, colors)).collect();
        Backdrop { picture: shown(&page, times), times, soft }
    }
}

impl Assembly<'_> {
    /// Behind all that is drawn after it; what it is drawn from.
    pub fn backdrop(&mut self, backdrop: &Backdrop) -> Vec<Binding> {
        let format = vk::Format::R32G32B32A32_SFLOAT;
        let pixels = backdrop.picture.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).flat_map(f32::to_le_bytes).collect();
        let (width, height) = ((WIDE * backdrop.times) as u32, (SHOWN * backdrop.times) as u32);
        let image = self.image(Image { format, shape: Shape::Flat, width, height, mips: vec![pixels] });
        let sampler = self.sampler(&Sampler {
            filter: vk::Filter::LINEAR,
            mip_filter: vk::SamplerMipmapMode::NEAREST,
            address: [vk::SamplerAddressMode::CLAMP_TO_EDGE; 3],
            anisotropy: 0.0,
            compare: None,
            border: vk::BorderColor::FLOAT_TRANSPARENT_BLACK,
        });
        let bindings = vec![
            Binding { set: PIXEL, binding: 0, resource: Resource::Image { image, format, opaque: false } },
            Binding { set: PIXEL, binding: 1, resource: Resource::Sampler(sampler) },
        ];
        self.cover(include_bytes!("shaders/backdrop.frag.spv"), bindings.clone(), None);
        bindings
    }

    /// The backdrop over all that is drawn before it, where the page hides the scene.
    pub fn fade(&mut self, mut backdrop: Vec<Binding>) {
        let Ok(image) = self.picture(MASK, false) else { return };
        let format = self.scene.images[image].format;
        backdrop.push(Binding { set: PIXEL, binding: 2, resource: Resource::Image { image, format, opaque: false } });
        backdrop.push(Binding { set: PIXEL, binding: 3, resource: Resource::Uniform(FADE_BUFFER) });
        let over = [vk::BlendFactor::SRC_ALPHA, vk::BlendFactor::ONE_MINUS_SRC_ALPHA];
        let alpha = [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA];
        let blend = Blend { op: vk::BlendOp::ADD, color: over, alpha };
        self.cover(include_bytes!("shaders/fade.frag.spv"), backdrop, Some(blend));
    }

    fn cover(&mut self, pixel_shader: &[u8], bindings: Vec<Binding>, blend: Option<Blend>) {
        let compiled: [&[u8]; 2] = [include_bytes!("shaders/backdrop.vert.spv"), pixel_shader];
        let [vertex_shader, pixel_shader] = compiled.map(|bytes| {
            let spirv = bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
            self.scene.shaders.push(Shader { spirv, entry: "main".into() });
            self.scene.shaders.len() - 1
        });
        let corners = [-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0].into_iter().flat_map(f32::to_le_bytes).collect();
        let buffer = self.buffer(corners);
        let index_buffer = self.buffer([0u16, 1, 2].into_iter().flat_map(u16::to_le_bytes).collect());
        self.scene.draws.push(Draw {
            vertex_shader,
            pixel_shader,
            streams: vec![Stream { binding: 0, buffer, stride: 8, per_instance: false }],
            attributes: vec![Attribute { location: 0, binding: 0, format: vk::Format::R32G32_SFLOAT, offset: 0 }],
            index_buffer,
            index_width: 2,
            index_count: 3,
            instances: 1,
            bindings,
            state: State {
                viewport: self.viewport,
                cull_back: false,
                depth_test: false,
                depth_write: false,
                depth_bias: [0.0; 2],
                blend,
            },
            glow: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_blur_keeps_a_flat_picture_and_turns_it() {
        let mut flat = vec![[10.0, 20.0, 30.0]; 12];
        assert!(blurred(&flat, 4, 1.5).iter().all(|c| (c[1] - 20.0).abs() < 0.01));
        flat[3] = [200.0; 3]; // the end of the first of three rows
        let turned = blurred(&flat, 4, 1.5);
        let brightest = (0..12).max_by(|&a, &b| turned[a][0].total_cmp(&turned[b][0]));
        assert_eq!(brightest, Some(9), "the start of the last of four rows");
    }

    #[test]
    fn the_mask_opens_as_the_camera_turns() {
        let home = Camera { position: [200.0, 0.0, 100.0], angles: [5.0, 180.0, 0.0], fov: 40.0, far: 1000.0 };
        let place = |pitch: f32| -> Vec<f32> {
            let now = Camera { angles: [5.0 + pitch, 180.0, 0.0], ..home.clone() };
            fade(&home, &now, [600.0, 1000.0]).chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
        };
        assert!(place(0.0)[1] > 0.9, "the game's own view keeps the page's mask");
        assert_eq!(place(30.0), [0.0, 0.0, 0.5, 0.5], "from above nothing is hidden");
        let half = place(12.0);
        assert!(half[1] > 0.1 && half[1] < place(0.0)[1], "{half:?}");
    }

    #[test]
    fn a_backdrop_goes_from_its_top_to_dark_corners() {
        let stage = json!({ "top": [0, 0, 255], "bottom": [0, 0, 0], "image": null, "wash": null, "opacity": 0.3 });
        let Backdrop { picture: b, .. } = Backdrop::read(&stage, &|_| None, true);
        assert!(b[TALL / 4 * WIDE + WIDE / 2][2] > 0.3);
        assert_eq!(b.len(), WIDE * SHOWN);
        assert!(b[WIDE * SHOWN - 1][2] < 0.01);
    }
}
