//! SPEC-P05 giai đoạn H — tái tạo vùng cháy trên GPU (`hl_ring`, `hl_pull`, `hl_push`, `hl_apply`).
//! Dựng trường sắc độ `ĉ` 1/4 độ phân giải một lần cho toàn ảnh và dùng chung trên mọi tile để
//! đầu ra tile khớp từng bit với full-frame (plan §3).
//! Tham chiếu CPU: `literaw_core::nodes::highlight::{clip, opposed}`.

use wgpu::util::DeviceExt;
use wgpu::{BindingResource, ComputePipeline, Texture};

const FIELD_SCALE: u32 = 4;
const FIELD_SIZE_OFFSET: usize = 8;
const ROI_ORIGIN_OFFSET: usize = 12;
const WG_RING: u32 = 16;
const WG_PYR: u32 = 8;
const WG_APPLY: u32 = 16;

const RING_WGSL: &str = concat!(
    include_str!("../../shaders/hl/common.wgsl"),
    include_str!("../../shaders/hl/hl_ring.wgsl"),
);
const PULL_WGSL: &str = concat!(
    include_str!("../../shaders/hl/common.wgsl"),
    include_str!("../../shaders/hl/hl_pull.wgsl"),
);
const PUSH_WGSL: &str = concat!(
    include_str!("../../shaders/hl/common.wgsl"),
    include_str!("../../shaders/hl/hl_push.wgsl"),
);
const APPLY_WGSL: &str = concat!(
    include_str!("../../shaders/hl/common.wgsl"),
    include_str!("../../shaders/hl/hl_apply.wgsl"),
);

#[derive(Debug, thiserror::Error)]
pub enum HighlightError {
    #[error("expected a 64-byte HlParamsGpu uniform")]
    Uniform,
    #[error("highlight clip levels, ring bounds, or method are invalid")]
    InvalidParams,
    #[error("opposed highlight reconstruction requires the full-image chroma field")]
    MissingField,
    #[error("highlight pyramid exceeds the device storage buffer limit")]
    PyramidSize,
    #[error("highlight tile extends beyond the full image")]
    TileBounds,
}

/// Trường sắc độ `ĉ` toàn ảnh ở độ phân giải 1/scale (`rgba16float`), dùng chung giữa các tile.
pub struct HlField {
    texture: Texture,
    source: wgpu::Extent3d,
}

impl HlField {
    #[must_use]
    pub fn texture(&self) -> &Texture {
        &self.texture
    }

    #[must_use]
    pub fn source_size(&self) -> (u32, u32) {
        (self.source.width, self.source.height)
    }
}

/// Các pipeline giai đoạn H (highlight reconstruction) đã biên dịch cho một thiết bị.
pub struct Highlight {
    ring: ComputePipeline,
    pull: ComputePipeline,
    push_f32: ComputePipeline,
    push_f16: ComputePipeline,
    apply: ComputePipeline,
    sampler: wgpu::Sampler,
    dummy_field: Texture,
}

impl Highlight {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let push_module = shader(device, "hl_push", PUSH_WGSL);
        let dummy_field = texture(
            device,
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        Self {
            ring: pipeline_from_src(device, "hl_ring", "hl_ring", RING_WGSL),
            pull: pipeline_from_src(device, "hl_pull", "hl_pull", PULL_WGSL),
            push_f32: pipeline(device, "hl_push_f32", &push_module, "hl_push_f32"),
            push_f16: pipeline(device, "hl_push_f16", &push_module, "hl_push_f16"),
            apply: pipeline_from_src(device, "hl_apply", "hl_apply", APPLY_WGSL),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("hl field linear"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            dummy_field,
        }
    }

    /// Dựng trường sắc độ `ĉ` toàn ảnh bằng `hl_ring` → chuỗi `hl_pull` → chuỗi `hl_push`.
    /// `src` ở miền `camera × wb_ref` với kênh A chứa bit clip (0..7).
    ///
    /// # Errors
    /// Uniform sai cỡ, tham số không hợp lệ, hoặc pyramid vượt giới hạn buffer.
    pub fn encode_field<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
    ) -> Result<HlField, HighlightError> {
        let mut words = uniform_words(params)?;
        validate_ring_params(&words)?;

        let source = src.size();
        let w0 = source.width.div_ceil(FIELD_SCALE);
        let h0 = source.height.div_ceil(FIELD_SCALE);
        words[FIELD_SIZE_OFFSET..FIELD_SIZE_OFFSET + 3].copy_from_slice(&[w0, h0, FIELD_SCALE]);

        // Mỗi mức giữ (ω·c, ω) khi pull. Khi push chỉ đọc mức thô và chính ô đang ghi,
        // vì vậy dùng lại cùng buffer cho (ĉ, ω) mà không cần pyramid thứ hai.
        let (mut w, mut h) = (w0, h0);
        let mut levels = Vec::new();
        let mut cells = 0u32;
        loop {
            levels.push([w, h, cells, 0]);
            cells += w * h;
            if w == 1 && h == 1 {
                break;
            }
            (w, h) = (w.div_ceil(2), h.div_ceil(2));
        }
        let size = u64::from(cells) * 16;
        let limits = device.limits();
        if size
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        {
            return Err(HighlightError::PyramidSize);
        }
        let pyramid = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hl pyramid RGBA32F"),
            size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let src_view = src.create_view(&wgpu::TextureViewDescriptor::default());
        let ring_uni = uniform(device, &words);
        dispatch(
            device,
            enc,
            &self.ring,
            [w0.div_ceil(WG_RING), h0.div_ceil(WG_RING)],
            &[
                (0, ring_uni.as_entire_binding()),
                (1, BindingResource::TextureView(&src_view)),
                (2, pyramid.as_entire_binding()),
            ],
        );

        let passes: Vec<_> = levels
            .windows(2)
            .map(|pair| uniform(device, &[pair[0], pair[1]]))
            .collect();
        for (pair, uni) in levels.windows(2).zip(&passes) {
            let [w, h, ..] = pair[1];
            dispatch(
                device,
                enc,
                &self.pull,
                [w.div_ceil(WG_PYR), h.div_ceil(WG_PYR)],
                &[
                    (0, uni.as_entire_binding()),
                    (1, pyramid.as_entire_binding()),
                ],
            );
        }

        for (level, uni) in levels.iter().take(passes.len()).zip(&passes).skip(1).rev() {
            let [w, h, ..] = *level;
            dispatch(
                device,
                enc,
                &self.push_f32,
                [w.div_ceil(WG_PYR), h.div_ceil(WG_PYR)],
                &[
                    (0, uni.as_entire_binding()),
                    (1, pyramid.as_entire_binding()),
                ],
            );
        }
        let out = texture(device, extent2d(w0, h0));
        let out_view = out.create_view(&wgpu::TextureViewDescriptor::default());
        let final_pass = match passes.first() {
            Some(uni) => uni.clone(),
            None => uniform(device, &[levels[0], levels[0]]),
        };
        dispatch(
            device,
            enc,
            &self.push_f16,
            [w0.div_ceil(WG_PYR), h0.div_ceil(WG_PYR)],
            &[
                (0, final_pass.as_entire_binding()),
                (1, pyramid.as_entire_binding()),
                (2, BindingResource::TextureView(&out_view)),
            ],
        );
        Ok(HlField {
            texture: out,
            source,
        })
    }

    /// Áp giai đoạn H lên một tile (hoặc toàn ảnh khi `roi_origin.xy = [0, 0]`).
    /// Chế độ `off` (method = 0) trả lại chính texture đầu vào (passthrough).
    /// Chế độ `opposed` (method = 2) yêu cầu `field` dựng từ toàn ảnh.
    ///
    /// # Errors
    /// Uniform sai cỡ, tham số không hợp lệ, thiếu trường `ĉ`, hoặc tile vượt biên ảnh gốc.
    pub fn encode_tile<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        field: Option<&HlField>,
    ) -> Result<Texture, HighlightError> {
        let mut words = uniform_words(params)?;
        let method = words[FIELD_SIZE_OFFSET + 3];
        if method == 0 {
            return Ok(src.clone());
        }
        if method > 2 {
            return Err(HighlightError::InvalidParams);
        }
        validate_clip_levels(&words)?;

        let field_tex = if method == 2 {
            let f = field.ok_or(HighlightError::MissingField)?;
            let [ox, oy] = [words[ROI_ORIGIN_OFFSET], words[ROI_ORIGIN_OFFSET + 1]];
            if ox.saturating_add(src.width()) > f.source.width
                || oy.saturating_add(src.height()) > f.source.height
            {
                return Err(HighlightError::TileBounds);
            }
            words[FIELD_SIZE_OFFSET] = f.texture.width();
            words[FIELD_SIZE_OFFSET + 1] = f.texture.height();
            words[FIELD_SIZE_OFFSET + 2] = FIELD_SCALE;
            &f.texture
        } else {
            field.map_or(&self.dummy_field, |f| &f.texture)
        };

        let out = texture(device, src.size());
        let [src_view, field_view, dst_view] =
            [src, field_tex, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let uni = uniform(device, &words);
        dispatch(
            device,
            enc,
            &self.apply,
            [
                src.width().div_ceil(WG_APPLY),
                src.height().div_ceil(WG_APPLY),
            ],
            &[
                (0, uni.as_entire_binding()),
                (1, BindingResource::TextureView(&src_view)),
                (2, BindingResource::TextureView(&field_view)),
                (3, BindingResource::Sampler(&self.sampler)),
                (4, BindingResource::TextureView(&dst_view)),
            ],
        );
        Ok(out)
    }
}

fn uniform_words(params: &impl bytemuck::Pod) -> Result<[u32; 16], HighlightError> {
    // HlParamsGpu thuộc literaw-core, vốn đã phụ thuộc crate này.
    bytemuck::try_pod_read_unaligned(bytemuck::bytes_of(params))
        .map_err(|_| HighlightError::Uniform)
}

fn validate_clip_levels(words: &[u32; 16]) -> Result<(), HighlightError> {
    for &w in &words[..4] {
        let v = f32::from_bits(w);
        if !v.is_finite() || v <= 0.0 {
            return Err(HighlightError::InvalidParams);
        }
    }
    Ok(())
}

fn validate_ring_params(words: &[u32; 16]) -> Result<(), HighlightError> {
    validate_clip_levels(words)?;
    let ring_lo = f32::from_bits(words[4]);
    let ring_hi = f32::from_bits(words[5]);
    if !ring_lo.is_finite() || !ring_hi.is_finite() || ring_lo < 0.0 || ring_lo >= ring_hi {
        return Err(HighlightError::InvalidParams);
    }
    Ok(())
}

fn extent2d(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

fn uniform<T: bytemuck::Pod>(device: &wgpu::Device, value: &T) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("highlight uniform"),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn texture(device: &wgpu::Device, size: wgpu::Extent3d) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("highlight texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn shader(device: &wgpu::Device, label: &str, source: &'static str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn pipeline(
    device: &wgpu::Device,
    label: &str,
    module: &wgpu::ShaderModule,
    entry: &str,
) -> ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn pipeline_from_src(
    device: &wgpu::Device,
    label: &str,
    entry: &str,
    source: &'static str,
) -> ComputePipeline {
    let module = shader(device, label, source);
    pipeline(device, label, &module, entry)
}

fn dispatch(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    pipeline: &ComputePipeline,
    groups: [u32; 2],
    resources: &[(u32, BindingResource<'_>)],
) {
    let entries: Vec<_> = resources
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("highlight"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(groups[0], groups[1], 1);
}
