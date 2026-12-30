//! SPEC-R03 application passes. The caller prepares normalized fields and ROI statistics
//! for each layer input, then schedules redness, even, and tone in N15 layer order.

use literaw_color::drt::{DRT_V1, gpu_params};
use wgpu::util::DeviceExt;
use wgpu::{Buffer, CommandEncoder, ComputePipeline, Device};

pub const REDNESS_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/skin.wgsl"),
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/redness.wgsl"),
);
pub const EVEN_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/skin.wgsl"),
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/even.wgsl"),
);
pub const TONE_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/skin.wgsl"),
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/retouch/tone.wgsl"),
);

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ChromaSample {
    /// Normalized fine band for even, chosen red detail for redness.
    pub fine: [f32; 2],
    /// Normalized coarse band for even, clean baseline for redness.
    pub coarse: [f32; 2],
    pub flush: f32,
    pub face_alpha: f32,
    /// Trusted body-match alpha after face exclusion and distance falloff.
    pub body_alpha: f32,
    /// 1 where both normalized bands have support, 0 elsewhere.
    pub valid: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RednessUniforms {
    pub size: [u32; 2],
    pub amount: f32,
    pub opacity: f32,
    pub sigma_a: f32,
    pub keep_flush: f32,
    pub pad: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct EvenUniforms {
    pub size: [u32; 2],
    pub amount: f32,
    pub opacity: f32,
    pub reference: [f32; 2],
    pub keep_flush: f32,
    pub pad: f32,
    /// Neck-to-face shift in Oklab, including Body Match strength and the ±0.04 L clamp.
    /// Use zero without a trusted neck reference. The fourth component is padding.
    pub body_shift: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ToneUniforms {
    pub size: [u32; 2],
    /// Measured effective Amount, including layer opacity, supplied by the ROI solve.
    pub amount: f32,
    pub q90_l: f32,
    /// Locked preset row: ΔL×100, Δh in degrees, chroma factor, highlight softening.
    pub preset: [f32; 4],
    pub max_dh_ab: f32,
    pub min_c_ratio: f32,
    pub max_c_ratio: f32,
    pub c_floor_ok: f32,
}

/// Each storage buffer covers the same nonempty rectangle, in row-major order.
/// Amounts, opacity, keep-flush and mask alphas are normalized to [0, 1].
#[derive(Clone, Copy)]
pub struct LayerInputs<'a> {
    /// Current layer input, linear Rec.2020 RGBA f32.
    pub rgba: &'a Buffer,
    /// Original N15 input on the same grid, for the P08 weight.
    pub n15_input: &'a Buffer,
    /// ChromaSample for redness/even, resolved skin alpha f32 for tone.
    pub samples: &'a Buffer,
}

pub struct RetouchTone {
    redness: ComputePipeline,
    even: ComputePipeline,
    tone: ComputePipeline,
    drt: Buffer,
}

impl RetouchTone {
    #[must_use]
    pub fn new(device: &Device) -> Self {
        let pipeline = |label, source: &'static str| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            redness: pipeline("R03 skin redness", REDNESS_WGSL),
            even: pipeline("R03 skin even", EVEN_WGSL),
            tone: pipeline("R03 skin tone", TONE_WGSL),
            drt: uniform(device, &gpu_params(&DRT_V1)),
        }
    }

    #[must_use]
    pub fn redness(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: LayerInputs<'_>,
        params: RednessUniforms,
    ) -> Buffer {
        if params.amount * params.opacity == 0.0 {
            return input.rgba.clone();
        }
        self.dispatch(device, encoder, &self.redness, input, params.size, &params)
    }

    #[must_use]
    pub fn even(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: LayerInputs<'_>,
        params: EvenUniforms,
    ) -> Buffer {
        if params.opacity == 0.0
            || (params.amount == 0.0 && params.body_shift[..3].iter().all(|&v| v == 0.0))
        {
            return input.rgba.clone();
        }
        self.dispatch(device, encoder, &self.even, input, params.size, &params)
    }

    #[must_use]
    pub fn tone(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: LayerInputs<'_>,
        params: ToneUniforms,
    ) -> Buffer {
        #[allow(clippy::float_cmp)] // The locked keep row is an exact identity.
        let keep = params.preset == [0.0, 0.0, 1.0, 0.0];
        if params.amount == 0.0 || keep {
            return input.rgba.clone();
        }
        self.dispatch(device, encoder, &self.tone, input, params.size, &params)
    }

    fn dispatch(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        pipeline: &ComputePipeline,
        input: LayerInputs<'_>,
        [width, height]: [u32; 2],
        params: &impl bytemuck::Pod,
    ) -> Buffer {
        let params = uniform(device, params);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R03 output"),
            size: u64::from(width) * u64::from(height) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let entries = [
            (0, &params),
            (1, &self.drt),
            (2, input.rgba),
            (3, input.n15_input),
            (4, input.samples),
            (5, &output),
        ]
        .map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        output
    }
}

fn uniform(device: &Device, data: &impl bytemuck::Pod) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("R03 uniforms"),
        contents: bytemuck::bytes_of(data),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}
