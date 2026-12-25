//! SPEC-M04 T-M04-08 — bounded A04 GPU pass. One padded tile per submission.

use wgpu::util::DeviceExt;

pub const MASK_REFINE_WGSL: &str = include_str!("../../shaders/mask/mask_refine.wgsl");

const MAX_SOURCE_SIDE: u32 = 8192; // LRMK limit.
const MAX_PADDED_SIDE: u32 = 1536; // A 1024 tile has room for its halo.
const MAX_WORKING_BYTES: u64 = 200_000_000;

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaskRefineParams {
    pub source_size: [u32; 2],
    pub padded_size: [u32; 2],
    pub out_offset: [u32; 2],
    pub out_size: [u32; 2],
    pub radius: u32,
    pub spatial_exp: f32,
    pub row_words: u32,
    #[allow(clippy::pub_underscore_fields)] // matches WGSL
    pub _pad: u32,
}

#[derive(Clone, Copy)]
pub struct MaskRefineInput<'a> {
    /// The selected R8 plane or box mip, tightly packed.
    pub source: &'a [u8],
    pub source_size: [u32; 2],
    /// Absolute render pixels (including halo) mapped to the selected mip's pixel coordinates.
    /// Coordinates outside the plane use [-1, -1].
    pub positions: &'a [[f32; 2]],
    pub guide: &'a [[f32; 3]],
    pub padded_size: [u32; 2],
    pub out_offset: [u32; 2],
    pub out_size: [u32; 2],
    /// Spatial sigma in destination pixels. Zero selects bilinear sampling alone.
    pub sigma_s: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum MaskRefineError {
    #[error("invalid mask refinement input")]
    InvalidInput,
    #[error("mask refinement tile exceeds the GPU working-set limit")]
    TileTooLarge,
}

impl MaskRefineInput<'_> {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn params(&self) -> Result<MaskRefineParams, MaskRefineError> {
        if self.source_size.into_iter().any(|n| n > MAX_SOURCE_SIDE)
            || self.padded_size.into_iter().any(|n| n > MAX_PADDED_SIDE)
        {
            return Err(MaskRefineError::TileTooLarge);
        }
        let pixels = pixel_count(self.padded_size);
        if self.source_size.contains(&0)
            || self.out_size.contains(&0)
            || (0..2)
                .any(|i| self.out_size[i] > self.padded_size[i].saturating_sub(self.out_offset[i]))
            || self.source.len() as u64 != pixel_count(self.source_size)
            || self.positions.len() as u64 != pixels
            || !self.sigma_s.is_finite()
            || self.sigma_s < 0.0
            || (self.sigma_s > 0.0 && (self.sigma_s < 1.0 || self.guide.len() as u64 != pixels))
        {
            return Err(MaskRefineError::InvalidInput);
        }
        if MaskRefinePass::working_bytes(self.source_size, self.padded_size, self.out_size)
            > MAX_WORKING_BYTES
        {
            return Err(MaskRefineError::TileTooLarge);
        }
        let row_bytes = row_bytes(self.out_size[0]);
        let radius = (2.0 * self.sigma_s).ceil().min(MAX_PADDED_SIDE as f32) as u32;
        Ok(MaskRefineParams {
            source_size: self.source_size,
            padded_size: self.padded_size,
            out_offset: self.out_offset,
            out_size: self.out_size,
            radius,
            spatial_exp: if radius == 0 {
                0.0
            } else {
                -0.5 / self.sigma_s.powi(2)
            },
            row_words: row_bytes / 4,
            _pad: 0,
        })
    }
}

pub struct MaskRefinePass {
    resample: wgpu::ComputePipeline,
    refine: wgpu::ComputePipeline,
}

impl MaskRefinePass {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mask refine"),
            source: wgpu::ShaderSource::Wgsl(MASK_REFINE_WGSL.into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            resample: pipeline("resample"),
            refine: pipeline("refine_and_pack"),
        }
    }

    /// Upper bound on bytes for a tile, counting duplicate upload staging on discrete GPUs.
    /// Sizes are in pixels and must satisfy the pass's plane/tile limits.
    #[must_use]
    pub fn working_bytes(source: [u32; 2], padded: [u32; 2], output: [u32; 2]) -> u64 {
        let pixels = pixel_count(padded);
        let upload = pixel_count(source).next_multiple_of(4)
            + (8 + 12) * pixels
            + size_of::<MaskRefineParams>() as u64;
        let packed = u64::from(row_bytes(output[0])) * u64::from(output[1]);
        2 * upload + 4 * pixels + packed + pixel_count(output)
    }

    /// Record a single padded tile and return its R8 texture. Retire each tile's submission
    /// before staging the next one when operating under the per-pass memory budget.
    ///
    /// # Errors
    /// Returns an error for inconsistent/empty input or a tile exceeding the working-set limit.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: MaskRefineInput<'_>,
    ) -> Result<wgpu::Texture, MaskRefineError> {
        use wgpu::BufferUsages as Buffer;
        use wgpu::TextureUsages as Texture;

        let params = input.params()?;
        let pixels = pixel_count(input.padded_size);
        let row_bytes = params.row_words * 4;
        let upload = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let storage = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let uniform = upload("A04 params", bytemuck::bytes_of(&params), Buffer::UNIFORM);
        let source = upload("A04 source R8", input.source, Buffer::STORAGE);
        let positions = upload(
            "A04 mapped positions",
            bytemuck::cast_slice(input.positions),
            Buffer::STORAGE,
        );
        let guide: &[[f32; 3]] = if params.radius == 0 {
            &[[0.0; 3]]
        } else {
            input.guide
        };
        let guide = upload(
            "A04 neutral guide",
            bytemuck::cast_slice(guide),
            Buffer::STORAGE,
        );
        let alpha = storage("A04 resampled alpha", 4 * pixels, Buffer::STORAGE);
        let packed = storage(
            "A04 packed output",
            u64::from(row_bytes) * u64::from(input.out_size[1]),
            Buffer::STORAGE | Buffer::COPY_SRC,
        );
        dispatch(
            device,
            encoder,
            &self.resample,
            &[(0, &uniform), (1, &source), (2, &positions), (3, &alpha)],
            input.padded_size.map(|n| n.div_ceil(8)),
        );
        dispatch(
            device,
            encoder,
            &self.refine,
            &[(0, &uniform), (3, &alpha), (4, &guide), (5, &packed)],
            [
                input.out_size[0].div_ceil(32),
                input.out_size[1].div_ceil(8),
            ],
        );

        let size = wgpu::Extent3d {
            width: input.out_size[0],
            height: input.out_size[1],
            depth_or_array_layers: 1,
        };
        let output = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("A04 mask R8"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: Texture::COPY_DST | Texture::COPY_SRC | Texture::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &packed,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: None,
                },
            },
            output.as_image_copy(),
            size,
        );
        Ok(output)
    }
}

fn pixel_count([w, h]: [u32; 2]) -> u64 {
    u64::from(w) * u64::from(h)
}

fn row_bytes(w: u32) -> u32 {
    w.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

fn dispatch(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    buffers: &[(u32, &wgpu::Buffer)],
    [w, h]: [u32; 2],
) {
    let entries: Vec<_> = buffers
        .iter()
        .map(|&(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("A04 resources"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(w, h, 1);
}
