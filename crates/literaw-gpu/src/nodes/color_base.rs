//! N05+N06 trên GPU (SPEC-P04 plan §4): `color/color_base.wgsl`, một pass camera-native → working.
//! Tham chiếu CPU: `literaw_core::nodes::color_base::color_base_px`.

use wgpu::util::DeviceExt;

const COLOR_BASE_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/color_base.wgsl"),
);
const WG: u32 = 16;
/// `size_of::<ColorBaseParamsGpu>()` (contract `color_uniforms.wgsl`).
const PARAMS_SIZE: usize = 224;

#[derive(Debug, thiserror::Error)]
#[error("uniform {0} B, cần {PARAMS_SIZE} B (ColorBaseParamsGpu)")]
pub struct ColorBaseParamsSize(pub usize);

/// Pipeline N05+N06 đã biên dịch cho một `wgpu::Device`.
pub struct ColorBase {
    pipeline: wgpu::ComputePipeline,
}

impl ColorBase {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("color_base"),
            source: wgpu::ShaderSource::Wgsl(COLOR_BASE_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("color_base"),
            layout: None,
            module: &module,
            entry_point: Some("color_base"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pipeline }
    }

    /// Ghi pass N05+N06 cho `src` (N04, camera-native) vào `enc`; trả texture `rgba16float` working
    /// cùng cỡ, A = 1.
    ///
    /// `params` là `ColorBaseParamsGpu` (literaw-core; crate này không phụ thuộc core được).
    ///
    /// # Errors
    /// Uniform sai cỡ.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        params: &P,
    ) -> Result<wgpu::Texture, ColorBaseParamsSize> {
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(ColorBaseParamsSize(bytes.len()));
        }
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("color_base"),
            size: src.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("color_base uniform"),
            contents: bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let [src_view, dst_view] =
            [src, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("color_base"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dst_view),
                },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(src.width().div_ceil(WG), src.height().div_ceil(WG), 1);
        drop(pass);
        Ok(out)
    }
}
