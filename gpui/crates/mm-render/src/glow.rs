//! What the game shows only as a glow: drawn apart from the picture, blurred both ways at a quarter
//! of the size, and added to it. The blur and the sum are of the numbers the pictures hold and not of
//! light, as in the game's `bloom_dota_cs`: in light the halo comes out half as strong. The game names
//! the steps `EffectsBloomOpaque`, `EffectsBloomTranslucent`, `Bloom: Blur X` and `Bloom: Blur Y`;
//! client.dll sets them up at a quarter of the picture's sides.

use crate::Gpu;
use ash::{vk, Device};

/// How much smaller the blurred picture is, in each side.
const SMALLER: u32 = 4;

/// The two steps after the glow itself is drawn; none of it depends on the picture's size.
pub(crate) struct Glow {
    sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    /// What each step reads: the glow as drawn, the glow blurred across.
    sets: [vk::DescriptorSet; 2],
    layout: vk::PipelineLayout,
    /// Blurs into the small picture; adds to the finished one.
    passes: [vk::RenderPass; 2],
    pipelines: [vk::Pipeline; 2],
}

/// The pictures of the glow, as large as the target asks for.
#[derive(Default, Clone, Copy)]
pub(crate) struct GlowTarget {
    pub drawn: vk::Framebuffer,
    pub small: [u32; 2],
    pub steps: [vk::Framebuffer; 2],
}

pub(crate) fn small(width: u32, height: u32) -> [u32; 2] {
    [width, height].map(|side| (side / SMALLER).max(1))
}

impl Glow {
    /// `color` is the format of all three pictures. The finished one comes and leaves ready to be copied.
    pub fn new(gpu: &Gpu, color: vk::Format) -> Result<Glow, vk::Result> {
        let mut glow = Glow {
            sampler: vk::Sampler::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            sets: Default::default(),
            layout: vk::PipelineLayout::null(),
            passes: Default::default(),
            pipelines: Default::default(),
        };
        // SAFETY: plain values, and what was made before a failure is freed here.
        unsafe { glow.fill(&gpu.device, color).inspect_err(|_| glow.free(&gpu.device))? };
        Ok(glow)
    }

    /// SAFETY: called once, on a `Glow` with nothing in it.
    unsafe fn fill(&mut self, d: &Device, color: vk::Format) -> Result<(), vk::Result> {
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(edge)
            .address_mode_v(edge);
        self.sampler = d.create_sampler(&sampler, None)?;
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots = [vk::DescriptorSetLayoutBinding::default()
            .descriptor_type(kind)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        self.set_layout =
            d.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&slots), None)?;
        let sizes = [vk::DescriptorPoolSize { ty: kind, descriptor_count: 2 }];
        self.pool =
            d.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(2).pool_sizes(&sizes), None)?;
        let layouts = [self.set_layout; 2];
        let sets = vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
        self.sets.copy_from_slice(&d.allocate_descriptor_sets(&sets)?);
        let way = [vk::PushConstantRange { stage_flags: vk::ShaderStageFlags::FRAGMENT, offset: 0, size: 8 }];
        let layout =
            vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts[..1]).push_constant_ranges(&way);
        self.layout = d.create_pipeline_layout(&layout, None)?;
        self.passes[0] = pass(d, color, false)?;
        self.passes[1] = pass(d, color, true)?;
        self.pipelines[0] = pipeline(d, self.layout, self.passes[0], false)?;
        self.pipelines[1] = pipeline(d, self.layout, self.passes[1], true)?;
        Ok(())
    }

    /// The frames of the two steps, over the small picture and the finished one, and what each reads.
    ///
    /// SAFETY: the views are live, and nothing drawn earlier is still in work.
    pub unsafe fn frames(
        &self,
        d: &Device,
        reads: [vk::ImageView; 2],
        into: [vk::ImageView; 2],
        sizes: [[u32; 2]; 2],
    ) -> Result<[vk::Framebuffer; 2], vk::Result> {
        for (set, view) in self.sets.into_iter().zip(reads) {
            let image = [vk::DescriptorImageInfo {
                sampler: self.sampler,
                image_view: view,
                image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            }];
            let write = vk::WriteDescriptorSet::default()
                .dst_set(set)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&image);
            d.update_descriptor_sets(&[write], &[]);
        }
        let frame = |n: usize| {
            let views = [into[n]];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(self.passes[n])
                .attachments(&views)
                .width(sizes[n][0])
                .height(sizes[n][1])
                .layers(1);
            d.create_framebuffer(&info, None)
        };
        let first = frame(0)?;
        Ok([first, frame(1).inspect_err(|_| d.destroy_framebuffer(first, None))?])
    }

    /// Blurs what was drawn into the glow's own picture and adds it to the finished one.
    ///
    /// SAFETY: `cmd` is recording outside a pass, and the frames of `target` are this glow's.
    pub unsafe fn record(&self, d: &Device, cmd: vk::CommandBuffer, target: &GlowTarget, whole: [u32; 2], finer: u32) {
        let small = target.small;
        // both ways the step is a pixel of the small picture, as in the game, and more of them where the
        // whole is drawn finer: the glow is as wide as before
        let step = finer.max(1) as f32;
        let ways = [[step / small[0] as f32, 0.0], [0.0, step / small[1] as f32]];
        for (n, size) in [small, whole].into_iter().enumerate() {
            let area = vk::Rect2D::default().extent(vk::Extent2D { width: size[0], height: size[1] });
            let begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.passes[n])
                .framebuffer(target.steps[n])
                .render_area(area);
            d.cmd_begin_render_pass(cmd, &begin, vk::SubpassContents::INLINE);
            let port =
                vk::Viewport { width: size[0] as f32, height: size[1] as f32, max_depth: 1.0, ..Default::default() };
            d.cmd_set_viewport(cmd, 0, &[port]);
            d.cmd_set_scissor(cmd, 0, &[area]);
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipelines[n]);
            let point = vk::PipelineBindPoint::GRAPHICS;
            d.cmd_bind_descriptor_sets(cmd, point, self.layout, 0, &[self.sets[n]], &[]);
            let [x, y] = ways[n].map(f32::to_le_bytes);
            let way = [x, y].concat();
            d.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::FRAGMENT, 0, &way);
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_render_pass(cmd);
        }
    }

    /// SAFETY: the GPU is done with it.
    pub unsafe fn free(&self, d: &Device) {
        self.pipelines.iter().for_each(|&x| d.destroy_pipeline(x, None));
        self.passes.iter().for_each(|&x| d.destroy_render_pass(x, None));
        d.destroy_pipeline_layout(self.layout, None);
        d.destroy_descriptor_pool(self.pool, None);
        d.destroy_descriptor_set_layout(self.set_layout, None);
        d.destroy_sampler(self.sampler, None);
    }
}

/// One picture and no depth. `over` adds to what is there and leaves it ready to be copied, the other
/// starts afresh and leaves its own to be read.
unsafe fn pass(d: &Device, color: vk::Format, over: bool) -> Result<vk::RenderPass, vk::Result> {
    use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
    let (load, begins, ends) = match over {
        true => (vk::AttachmentLoadOp::LOAD, L::TRANSFER_SRC_OPTIMAL, L::TRANSFER_SRC_OPTIMAL),
        false => (vk::AttachmentLoadOp::DONT_CARE, L::UNDEFINED, L::SHADER_READ_ONLY_OPTIMAL),
    };
    let attachments = [vk::AttachmentDescription::default()
        .format(color)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(load)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(begins)
        .final_layout(ends)];
    let into = [vk::AttachmentReference { attachment: 0, layout: L::COLOR_ATTACHMENT_OPTIMAL }];
    let subpasses = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&into)];
    // each step waits for the pictures of the one before, and what comes next waits for it
    let waits = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(S::COLOR_ATTACHMENT_OUTPUT | S::TRANSFER)
            .src_access_mask(A::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(S::FRAGMENT_SHADER | S::COLOR_ATTACHMENT_OUTPUT)
            .dst_access_mask(A::SHADER_READ | A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(S::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(A::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(S::FRAGMENT_SHADER | S::TRANSFER)
            .dst_access_mask(A::SHADER_READ | A::TRANSFER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(&subpasses).dependencies(&waits);
    d.create_render_pass(&info, None)
}

/// A triangle over the whole picture, put in its place or added to it.
unsafe fn pipeline(
    d: &Device,
    layout: vk::PipelineLayout,
    pass: vk::RenderPass,
    over: bool,
) -> Result<vk::Pipeline, vk::Result> {
    let words = |b: &[u8]| b.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect::<Vec<_>>();
    let (vertex, pixel) =
        (words(include_bytes!("shaders/glow.vert.spv")), words(include_bytes!("shaders/glow.frag.spv")));
    let vertex = d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vertex), None)?;
    let pixel = match d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&pixel), None) {
        Ok(p) => p,
        Err(e) => {
            d.destroy_shader_module(vertex, None);
            return Err(e);
        }
    };
    let stage = vk::PipelineShaderStageCreateInfo::default().name(c"main");
    let stages =
        [stage.stage(vk::ShaderStageFlags::VERTEX).module(vertex), stage.stage(vk::ShaderStageFlags::FRAGMENT).module(pixel)];
    let input = vk::PipelineVertexInputStateCreateInfo::default();
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    let raster = vk::PipelineRasterizationStateCreateInfo::default().line_width(1.0);
    let samples =
        vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
    // the glow lights what is under it and makes none of it more solid
    let targets = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(over)
        .src_color_blend_factor(vk::BlendFactor::ONE)
        .dst_color_blend_factor(vk::BlendFactor::ONE)
        .src_alpha_blend_factor(vk::BlendFactor::ZERO)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&targets);
    let dynamic = vk::PipelineDynamicStateCreateInfo::default()
        .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport)
        .rasterization_state(&raster)
        .multisample_state(&samples)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(layout)
        .render_pass(pass);
    let made = d.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
    d.destroy_shader_module(vertex, None);
    d.destroy_shader_module(pixel, None);
    made.map(|p| p[0]).map_err(|(_, e)| e)
}
