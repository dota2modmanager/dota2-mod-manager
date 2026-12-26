//! A scene put on the GPU once and drawn as many times as asked, each frame given back as pixels.
//!
//! The target is what the game draws its loadout hero into: 8-bit sRGB with alpha, cleared to
//! nothing. The game takes one sample a pixel; the app asks for four, for smooth edges. Buffers stay
//! mapped, so moving a bone is a copy (`set_buffer`).

use std::collections::BTreeMap;
use std::ffi::CString;
use std::sync::Arc;

use ash::{vk, Device};

use crate::glow::{small, Glow, GlowTarget};
use crate::scene::{Attribute, Binding, Draw, Image, Resource, Sampler, Scene, Shader, Shape, State};
use crate::spirv::discards;
use crate::stage::Camera;
use crate::{Error, Gpu, Result};

const COLOR: vk::Format = vk::Format::R8G8B8A8_SRGB;
/// The same bytes taken as they are: the game blurs its glow and adds it so, never in light.
const PLAIN: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
/// No device asks for a uniform or storage buffer to start on a larger step.
const ALIGN: u64 = 256;

fn scene_error<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Scene(m.into()))
}

fn whole(aspect: vk::ImageAspectFlags, mips: u32, layers: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default().aspect_mask(aspect).level_count(mips).layer_count(layers)
}

fn aspect_of(format: vk::Format) -> vk::ImageAspectFlags {
    if format == DEPTH {
        vk::ImageAspectFlags::DEPTH
    } else {
        vk::ImageAspectFlags::COLOR
    }
}

/// A buffer the CPU writes or reads through `at`.
struct Mapped {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    alloc_size: u64,
    at: *mut u8,
    size: usize,
}

impl Default for Mapped {
    fn default() -> Mapped {
        Mapped::NONE
    }
}

// SAFETY: the mapping belongs to this buffer alone, and only its owner reads or writes through it.
unsafe impl Send for Mapped {}

impl Mapped {
    const NONE: Mapped = Mapped {
        buffer: vk::Buffer::null(),
        memory: vk::DeviceMemory::null(),
        alloc_size: 0,
        at: std::ptr::null_mut(),
        size: 0,
    };

    fn new(gpu: &Gpu, size: u64, usage: vk::BufferUsageFlags, kinds: &[vk::MemoryPropertyFlags]) -> Result<Mapped> {
        let mut m = Mapped { size: size as usize, ..Mapped::NONE };
        match m.fill(gpu, size, usage, kinds) {
            Ok(()) => Ok(m),
            Err(e) => {
                // SAFETY: nothing uses a buffer that was never handed out.
                unsafe { m.free(gpu) };
                Err(e)
            }
        }
    }

    fn fill(
        &mut self,
        gpu: &Gpu,
        size: u64,
        usage: vk::BufferUsageFlags,
        kinds: &[vk::MemoryPropertyFlags],
    ) -> Result<()> {
        let d = &gpu.device;
        // SAFETY: the memory is sized and typed by what the buffer asks for, and host visible by `kinds`.
        unsafe {
            self.buffer = d.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(usage), None)?;
            let need = d.get_buffer_memory_requirements(self.buffer);
            self.memory = gpu.allocate(need.size, need.memory_type_bits, kinds)?;
            self.alloc_size = need.size;
            d.bind_buffer_memory(self.buffer, self.memory, 0)?;
            self.at = d.map_memory(self.memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())?.cast();
        }
        Ok(())
    }

    fn write(&mut self, at: usize, data: &[u8]) {
        assert!(at + data.len() <= self.size);
        // SAFETY: in range by the assert; the mapping lives as long as the buffer.
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.at.add(at), data.len()) }
    }

    /// SAFETY: the GPU is done with the buffer.
    unsafe fn free(&self, gpu: &Gpu) {
        gpu.device.destroy_buffer(self.buffer, None);
        gpu.free(self.memory, self.alloc_size);
    }
}

/// A world-space camera-facing square to test against the opaque depth buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub center: [f32; 3],
    pub radius: f32,
}

/// Visible share out of `(visible, total)` occlusion query counts. Without `occlusionQueryPrecise`
/// the hardware only guarantees zero vs non-zero, so any non-zero visible count is treated as whole.
pub(crate) fn occlusion_share(visible: u64, total: u64, precise: bool) -> f64 {
    if total == 0 || visible == 0 {
        return 0.0;
    }
    if !precise {
        return 1.0;
    }
    (visible as f64 / total as f64).clamp(0.0, 1.0)
}

/// Vulkan objects for occlusion-query proxies, created lazily only when a frame has probes.
struct Occlusion {
    layout: vk::PipelineLayout,
    /// `[depth_test_on, depth_test_off]`, both with colour and depth writes off.
    pipelines: [vk::Pipeline; 2],
    vertices: Mapped,
    vertex_cap: usize,
    pool: vk::QueryPool,
    query_cap: u32,
}

impl Occlusion {
    /// SAFETY: the GPU is done with all handles inside `self`.
    unsafe fn free(&self, gpu: &Gpu) {
        let d = &gpu.device;
        d.destroy_query_pool(self.pool, None);
        self.vertices.free(gpu);
        for p in self.pipelines {
            d.destroy_pipeline(p, None);
        }
        d.destroy_pipeline_layout(self.layout, None);
    }
}

#[derive(Clone)]
struct ReadyDraw {
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    sets: Vec<vk::DescriptorSet>,
    streams: Vec<(u32, u64)>,
    index: u64,
    index_type: vk::IndexType,
    index_count: u32,
    instances: u32,
    viewport: [f32; 4],
    /// It reads what is drawn before it.
    looks_behind: bool,
    /// It blends over the picture, so it runs after the opaque draws and occlusion probes.
    transparent: bool,
    /// It goes into the glow's picture, not into the frame.
    glow: bool,
}

/// What a pipeline is made of: the shaders, the vertex streams and their fields, the slots of the sets,
/// the state without its viewport.
#[derive(Clone, PartialEq)]
struct PipelineKey {
    shaders: [usize; 2],
    streams: Vec<(u32, u32, bool)>,
    attributes: Vec<Attribute>,
    slots: Vec<(u32, u32, vk::DescriptorType)>,
    state: State,
    /// It draws nothing but how far things are, for the light.
    depth_only: bool,
}

impl PipelineKey {
    fn of(draw: &Draw, depth_only: bool) -> PipelineKey {
        PipelineKey {
            shaders: [draw.vertex_shader, draw.pixel_shader],
            streams: draw.streams.iter().map(|s| (s.binding, s.stride, s.per_instance)).collect(),
            attributes: draw.attributes.clone(),
            slots: draw.bindings.iter().map(|b| (b.set, b.binding, kind(&b.resource))).collect(),
            state: State { viewport: [0.0; 4], ..draw.state },
            depth_only,
        }
    }
}

/// A picture, the whole of it, and where in a buffer its parts lie.
type Upload = (vk::Image, vk::ImageSubresourceRange, Vec<vk::BufferImageCopy>);

pub struct Renderer {
    gpu: Arc<Gpu>,
    cmd: vk::CommandBuffer,
    /// Every buffer of the scene end to end, and where each starts and how long it is.
    data: Mapped,
    places: Vec<(u64, usize)>,
    images: Vec<vk::Image>,
    memory: Vec<(vk::DeviceMemory, u64)>,
    views: Vec<vk::ImageView>,
    samplers: Vec<vk::Sampler>,
    set_layouts: Vec<vk::DescriptorSetLayout>,
    descriptors: vk::DescriptorPool,
    samples: vk::SampleCountFlags,
    /// How many pixels are drawn for one of the picture handed out, each way.
    finer: u32,
    pass: vk::RenderPass,
    /// Goes on with the picture after a copy of it was taken; null when no draw asks for one.
    onward: vk::RenderPass,
    /// Draws what only glows against the finished frame's depth, and what blurs it; None without such draws.
    glow: Option<(vk::RenderPass, Glow)>,
    /// Where the sets name that copy.
    behind: Vec<(vk::DescriptorSet, u32)>,
    /// How far the solid draws are, one sample a pixel; None when no draw asks for it.
    solid: Option<Solid>,
    target: Target,
    /// Made once for all the draws that differ in nothing a pipeline holds.
    pipelines: Vec<(PipelineKey, vk::PipelineLayout, vk::Pipeline)>,
    draws: Vec<ReadyDraw>,
    shadows: Option<Shadows>,
    occlusion: Option<Occlusion>,
}

/// What is drawn ahead of a frame to know how far the solid part of it is.
struct Solid {
    pass: vk::RenderPass,
    /// Which draw of the scene each is.
    draws: Vec<(usize, ReadyDraw)>,
    /// Where the sets name its picture.
    seen: Vec<(vk::DescriptorSet, u32)>,
}

/// The light's picture and what is drawn into it ahead of every frame.
struct Shadows {
    side: u32,
    pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    draws: Vec<ReadyDraw>,
}

/// What a frame is drawn into, the one part that depends on the picture's size.
#[derive(Default)]
struct Target {
    width: u32,
    height: u32,
    framebuffer: vk::Framebuffer,
    /// The finished picture, one sample a pixel.
    picture: vk::Image,
    /// What it is brought down to, if it was drawn finer.
    shown: Option<vk::Image>,
    finer: u32,
    /// A copy of it halfway, and the view of that; null when no draw asks for one.
    behind: (vk::Image, vk::ImageView),
    glow: Option<GlowTarget>,
    solid: (vk::Framebuffer, vk::ImageView),
    images: Vec<vk::Image>,
    memory: Vec<(vk::DeviceMemory, u64)>,
    views: Vec<vk::ImageView>,
    pixels: Mapped,
}

impl Target {
    /// SAFETY: the GPU is done with it.
    unsafe fn free(&self, gpu: &Gpu) {
        let d = &gpu.device;
        d.destroy_framebuffer(self.framebuffer, None);
        d.destroy_framebuffer(self.solid.0, None);
        if let Some(glow) = &self.glow {
            glow.steps.iter().chain([&glow.drawn]).for_each(|&x| d.destroy_framebuffer(x, None));
        }
        self.views.iter().for_each(|&x| d.destroy_image_view(x, None));
        self.images.iter().for_each(|&x| d.destroy_image(x, None));
        self.memory.iter().for_each(|&(m, s)| gpu.free(m, s));
        self.pixels.free(gpu);
    }
}

impl Renderer {
    /// `samples` a pixel, 1 as in the game or 4, which every device can do.
    pub fn new(gpu: Arc<Gpu>, scene: &Scene, samples: u32) -> Result<Renderer> {
        let cmd = gpu.command_buffer()?;
        // filled step by step, so a failure halfway drops what was made by then
        let mut r = Renderer {
            gpu,
            cmd,
            data: Mapped::NONE,
            places: Vec::new(),
            images: Vec::new(),
            memory: Vec::new(),
            views: Vec::new(),
            samplers: Vec::new(),
            set_layouts: Vec::new(),
            descriptors: vk::DescriptorPool::null(),
            finer: 1,
            samples: if samples > 1 { vk::SampleCountFlags::TYPE_4 } else { vk::SampleCountFlags::TYPE_1 },
            pass: vk::RenderPass::null(),
            onward: vk::RenderPass::null(),
            glow: None,
            behind: Vec::new(),
            solid: None,
            target: Target::default(),
            pipelines: Vec::new(),
            draws: Vec::new(),
            shadows: None,
            occlusion: None,
        };
        r.load_buffers(&scene.buffers)?;
        r.load_images(&scene.images, scene.shadow.as_ref().map(|s| s.image))?;
        for s in &scene.samplers {
            let s = r.sampler(s)?;
            r.samplers.push(s);
        }
        let halfway = scene.draws.iter().any(looks_behind);
        let glows = scene.draws.iter().any(|d| d.glow);
        r.pass = r.make_pass(false, halfway || glows)?;
        if halfway {
            r.onward = r.make_pass(true, true)?;
        }
        if glows {
            let blur = Glow::new(&r.gpu, PLAIN)?;
            match r.make_glow_pass() {
                Ok(pass) => r.glow = Some((pass, blur)),
                Err(e) => {
                    // SAFETY: nothing has used it.
                    unsafe { blur.free(&r.gpu.device) };
                    return Err(e);
                }
            }
        }
        let soft = scene.draws.iter().any(|d| d.bindings.iter().any(|b| b.resource == Resource::Solid));
        if soft {
            r.solid = Some(Solid { pass: r.make_depth_pass()?, draws: vec![], seen: vec![] });
        }
        r.make_target(scene.width, scene.height)?;
        let shaded = scene.shadow.as_ref().map_or(&[][..], |s| &s.draws);
        let solid = |d: &&Draw| soft && d.state.blend.is_none() && d.state.depth_write && !d.glow;
        let again: Vec<Draw> = scene.draws.iter().filter(solid).cloned().collect();
        r.make_descriptor_pool(&[&scene.draws, shaded, &again])?;
        for draw in &scene.draws {
            let ready = r.ready(scene, draw, None)?;
            r.draws.push(ready);
        }
        if let Some(pass) = r.solid.as_ref().map(|s| s.pass) {
            for (i, draw) in scene.draws.iter().enumerate().filter(|(_, d)| solid(d)) {
                let ready = r.ready(scene, draw, Some(pass))?;
                r.solid.iter_mut().for_each(|s| s.draws.push((i, ready.clone())));
            }
        }
        if let Some(shadow) = &scene.shadow {
            r.make_shadows(scene, shadow.image)?;
            for draw in &shadow.draws {
                let pass = r.shadows.as_ref().map(|s| s.pass);
                let ready = r.ready(scene, draw, pass)?;
                r.shadows.iter_mut().for_each(|s| s.draws.push(ready.clone()));
            }
        }
        Ok(r)
    }

    /// A picture of another size, drawn in whole.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        self.resize_finer(width, height, 1)
    }

    /// The same, drawn `finer` times larger each way and brought down to that size: a thin highlight
    /// or the edge of a shadow then slides over the pixels, where it jumped from one to the next.
    /// The scene's own view is the size that is drawn.
    pub fn resize_finer(&mut self, width: u32, height: u32, finer: u32) -> Result<()> {
        let was = std::mem::replace(&mut self.finer, finer);
        let (width, height) = (width * finer, height * finer);
        self.make_target(width, height).inspect_err(|_| self.finer = was)?;
        for &(set, binding) in &self.behind {
            self.show(self.target.behind.1, set, binding);
        }
        for &(set, binding) in self.solid.iter().flat_map(|s| &s.seen) {
            self.show(self.target.solid.1, set, binding);
        }
        for draw in &mut self.draws {
            draw.viewport = [0.0, 0.0, width as f32, height as f32];
        }
        Ok(())
    }

    pub fn draws(&self) -> usize {
        self.draws.len()
    }

    /// New contents for a buffer of the scene, the same length: bones, light, camera.
    pub fn set_buffer(&mut self, buffer: usize, data: &[u8]) -> Result<()> {
        match self.places.get(buffer) {
            Some(&(at, size)) if size == data.len() => self.data.write(at as usize, data),
            _ => return scene_error("a buffer of another size"),
        }
        Ok(())
    }

    /// New contents for the beginning of a buffer.
    pub fn fill_buffer(&mut self, buffer: usize, data: &[u8]) -> Result<()> {
        match self.places.get(buffer) {
            Some(&(at, size)) if size >= data.len() => self.data.write(at as usize, data),
            _ => return scene_error("more than the buffer holds"),
        }
        Ok(())
    }

    /// How many times a draw is drawn; none at 0.
    pub fn set_instances(&mut self, draw: usize, instances: u32) {
        if let Some(draw) = self.draws.get_mut(draw) {
            draw.instances = instances;
        }
    }

    /// New contents for a flat picture of the scene with one mip, the same size.
    pub fn set_image(&mut self, image: usize, size: [u32; 2], data: &[u8]) -> Result<()> {
        let Some(&image) = self.images.get(image) else { return scene_error("no such picture") };
        let color = vk::ImageAspectFlags::COLOR;
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(color).layer_count(1))
            .image_extent(vk::Extent3D { width: size[0], height: size[1], depth: 1 });
        self.upload(data, &[(image, whole(color, 1, 1), vec![region])])
    }

    /// Draw the scene: RGBA rows from the top, sRGB, the colour already multiplied by alpha.
    pub fn render(&mut self) -> Result<Vec<u8>> {
        self.render_inner(None).map(|(pixels, _)| pixels)
    }

    /// Draw the scene and measure how much of each camera-facing proxy square passes the opaque
    /// depth buffer. With no probes, runs the exact same commands as `render` and creates no query
    /// resources.
    pub fn render_with_probes(
        &mut self,
        camera: &Camera,
        viewport: [f32; 4],
        probes: &[Probe],
    ) -> Result<(Vec<u8>, Vec<f64>)> {
        if probes.is_empty() {
            return self.render_inner(None);
        }
        self.write_probes(camera, viewport, probes)?;
        self.render_inner(Some((viewport, probes.len())))
    }

    fn render_inner(&mut self, probing: Option<([f32; 4], usize)>) -> Result<(Vec<u8>, Vec<f64>)> {
        let area = vk::Rect2D::default().extent(vk::Extent2D { width: self.target.width, height: self.target.height });
        let query_flags = if self.gpu.precise_occlusion {
            vk::QueryControlFlags::PRECISE
        } else {
            vk::QueryControlFlags::empty()
        };
        self.gpu.run(self.cmd, |d| {
            let clear = [
                vk::ClearValue { color: vk::ClearColorValue { float32: [0.0; 4] } },
                vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } },
            ];
            let begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.pass)
                .framebuffer(self.target.framebuffer)
                .render_area(area)
                .clear_values(&clear);
            // SAFETY: every handle is this renderer's own and lives until the run has ended.
            unsafe {
                if let (Some((_, count)), Some(occ)) = (probing, self.occlusion.as_ref()) {
                    d.cmd_reset_query_pool(self.cmd, occ.pool, 0, (count * 2) as u32);
                }
                self.record_shadows(d);
                self.record_solid(d);
                d.cmd_begin_render_pass(self.cmd, &begin, vk::SubpassContents::INLINE);
                let mut probed = probing.is_none();
                for draw in self.draws.iter().filter(|d| d.instances > 0 && !d.glow) {
                    if !probed && draw.transparent {
                        if let (Some((viewport, count)), Some(occ)) = (probing, self.occlusion.as_ref()) {
                            self.record_probes(d, occ, viewport, count, query_flags);
                        }
                        probed = true;
                    }
                    if draw.looks_behind {
                        d.cmd_end_render_pass(self.cmd);
                        self.copy_behind(d, draw.viewport);
                        let onward = begin.render_pass(self.onward);
                        d.cmd_begin_render_pass(self.cmd, &onward, vk::SubpassContents::INLINE);
                    }
                    self.record(d, draw, [self.target.width, self.target.height]);
                }
                if !probed {
                    if let (Some((viewport, count)), Some(occ)) = (probing, self.occlusion.as_ref()) {
                        self.record_probes(d, occ, viewport, count, query_flags);
                    }
                }
                d.cmd_end_render_pass(self.cmd);
                self.record_glow(d, area);
                self.copy_out(d);
            }
        })?;
        let shares = match (probing, self.occlusion.as_ref()) {
            (Some((_, count)), Some(occ)) => self.read_probes(occ.pool, count)?,
            _ => Vec::new(),
        };
        // SAFETY: the GPU has finished writing, and the mapping is `size` bytes long.
        let pixels = unsafe { std::slice::from_raw_parts(self.target.pixels.at, self.target.pixels.size) }.to_vec();
        Ok((pixels, shares))
    }

    fn write_probes(&mut self, camera: &Camera, viewport: [f32; 4], probes: &[Probe]) -> Result<()> {
        self.ensure_occlusion(probes.len())?;
        let mut bytes = Vec::with_capacity(probes.len() * 6 * 16);
        for p in probes {
            let [c00, c10, c01, c11] = camera.proxy_quad(viewport, p.center, p.radius);
            for corner in [c00, c10, c01, c01, c10, c11] {
                for f in corner {
                    bytes.extend(f.to_le_bytes());
                }
            }
        }
        self.occlusion.as_mut().unwrap().vertices.write(0, &bytes);
        Ok(())
    }

    fn ensure_occlusion(&mut self, count: usize) -> Result<()> {
        if self.occlusion.is_none() {
            self.occlusion = Some(self.make_occlusion()?);
        }
        let occ = self.occlusion.as_mut().unwrap();
        if count > occ.vertex_cap {
            use vk::{BufferUsageFlags as U, MemoryPropertyFlags as M};
            let host = M::HOST_VISIBLE | M::HOST_COHERENT;
            let bytes = (count * 6 * 16) as u64;
            let next = Mapped::new(&self.gpu, bytes, U::VERTEX_BUFFER, &[host | M::DEVICE_LOCAL, host])?;
            // SAFETY: every run waits for its end, so the old buffer is not in use.
            unsafe { std::mem::replace(&mut occ.vertices, next).free(&self.gpu) };
            occ.vertex_cap = count;
        }
        let need_queries = (count * 2) as u32;
        if need_queries > occ.query_cap {
            let info =
                vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::OCCLUSION).query_count(need_queries);
            // SAFETY: plain values; Drop frees the pool, and the old pool is idle.
            unsafe {
                let next = self.gpu.device.create_query_pool(&info, None)?;
                self.gpu.device.destroy_query_pool(std::mem::replace(&mut occ.pool, next), None);
            }
            occ.query_cap = need_queries;
        }
        Ok(())
    }

    fn make_occlusion(&self) -> Result<Occlusion> {
        let d = &self.gpu.device;
        let words = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect::<Vec<_>>();
        let vs_code = words(include_bytes!("shaders/proxy.vert.spv"));
        let ps_code = words(include_bytes!("shaders/proxy.frag.spv"));
        // SAFETY: shader modules outlive pipeline creation and are destroyed before returning;
        // on failure any partially created handles are cleaned up here.
        unsafe {
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default(), None)?;
            let v = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_code), None);
            let p = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&ps_code), None);
            let made = match (v, p) {
                (Ok(v), Ok(p)) => self.proxy_pipelines(layout, v, p),
                (Err(e), _) | (_, Err(e)) => Err(e),
            };
            for m in [v, p].into_iter().flatten() {
                d.destroy_shader_module(m, None);
            }
            match made {
                Ok(pipelines) => Ok(Occlusion {
                    layout,
                    pipelines,
                    vertices: Mapped::NONE,
                    vertex_cap: 0,
                    pool: vk::QueryPool::null(),
                    query_cap: 0,
                }),
                Err(e) => {
                    d.destroy_pipeline_layout(layout, None);
                    Err(e.into())
                }
            }
        }
    }

    /// Two proxy pipelines: `[depth_test_on, depth_test_off]`, both with colour and depth writes off.
    ///
    /// SAFETY: `layout`, `vs` and `ps` are live handles on `self.gpu.device`.
    unsafe fn proxy_pipelines(
        &self,
        layout: vk::PipelineLayout,
        vs: vk::ShaderModule,
        ps: vk::ShaderModule,
    ) -> std::result::Result<[vk::Pipeline; 2], vk::Result> {
        let stage = vk::PipelineShaderStageCreateInfo::default();
        let stages = [
            stage.stage(vk::ShaderStageFlags::VERTEX).module(vs).name(c"main"),
            stage.stage(vk::ShaderStageFlags::FRAGMENT).module(ps).name(c"main"),
        ];
        let streams = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: 16,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let attributes = [vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32A32_SFLOAT,
            offset: 0,
        }];
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&streams)
            .vertex_attribute_descriptions(&attributes);
        let assembly =
            vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(self.samples);
        let depth_on = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(false)
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let depth_off = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(false)
            .depth_write_enable(false)
            .depth_compare_op(vk::CompareOp::ALWAYS);
        let targets =
            [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::empty())];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&targets);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let base = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(layout)
            .render_pass(self.pass);
        let infos = [base.depth_stencil_state(&depth_on), base.depth_stencil_state(&depth_off)];
        match self.gpu.device.create_graphics_pipelines(vk::PipelineCache::null(), &infos, None) {
            Ok(p) => Ok([p[0], p[1]]),
            Err((partial, e)) => {
                for p in partial {
                    self.gpu.device.destroy_pipeline(p, None);
                }
                Err(e)
            }
        }
    }

    /// SAFETY: `self.cmd` is recording inside `self.pass`, and `occ` holds at least `count` probes.
    unsafe fn record_probes(
        &self,
        d: &Device,
        occ: &Occlusion,
        viewport: [f32; 4],
        count: usize,
        flags: vk::QueryControlFlags,
    ) {
        let cmd = self.cmd;
        self.set_viewport(d, viewport, [self.target.width, self.target.height]);
        d.cmd_bind_vertex_buffers(cmd, 0, &[occ.vertices.buffer], &[0]);
        // first pass: depth test on (visible samples); second pass: depth test off (all samples)
        for (pass, &pipeline) in occ.pipelines.iter().enumerate() {
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            for i in 0..count {
                let query = (i * 2 + pass) as u32;
                d.cmd_begin_query(cmd, occ.pool, query, flags);
                d.cmd_draw(cmd, 6, 1, (i * 6) as u32, 0);
                d.cmd_end_query(cmd, occ.pool, query);
            }
        }
    }

    fn read_probes(&self, pool: vk::QueryPool, count: usize) -> Result<Vec<f64>> {
        let mut raw = vec![0u64; count * 2];
        let flags = vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT;
        // SAFETY: `self.gpu.run` waited for the queue, so all `count * 2` queries are finished.
        unsafe { self.gpu.device.get_query_pool_results(pool, 0, &mut raw, flags) }?;
        let precise = self.gpu.precise_occlusion;
        Ok(raw.as_chunks::<2>().0.iter().map(|&[vis, total]| occlusion_share(vis, total, precise)).collect())
    }

    /// SAFETY: `self.cmd` is recording inside the render pass.
    unsafe fn set_viewport(&self, d: &Device, [x, y, width, height]: [f32; 4], whole: [u32; 2]) {
        let [wide, tall] = whole.map(|v| v as f32);
        let port = vk::Viewport { x, y, width, height, min_depth: 0.0, max_depth: 1.0 };
        let left = x.clamp(0.0, wide);
        let top = y.clamp(0.0, tall);
        let cut = vk::Rect2D {
            offset: vk::Offset2D { x: left as i32, y: top as i32 },
            extent: vk::Extent2D {
                width: ((x + width).clamp(left, wide) - left) as u32,
                height: ((y + height).clamp(top, tall) - top) as u32,
            },
        };
        d.cmd_set_viewport(self.cmd, 0, &[port]);
        d.cmd_set_scissor(self.cmd, 0, &[cut]);
    }

    /// SAFETY: `self.cmd` is recording inside the render pass.
    unsafe fn record(&self, d: &Device, draw: &ReadyDraw, whole: [u32; 2]) {
        let cmd = self.cmd;
        self.set_viewport(d, draw.viewport, whole);
        d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, draw.pipeline);
        if !draw.sets.is_empty() {
            d.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, draw.layout, 0, &draw.sets, &[]);
        }
        for &(binding, at) in &draw.streams {
            d.cmd_bind_vertex_buffers(cmd, binding, &[self.data.buffer], &[at]);
        }
        d.cmd_bind_index_buffer(cmd, self.data.buffer, draw.index, draw.index_type);
        d.cmd_draw_indexed(cmd, draw.index_count, draw.instances, 0, 0, 0);
    }

    /// Keeps the picture as it is now, the part a viewport shows.
    ///
    /// SAFETY: `self.cmd` is recording between two render passes, the second of them `onward`.
    unsafe fn copy_behind(&self, d: &Device, [x, y, width, height]: [f32; 4]) {
        use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
        let (wide, tall) = (self.target.width, self.target.height);
        let (left, top) = ((x.max(0.0) as u32).min(wide), (y.max(0.0) as u32).min(tall));
        let extent = vk::Extent3D {
            width: (width.max(0.0) as u32).min(wide - left),
            height: (height.max(0.0) as u32).min(tall - top),
            depth: 1,
        };
        let turn = vk::ImageMemoryBarrier::default()
            .image(self.target.behind.0)
            .subresource_range(whole(vk::ImageAspectFlags::COLOR, 1, 1));
        let before = turn
            .src_access_mask(A::SHADER_READ)
            .dst_access_mask(A::TRANSFER_WRITE)
            .old_layout(L::UNDEFINED)
            .new_layout(L::TRANSFER_DST_OPTIMAL);
        let after = turn
            .src_access_mask(A::TRANSFER_WRITE)
            .dst_access_mask(A::SHADER_READ)
            .old_layout(L::TRANSFER_DST_OPTIMAL)
            .new_layout(L::SHADER_READ_ONLY_OPTIMAL);
        let none = vk::DependencyFlags::empty();
        d.cmd_pipeline_barrier(self.cmd, S::FRAGMENT_SHADER, S::TRANSFER, none, &[], &[], &[before]);
        if extent.width > 0 && extent.height > 0 {
            let color = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
            let copy = vk::ImageCopy::default()
                .src_subresource(color)
                .src_offset(vk::Offset3D { x: left as i32, y: top as i32, z: 0 })
                .dst_subresource(color)
                .extent(extent);
            let (from, to) = (self.target.picture, self.target.behind.0);
            d.cmd_copy_image(self.cmd, from, L::TRANSFER_SRC_OPTIMAL, to, L::TRANSFER_DST_OPTIMAL, &[copy]);
        }
        d.cmd_pipeline_barrier(self.cmd, S::TRANSFER, S::FRAGMENT_SHADER, none, &[], &[], &[after]);
    }

    /// What only glows, against the depth of the finished frame, then its blur over the frame.
    ///
    /// SAFETY: `self.cmd` is recording, past the render pass.
    unsafe fn record_glow(&self, d: &Device, area: vk::Rect2D) {
        let (Some((pass, blur)), Some(target)) = (&self.glow, &self.target.glow) else { return };
        let mut draws = self.draws.iter().filter(|d| d.instances > 0 && d.glow).peekable();
        if draws.peek().is_none() {
            return;
        }
        // the depth is kept, its clear value is not used
        let clear = [vk::ClearValue::default(); 2];
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(*pass)
            .framebuffer(target.drawn)
            .render_area(area)
            .clear_values(&clear);
        d.cmd_begin_render_pass(self.cmd, &begin, vk::SubpassContents::INLINE);
        let whole = [self.target.width, self.target.height];
        for draw in draws {
            self.record(d, draw, whole);
        }
        d.cmd_end_render_pass(self.cmd);
        blur.record(d, self.cmd, target, whole, self.target.finer);
    }

    /// SAFETY: `self.cmd` is recording, past the render pass.
    unsafe fn copy_out(&self, d: &Device) {
        let color = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let t = &self.target;
        let (width, height) = (t.width / t.finer.max(1), t.height / t.finer.max(1));
        let copy = vk::BufferImageCopy::default()
            .image_subresource(color)
            .image_extent(vk::Extent3D { width, height, depth: 1 });
        let drawn = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        if let Some(shown) = t.shown {
            use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
            let turned = |from, to, had, wants| {
                [vk::ImageMemoryBarrier::default()
                    .image(shown)
                    .old_layout(from)
                    .new_layout(to)
                    .src_access_mask(had)
                    .dst_access_mask(wants)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .subresource_range(whole(vk::ImageAspectFlags::COLOR, 1, 1))]
            };
            let none = vk::DependencyFlags::empty();
            let before = turned(L::UNDEFINED, L::TRANSFER_DST_OPTIMAL, A::empty(), A::TRANSFER_WRITE);
            d.cmd_pipeline_barrier(self.cmd, S::TRANSFER, S::TRANSFER, none, &[], &[], &before);
            let corner = |w: u32, h: u32| [vk::Offset3D::default(), vk::Offset3D { x: w as i32, y: h as i32, z: 1 }];
            // twice as large, the middle of a pixel falls between four, and a linear look takes them evenly
            let smaller = vk::ImageBlit::default()
                .src_subresource(color)
                .dst_subresource(color)
                .src_offsets(corner(t.width, t.height))
                .dst_offsets(corner(width, height));
            let into = L::TRANSFER_DST_OPTIMAL;
            d.cmd_blit_image(self.cmd, t.picture, drawn, shown, into, &[smaller], vk::Filter::LINEAR);
            let after = turned(into, drawn, A::TRANSFER_WRITE, A::TRANSFER_READ);
            d.cmd_pipeline_barrier(self.cmd, S::TRANSFER, S::TRANSFER, none, &[], &[], &after);
        }
        d.cmd_copy_image_to_buffer(self.cmd, t.shown.unwrap_or(t.picture), drawn, t.pixels.buffer, &[copy]);
        let done = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ);
        d.cmd_pipeline_barrier(
            self.cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[done],
            &[],
            &[],
        );
    }

    fn load_buffers(&mut self, buffers: &[Vec<u8>]) -> Result<()> {
        use vk::{BufferUsageFlags as U, MemoryPropertyFlags as M};
        let mut end = 0;
        for b in buffers {
            self.places.push((end, b.len()));
            end += (b.len().max(1) as u64).next_multiple_of(ALIGN);
        }
        let host = M::HOST_VISIBLE | M::HOST_COHERENT;
        self.data = Mapped::new(
            &self.gpu,
            end.max(ALIGN),
            U::UNIFORM_BUFFER | U::STORAGE_BUFFER | U::VERTEX_BUFFER | U::INDEX_BUFFER,
            // on the card when the CPU can write there (resizable BAR), else in RAM
            &[host | M::DEVICE_LOCAL, host],
        )?;
        for (b, &(at, _)) in buffers.iter().zip(&self.places) {
            self.data.write(at as usize, b);
        }
        Ok(())
    }

    /// An image with memory of its own, owned by the renderer.
    fn image(
        &mut self,
        format: vk::Format,
        shape: Shape,
        size: [u32; 2],
        mips: u32,
        samples: vk::SampleCountFlags,
        usage: vk::ImageUsageFlags,
    ) -> Result<vk::Image> {
        // the game reads an sRGB picture as plain numbers too
        let mutable = aspect_of(format) == vk::ImageAspectFlags::COLOR;
        let mut flags = if mutable { vk::ImageCreateFlags::MUTABLE_FORMAT } else { vk::ImageCreateFlags::empty() };
        if shape == Shape::Cube {
            flags |= vk::ImageCreateFlags::CUBE_COMPATIBLE;
        }
        let volume = matches!(shape, Shape::Volume(_));
        let info = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(if volume { vk::ImageType::TYPE_3D } else { vk::ImageType::TYPE_2D })
            .format(format)
            .extent(vk::Extent3D { width: size[0], height: size[1], depth: shape.depth(0) })
            .mip_levels(mips)
            .array_layers(shape.layers())
            .samples(samples)
            .usage(usage);
        // SAFETY: image and memory are kept in the lists Drop frees.
        unsafe {
            let d = &self.gpu.device;
            let image = d.create_image(&info, None)?;
            self.images.push(image);
            let need = d.get_image_memory_requirements(image);
            let on_card = [vk::MemoryPropertyFlags::DEVICE_LOCAL];
            let memory = self.gpu.allocate(need.size, need.memory_type_bits, &on_card)?;
            self.memory.push((memory, need.size));
            d.bind_image_memory(image, memory, 0)?;
            Ok(image)
        }
    }

    fn view(
        &mut self,
        image: vk::Image,
        shape: Shape,
        format: vk::Format,
        mips: u32,
        opaque: bool,
    ) -> Result<vk::ImageView> {
        let a = if opaque { vk::ComponentSwizzle::ONE } else { vk::ComponentSwizzle::IDENTITY };
        let info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(match shape {
                Shape::Flat => vk::ImageViewType::TYPE_2D,
                Shape::Cube => vk::ImageViewType::CUBE,
                Shape::Volume(_) => vk::ImageViewType::TYPE_3D,
            })
            .format(format)
            .components(vk::ComponentMapping::default().a(a))
            .subresource_range(whole(aspect_of(format), mips, shape.layers()));
        // SAFETY: the image is live, and the view is kept in the list Drop frees.
        let view = unsafe { self.gpu.device.create_image_view(&info, None) }?;
        self.views.push(view);
        Ok(view)
    }

    /// `shadow` is the one that is drawn and not loaded.
    fn load_images(&mut self, images: &[Image], shadow: Option<usize>) -> Result<()> {
        if images.is_empty() {
            return Ok(());
        }
        let mut staging = Vec::new();
        let mut copies = Vec::new();
        for (i, picture) in images.iter().enumerate() {
            let mips = picture.mips.len() as u32;
            if mips == 0 || mips > 32 - picture.width.max(picture.height).max(picture.shape.depth(0)).leading_zeros() {
                return scene_error(format!("picture {i}: {mips} mips at {}x{}", picture.width, picture.height));
            }
            let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
            let (size, one) = ([picture.width, picture.height], vk::SampleCountFlags::TYPE_1);
            if shadow == Some(i) {
                let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
                self.image(picture.format, picture.shape, size, 1, one, usage)?;
                continue;
            }
            let image = self.image(picture.format, picture.shape, size, mips, one, usage)?;
            let mut regions = Vec::new();
            for (level, bytes) in picture.mips.iter().enumerate() {
                let (w, h) = ((picture.width >> level).max(1), (picture.height >> level).max(1));
                let Some(slice) = level_size(picture.format, w, h) else {
                    return scene_error(format!("picture {i} is {:?}, which is not read yet", picture.format));
                };
                let depth = picture.shape.depth(level);
                let need = slice * (picture.shape.layers() * depth) as usize;
                if bytes.len() < need {
                    return scene_error(format!("picture {i}, mip {level}: {} bytes of {need}", bytes.len()));
                }
                let layer = vk::ImageSubresourceLayers::default()
                    .aspect_mask(aspect_of(picture.format))
                    .mip_level(level as u32)
                    .layer_count(picture.shape.layers());
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(staging.len() as u64)
                        .image_subresource(layer)
                        .image_extent(vk::Extent3D { width: w, height: h, depth }),
                );
                staging.extend(&bytes[..need]);
                staging.resize(staging.len().next_multiple_of(16), 0);
            }
            copies.push((image, whole(aspect_of(picture.format), mips, picture.shape.layers()), regions));
        }
        self.upload(&staging, &copies)
    }

    /// Fills pictures, whatever they held before.
    fn upload(&self, staging: &[u8], copies: &[Upload]) -> Result<()> {
        let host = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let mut from = Mapped::new(&self.gpu, staging.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC, &[host])?;
        from.write(0, staging);
        let ran = self.gpu.run(self.cmd, |d| {
            use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
            for (image, range, regions) in copies {
                let turn = vk::ImageMemoryBarrier::default().image(*image).subresource_range(*range);
                let before = turn
                    .old_layout(L::UNDEFINED)
                    .new_layout(L::TRANSFER_DST_OPTIMAL)
                    .dst_access_mask(A::TRANSFER_WRITE);
                let after = turn
                    .old_layout(L::TRANSFER_DST_OPTIMAL)
                    .new_layout(L::SHADER_READ_ONLY_OPTIMAL)
                    .src_access_mask(A::TRANSFER_WRITE)
                    .dst_access_mask(A::SHADER_READ);
                let none = vk::DependencyFlags::empty();
                // SAFETY: the images and the staging buffer live until the run has ended.
                unsafe {
                    d.cmd_pipeline_barrier(self.cmd, S::TOP_OF_PIPE, S::TRANSFER, none, &[], &[], &[before]);
                    d.cmd_copy_buffer_to_image(self.cmd, from.buffer, *image, L::TRANSFER_DST_OPTIMAL, regions);
                    d.cmd_pipeline_barrier(self.cmd, S::TRANSFER, S::ALL_GRAPHICS, none, &[], &[], &[after]);
                }
            }
        });
        // SAFETY: the run has ended.
        unsafe { from.free(&self.gpu) };
        ran
    }

    fn sampler(&self, s: &Sampler) -> Result<vk::Sampler> {
        let aniso = s.anisotropy.min(self.gpu.max_anisotropy);
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(s.filter)
            .min_filter(s.filter)
            .mipmap_mode(s.mip_filter)
            .address_mode_u(s.address[0])
            .address_mode_v(s.address[1])
            .address_mode_w(s.address[2])
            .anisotropy_enable(aniso >= 1.0)
            .max_anisotropy(aniso.max(1.0))
            .compare_enable(s.compare.is_some())
            .compare_op(s.compare.unwrap_or(vk::CompareOp::NEVER))
            .max_lod(vk::LOD_CLAMP_NONE)
            .border_color(s.border);
        // SAFETY: plain values, and the caller keeps the sampler in the list Drop frees.
        Ok(unsafe { self.gpu.device.create_sampler(&info, None) }?)
    }

    /// Into a colour and a depth picture, and from several samples a pixel into a third with one.
    /// The pass a frame is drawn in. One that goes `on` takes up what the last one left; `halfway`
    /// leaves it for another.
    fn make_pass(&self, on: bool, halfway: bool) -> Result<vk::RenderPass> {
        self.pass_of(on, halfway, false)
    }

    /// Takes up the depth of the finished frame and leaves a picture of its own to be read.
    fn make_glow_pass(&self) -> Result<vk::RenderPass> {
        self.pass_of(true, true, true)
    }

    fn pass_of(&self, on: bool, halfway: bool, glow: bool) -> Result<vk::RenderPass> {
        use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
        let (load, store) = (vk::AttachmentLoadOp::LOAD, vk::AttachmentStoreOp::STORE);
        let attachment = |format, samples, end| {
            vk::AttachmentDescription::default()
                .format(format)
                .samples(samples)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .final_layout(end)
        };
        let finished = |samples| attachment(COLOR, samples, L::TRANSFER_SRC_OPTIMAL).store_op(store);
        let one = vk::SampleCountFlags::TYPE_1;
        let smooth = self.samples != one;
        let mut attachments = vec![
            if smooth { attachment(COLOR, self.samples, L::COLOR_ATTACHMENT_OPTIMAL) } else { finished(one) },
            attachment(DEPTH, self.samples, L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
        ];
        for a in &mut attachments {
            if halfway {
                *a = a.store_op(store);
            }
            if on {
                *a = a.load_op(load).initial_layout(a.final_layout);
            }
        }
        if smooth {
            attachments.push(finished(one).load_op(vk::AttachmentLoadOp::DONT_CARE));
        }
        if glow {
            attachments[0] = attachments[0].load_op(vk::AttachmentLoadOp::CLEAR).initial_layout(L::UNDEFINED);
            let seen = if smooth { 2 } else { 0 };
            attachments[seen] = attachments[seen].final_layout(L::SHADER_READ_ONLY_OPTIMAL);
        }
        let color = [vk::AttachmentReference { attachment: 0, layout: L::COLOR_ATTACHMENT_OPTIMAL }];
        let depth = vk::AttachmentReference { attachment: 1, layout: L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        let into = [vk::AttachmentReference { attachment: 2, layout: L::COLOR_ATTACHMENT_OPTIMAL }];
        let mut subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color)
            .depth_stencil_attachment(&depth);
        if smooth {
            subpass = subpass.resolve_attachments(&into);
        }
        let subpass = [subpass];
        // a copy waits for the last pixel drawn
        let mut waits = vec![vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(S::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(A::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(S::TRANSFER)
            .dst_access_mask(A::TRANSFER_READ)];
        if halfway {
            // and what is drawn next for the copy, and for what was drawn before it; both passes say
            // so, or a pipeline made for one would not do for the other
            waits.push(
                vk::SubpassDependency::default()
                    .src_subpass(vk::SUBPASS_EXTERNAL)
                    .dst_subpass(0)
                    .src_stage_mask(S::COLOR_ATTACHMENT_OUTPUT | S::LATE_FRAGMENT_TESTS | S::TRANSFER)
                    .src_access_mask(A::COLOR_ATTACHMENT_WRITE | A::DEPTH_STENCIL_ATTACHMENT_WRITE)
                    .dst_stage_mask(S::COLOR_ATTACHMENT_OUTPUT | S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS)
                    .dst_access_mask(
                        A::COLOR_ATTACHMENT_READ
                            | A::COLOR_ATTACHMENT_WRITE
                            | A::DEPTH_STENCIL_ATTACHMENT_READ
                            | A::DEPTH_STENCIL_ATTACHMENT_WRITE,
                    ),
            );
        }
        let pass =
            vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpass).dependencies(&waits);
        // SAFETY: plain values; Drop frees the pass.
        Ok(unsafe { self.gpu.device.create_render_pass(&pass, None) }?)
    }

    /// The pass and the frame of the light's picture, whose place in the scene is `image`.
    fn make_shadows(&mut self, scene: &Scene, image: usize) -> Result<()> {
        let Some(picture) = scene.images.get(image) else { return scene_error("no picture for the shadows") };
        let view = self.view(self.images[image], Shape::Flat, DEPTH, 1, false)?;
        let pass = self.make_depth_pass()?;
        // SAFETY: the view matches the pass, and Drop frees both.
        let framebuffer = unsafe {
            let d = &self.gpu.device;
            let views = [view];
            let frame = vk::FramebufferCreateInfo::default()
                .render_pass(pass)
                .attachments(&views)
                .width(picture.width)
                .height(picture.height)
                .layers(1);
            d.create_framebuffer(&frame, None).inspect_err(|_| d.destroy_render_pass(pass, None))?
        };
        self.shadows = Some(Shadows { side: picture.width, pass, framebuffer, draws: vec![] });
        Ok(())
    }

    /// Into a picture of how far things are, cleared first and left to be read.
    fn make_depth_pass(&self) -> Result<vk::RenderPass> {
        use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
        let attachments = [vk::AttachmentDescription::default()
            .format(DEPTH)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .final_layout(L::SHADER_READ_ONLY_OPTIMAL)];
        let depth = vk::AttachmentReference { attachment: 0, layout: L::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .depth_stencil_attachment(&depth)];
        let tests = S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS;
        let waits = [
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(S::FRAGMENT_SHADER)
                .dst_stage_mask(tests)
                .dst_access_mask(A::DEPTH_STENCIL_ATTACHMENT_READ | A::DEPTH_STENCIL_ATTACHMENT_WRITE),
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(tests)
                .src_access_mask(A::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_stage_mask(S::FRAGMENT_SHADER)
                .dst_access_mask(A::SHADER_READ),
        ];
        let info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpass).dependencies(&waits);
        // SAFETY: plain values; Drop frees the pass.
        Ok(unsafe { self.gpu.device.create_render_pass(&info, None) }?)
    }

    /// SAFETY: `self.cmd` is recording outside a render pass.
    unsafe fn record_solid(&self, d: &Device) {
        let Some(solid) = &self.solid else { return };
        let whole = [self.target.width, self.target.height];
        let clear = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(solid.pass)
            .framebuffer(self.target.solid.0)
            .render_area(vk::Rect2D::default().extent(vk::Extent2D { width: whole[0], height: whole[1] }))
            .clear_values(&clear);
        d.cmd_begin_render_pass(self.cmd, &begin, vk::SubpassContents::INLINE);
        for (i, draw) in &solid.draws {
            // how many there are of it and where the picture lies change on the scene's own draw
            let now = &self.draws[*i];
            if now.instances > 0 {
                self.record(d, &ReadyDraw { instances: now.instances, viewport: now.viewport, ..draw.clone() }, whole);
            }
        }
        d.cmd_end_render_pass(self.cmd);
    }

    /// SAFETY: `self.cmd` is recording outside a render pass.
    unsafe fn record_shadows(&self, d: &Device) {
        let Some(shadows) = &self.shadows else { return };
        let clear = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
        let area = vk::Rect2D::default().extent(vk::Extent2D { width: shadows.side, height: shadows.side });
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(shadows.pass)
            .framebuffer(shadows.framebuffer)
            .render_area(area)
            .clear_values(&clear);
        d.cmd_begin_render_pass(self.cmd, &begin, vk::SubpassContents::INLINE);
        for draw in &shadows.draws {
            self.record(d, draw, [shadows.side; 2]);
        }
        d.cmd_end_render_pass(self.cmd);
    }

    /// The pictures a frame is drawn into, in place of those before.
    fn make_target(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return scene_error("an empty picture");
        }
        if width.max(height) > self.gpu.max_image_dimension_2d() {
            return scene_error("a picture larger than the graphics card can draw");
        }
        // what is made goes on the lists first, so a failure halfway leaves it to Drop
        let before = (self.images.len(), self.memory.len(), self.views.len());
        let pictures = self.target_pictures(width, height)?;
        let drawn_into = before.2..self.views.len();
        let behind = match self.onward != vk::RenderPass::null() {
            true => self.copy_of(width, height).inspect_err(|_| {
                // SAFETY: nothing uses it yet.
                unsafe { pictures.1.free(&self.gpu) }
            })?,
            false => Default::default(),
        };
        let drawn_into = self.views[drawn_into].to_vec();
        let glow = self.glow_frames(width, height, pictures.0, &drawn_into).inspect_err(|_| {
            // SAFETY: nothing uses it yet.
            unsafe { pictures.1.free(&self.gpu) }
        })?;
        let undo = |r: &Self| {
            // SAFETY: nothing uses them yet.
            unsafe {
                pictures.1.free(&r.gpu);
                let glow = glow.unwrap_or_default();
                glow.steps
                    .iter()
                    .chain([&glow.drawn])
                    .for_each(|&x| r.gpu.device.destroy_framebuffer(x, None));
            }
        };
        let solid = self.solid_frame(width, height).inspect_err(|_| undo(self))?;
        let d = &self.gpu.device;
        // SAFETY: the views match the pass, and the target frees the frame.
        let framebuffer = unsafe {
            let frame = vk::FramebufferCreateInfo::default()
                .render_pass(self.pass)
                .attachments(&drawn_into)
                .width(width)
                .height(height)
                .layers(1);
            d.create_framebuffer(&frame, None).inspect_err(|_| {
                d.destroy_framebuffer(solid.0, None);
                undo(self);
            })?
        };
        let made = Target {
            width,
            height,
            framebuffer,
            picture: pictures.0,
            shown: pictures.2,
            finer: self.finer,
            behind,
            glow,
            solid,
            images: self.images.split_off(before.0),
            memory: self.memory.split_off(before.1),
            views: self.views.split_off(before.2),
            pixels: pictures.1,
        };
        // SAFETY: every run waits for its end, so the old one is not in use.
        unsafe { std::mem::replace(&mut self.target, made).free(&self.gpu) };
        Ok(())
    }

    /// The picture of how far the solid part is, and the frame it is drawn in; null when nothing asks.
    fn solid_frame(&mut self, width: u32, height: u32) -> Result<(vk::Framebuffer, vk::ImageView)> {
        let Some(pass) = self.solid.as_ref().map(|s| s.pass) else { return Ok(Default::default()) };
        let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        let image = self.image(DEPTH, Shape::Flat, [width, height], 1, vk::SampleCountFlags::TYPE_1, usage)?;
        let view = self.view(image, Shape::Flat, DEPTH, 1, false)?;
        let views = [view];
        let frame = vk::FramebufferCreateInfo::default()
            .render_pass(pass)
            .attachments(&views)
            .width(width)
            .height(height)
            .layers(1);
        // SAFETY: the view matches the pass, and the target frees the frame.
        Ok((unsafe { self.gpu.device.create_framebuffer(&frame, None) }?, view))
    }

    /// The glow's pictures and frames over a target with these views, if anything glows.
    fn glow_frames(
        &mut self,
        width: u32,
        height: u32,
        finished: vk::Image,
        views: &[vk::ImageView],
    ) -> Result<Option<GlowTarget>> {
        if self.glow.is_none() {
            return Ok(None);
        }
        use vk::ImageUsageFlags as U;
        let (one, small) = (vk::SampleCountFlags::TYPE_1, small(width, height));
        let finished = self.view(finished, Shape::Flat, PLAIN, 1, false)?;
        let mut picture = |size| {
            let image = self.image(COLOR, Shape::Flat, size, 1, one, U::COLOR_ATTACHMENT | U::SAMPLED)?;
            Ok::<_, crate::Error>([COLOR, PLAIN].map(|format| self.view(image, Shape::Flat, format, 1, false)))
        };
        let ([drawn, read], [_, blurred]) = (picture([width, height])?, picture(small)?);
        let (drawn, read, blurred) = (drawn?, read?, blurred?);
        // several samples a pixel go into the frame's own picture, done with by then, and from it into this
        let into = if views.len() > 2 { vec![views[0], views[1], drawn] } else { vec![drawn, views[1]] };
        let Some((pass, blur)) = &self.glow else { return Ok(None) };
        let d = &self.gpu.device;
        // SAFETY: the views match the passes, and the target frees the frames.
        unsafe {
            let steps = blur.frames(d, [read, blurred], [blurred, finished], [small, [width, height]])?;
            let frame = vk::FramebufferCreateInfo::default()
                .render_pass(*pass)
                .attachments(&into)
                .width(width)
                .height(height)
                .layers(1);
            let drawn = d
                .create_framebuffer(&frame, None)
                .inspect_err(|_| steps.iter().for_each(|&x| d.destroy_framebuffer(x, None)))?;
            Ok(Some(GlowTarget { drawn, small, steps }))
        }
    }

    /// A picture of that size to copy the target into and read.
    fn copy_of(&mut self, width: u32, height: u32) -> Result<(vk::Image, vk::ImageView)> {
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        let image = self.image(COLOR, Shape::Flat, [width, height], 1, vk::SampleCountFlags::TYPE_1, usage)?;
        Ok((image, self.view(image, Shape::Flat, COLOR, 1, false)?))
    }

    /// Names a picture of the target in a set.
    fn show(&self, picture: vk::ImageView, set: vk::DescriptorSet, binding: u32) {
        let image = [vk::DescriptorImageInfo::default()
            .image_view(picture)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(binding)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&image);
        // SAFETY: every run waits for its end, so the set is not in use.
        unsafe { self.gpu.device.update_descriptor_sets(&[write], &[]) };
    }

    /// The finished picture, and the memory it is copied to. The views stand in the pass's order.
    fn target_pictures(&mut self, width: u32, height: u32) -> Result<(vk::Image, Mapped, Option<vk::Image>)> {
        use vk::{ImageUsageFlags as U, MemoryPropertyFlags as M};
        let (size, one) = ([width, height], vk::SampleCountFlags::TYPE_1);
        let flat = |r: &mut Self, format, samples, usage| {
            // what is brought down is averaged as it is stored: in light one bright sample outweighs
            // the rest, and a highlight finer than a pixel would still jump
            let kept = if format == COLOR { PLAIN } else { format };
            let image = r.image(kept, Shape::Flat, size, 1, samples, usage)?;
            r.view(image, Shape::Flat, format, 1, false).map(|_| image)
        };
        let finished = U::COLOR_ATTACHMENT | U::TRANSFER_SRC;
        let mut picture = flat(self, COLOR, self.samples, finished)?;
        flat(self, DEPTH, self.samples, U::DEPTH_STENCIL_ATTACHMENT)?;
        if self.samples != one {
            picture = flat(self, COLOR, one, finished)?;
        }
        let small = [width / self.finer, height / self.finer];
        let shown = match self.finer {
            1 => None,
            _ => Some(self.image(PLAIN, Shape::Flat, small, 1, one, U::TRANSFER_DST | U::TRANSFER_SRC)?),
        };
        let host = M::HOST_VISIBLE | M::HOST_COHERENT;
        let pixels = Mapped::new(
            &self.gpu,
            u64::from(small[0]) * u64::from(small[1]) * 4,
            vk::BufferUsageFlags::TRANSFER_DST,
            // reading back memory the CPU does not cache is many times slower
            &[host | M::HOST_CACHED, host],
        )?;
        Ok((picture, pixels, shown))
    }

    fn make_descriptor_pool(&mut self, draws: &[&[Draw]]) -> Result<()> {
        let mut counts: BTreeMap<i32, u32> = BTreeMap::new();
        for b in draws.iter().copied().flatten().flat_map(|d| &d.bindings) {
            *counts.entry(kind(&b.resource).as_raw()).or_default() += 1;
        }
        let sets: u32 = draws.iter().copied().flatten().map(set_count).sum();
        if sets == 0 {
            return Ok(());
        }
        let sizes: Vec<_> = counts
            .into_iter()
            .map(|(t, n)| vk::DescriptorPoolSize { ty: vk::DescriptorType::from_raw(t), descriptor_count: n })
            .collect();
        let info = vk::DescriptorPoolCreateInfo::default().max_sets(sets).pool_sizes(&sizes);
        // SAFETY: plain values; Drop frees the pool.
        self.descriptors = unsafe { self.gpu.device.create_descriptor_pool(&info, None) }?;
        Ok(())
    }

    fn place(&self, buffer: usize) -> Result<(u64, usize)> {
        self.places.get(buffer).copied().ok_or_else(|| Error::Scene(format!("no buffer {buffer}")))
    }

    /// `dark` is the pass of the light's picture for what is drawn into it.
    fn ready(&mut self, scene: &Scene, draw: &Draw, dark: Option<vk::RenderPass>) -> Result<ReadyDraw> {
        let (index, size) = self.place(draw.index_buffer)?;
        let index_type = if draw.index_width == 4 { vk::IndexType::UINT32 } else { vk::IndexType::UINT16 };
        if size < draw.index_count as usize * draw.index_width as usize {
            return scene_error("the indices run past their buffer");
        }
        let streams =
            draw.streams.iter().map(|s| Ok((s.binding, self.place(s.buffer)?.0))).collect::<Result<Vec<_>>>()?;
        let mut layouts = Vec::new();
        for set in 0..set_count(draw) {
            let slots: Vec<_> = draw
                .bindings
                .iter()
                .filter(|b| b.set == set)
                .map(|b| {
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(b.binding)
                        .descriptor_type(kind(&b.resource))
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
                })
                .collect();
            let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&slots);
            // SAFETY: kept in the list Drop frees.
            let layout = unsafe { self.gpu.device.create_descriptor_set_layout(&info, None) }?;
            self.set_layouts.push(layout);
            layouts.push(layout);
        }
        let mut sets = Vec::new();
        if !layouts.is_empty() {
            let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.descriptors).set_layouts(&layouts);
            // SAFETY: the pool was sized for every draw of the scene.
            sets = unsafe { self.gpu.device.allocate_descriptor_sets(&info) }?;
        }
        for b in &draw.bindings {
            self.bind(scene, sets[b.set as usize], b)?;
        }
        let key = PipelineKey::of(draw, dark.is_some());
        let (layout, pipeline) = match self.pipelines.iter().find(|p| p.0 == key) {
            Some(&(_, layout, pipeline)) => (layout, pipeline),
            None => {
                let (layout, pipeline) = self.pipeline(scene, draw, &layouts, dark)?;
                self.pipelines.push((key, layout, pipeline));
                (layout, pipeline)
            }
        };
        Ok(ReadyDraw {
            pipeline,
            layout,
            sets,
            streams,
            index,
            index_type,
            index_count: draw.index_count,
            instances: draw.instances,
            viewport: draw.state.viewport,
            looks_behind: looks_behind(draw),
            transparent: draw.state.blend.is_some(),
            glow: draw.glow,
        })
    }

    fn bind(&mut self, scene: &Scene, set: vk::DescriptorSet, b: &Binding) -> Result<()> {
        let mut buffer = [vk::DescriptorBufferInfo::default()];
        let mut image = [vk::DescriptorImageInfo::default()];
        let write =
            vk::WriteDescriptorSet::default().dst_set(set).dst_binding(b.binding).descriptor_type(kind(&b.resource));
        let write = match b.resource {
            Resource::Uniform(i) | Resource::Storage(i) => {
                let (at, size) = self.place(i)?;
                // rounded up to whole vectors; `ALIGN` left the room
                let range = (size.max(1) as u64).next_multiple_of(16);
                buffer[0] = vk::DescriptorBufferInfo { buffer: self.data.buffer, offset: at, range };
                write.buffer_info(&buffer)
            }
            Resource::Image { image: i, format, opaque } => {
                let Some(picture) = scene.images.get(i) else { return scene_error(format!("no picture {i}")) };
                // pictures were loaded first, so they sit at the same places
                let view = self.view(self.images[i], picture.shape, format, picture.mips.len() as u32, opaque)?;
                image[0] = vk::DescriptorImageInfo::default()
                    .image_view(view)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
                write.image_info(&image)
            }
            Resource::Sampler(i) => {
                let Some(&s) = self.samplers.get(i) else { return scene_error(format!("no sampler {i}")) };
                image[0] = vk::DescriptorImageInfo::default().sampler(s);
                write.image_info(&image)
            }
            Resource::Behind => {
                self.behind.push((set, b.binding));
                self.show(self.target.behind.1, set, b.binding);
                return Ok(());
            }
            Resource::Solid => {
                self.solid.iter_mut().for_each(|s| s.seen.push((set, b.binding)));
                self.show(self.target.solid.1, set, b.binding);
                return Ok(());
            }
        };
        // SAFETY: the set is not in use: nothing has been drawn yet.
        unsafe { self.gpu.device.update_descriptor_sets(&[write], &[]) };
        Ok(())
    }

    fn pipeline(
        &self,
        scene: &Scene,
        draw: &Draw,
        sets: &[vk::DescriptorSetLayout],
        dark: Option<vk::RenderPass>,
    ) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
        let shader = |i: usize| scene.shaders.get(i).ok_or_else(|| Error::Scene(format!("no shader {i}")));
        let (vs, ps) = (shader(draw.vertex_shader)?, shader(draw.pixel_shader)?);
        let entry = |s: &Shader| CString::new(s.entry.as_str()).map_err(|_| Error::Scene("a bad entry point".into()));
        let (vs_entry, ps_entry) = (entry(vs)?, entry(ps)?);
        let d = &self.gpu.device;
        // SAFETY: the create infos point at locals that outlive the calls; what fails is freed here,
        // what is returned is freed by Drop.
        unsafe {
            let layout = d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(sets), None)?;
            let module =
                |s: &Shader| d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&s.spirv), None);
            let (v, p) = (module(vs), module(ps));
            let made = match (v, p) {
                (Ok(v), Ok(p)) => {
                    let stage = vk::PipelineShaderStageCreateInfo::default();
                    let stages = [
                        stage.stage(vk::ShaderStageFlags::VERTEX).module(v).name(&vs_entry),
                        stage.stage(vk::ShaderStageFlags::FRAGMENT).module(p).name(&ps_entry),
                    ];
                    // only a shader that leaves pixels out has a say in how far things are
                    let used = if dark.is_some() && !discards(&ps.spirv) { &stages[..1] } else { &stages[..] };
                    self.graphics(draw, layout, used, dark)
                }
                (Err(e), _) | (_, Err(e)) => Err(e),
            };
            for m in [v, p].into_iter().flatten() {
                d.destroy_shader_module(m, None);
            }
            match made {
                Ok(p) => Ok((layout, p)),
                Err(e) => {
                    d.destroy_pipeline_layout(layout, None);
                    Err(e.into())
                }
            }
        }
    }

    /// SAFETY: `layout` and the modules in `stages` are live.
    unsafe fn graphics(
        &self,
        draw: &Draw,
        layout: vk::PipelineLayout,
        stages: &[vk::PipelineShaderStageCreateInfo],
        dark: Option<vk::RenderPass>,
    ) -> std::result::Result<vk::Pipeline, vk::Result> {
        let streams: Vec<_> = draw
            .streams
            .iter()
            .map(|s| vk::VertexInputBindingDescription {
                binding: s.binding,
                stride: s.stride,
                input_rate: if s.per_instance { vk::VertexInputRate::INSTANCE } else { vk::VertexInputRate::VERTEX },
            })
            .collect();
        let attributes: Vec<_> = draw
            .attributes
            .iter()
            .map(|a| vk::VertexInputAttributeDescription {
                location: a.location,
                binding: a.binding,
                format: a.format,
                offset: a.offset,
            })
            .collect();
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&streams)
            .vertex_attribute_descriptions(&attributes);
        let assembly =
            vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .cull_mode(if draw.state.cull_back { vk::CullModeFlags::BACK } else { vk::CullModeFlags::NONE })
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(draw.state.depth_bias != [0.0; 2])
            .depth_bias_constant_factor(draw.state.depth_bias[0])
            .depth_bias_slope_factor(draw.state.depth_bias[1])
            .line_width(1.0);
        let samples = if dark.is_some() { vk::SampleCountFlags::TYPE_1 } else { self.samples };
        let samples = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(samples);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(draw.state.depth_test)
            .depth_write_enable(draw.state.depth_write)
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let mut target =
            vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA);
        if let Some(b) = draw.state.blend {
            target = target
                .blend_enable(true)
                .color_blend_op(b.op)
                .alpha_blend_op(b.op)
                .src_color_blend_factor(b.color[0])
                .dst_color_blend_factor(b.color[1])
                .src_alpha_blend_factor(b.alpha[0])
                .dst_alpha_blend_factor(b.alpha[1]);
        }
        let targets = [target];
        let targets = if dark.is_some() { &[][..] } else { &targets[..] };
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(targets);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(layout)
            .render_pass(dark.unwrap_or(self.pass));
        match self.gpu.device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) {
            Ok(p) => Ok(p[0]),
            Err((_, e)) => Err(e),
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let d = &self.gpu.device;
        // SAFETY: every run waits for its end, so nothing here is in use; null handles are allowed.
        unsafe {
            if let Some(occ) = &self.occlusion {
                occ.free(&self.gpu);
            }
            if let Some(s) = &self.shadows {
                d.destroy_framebuffer(s.framebuffer, None);
                d.destroy_render_pass(s.pass, None);
            }
            if let Some(solid) = &self.solid {
                d.destroy_render_pass(solid.pass, None);
            }
            if let Some((pass, blur)) = &self.glow {
                d.destroy_render_pass(*pass, None);
                blur.free(d);
            }
            for (_, layout, pipeline) in &self.pipelines {
                d.destroy_pipeline(*pipeline, None);
                d.destroy_pipeline_layout(*layout, None);
            }
            d.destroy_descriptor_pool(self.descriptors, None);
            self.set_layouts.iter().for_each(|&x| d.destroy_descriptor_set_layout(x, None));
            self.target.free(&self.gpu);
            d.destroy_render_pass(self.pass, None);
            d.destroy_render_pass(self.onward, None);
            self.samplers.iter().for_each(|&x| d.destroy_sampler(x, None));
            self.views.iter().for_each(|&x| d.destroy_image_view(x, None));
            self.images.iter().for_each(|&x| d.destroy_image(x, None));
            self.memory.iter().for_each(|&(m, s)| self.gpu.free(m, s));
            self.data.free(&self.gpu);
            d.free_command_buffers(self.gpu.pool, &[self.cmd]);
        }
    }
}

fn looks_behind(draw: &Draw) -> bool {
    draw.bindings.iter().any(|b| b.resource == Resource::Behind)
}

fn set_count(draw: &Draw) -> u32 {
    draw.bindings.iter().map(|b| b.set + 1).max().unwrap_or(0)
}

fn kind(r: &Resource) -> vk::DescriptorType {
    match r {
        Resource::Uniform(_) => vk::DescriptorType::UNIFORM_BUFFER,
        Resource::Storage(_) => vk::DescriptorType::STORAGE_BUFFER,
        Resource::Image { .. } | Resource::Behind | Resource::Solid => vk::DescriptorType::SAMPLED_IMAGE,
        Resource::Sampler(_) => vk::DescriptorType::SAMPLER,
    }
}

/// Bytes in one mip of that size, None for a format nothing has needed yet.
fn level_size(format: vk::Format, w: u32, h: u32) -> Option<usize> {
    use vk::Format as F;
    let (w, h) = (w as usize, h as usize);
    let blocks = w.div_ceil(4) * h.div_ceil(4);
    Some(match format {
        F::BC1_RGBA_UNORM_BLOCK | F::BC1_RGBA_SRGB_BLOCK => blocks * 8,
        F::BC4_UNORM_BLOCK => blocks * 8,
        F::BC5_UNORM_BLOCK | F::BC6H_UFLOAT_BLOCK | F::BC6H_SFLOAT_BLOCK => blocks * 16,
        F::R8_UNORM => w * h,
        F::B8G8R8A8_UNORM | F::B8G8R8A8_SRGB => w * h * 4,
        F::R32G32B32A32_SFLOAT => w * h * 16,
        F::BC3_UNORM_BLOCK | F::BC3_SRGB_BLOCK | F::BC7_UNORM_BLOCK | F::BC7_SRGB_BLOCK => blocks * 16,
        F::R8G8B8A8_UNORM | F::R8G8B8A8_SRGB | F::D32_SFLOAT => w * h * 4,
        F::R16G16B16A16_SFLOAT | F::R16G16B16A16_UNORM => w * h * 8,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Blend, Stream};
    use crate::spirv::Interface;

    #[test]
    fn a_block_picture_is_never_smaller_than_a_block() {
        assert_eq!(level_size(vk::Format::BC1_RGBA_SRGB_BLOCK, 1, 1), Some(8));
        assert_eq!(level_size(vk::Format::BC3_SRGB_BLOCK, 8, 4), Some(32));
        assert_eq!(level_size(vk::Format::R5G6B5_UNORM_PACK16, 8, 4), None);
    }

    #[test]
    fn occlusion_share_handles_precise_imprecise_and_zero_total() {
        assert_eq!(occlusion_share(0, 0, true), 0.0);
        assert_eq!(occlusion_share(0, 100, true), 0.0);
        assert!((occlusion_share(50, 100, true) - 0.5).abs() < 1e-9);
        assert_eq!(occlusion_share(100, 100, true), 1.0);
        assert_eq!(occlusion_share(120, 100, true), 1.0);
        // without occlusionQueryPrecise, non-zero visible means whole
        assert_eq!(occlusion_share(0, 0, false), 0.0);
        assert_eq!(occlusion_share(0, 100, false), 0.0);
        assert_eq!(occlusion_share(1, 100, false), 1.0);
        assert_eq!(occlusion_share(50, 100, false), 1.0);
    }

    #[test]
    fn proxy_shaders_have_expected_spirv_interface() {
        let words = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect::<Vec<_>>();
        let vs = Interface::read(&words(include_bytes!("shaders/proxy.vert.spv")));
        let ps = Interface::read(&words(include_bytes!("shaders/proxy.frag.spv")));
        assert_eq!(vs, Interface { entry: "main".into(), inputs: vec![0], pictures: vec![] });
        assert_eq!(ps, Interface { entry: "main".into(), inputs: vec![], pictures: vec![] });
    }

    #[test]
    fn occlusion_queries_run_after_opaque_before_transparent_and_measure_shares() {
        let Ok(gpu) = Gpu::open() else { return };
        let gpu = Arc::new(gpu);
        let words = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect::<Vec<_>>();
        let cam = Camera { position: [600.0, 0.0, 0.0], angles: [0.0, 180.0, 0.0], fov: 30.0, far: 2000.0 };
        let (w, h) = (128u32, 128u32);
        let viewport = [0.0, 0.0, w as f32, h as f32];
        let plane = cam.proxy_quad(viewport, [0.0, 0.0, 0.0], 10.0)[0];
        let z_block = plane[2] / plane[3];
        let quad = |x0: f32, x1: f32, y0: f32, y1: f32, z: f32| -> Vec<u8> {
            [[x0, y0, z, 1.0], [x1, y0, z, 1.0], [x0, y1, z, 1.0], [x1, y1, z, 1.0]]
                .into_iter()
                .flatten()
                .flat_map(f32::to_le_bytes)
                .collect()
        };
        let indices: Vec<u8> = [0u16, 1, 2, 2, 1, 3].into_iter().flat_map(u16::to_le_bytes).collect();
        let draw_quad = |vb: usize, blend: Option<Blend>| Draw {
            vertex_shader: 0,
            pixel_shader: 1,
            streams: vec![Stream { binding: 0, buffer: vb, stride: 16, per_instance: false }],
            attributes: vec![Attribute { location: 0, binding: 0, format: vk::Format::R32G32B32A32_SFLOAT, offset: 0 }],
            index_buffer: 2,
            index_width: 2,
            index_count: 6,
            instances: 1,
            bindings: vec![],
            state: State { viewport, cull_back: false, depth_test: true, depth_write: true, depth_bias: [0.0; 2], blend },
            glow: false,
        };
        let blend = Blend {
            op: vk::BlendOp::ADD,
            color: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
            alpha: [vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA],
        };
        let scene = Scene {
            width: w,
            height: h,
            // buffer 0: opaque top-right blocker (x in [0,1], y in [-1,0]); buffer 1: transparent nearer full screen
            buffers: vec![quad(0.0, 1.0, -1.0, 0.0, z_block), quad(-1.0, 1.0, -1.0, 1.0, 0.1), indices],
            images: vec![],
            samplers: vec![],
            shaders: vec![
                Shader { spirv: words(include_bytes!("shaders/proxy.vert.spv")), entry: "main".into() },
                Shader { spirv: words(include_bytes!("shaders/proxy.frag.spv")), entry: "main".into() },
            ],
            draws: vec![draw_quad(0, None), draw_quad(1, Some(blend))],
            shadow: None,
        };
        let probes = [
            Probe { center: [50.0, 40.0, 40.0], radius: 15.0 },   // in front of top-right blocker
            Probe { center: [-50.0, 40.0, 40.0], radius: 15.0 },  // hidden behind top-right blocker (+Y right, +Z top)
            Probe { center: [-50.0, 40.0, -40.0], radius: 15.0 }, // below blocker (-Z bottom): still visible
            Probe { center: [-50.0, 0.0, 40.0], radius: 15.0 },   // half hidden across x=0 edge in top half
            Probe { center: [0.0, 1000.0, 0.0], radius: 15.0 },   // off screen
            Probe { center: [700.0, 0.0, 0.0], radius: 15.0 },    // behind camera
        ];
        for samples in [1, 4] {
            let mut r = Renderer::new(gpu.clone(), &scene, samples).unwrap();
            // no probes: no occlusion pipeline or query pool created
            r.render().unwrap();
            assert!(r.occlusion.is_none());
            let (_, empty) = r.render_with_probes(&cam, viewport, &[]).unwrap();
            assert!(empty.is_empty() && r.occlusion.is_none());

            let (_, shares) = r.render_with_probes(&cam, viewport, &probes).unwrap();
            assert!(r.occlusion.is_some());
            assert_eq!(shares.len(), 6);
            // front and bottom probes stay visible even though the later transparent draw writes depth 0.1
            assert!(shares[0] > 0.99, "samples={samples}: front={}", shares[0]);
            assert_eq!(shares[1], 0.0, "samples={samples}: hidden={}", shares[1]);
            assert!(shares[2] > 0.99, "samples={samples}: bottom={}", shares[2]);
            if gpu.precise_occlusion {
                assert!((shares[3] - 0.5).abs() < 0.05, "samples={samples}: half={}", shares[3]);
            } else {
                assert_eq!(shares[3], 1.0, "samples={samples}: half imprecise={}", shares[3]);
            }
            assert_eq!(shares[4], 0.0, "samples={samples}: offscreen={}", shares[4]);
            assert_eq!(shares[5], 0.0, "samples={samples}: behind_cam={}", shares[5]);
            drop(r);
            assert_eq!(gpu.allocations(), (0, 0), "samples={samples}: GPU memory leaked");
        }
    }
}
