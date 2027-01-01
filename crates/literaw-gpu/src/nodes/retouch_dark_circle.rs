//! SPEC-R02 `dark_circle` pass. The caller samples the canonical low bands and masks for
//! the tile, and schedules the pass in N15 after `blemish`.

use wgpu::util::DeviceExt;
use wgpu::{Buffer, CommandEncoder, ComputePipeline, Device};

pub const DARK_CIRCLE_WGSL: &str = concat!(
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/dark_circle.wgsl"),
);

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DarkCircleUniforms {
    pub size: [u32; 2],
    /// Amount and layer opacity in [0, 1].
    pub amount: f32,
    pub opacity: f32,
    /// Cheek `(B1, a, b)` for the left and right eye. The fourth component is padding.
    pub references: [[f32; 4]; 2],
}

/// Independent of amount and opacity, so a slider drag can reuse the buffer.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DarkCircleSample {
    /// `(B1, a_low, b_low)` of the layer input.
    pub low: [f32; 3],
    /// Left and right under-eye masks inside the face skin.
    pub alpha: [f32; 2],
    pub pad: [f32; 3],
}

pub struct RetouchDarkCircle {
    pipeline: ComputePipeline,
}

impl RetouchDarkCircle {
    #[must_use]
    pub fn new(device: &Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("R02 dark circle"),
            source: wgpu::ShaderSource::Wgsl(DARK_CIRCLE_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("R02 dark circle"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pipeline }
    }

    /// `rgba` is the layer input in linear Rec.2020 RGBA f32 and `samples` holds
    /// [`DarkCircleSample`], both row-major over the same nonempty rectangle.
    /// Pixels without a masked change are copied bit for bit.
    #[must_use]
    pub fn encode(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        rgba: &Buffer,
        samples: &Buffer,
        params: DarkCircleUniforms,
    ) -> Buffer {
        if params.amount * params.opacity == 0.0 {
            return rgba.clone();
        }
        let [width, height] = params.size;
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("R02 dark circle uniforms"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R02 dark circle output"),
            size: u64::from(width) * u64::from(height) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let entries =
            [(0, &uniforms), (1, rgba), (2, samples), (3, &output)].map(|(binding, buffer)| {
                wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }
            });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        output
    }
}
