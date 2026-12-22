//! N17 trên GPU (SPEC-P10 plan §2.11): `geom/warp.wgsl`, một lần lấy mẫu bilinear/Lanczos-3 bằng
//! `textureLoad`, từng tile. Tham chiếu CPU: `literaw_core::nodes::geometry::warp_cpu`.

use wgpu::util::DeviceExt;

const WARP_WGSL: &str = concat!(
    include_str!("../../shaders/geom/uniforms.wgsl"),
    include_str!("../../shaders/geom/warp.wgsl"),
);
const WG: u32 = 16;
/// `size_of::<WarpParamsGpu>()` (contract `geom_uniforms.wgsl`).
const PARAMS_SIZE: usize = 192;
/// Offset của `src_w_h` trong `WarpParamsGpu`.
const SRC_W_H: usize = 188;

#[derive(Debug, thiserror::Error)]
pub enum WarpGpuError {
    #[error("uniform {0} B, cần {PARAMS_SIZE} B (WarpParamsGpu)")]
    ParamsSize(usize),
    #[error("kích thước tile ra {width}×{height} bằng 0 hoặc vượt giới hạn texture {max} px")]
    Dimension { width: u32, height: u32, max: u32 },
    #[error("tile nguồn {size:?} tại {origin:?} nằm ngoài ảnh nguồn {full:?}")]
    SourceTile {
        origin: [u32; 2],
        size: [u32; 2],
        full: [u32; 2],
    },
}

/// Kết quả một tile N17.
pub struct WarpOutput {
    /// `rgba32float`, cỡ tile ra.
    pub texture: wgpu::Texture,
    /// Một `u32` (`COPY_SRC`): khác 0 khi có điểm lấy mẫu ngoài ảnh nguồn (REQ-P10-14).
    pub out_of_bounds: wgpu::Buffer,
}

/// Pipeline N17 đã biên dịch cho một `wgpu::Device`.
pub struct Warp {
    pipeline: wgpu::ComputePipeline,
}

impl Warp {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp"),
            source: wgpu::ShaderSource::Wgsl(WARP_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("warp"),
            layout: None,
            module: &module,
            entry_point: Some("warp"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pipeline }
    }

    /// Ghi pass N17 cho tile `out_rect = [x, y, w, h]` (px V) vào `enc`.
    ///
    /// `src` là vùng ảnh nguồn có góc tại `src_origin` (px S), phải chứa
    /// `GeomMap::source_bbox(out_rect, 0)`; ảnh nguồn đầy đủ thì `src_origin = [0, 0]`.
    /// `params` là `WarpParamsGpu` (literaw-core; crate này không phụ thuộc core được).
    ///
    /// # Errors
    /// Uniform sai cỡ, tile ra rỗng / vượt giới hạn texture, hoặc `src` lấn ra ngoài ảnh nguồn.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        params: &P,
        src_origin: [u32; 2],
        out_rect: [u32; 4],
    ) -> Result<WarpOutput, WarpGpuError> {
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(WarpGpuError::ParamsSize(bytes.len()));
        }
        let [x, y, width, height] = out_rect;
        let max = device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > max || height > max {
            return Err(WarpGpuError::Dimension { width, height, max });
        }
        let packed: u32 = bytemuck::pod_read_unaligned(&bytes[SRC_W_H..SRC_W_H + 4]);
        let full = [packed & 0xffff, packed >> 16];
        let size = [src.width(), src.height()];
        if (0..2).any(|i| src_origin[i].saturating_add(size[i]) > full[i]) {
            return Err(WarpGpuError::SourceTile {
                origin: src_origin,
                size,
                full,
            });
        }

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("warp"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let uniform = |contents| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("warp uniform"),
                contents,
                usage: wgpu::BufferUsages::UNIFORM,
            })
        };
        let tile = [x, y, src_origin[0], src_origin[1]];
        let (params, tile) = (uniform(bytes), uniform(bytemuck::bytes_of(&tile)));
        // wgpu khởi tạo buffer bằng 0.
        let out_of_bounds = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp out_of_bounds"),
            size: 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let [src, dst] =
            [src, &texture].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let entries = [
            params.as_entire_binding(),
            tile.as_entire_binding(),
            wgpu::BindingResource::TextureView(&src),
            wgpu::BindingResource::TextureView(&dst),
            out_of_bounds.as_entire_binding(),
        ];
        let entries: Vec<_> = entries
            .into_iter()
            .zip(0..)
            .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warp"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(width.div_ceil(WG), height.div_ceil(WG), 1);
        drop(pass);
        Ok(WarpOutput {
            texture,
            out_of_bounds,
        })
    }
}
