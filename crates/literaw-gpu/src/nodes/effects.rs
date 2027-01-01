//! GPU N16 pass. The shared Develop executor resolves V and the grain footprint.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use literaw_color::curvespace::perceptual_luma_inv;
use literaw_color::drt::{DRT_V1, gpu_params};
use wgpu::util::DeviceExt;

pub const EFFECTS_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/transfer.wgsl"),
    include_str!("../../shaders/color/curve.wgsl"),
    include_str!("../../shaders/effects/grain.wgsl"),
    include_str!("../../shaders/effects/vignette.wgsl"),
    include_str!("../../shaders/effects/apply.wgsl"),
);
const WG: u32 = 16;

/// Resolved grain parameters from the CHG-0101 grain kernel.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct GrainUniform {
    pub seed: u32,
    pub sample_count: u32,
    pub frequency: f32,
    pub amplitude: f32,
    pub octave_weights: [f32; 3],
    pub sample_step: f32,
    pub sample_weights: [f32; 2],
    pub padding: [u32; 2],
}

/// N16 uniform, 96 bytes. The mask retains SPEC-L03's vignette and grain bits.
#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct EffectsUniform {
    pub grain: GrainUniform,
    pub view_size_px: [f32; 2],
    pub vignette_s: [f32; 2],
    pub vignette_shape: [f32; 4],
    pub vignette_h: f32,
    pub enable_mask: u32,
    /// L0 grid cells per pixel of the current source level.
    pub grid_scale: [f32; 2],
}

#[derive(Clone)]
pub struct EffectsStage {
    pub uniform: EffectsUniform,
    /// Row-major 129 × 129 S → V map in L0 pixels, with finite entries.
    pub grid: Arc<[[f32; 2]]>,
}

pub(crate) struct EffectsGpu {
    pipeline: wgpu::ComputePipeline,
    drt: wgpu::Buffer,
}

impl EffectsGpu {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("N16 effects"),
            source: wgpu::ShaderSource::Wgsl(EFFECTS_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("N16 effects"),
            layout: None,
            module: &module,
            entry_point: Some("apply_effects"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let params = gpu_params(&DRT_V1);
        let mut drt = [0.0; 36];
        drt[..32].copy_from_slice(&params);
        drt[32..34].copy_from_slice(&[params[29], perceptual_luma_inv(&DRT_V1, 1.0)]);
        let drt = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 DRT"),
            contents: bytemuck::cast_slice(&drt),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        Self { pipeline, drt }
    }

    pub(crate) fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        stage: &EffectsStage,
    ) -> (wgpu::Texture, wgpu::Buffer) {
        let size = source.size();
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("N16 output"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let upload = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let uniform = upload(
            "N16 uniform",
            bytemuck::bytes_of(&stage.uniform),
            wgpu::BufferUsages::UNIFORM,
        );
        let grid = upload(
            "N16 view grid",
            bytemuck::cast_slice(&stage.grid),
            wgpu::BufferUsages::STORAGE,
        );
        let non_finite = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("N16 non-finite count"),
            size: 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let [src, dst] =
            [source, &target].map(|tex| tex.create_view(&wgpu::TextureViewDescriptor::default()));
        let entries = [
            uniform.as_entire_binding(),
            self.drt.as_entire_binding(),
            grid.as_entire_binding(),
            wgpu::BindingResource::TextureView(&src),
            wgpu::BindingResource::TextureView(&dst),
            non_finite.as_entire_binding(),
        ];
        let entries: Vec<_> = entries
            .into_iter()
            .zip(0..)
            .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("N16 effects"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.width.div_ceil(WG), size.height.div_ceil(WG), 1);
        drop(pass);
        (target, non_finite)
    }
}
