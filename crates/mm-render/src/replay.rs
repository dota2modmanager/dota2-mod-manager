//! A frame of the game captured with RenderDoc (tools/re/rd_bundle.py), drawn by our renderer and
//! compared with what the game drew from the same data. This is the renderer's yardstick.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use mm_render::scene::{
    Attribute, Binding, Blend, Draw, Image, Resource, Sampler, Scene, Shader, Shape, State, Stream,
};
use mm_render::{vk, Gpu, Renderer};
use serde::Deserialize;

use crate::AnyError;

type Res<T> = Result<T, AnyError>;

#[derive(Deserialize)]
struct BundleDraw {
    eid: u32,
    indices: u32,
    instances: u32,
    ib: Blob,
    attrs: Vec<BundleAttr>,
    vkattrs: Vec<VkAttr>,
    vb: Vec<BundleStream>,
    stages: HashMap<String, Stage>,
    viewport: [f32; 6],
    raster: Raster,
    depth: Depth,
    blend: BundleBlend,
    targets: Vec<Texture>,
}

#[derive(Deserialize)]
struct Blob {
    stride: u32,
    data: String,
}

#[derive(Deserialize)]
struct BundleAttr {
    vb: usize,
    inst: bool,
}

#[derive(Deserialize)]
struct VkAttr {
    loc: u32,
    bind: u32,
    fmt: String,
    off: u32,
}

#[derive(Deserialize)]
struct BundleStream {
    stride: u32,
    data: Option<String>,
}

#[derive(Deserialize)]
struct Stage {
    spv: String,
    entry: String,
    ubo: Vec<Slot>,
    ro: Vec<Slot>,
    samp: Vec<SamplerSlot>,
}

#[derive(Deserialize)]
struct Slot {
    set: u32,
    bind: u32,
    data: Option<String>,
    tex: Option<Texture>,
    view: Option<View>,
}

#[derive(Deserialize)]
struct Texture {
    fmt: String,
    w: u32,
    h: u32,
    subs: Vec<Sub>,
}

#[derive(Deserialize)]
struct Sub {
    data: String,
}

#[derive(Deserialize)]
struct View {
    fmt: String,
    swz: [String; 4],
}

#[derive(Deserialize)]
struct SamplerSlot {
    set: u32,
    bind: u32,
    addr: [String; 3],
    min: String,
    func: String,
    aniso: f32,
    border: [f32; 4],
}

#[derive(Deserialize)]
struct Raster {
    cull: String,
}

#[derive(Deserialize)]
struct Depth {
    write: bool,
}

#[derive(Deserialize)]
struct BundleBlend {
    on: bool,
    c: [String; 3],
    a: [String; 3],
}

fn unknown<T>(what: &str, name: &str) -> Res<T> {
    Err(format!("{what} {name} is not known here yet").into())
}

fn format(name: &str) -> Res<vk::Format> {
    use vk::Format as F;
    Ok(match name {
        "R32_FLOAT" => F::R32_SFLOAT,
        "R32G32_FLOAT" => F::R32G32_SFLOAT,
        "R32G32B32_FLOAT" => F::R32G32B32_SFLOAT,
        "R32G32B32A32_FLOAT" => F::R32G32B32A32_SFLOAT,
        "R16G16_FLOAT" => F::R16G16_SFLOAT,
        "R16G16_SNORM" => F::R16G16_SNORM,
        "R32_UINT" => F::R32_UINT,
        "R8G8B8A8_UINT" => F::R8G8B8A8_UINT,
        "R8G8B8A8_UNORM" => F::R8G8B8A8_UNORM,
        "R8G8B8A8_SRGB" => F::R8G8B8A8_SRGB,
        "R16G16B16A16_FLOAT" => F::R16G16B16A16_SFLOAT,
        "R16G16B16A16_UNORM" => F::R16G16B16A16_UNORM,
        "BC1_SRGB" => F::BC1_RGBA_SRGB_BLOCK,
        "BC1_UNORM" => F::BC1_RGBA_UNORM_BLOCK,
        "BC3_SRGB" => F::BC3_SRGB_BLOCK,
        "BC3_UNORM" => F::BC3_UNORM_BLOCK,
        "BC7_SRGB" => F::BC7_SRGB_BLOCK,
        "BC7_UNORM" => F::BC7_UNORM_BLOCK,
        "D32" => F::D32_SFLOAT,
        _ => return unknown("format", name),
    })
}

fn factor(name: &str) -> Res<vk::BlendFactor> {
    use vk::BlendFactor as B;
    Ok(match name {
        "Zero" => B::ZERO,
        "One" => B::ONE,
        "SrcAlpha" => B::SRC_ALPHA,
        "InvSrcAlpha" => B::ONE_MINUS_SRC_ALPHA,
        _ => return unknown("blend", name),
    })
}

fn address(name: &str) -> Res<vk::SamplerAddressMode> {
    use vk::SamplerAddressMode as A;
    Ok(match name {
        "Wrap" => A::REPEAT,
        "ClampEdge" => A::CLAMP_TO_EDGE,
        "ClampBorder" => A::CLAMP_TO_BORDER,
        _ => return unknown("address mode", name),
    })
}

fn sampler(s: &SamplerSlot) -> Res<Sampler> {
    let point = s.min == "Point";
    let white = s.border[0] > 0.5;
    Ok(Sampler {
        filter: if point { vk::Filter::NEAREST } else { vk::Filter::LINEAR },
        mip_filter: if point { vk::SamplerMipmapMode::NEAREST } else { vk::SamplerMipmapMode::LINEAR },
        address: [address(&s.addr[0])?, address(&s.addr[1])?, address(&s.addr[2])?],
        anisotropy: s.aniso,
        compare: (s.func == "Comparison").then_some(vk::CompareOp::LESS_OR_EQUAL),
        border: if white { vk::BorderColor::FLOAT_OPAQUE_WHITE } else { vk::BorderColor::FLOAT_TRANSPARENT_BLACK },
    })
}

/// The scene being put together, each file of the bundle loaded once.
struct Loading<'a> {
    folder: &'a Path,
    scene: Scene,
    buffers: HashMap<String, usize>,
    images: HashMap<String, usize>,
    shaders: HashMap<String, usize>,
}

impl Loading<'_> {
    fn buffer(&mut self, name: &str) -> Res<usize> {
        if let Some(&i) = self.buffers.get(name) {
            return Ok(i);
        }
        self.scene.buffers.push(std::fs::read(self.folder.join(name))?);
        self.buffers.insert(name.into(), self.scene.buffers.len() - 1);
        Ok(self.scene.buffers.len() - 1)
    }

    fn image(&mut self, t: &Texture) -> Res<usize> {
        // the files are named by what is in them, and two pictures can hold the same bytes
        let key = format!("{}x{} {} {}", t.w, t.h, t.fmt, t.subs.first().ok_or("a picture with no pixels")?.data);
        if let Some(&i) = self.images.get(&key) {
            return Ok(i);
        }
        let mips = t.subs.iter().map(|s| std::fs::read(self.folder.join(&s.data))).collect::<Result<_, _>>()?;
        self.scene.images.push(Image { format: format(&t.fmt)?, shape: Shape::Flat, width: t.w, height: t.h, mips });
        self.images.insert(key, self.scene.images.len() - 1);
        Ok(self.scene.images.len() - 1)
    }

    fn shader(&mut self, s: &Stage) -> Res<usize> {
        if let Some(&i) = self.shaders.get(&s.spv) {
            return Ok(i);
        }
        let bytes = std::fs::read(self.folder.join(&s.spv))?;
        let spirv = bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
        self.scene.shaders.push(Shader { spirv, entry: s.entry.clone() });
        self.shaders.insert(s.spv.clone(), self.scene.shaders.len() - 1);
        Ok(self.scene.shaders.len() - 1)
    }

    fn bindings(&mut self, stage: &Stage, into: &mut Vec<Binding>) -> Res<()> {
        let mut add = |set, binding, resource| {
            // the two stages share the frame's own blocks
            if !into.iter().any(|b| (b.set, b.binding) == (set, binding)) {
                into.push(Binding { set, binding, resource });
            }
        };
        for (slots, storage) in [(&stage.ubo, false), (&stage.ro, true)] {
            for s in slots {
                let resource = match (&s.data, &s.tex, &s.view) {
                    (Some(d), ..) if storage => Resource::Storage(self.buffer(d)?),
                    (Some(d), ..) => Resource::Uniform(self.buffer(d)?),
                    (_, Some(t), Some(v)) => Resource::Image {
                        image: self.image(t)?,
                        format: format(&v.fmt)?,
                        opaque: v.swz[3] == "One" && v.fmt != "D32",
                    },
                    _ => return Err("a binding with nothing in it".into()),
                };
                add(s.set, s.bind, resource);
            }
        }
        for s in &stage.samp {
            let made = sampler(s)?;
            let known = self.scene.samplers.iter().position(|x| *x == made);
            let i = known.unwrap_or_else(|| {
                self.scene.samplers.push(made);
                self.scene.samplers.len() - 1
            });
            add(s.set, s.bind, Resource::Sampler(i));
        }
        Ok(())
    }

    fn draw(&mut self, d: &BundleDraw, scale: [f32; 2]) -> Res<()> {
        if d.ib.stride != 2 {
            return Err(format!("event {}: {}-byte indices", d.eid, d.ib.stride).into());
        }
        let stage = |n: &str| d.stages.get(n).ok_or_else(|| format!("event {} has no {n}", d.eid));
        let (vs, ps) = (stage("vs")?, stage("ps")?);
        let mut bindings = Vec::new();
        self.bindings(vs, &mut bindings)?;
        self.bindings(ps, &mut bindings)?;
        let mut streams = Vec::new();
        for (i, v) in d.vb.iter().enumerate() {
            let used = d.vkattrs.iter().any(|a| a.bind as usize == i);
            if let (true, Some(data)) = (used, &v.data) {
                let per_instance = d.attrs.iter().any(|a| a.vb == i && a.inst);
                streams.push(Stream { binding: i as u32, buffer: self.buffer(data)?, stride: v.stride, per_instance });
            }
        }
        let attributes = d
            .vkattrs
            .iter()
            .map(|a| Ok(Attribute { location: a.loc, binding: a.bind, format: format(&a.fmt)?, offset: a.off }))
            .collect::<Res<_>>()?;
        let [x, y, w, h, ..] = d.viewport;
        let blend = Blend {
            color: [factor(&d.blend.c[0])?, factor(&d.blend.c[1])?],
            alpha: [factor(&d.blend.a[0])?, factor(&d.blend.a[1])?],
        };
        let draw = Draw {
            vertex_shader: self.shader(vs)?,
            pixel_shader: self.shader(ps)?,
            streams,
            attributes,
            index_buffer: self.buffer(&d.ib.data)?,
            index_count: d.indices,
            instances: d.instances,
            bindings,
            state: State {
                viewport: [x * scale[0], y * scale[1], w * scale[0], h * scale[1]],
                cull_back: d.raster.cull == "Back",
                depth_write: d.depth.write,
                blend: d.blend.on.then_some(blend),
            },
        };
        self.scene.draws.push(draw);
        Ok(())
    }
}

pub fn run(folder: &Path, out: &Path, rest: &[&str]) -> Res<()> {
    let option = |n: &str| rest.iter().position(|a| *a == n).and_then(|i| rest.get(i + 1));
    let until: u64 = option("--until").map_or(Ok(u64::MAX), |v| v.parse())?;
    let all: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(folder.join("bundle.json"))?)?;
    let mut draws = Vec::new();
    for d in all {
        // an event with no indices is the portrait put into the interface, which is not ours to draw
        if !d["ib"].is_null() && d["eid"].as_u64().is_some_and(|e| e <= until) {
            draws.push(serde_json::from_value::<BundleDraw>(d)?);
        }
    }
    let theirs = draws.last().and_then(|d| d.targets.first()).ok_or("nothing to draw")?;
    let (width, height) = match option("--size") {
        Some(s) => {
            let (w, h) = s.split_once('x').ok_or("--size is WxH")?;
            (w.parse()?, h.parse()?)
        }
        None => (theirs.w, theirs.h),
    };
    let scale = [width as f32 / theirs.w as f32, height as f32 / theirs.h as f32];
    let mut loading = Loading {
        folder,
        scene: Scene { width, height, ..Scene::default() },
        buffers: HashMap::new(),
        images: HashMap::new(),
        shaders: HashMap::new(),
    };
    for d in &draws {
        loading.draw(d, scale)?;
    }

    let start = Instant::now();
    let gpu = Arc::new(Gpu::open()?);
    let opened = start.elapsed();
    let start = Instant::now();
    let mut renderer = Renderer::new(gpu.clone(), &loading.scene)?;
    println!("{}: device {opened:.1?}, scene {:.1?}", gpu.name, start.elapsed());
    let ours = renderer.render()?;
    let mut times = Vec::new();
    for _ in 0..200 {
        let start = Instant::now();
        renderer.render()?;
        times.push(start.elapsed());
    }
    times.sort();
    let (median, slow) = (times[times.len() / 2], times[times.len() * 95 / 100]);
    println!("{width}x{height}, {} draws: frame {median:.2?} median, {slow:.2?} at 95%", draws.len());

    let file = std::io::BufWriter::new(std::fs::File::create(out)?);
    let mut png = png::Encoder::new(file, width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(&ours)?;
    if (width, height) == (theirs.w, theirs.h) {
        println!("{}", compare(&ours, &std::fs::read(folder.join(&theirs.subs[0].data))?));
    }
    Ok(())
}

/// How far our pixels are from the game's, over those either of them drew.
fn compare(ours: &[u8], theirs: &[u8]) -> String {
    let (mut drawn, mut exact, mut near, mut sum, mut worst) = (0u64, 0u64, 0u64, 0u64, 0u8);
    for (a, b) in ours.as_chunks::<4>().0.iter().zip(theirs.as_chunks::<4>().0) {
        if *a == [0; 4] && *b == [0; 4] {
            continue;
        }
        let off = [0, 1, 2, 3].map(|i| a[i].abs_diff(b[i]));
        let most = off.into_iter().max().unwrap_or(0);
        sum += off.into_iter().map(u64::from).sum::<u64>();
        worst = worst.max(most);
        drawn += 1;
        exact += u64::from(most == 0);
        near += u64::from(most <= 1);
    }
    let share = |n: u64| 100.0 * n as f64 / drawn.max(1) as f64;
    format!(
        "{drawn} pixels drawn: {:.3}% the same, {:.3}% within 1 of 255, mean difference {:.4}, worst {worst}",
        share(exact),
        share(near),
        sum as f64 / (drawn.max(1) * 4) as f64
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn compare_counts_only_what_was_drawn() {
        let ours = [0, 0, 0, 0, 10, 10, 10, 255, 20, 20, 20, 255];
        let theirs = [0, 0, 0, 0, 10, 10, 10, 255, 20, 24, 20, 255];
        let said = super::compare(&ours, &theirs);
        assert!(said.starts_with("2 pixels drawn: 50.000% the same, 50.000% within 1"), "{said}");
        assert!(said.ends_with("worst 4"), "{said}");
    }
}
