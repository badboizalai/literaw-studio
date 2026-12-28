//! N14 pointwise WGSL dispatch. Heavy local adjustments run through the CPU reference.

use wgpu::util::DeviceExt;

const WGSL: &str = concat!(
    include_str!("../../shaders/tone/common.wgsl"),
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/local/n14_local.wgsl"),
);
const PARAM_SIZE: usize = 192;
const MAX_LAYERS: usize = 32;
const WORKGROUP: u32 = 16;

#[derive(Debug, thiserror::Error)]
pub enum LocalGpuError {
    #[error("N14 needs a single-sample 2D RGBA32Float source texture with texture binding usage")]
    Texture,
    #[error(
        "N14 needs at most {MAX_LAYERS} layers with {PARAM_SIZE}-byte parameters and matching alpha planes"
    )]
    Layers,
    #[error("N14 alpha planes exceed the storage binding limit")]
    StorageLimit,
}

pub struct LocalPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl LocalPass {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let storage = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("n14_local"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                entry(2, storage),
                entry(3, storage),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("n14_local"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("n14_local"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("n14_local"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("n14_local"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// Record an N14 dispatch. Each layer has one aligned alpha plane in row-major order.
    /// The caller submits the encoder. An empty stack returns the source texture.
    ///
    /// # Errors
    /// Incompatible source texture, layer layout or device storage limit.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        layers: &[(P, &[f32])],
    ) -> Result<wgpu::Texture, LocalGpuError> {
        if layers.is_empty() {
            return Ok(src.clone());
        }
        let size = src.size();
        if src.dimension() != wgpu::TextureDimension::D2
            || size.depth_or_array_layers != 1
            || src.sample_count() != 1
            || src.format() != wgpu::TextureFormat::Rgba32Float
            || !src.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING)
        {
            return Err(LocalGpuError::Texture);
        }
        let pixels = size.width as usize * size.height as usize;
        if size_of::<P>() != PARAM_SIZE
            || layers.len() > MAX_LAYERS
            || layers.iter().any(|(_, alpha)| alpha.len() != pixels)
        {
            return Err(LocalGpuError::Layers);
        }
        let limits = device.limits();
        let max_bytes = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        if (pixels as u64) * (layers.len() as u64) * 4 > max_bytes {
            return Err(LocalGpuError::StorageLimit);
        }

        let upload = |contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("n14_local"),
                contents,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let params: Vec<_> = layers.iter().map(|(params, _)| *params).collect();
        let alpha: Vec<_> = layers
            .iter()
            .flat_map(|(_, alpha)| *alpha)
            .copied()
            .collect();
        let params = upload(bytemuck::cast_slice(&params));
        let alpha = upload(bytemuck::cast_slice(&alpha));
        let dst = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("n14_local"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let src_view = src.create_view(&wgpu::TextureViewDescriptor {
            mip_level_count: Some(1),
            ..Default::default()
        });
        let dst_view = dst.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("n14_local"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dst_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: alpha.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(
            size.width.div_ceil(WORKGROUP),
            size.height.div_ceil(WORKGROUP),
            1,
        );
        Ok(dst)
    }
}
