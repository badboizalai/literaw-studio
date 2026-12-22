//! N01 trên GPU (SPEC-P03 plan §3.1, §4): upload mosaic `R16Uint` + `n01_normalize.wgsl` →
//! tile `r32float`. Tham chiếu CPU: `literaw_core::nodes::demosaic::normalize::normalize_tile_cpu`.

const N01_WGSL: &str = concat!(
    include_str!("../../shaders/demosaic/common.wgsl"),
    include_str!("../../shaders/demosaic/n01_normalize.wgsl"),
);
const WG: u32 = 16;
/// `size_of::<DemosaicParams>()` (contract `demosaic_uniforms.wgsl`).
const PARAMS_SIZE: usize = 496;

#[derive(Debug, thiserror::Error)]
pub enum DemosaicGpuError {
    #[error("mosaic {len} px không khớp {width}×{height}")]
    BadSize { len: usize, width: u32, height: u32 },
    #[error("kích thước {width}×{height} bằng 0 hoặc vượt giới hạn texture {max} px")]
    Dimension { width: u32, height: u32, max: u32 },
    #[error("uniform DemosaicParams không hợp lệ (cỡ, chu kỳ CFA hoặc kích thước ảnh)")]
    Params,
}

fn check_dims(device: &wgpu::Device, width: u32, height: u32) -> Result<(), DemosaicGpuError> {
    let max = device.limits().max_texture_dimension_2d;
    if width == 0 || height == 0 || width > max || height > max {
        return Err(DemosaicGpuError::Dimension { width, height, max });
    }
    Ok(())
}

fn texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("n01"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Pipeline N01 đã biên dịch cho một `wgpu::Device`.
pub struct Normalize {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl Normalize {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("n01"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::R32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("n01"),
            source: wgpu::ShaderSource::Wgsl(N01_WGSL.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("n01"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("n01"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("normalize"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// Upload mosaic (stride = width) thành texture `R16Uint`; một lần cho mỗi ảnh.
    ///
    /// # Errors
    /// Kích thước 0 / vượt giới hạn texture, hoặc độ dài mosaic không khớp.
    pub fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mosaic: &[u16],
        (width, height): (u32, u32),
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        check_dims(device, width, height)?;
        if (width as usize).checked_mul(height as usize) != Some(mosaic.len()) {
            return Err(DemosaicGpuError::BadSize {
                len: mosaic.len(),
                width,
                height,
            });
        }
        let tex = texture(
            device,
            (width, height),
            wgpu::TextureFormat::R16Uint,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(mosaic),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 2),
                rows_per_image: None,
            },
            tex.size(),
        );
        Ok(tex)
    }

    /// Ghi pass N01 cho một tile vào `enc`; trả texture `r32float` cỡ `tile_size`.
    ///
    /// `params` là `DemosaicParams` (literaw-core; crate này không phụ thuộc core được).
    ///
    /// # Errors
    /// Uniform sai cỡ / chu kỳ CFA / `image_size` khác mosaic, hoặc tile vượt giới hạn texture.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        mosaic: &wgpu::Texture,
        params: &P,
    ) -> Result<wgpu::Texture, DemosaicGpuError> {
        use wgpu::util::DeviceExt;
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(DemosaicGpuError::Params);
        }
        // Offset trong uniform: tile_size 8, image_size 16, cfa_period 40.
        let word = |offset: usize| bytemuck::pod_read_unaligned::<u32>(&bytes[offset..offset + 4]);
        let (tile_w, tile_h) = (word(8), word(12));
        if (word(16), word(20)) != (mosaic.width(), mosaic.height()) || !matches!(word(40), 2 | 6) {
            return Err(DemosaicGpuError::Params);
        }
        check_dims(device, tile_w, tile_h)?;
        let out = texture(
            device,
            (tile_w, tile_h),
            wgpu::TextureFormat::R32Float,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("n01 uniform"),
            contents: bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (src, dst) = (view(mosaic), view(&out));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("n01"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&src),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&dst),
                },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(tile_w.div_ceil(WG), tile_h.div_ceil(WG), 1);
        drop(pass);
        Ok(out)
    }
}
