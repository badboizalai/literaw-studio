//! N19 output sharpening trên GPU (SPEC-P12 T-P12-10, REQ-P12-14, plan §2.4):
//! `output/sharpen.wgsl`, 3 pass trên Oklab L (extract → blur_h → blur_v + apply).
//! Tham chiếu CPU f64: `literaw_core::nodes::output_sharpen::OutputSharpenResolved`.

use wgpu::util::DeviceExt;

/// Nguồn WGSL ghép đầy đủ (oklab + transfer + output/sharpen) để biên dịch và kiểm Naga.
pub const OUTPUT_SHARPEN_WGSL: &str = concat!(
    include_str!("../../shaders/color/oklab.wgsl"),
    include_str!("../../shaders/color/transfer.wgsl"),
    include_str!("../../shaders/output/sharpen.wgsl"),
);

const WG: u32 = 16;
/// `size_of::<OutputSharpenParamsGpu>()` và offset của `out_bits`.
const PARAMS_SIZE: usize = 160;
const OUT_BITS_AT: usize = 132;

#[derive(Debug, thiserror::Error)]
pub enum OutputSharpenGpuError {
    #[error("uniform {0} B, cần {PARAMS_SIZE} B (OutputSharpenParamsGpu)")]
    ParamsSize(usize),
    #[error("out_bits = {0}, cần 8, 16 hoặc 32")]
    OutBits(u32),
    #[error("định dạng texture đầu vào {actual:?} không khớp out_bits = {bits}")]
    FormatMismatch {
        actual: wgpu::TextureFormat,
        bits: u32,
    },
}

/// Nạp mặt nạ da M04 (`w × h`, `f32` trong `[0, 1]`) lên texture `r32float`.
#[must_use]
pub fn upload_skin_mask(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    weights: &[f32],
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("output sharpen skin mask"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(weights),
    )
}

/// Pipeline N19 đã biên dịch cho một `wgpu::Device`.
pub struct OutputSharpen {
    extract_f: wgpu::ComputePipeline,
    extract_u16: wgpu::ComputePipeline,
    blur_h: wgpu::ComputePipeline,
    apply_u8: wgpu::ComputePipeline,
    apply_u16: wgpu::ComputePipeline,
    apply_f32: wgpu::ComputePipeline,
    /// Texture 1×1 `r32float` = 0.0 dùng khi không có mask da M04.
    no_skin: wgpu::Texture,
}

impl OutputSharpen {
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("output sharpen"),
            source: wgpu::ShaderSource::Wgsl(OUTPUT_SHARPEN_WGSL.into()),
        });
        let mk = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            extract_f: mk("extract_f"),
            extract_u16: mk("extract_u16"),
            blur_h: mk("blur_h"),
            apply_u8: mk("apply_u8"),
            apply_u16: mk("apply_u16"),
            apply_f32: mk("apply_f32"),
            no_skin: upload_skin_mask(device, queue, 1, 1, &[0.0]),
        }
    }

    /// Ghi 3 pass N19 (extract → blur_h → blur_v+apply) vào `enc`; trả texture cùng cỡ và định
    /// dạng với `src` (`COPY_SRC`).
    ///
    /// `params` là `OutputSharpenParamsGpu` (160 byte, `literaw-core`).
    ///
    /// # Errors
    /// Uniform sai cỡ, `out_bits` không hợp lệ, hoặc `src.format()` không khớp `out_bits`.
    pub fn encode<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        skin_mask: Option<&wgpu::Texture>,
        params: &P,
    ) -> Result<wgpu::Texture, OutputSharpenGpuError> {
        let bytes = bytemuck::bytes_of(params);
        if bytes.len() != PARAMS_SIZE {
            return Err(OutputSharpenGpuError::ParamsSize(bytes.len()));
        }
        let bits = bytemuck::pod_read_unaligned::<u32>(&bytes[OUT_BITS_AT..OUT_BITS_AT + 4]);
        let (expected_fmt, extract_pipe, apply_pipe, src_binding, dst_binding) =
            self.pipelines_for(bits)?;
        if src.format() != expected_fmt {
            return Err(OutputSharpenGpuError::FormatMismatch {
                actual: src.format(),
                bits,
            });
        }

        let size = src.size();
        let lab_tex = create_2d_storage(
            device,
            "output sharpen lab",
            size,
            wgpu::TextureFormat::Rgba32Float,
            wgpu::TextureUsages::empty(),
        );
        let blur_h_tex = create_2d_storage(
            device,
            "output sharpen blur_h",
            size,
            wgpu::TextureFormat::R32Float,
            wgpu::TextureUsages::empty(),
        );
        let dst = create_2d_storage(
            device,
            "output sharpen dst",
            size,
            expected_fmt,
            wgpu::TextureUsages::COPY_SRC,
        );
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("output sharpen uniform"),
            contents: bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let view_of = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (src_v, lab_v, blur_h_v, skin_v, dst_v) = (
            view_of(src),
            view_of(&lab_tex),
            view_of(&blur_h_tex),
            view_of(skin_mask.unwrap_or(&self.no_skin)),
            view_of(&dst),
        );
        let wg = (size.width.div_ceil(WG), size.height.div_ceil(WG));
        let u = uniform.as_entire_binding();

        dispatch_pass(
            device,
            enc,
            extract_pipe,
            "output sharpen extract",
            &[
                (0, u.clone()),
                (src_binding, wgpu::BindingResource::TextureView(&src_v)),
                (6, wgpu::BindingResource::TextureView(&lab_v)),
            ],
            wg,
        );
        dispatch_pass(
            device,
            enc,
            &self.blur_h,
            "output sharpen blur_h",
            &[
                (0, u.clone()),
                (3, wgpu::BindingResource::TextureView(&lab_v)),
                (7, wgpu::BindingResource::TextureView(&blur_h_v)),
            ],
            wg,
        );
        dispatch_pass(
            device,
            enc,
            apply_pipe,
            "output sharpen apply",
            &[
                (0, u),
                (src_binding, wgpu::BindingResource::TextureView(&src_v)),
                (3, wgpu::BindingResource::TextureView(&lab_v)),
                (4, wgpu::BindingResource::TextureView(&blur_h_v)),
                (5, wgpu::BindingResource::TextureView(&skin_v)),
                (dst_binding, wgpu::BindingResource::TextureView(&dst_v)),
            ],
            wg,
        );

        Ok(dst)
    }

    fn pipelines_for(
        &self,
        bits: u32,
    ) -> Result<
        (
            wgpu::TextureFormat,
            &wgpu::ComputePipeline,
            &wgpu::ComputePipeline,
            u32,
            u32,
        ),
        OutputSharpenGpuError,
    > {
        match bits {
            8 => Ok((
                wgpu::TextureFormat::Rgba8Unorm,
                &self.extract_f,
                &self.apply_u8,
                1,
                8,
            )),
            16 => Ok((
                wgpu::TextureFormat::Rgba16Uint,
                &self.extract_u16,
                &self.apply_u16,
                2,
                9,
            )),
            32 => Ok((
                wgpu::TextureFormat::Rgba32Float,
                &self.extract_f,
                &self.apply_f32,
                1,
                10,
            )),
            other => Err(OutputSharpenGpuError::OutBits(other)),
        }
    }
}

fn create_2d_storage(
    device: &wgpu::Device,
    label: &str,
    size: wgpu::Extent3d,
    format: wgpu::TextureFormat,
    extra: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | extra,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn dispatch_pass(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    label: &str,
    bindings: &[(u32, wgpu::BindingResource<'_>)],
    workgroups: (u32, u32),
) {
    let entries: Vec<_> = bindings
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind_group, &[]);
    pass.dispatch_workgroups(workgroups.0, workgroups.1, 1);
}
