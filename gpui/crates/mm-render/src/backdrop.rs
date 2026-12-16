//! What is behind a hero on the game's hero page (mm_core::hero_backdrop): the hero's gradient; over
//! it the hero's painting, blurred, less coloured, tinted by its wash and seen through a mask bright at
//! the top; all of it more coloured; dark edges. The game mixes them in linear light, so they are
//! mixed here and drawn behind the hero in the same scene, where particles blend with them.

use ash::vk;
use mm_core::hero_backdrop::jpeg_from_vtex;
use serde_json::Value;

use crate::assembly::{Assembly, PIXEL};
use crate::scene::{Attribute, Binding, Draw, Image, Resource, Sampler, Shader, Shape, State, Stream};

const WIDE: usize = 480;
const TALL: usize = 270;
/// The page's blur of the painting, 6 pixels at 1080 lines.
const BLUR: f32 = 6.0 * TALL as f32 / 1080.0;

/// The finished picture, RGB in linear light, `WIDE` by `TALL`.
#[derive(Debug, Clone, PartialEq)]
pub struct Backdrop(Vec<[f32; 3]>);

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
fn blurred(from: &[[f32; 3]], width: usize) -> Vec<[f32; 3]> {
    let reach = (BLUR * 3.0).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-0.5 * (i as f32 / BLUR).powi(2)).exp()).collect();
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

/// The painting as the page shows it before its wash, in sRGB numbers.
fn painting(file: &[u8]) -> Option<Vec<[f32; 3]>> {
    let big = image::load_from_memory_with_format(jpeg_from_vtex(file)?, image::ImageFormat::Jpeg).ok()?;
    let small = big.thumbnail_exact(WIDE as u32, TALL as u32).into_rgb8();
    let pixels: Vec<[f32; 3]> = small.pixels().map(|p| p.0.map(f32::from)).collect();
    let once = blurred(&pixels, WIDE);
    Some(blurred(&once, TALL).into_iter().map(|c| saturated(c, 0.4)).collect())
}

impl Backdrop {
    /// `stage` is what the plan says of it; a hero with none gets a plain dark one.
    pub fn read(stage: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Backdrop {
        let top = color(&stage["top"]).unwrap_or([38.0, 40.0, 50.0]);
        let bottom = color(&stage["bottom"]).unwrap_or(if stage.is_null() { [12.0, 13.0, 18.0] } else { top });
        let (top, bottom) = (top.map(linear), bottom.map(linear));
        let paint = stage["image"].as_str().and_then(read).and_then(|f| painting(&f));
        let wash = color(&stage["wash"]).map(|c| c.map(linear));
        let wash_alpha = stage["wash"][3].as_f64().unwrap_or(0.0) as f32;
        let opacity = stage["opacity"].as_f64().unwrap_or(0.0) as f32;
        let mut out = Vec::with_capacity(WIDE * TALL);
        for i in 0..WIDE * TALL {
            let (x, y) = ((i % WIDE) as f32 / (WIDE - 1) as f32, (i / WIDE) as f32 / (TALL - 1) as f32);
            let mut c: [f32; 3] = std::array::from_fn(|k| top[k] + (bottom[k] - top[k]) * y);
            if let Some(paint) = &paint {
                // gone toward the sides and the bottom
                let mask = (1.0 - ((x - 0.5) / 0.75).hypot(y / 0.8)).clamp(0.0, 1.0);
                for k in 0..3 {
                    let tint = wash.map_or(1.0, |w| 1.0 + (w[k] - 1.0) * wash_alpha);
                    c[k] += (linear(paint[i][k]) * tint - c[k]) * opacity * mask;
                }
            }
            let edge = ((((x - 0.5) / 0.8).hypot(y - 0.5) - 0.2) / 0.8).clamp(0.0, 1.0);
            out.push(saturated(c, 1.3).map(|v| v * (1.0 - edge)));
        }
        Backdrop(out)
    }
}

impl Assembly<'_> {
    /// Behind all that is drawn after it.
    pub fn backdrop(&mut self, backdrop: &Backdrop) {
        let compiled: [&[u8]; 2] =
            [include_bytes!("shaders/backdrop.vert.spv"), include_bytes!("shaders/backdrop.frag.spv")];
        let [vertex_shader, pixel_shader] = compiled.map(|bytes| {
            let spirv = bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
            self.scene.shaders.push(Shader { spirv, entry: "main".into() });
            self.scene.shaders.len() - 1
        });
        let format = vk::Format::R32G32B32A32_SFLOAT;
        let pixels = backdrop.0.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).flat_map(f32::to_le_bytes).collect();
        let (width, height) = (WIDE as u32, TALL as u32);
        let image = self.image(Image { format, shape: Shape::Flat, width, height, mips: vec![pixels] });
        let sampler = self.sampler(&Sampler {
            filter: vk::Filter::LINEAR,
            mip_filter: vk::SamplerMipmapMode::NEAREST,
            address: [vk::SamplerAddressMode::CLAMP_TO_EDGE; 3],
            anisotropy: 0.0,
            compare: None,
            border: vk::BorderColor::FLOAT_TRANSPARENT_BLACK,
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
            bindings: vec![
                Binding { set: PIXEL, binding: 0, resource: Resource::Image { image, format, opaque: false } },
                Binding { set: PIXEL, binding: 1, resource: Resource::Sampler(sampler) },
            ],
            state: State {
                viewport: self.viewport,
                cull_back: false,
                depth_test: false,
                depth_write: false,
                blend: None,
            },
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
        assert!(blurred(&flat, 4).iter().all(|c| (c[1] - 20.0).abs() < 0.01));
        flat[3] = [200.0; 3]; // the end of the first of three rows
        let turned = blurred(&flat, 4);
        let brightest = (0..12).max_by(|&a, &b| turned[a][0].total_cmp(&turned[b][0]));
        assert_eq!(brightest, Some(9), "the start of the last of four rows");
    }

    #[test]
    fn a_backdrop_goes_from_its_top_to_dark_corners() {
        let stage = json!({ "top": [0, 0, 255], "bottom": [0, 0, 0], "image": null, "wash": null, "opacity": 0.3 });
        let Backdrop(b) = Backdrop::read(&stage, &|_| None);
        assert!(b[TALL / 4 * WIDE + WIDE / 2][2] > 0.3);
        assert!(b[WIDE * TALL - 1][2] < 0.01);
    }
}
