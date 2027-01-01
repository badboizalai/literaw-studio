//! N18 trên GPU (SPEC-P04 plan §3.8, §4): `color/output.wgsl`, một pass working → ảnh đã mã hóa.
//! Tham chiếu CPU: `literaw_core::nodes::output::OutputTransform`.

use std::sync::OnceLock;

use literaw_color::drt::{DRT_V1, gpu_params};
use literaw_color::lut::Lut3d;
use wgpu::util::DeviceExt;

const OUTPUT_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/color/transfer.wgsl"),
    include_str!("../../shaders/color/lut3d.wgsl"),
    include_str!("../../shaders/color/bluenoise.wgsl"),
    include_str!("../../shaders/color/output.wgsl"),
);
const WG: u32 = 16;
/// `size_of::<OutputParamsGpu>()` và offset của `transfer`, `out_bits`, `lut_size` (contract
/// `color_uniforms.wgsl`).
const PARAMS_SIZE: usize = 288;
const TRANSFER_AT: usize = 240;
const OUT_BITS_AT: usize = 256;
const LUT_SIZE_AT: usize = 264;
const TRANSFER_ICC_LUT: u32 = 4;

/// Mặt nạ dither 64×64, binary16 little-endian; sinh bởi `tools/golden-gen` (bin `bluenoise64`).
pub const BLUE_NOISE_R16: &[u8; 64 * 64 * 2] = include_bytes!("../../../../assets/bluenoise64.r16");

#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    #[error("uniform {0} B, cần {PARAMS_SIZE} B (OutputParamsGpu)")]
    ParamsSize(usize),
    #[error("out_bits = {0}, cần 8, 16 hoặc 32")]
    OutBits(u32),
    #[error("LUT ICC không khớp uniform (transfer, lut_size)")]
    Lut,
}

/// Pipeline N18 đã biên dịch cho một `wgpu::Device`.
pub struct Output {
    module: wgpu::ShaderModule,
    /// 8, 16, 32 bit; biên dịch khi dùng lần đầu.
    pipelines: [OnceLock<wgpu::ComputePipeline>; 3],
    drt: wgpu::Buffer,
    blue_noise: wgpu::Texture,
    /// 1³, thế chỗ binding LUT cho đích giải tích.
    no_lut: wgpu::Texture,
}

/// Bit binary16 của `v`, kẹp vào [0, 1] và làm tròn gần nhất.
#[allow(clippy::cast_possible_truncation)] // ≤ 0x3C00 (1.0)
fn f16_bits(v: f32) -> u16 {
    // Đổi bias số mũ 127 → 15; số quá nhỏ thành subnormal đúng như binary16.
    let bits = (v.clamp(0.0, 1.0) * 2f32.powi(-112)).to_bits();
    ((bits + 0x1000) >> 13) as u16
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [u32; 3],
    format: wgpu::TextureFormat,
    data: &[u8],
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("output"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: size[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: if format == wgpu::TextureFormat::R16Float {
                wgpu::TextureDimension::D2
            } else {
                wgpu::TextureDimension::D3
            },
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        data,
    )
}

/// Nạp LUT của `IccTransformCache` thành texture `rgba16float`; dùng lại cho mọi khung cùng ICC.
#[must_use]
pub fn upload_lut(device: &wgpu::Device, queue: &wgpu::Queue, lut: &Lut3d) -> wgpu::Texture {
    let texels: Vec<[u16; 4]> = lut
        .data
        .iter()
        .map(|c| [c[0], c[1], c[2], 1.0].map(f16_bits))
        .collect();
    let format = wgpu::TextureFormat::Rgba16Float;
    texture(
        device,
        queue,
        [lut.size; 3],
        format,
        bytemuck::cast_slice(&texels),
    )
}

impl Output {
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("output"),
            source: wgpu::ShaderSource::Wgsl(OUTPUT_WGSL.into()),
        });
        Self {
            module,
            pipelines: Default::default(),
            drt: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("output drt"),
                contents: bytemuck::cast_slice(&gpu_params(&DRT_V1)),
                usage: wgpu::BufferUsages::UNIFORM,
            }),
            blue_noise: texture(
                device,
                queue,
                [64, 64, 1],
                wgpu::TextureFormat::R16Float,
                BLUE_NOISE_R16,
            ),
            no_lut: texture(
                device,
                queue,
                [1; 3],
                wgpu::TextureFormat::Rgba16Float,
                &[0; 8],
            ),
        }
    }

    fn pipeline(&self, device: &wgpu::Device, index: usize, entry: &str) -> &wgpu::ComputePipeline {
        self.pipelines[index].get_or_init(|| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        })
    }

    /// Ghi pass N18 cho `src` (working, sau N17) vào `enc`; trả texture cùng cỡ, A = 1:
    /// `rgba8unorm`, `rgba16uint` hoặc `rgba32float` theo `out_bits`.
    ///
    /// `params` là `OutputParamsGpu` (literaw-core; crate này không phụ thuộc core được). `lut` là
    /// texture của [`upload_lut`], cần khi và chỉ khi đích là ICC.
    ///
    /// # Errors
    /// Uniform sai cỡ, `out_bits` lạ, hoặc `lut` không khớp uniform.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        lut: Option<&wgpu::Texture>,
        params: &P,
    ) -> Result<wgpu::Texture, OutputError> {
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(OutputError::ParamsSize(bytes.len()));
        }
        let field = |at: usize| bytemuck::pod_read_unaligned::<u32>(&bytes[at..at + 4]);
        let (pipeline, format) = match field(OUT_BITS_AT) {
            8 => (
                self.pipeline(device, 0, "output_u8"),
                wgpu::TextureFormat::Rgba8Unorm,
            ),
            16 => (
                self.pipeline(device, 1, "output_u16"),
                wgpu::TextureFormat::Rgba16Uint,
            ),
            32 => (
                self.pipeline(device, 2, "output_f32"),
                wgpu::TextureFormat::Rgba32Float,
            ),
            bits => return Err(OutputError::OutBits(bits)),
        };
        let lut_size = lut.map_or(0, wgpu::Texture::width);
        if lut.is_some() != (field(TRANSFER_AT) == TRANSFER_ICC_LUT)
            || lut_size != field(LUT_SIZE_AT)
        {
            return Err(OutputError::Lut);
        }
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("output"),
            size: src.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("output uniform"),
            contents: bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let views = [src, &self.blue_noise, lut.unwrap_or(&self.no_lut), &out]
            .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let view = |binding, i: usize| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(&views[i]),
        };
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.drt.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: uniform.as_entire_binding(),
            },
            view(2, 0),
            view(4, 2),
        ];
        // Layout suy từ entry point: chỉ bản 8-bit đọc blue-noise, mỗi bản có một binding đích.
        match format {
            wgpu::TextureFormat::Rgba8Unorm => entries.extend([view(3, 1), view(5, 3)]),
            wgpu::TextureFormat::Rgba16Uint => entries.push(view(6, 3)),
            _ => entries.push(view(7, 3)),
        }
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("output"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(src.width().div_ceil(WG), src.height().div_ceil(WG), 1);
        drop(pass);
        Ok(out)
    }
}
