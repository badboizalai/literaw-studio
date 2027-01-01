//! GPU N16 pass: L3 global glow/Orton pyramid, L3 halation, and per-pixel apply
//! (SPEC-L03 T-L03-06/07).

use std::sync::Arc;
use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use literaw_color::curvespace::perceptual_luma_inv;
use literaw_color::drt::{DRT_V1, gpu_params};
use wgpu::util::DeviceExt;

pub const PYRAMID_WGSL: &str = include_str!("../../shaders/effects/pyramid.wgsl");
pub const HALATION_WGSL: &str = include_str!("../../shaders/effects/halation.wgsl");
pub const EFFECTS_WGSL: &str = concat!(
    include_str!("../../shaders/color/common.wgsl"),
    include_str!("../../shaders/color/transfer.wgsl"),
    include_str!("../../shaders/color/curve.wgsl"),
    include_str!("../../shaders/effects/grain.wgsl"),
    include_str!("../../shaders/effects/vignette.wgsl"),
    include_str!("../../shaders/effects/apply.wgsl"),
);

const WG: u32 = 16;

/// Resolved grain parameters from the CHG-0101 grain kernel.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct GrainUniform {
    pub seed: u32,
    pub sample_count: u32,
    pub frequency: f32,
    pub amplitude: f32,
    pub octave_weights: [f32; 3],
    pub sample_step: f32,
    pub sample_weights: [f32; 2],
    pub padding: [u32; 2],
}

/// N16 uniform, 144 bytes. `enable_mask`: bit 0 glow, 1 halation, 2 vignette, 3 grain.
#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct EffectsUniform {
    pub grain: GrainUniform,
    pub view_size_px: [f32; 2],
    pub vignette_s: [f32; 2],
    pub vignette_shape: [f32; 4],
    pub vignette_h: f32,
    pub enable_mask: u32,
    /// L0 grid cells per pixel of the current source level.
    pub grid_scale: [f32; 2],
    /// Normalized full-image UV origin of the buffer ROI.
    pub uv_origin: [f32; 2],
    /// Normalized full-image UV step per buffer pixel.
    pub uv_scale: [f32; 2],
    /// `1.5 * halation.amount/100 * c_h` in `.rgb`.
    pub halation_tint: [f32; 4],
    /// `0.6 * glow.amount/100` for bloom, `0.5 * glow.amount/100` for Orton.
    pub glow_gain: f32,
    /// `0` = bloom, `1` = orton.
    pub glow_mode: u32,
    pub padding: [u32; 2],
}

/// Full-frame L3 N15 linear working RGBA image (`x0` at L3) uploaded for global passes.
#[derive(Clone)]
pub struct EffectsL3Source {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[[f32; 4]]>,
}

/// Resolved L3 glow and halation preparation inputs for [`EffectsGpu`].
#[derive(Clone)]
pub struct EffectsLightStage {
    /// Key covering N15 L3 input, glow/halation params, and `D_V` (for GPU field caching).
    pub key: [u8; 32],
    /// Full-frame N15 output at L3.
    pub l3_source: EffectsL3Source,
    /// `σ_glow / 8` in L3 texels (`0.0` when glow is off).
    pub glow_sigma_l3: f32,
    /// `Ψ⁻¹(glow.threshold / 100)`.
    pub glow_threshold_y: f32,
    /// `0` = bloom, `1` = orton.
    pub glow_mode: u32,
    /// `σ_halation / 8` in L3 texels (`0.0` when halation is off).
    pub halation_sigma_l3: f32,
    /// `Ψ⁻¹(0.80)`.
    pub halation_threshold_y: f32,
}

#[derive(Clone)]
pub struct EffectsStage {
    pub uniform: EffectsUniform,
    /// Row-major 129 × 129 S → V map in L0 pixels, with finite entries (empty when neither
    /// vignette nor grain is enabled).
    pub grid: Arc<[[f32; 2]]>,
    /// Shared L3 glow and halation stage (`None` when neither glow nor halation is enabled).
    pub light: Option<EffectsLightStage>,
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct PyramidParams {
    threshold: f32,
    mode: u32,
    blur_radius: i32,
    _pad: u32,
    weights: [[f32; 4]; 4],
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct HalationParams {
    threshold: f32,
    radius: i32,
    _pad: [u32; 2],
}

struct CachedLight {
    key: [u8; 32],
    glow: Option<wgpu::Texture>,
    halation: Option<wgpu::Texture>,
}

pub(crate) struct EffectsGpu {
    apply: wgpu::ComputePipeline,
    drt: wgpu::Buffer,
    dummy_grid: wgpu::Buffer,
    dummy_glow: wgpu::Texture,
    dummy_halation: wgpu::Texture,
    light: Option<LightGpu>,
}

impl EffectsGpu {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let apply = apply_pipeline(device);
        let params = gpu_params(&DRT_V1);
        let mut drt = [0.0; 36];
        drt[..32].copy_from_slice(&params);
        drt[32..34].copy_from_slice(&[params[29], perceptual_luma_inv(&DRT_V1, 1.0)]);
        let drt = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 DRT"),
            contents: bytemuck::cast_slice(&drt),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let dummy_grid = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("N16 dummy view grid"),
            size: size_of::<[f32; 2]>() as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let dummy_glow = create_tex(
            device,
            "N16 dummy glow",
            1,
            1,
            wgpu::TextureFormat::Rgba32Float,
        );
        let dummy_halation = create_tex(
            device,
            "N16 dummy halation",
            1,
            1,
            wgpu::TextureFormat::R32Float,
        );

        Self {
            apply,
            drt,
            dummy_grid,
            dummy_glow,
            dummy_halation,
            light: None,
        }
    }

    pub(crate) fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        stage: &EffectsStage,
    ) -> (wgpu::Texture, wgpu::Buffer) {
        let glow_on = (stage.uniform.enable_mask & 1) != 0;
        let hal_on = (stage.uniform.enable_mask & 2) != 0;
        let (glow_tex, hal_tex) = if glow_on || hal_on {
            stage.light.as_ref().map_or((None, None), |light| {
                self.light
                    .get_or_insert_with(|| LightGpu::new(device))
                    .resolve_light_fields(device, queue, enc, light, glow_on, hal_on)
            })
        } else {
            (None, None)
        };

        let size = source.size();
        let target = create_tex(
            device,
            "N16 output",
            size.width,
            size.height,
            wgpu::TextureFormat::Rgba32Float,
        );
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 uniform"),
            contents: bytemuck::bytes_of(&stage.uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let uploaded_grid = (!stage.grid.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("N16 view grid"),
                contents: bytemuck::cast_slice(&stage.grid),
                usage: wgpu::BufferUsages::STORAGE,
            })
        });
        let grid_buf = uploaded_grid.as_ref().unwrap_or(&self.dummy_grid);
        let counters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("N16 counters"),
            size: 8,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let src_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let dst_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let glow_view = glow_tex
            .as_ref()
            .unwrap_or(&self.dummy_glow)
            .create_view(&wgpu::TextureViewDescriptor::default());
        let hal_view = hal_tex
            .as_ref()
            .unwrap_or(&self.dummy_halation)
            .create_view(&wgpu::TextureViewDescriptor::default());

        let entries = [
            uniform.as_entire_binding(),
            self.drt.as_entire_binding(),
            grid_buf.as_entire_binding(),
            wgpu::BindingResource::TextureView(&src_view),
            wgpu::BindingResource::TextureView(&dst_view),
            counters.as_entire_binding(),
            wgpu::BindingResource::TextureView(&glow_view),
            wgpu::BindingResource::TextureView(&hal_view),
        ];
        let entries: Vec<_> = entries
            .into_iter()
            .zip(0..)
            .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("N16 effects"),
            layout: &self.apply.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.apply);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.width.div_ceil(WG), size.height.div_ceil(WG), 1);
        drop(pass);
        (target, counters)
    }
}

struct LightGpu {
    pyramid_bgl: wgpu::BindGroupLayout,
    bright_pass: wgpu::ComputePipeline,
    downsample13: wgpu::ComputePipeline,
    blur_h: wgpu::ComputePipeline,
    blur_v: wgpu::ComputePipeline,
    upsample2x: wgpu::ComputePipeline,
    halation_bgl: wgpu::BindGroupLayout,
    halation_excess: wgpu::ComputePipeline,
    halation_blur_h: wgpu::ComputePipeline,
    halation_blur_v: wgpu::ComputePipeline,
    cached_light: Option<CachedLight>,
}

impl LightGpu {
    fn new(device: &wgpu::Device) -> Self {
        let pyramid_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("N16 pyramid bgl"),
            entries: &[
                bgl_uniform(0),
                bgl_texture(1),
                bgl_storage_tex(2, wgpu::TextureFormat::Rgba32Float),
            ],
        });
        let pyramid_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("N16 pyramid pl"),
            bind_group_layouts: &[Some(&pyramid_bgl)],
            immediate_size: 0,
        });
        let pyramid_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("N16 pyramid"),
            source: wgpu::ShaderSource::Wgsl(PYRAMID_WGSL.into()),
        });
        let make_pyr = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pyramid_pl),
                module: &pyramid_mod,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };

        let halation_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("N16 halation bgl"),
            entries: &[
                bgl_uniform(0),
                bgl_storage_read(1),
                bgl_texture(2),
                bgl_storage_tex(3, wgpu::TextureFormat::R32Float),
            ],
        });
        let halation_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("N16 halation pl"),
            bind_group_layouts: &[Some(&halation_bgl)],
            immediate_size: 0,
        });
        let halation_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("N16 halation"),
            source: wgpu::ShaderSource::Wgsl(HALATION_WGSL.into()),
        });
        let make_hal = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&halation_pl),
                module: &halation_mod,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };

        Self {
            pyramid_bgl,
            bright_pass: make_pyr("bright_pass"),
            downsample13: make_pyr("downsample13"),
            blur_h: make_pyr("blur_h"),
            blur_v: make_pyr("blur_v"),
            upsample2x: make_pyr("upsample2x"),
            halation_bgl,
            halation_excess: make_hal("halation_excess"),
            halation_blur_h: make_hal("halation_blur_h"),
            halation_blur_v: make_hal("halation_blur_v"),
            cached_light: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_light_fields(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        light: &EffectsLightStage,
        glow_on: bool,
        hal_on: bool,
    ) -> (Option<wgpu::Texture>, Option<wgpu::Texture>) {
        if let Some(cached) = self.cached_light.as_ref().filter(|c| c.key == light.key)
            && (!glow_on || cached.glow.is_some())
            && (!hal_on || cached.halation.is_some())
        {
            return (cached.glow.clone(), cached.halation.clone());
        }

        let l3 = &light.l3_source;
        let l3_tex = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("N16 L3 x0"),
                size: wgpu::Extent3d {
                    width: l3.width,
                    height: l3.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&l3.rgba),
        );

        let glow = glow_on.then(|| self.encode_glow(device, enc, &l3_tex, light));
        let halation = hal_on.then(|| self.encode_halation(device, enc, &l3_tex, light));

        self.cached_light = Some(CachedLight {
            key: light.key,
            glow: glow.clone(),
            halation: halation.clone(),
        });
        (glow, halation)
    }

    fn encode_glow(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        l3_x0: &wgpu::Texture,
        light: &EffectsLightStage,
    ) -> wgpu::Texture {
        let (mut w, mut h) = (l3_x0.width(), l3_x0.height());
        let mut variance = f64::from(light.glow_sigma_l3) * f64::from(light.glow_sigma_l3);
        let mut sizes = Vec::new();
        while variance > 4.0 {
            sizes.push((w, h));
            w = w.div_ceil(2);
            h = h.div_ceil(2);
            variance = (variance - 2.5) / 4.0;
        }
        let (blur_radius, kernel) = gaussian_kernel(variance.max(0.0).sqrt());
        let mut weights = [[0.0_f32; 4]; 4];
        for (i, &val) in kernel.iter().take(16).enumerate() {
            weights[i / 4][i % 4] = val;
        }
        let params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 pyramid params"),
            contents: bytemuck::bytes_of(&PyramidParams {
                threshold: light.glow_threshold_y,
                mode: light.glow_mode,
                blur_radius,
                _pad: 0,
                weights,
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        // 1. Bright-pass (or sanitized full image for Orton) at L3.
        let mut current = create_tex(
            device,
            "N16 bright",
            l3_x0.width(),
            l3_x0.height(),
            wgpu::TextureFormat::Rgba32Float,
        );
        self.dispatch_pyramid(device, enc, &self.bright_pass, &params_buf, l3_x0, &current);

        // 2. 13-tap ×2 downsample chain.
        for &(src_w, src_h) in &sizes {
            let next = create_tex(
                device,
                "N16 down13",
                src_w.div_ceil(2),
                src_h.div_ceil(2),
                wgpu::TextureFormat::Rgba32Float,
            );
            self.dispatch_pyramid(
                device,
                enc,
                &self.downsample13,
                &params_buf,
                &current,
                &next,
            );
            current = next;
        }

        // 3. Separable Gaussian at coarsest level (sigma <= 2 px).
        let mid = create_tex(device, "N16 blur_h", w, h, wgpu::TextureFormat::Rgba32Float);
        self.dispatch_pyramid(device, enc, &self.blur_h, &params_buf, &current, &mid);
        let blurred = create_tex(device, "N16 blur_v", w, h, wgpu::TextureFormat::Rgba32Float);
        self.dispatch_pyramid(device, enc, &self.blur_v, &params_buf, &mid, &blurred);
        current = blurred;

        // 4. Bilinear ×2 upsample chain back to L3.
        for &(dst_w, dst_h) in sizes.iter().rev() {
            let next = create_tex(
                device,
                "N16 up2x",
                dst_w,
                dst_h,
                wgpu::TextureFormat::Rgba32Float,
            );
            self.dispatch_pyramid(device, enc, &self.upsample2x, &params_buf, &current, &next);
            current = next;
        }
        current
    }

    fn encode_halation(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        l3_x0: &wgpu::Texture,
        light: &EffectsLightStage,
    ) -> wgpu::Texture {
        let (w, h) = (l3_x0.width(), l3_x0.height());
        let (radius, kernel) = gaussian_kernel(f64::from(light.halation_sigma_l3));
        let params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 halation params"),
            contents: bytemuck::bytes_of(&HalationParams {
                threshold: light.halation_threshold_y,
                radius,
                _pad: [0; 2],
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let kernel_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("N16 halation kernel"),
            contents: bytemuck::cast_slice(&kernel),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let excess = create_tex(
            device,
            "N16 hal excess",
            w,
            h,
            wgpu::TextureFormat::R32Float,
        );
        let horiz = create_tex(
            device,
            "N16 hal blur_h",
            w,
            h,
            wgpu::TextureFormat::R32Float,
        );
        let out = create_tex(
            device,
            "N16 hal blur_v",
            w,
            h,
            wgpu::TextureFormat::R32Float,
        );

        self.dispatch_halation(
            device,
            enc,
            &self.halation_excess,
            &params_buf,
            &kernel_buf,
            l3_x0,
            &excess,
        );
        self.dispatch_halation(
            device,
            enc,
            &self.halation_blur_h,
            &params_buf,
            &kernel_buf,
            &excess,
            &horiz,
        );
        self.dispatch_halation(
            device,
            enc,
            &self.halation_blur_v,
            &params_buf,
            &kernel_buf,
            &horiz,
            &out,
        );
        out
    }

    fn dispatch_pyramid(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        params: &wgpu::Buffer,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
    ) {
        let src_view = src.create_view(&wgpu::TextureViewDescriptor::default());
        let dst_view = dst.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("N16 pyramid"),
            layout: &self.pyramid_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(dst.width().div_ceil(WG), dst.height().div_ceil(WG), 1);
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_halation(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        params: &wgpu::Buffer,
        kernel: &wgpu::Buffer,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
    ) {
        let src_view = src.create_view(&wgpu::TextureViewDescriptor::default());
        let dst_view = dst.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("N16 halation"),
            layout: &self.halation_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: kernel.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&dst_view),
                },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(dst.width().div_ceil(WG), dst.height().div_ceil(WG), 1);
    }
}

/// Runs the standalone GPU N16 pass (including L3 glow/halation prep) on a linear Rec.2020
/// RGBA image and reads back the RGBA32F result. Used for direct GPU golden verification.
#[must_use]
pub fn apply_effects_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source_rgba: &[[f32; 4]],
    (width, height): (u32, u32),
    stage: &EffectsStage,
) -> Vec<[f32; 4]> {
    let source = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("N16 standalone src"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(source_rgba),
    );
    let mut gpu = EffectsGpu::new(device);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("N16 standalone"),
    });
    let (target, _) = gpu.encode(device, queue, &mut enc, &source, stage);

    let row_bytes = (width * 16).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("N16 standalone readback"),
        size: u64::from(row_bytes) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    let submission = queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: submission,
        timeout: Some(Duration::from_secs(10)),
    });
    if rx
        .recv_timeout(Duration::from_secs(10))
        .ok()
        .and_then(Result::ok)
        .is_none()
    {
        return Vec::new();
    }
    let Ok(mapped) = readback.slice(..).get_mapped_range() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for line in mapped.chunks_exact(row_bytes as usize) {
        out.extend_from_slice(bytemuck::cast_slice(&line[..width as usize * 16]));
    }
    out
}

fn apply_pipeline(device: &wgpu::Device) -> wgpu::ComputePipeline {
    let apply_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("N16 effects"),
        source: wgpu::ShaderSource::Wgsl(EFFECTS_WGSL.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("N16 effects"),
        entries: &[
            bgl_uniform(0),
            bgl_uniform(1),
            bgl_storage_read(2),
            bgl_texture(3),
            bgl_storage_tex(4, wgpu::TextureFormat::Rgba32Float),
            bgl_storage_buffer(5, false),
            bgl_texture(6),
            bgl_texture(7),
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("N16 effects"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("N16 effects"),
        layout: Some(&layout),
        module: &apply_module,
        entry_point: Some("apply_effects"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn create_tex(
    device: &wgpu::Device,
    label: &'static str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn bgl_uniform(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn bgl_storage_read(binding: u32) -> wgpu::BindGroupLayoutEntry {
    bgl_storage_buffer(binding, true)
}

fn bgl_storage_buffer(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn bgl_texture(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn bgl_storage_tex(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn gaussian_kernel(sigma: f64) -> (i32, Vec<f32>) {
    if !sigma.is_finite() || sigma <= 1e-9 {
        return (0, vec![1.0]);
    }
    let radius = (3.0 * sigma).ceil() as i32;
    let weights: Vec<f64> = (-radius..=radius)
        .map(|o| (-0.5 * (f64::from(o) / sigma).powi(2)).exp())
        .collect();
    let sum: f64 = weights.iter().sum();
    let norm = weights.into_iter().map(|w| (w / sum) as f32).collect();
    (radius, norm)
}
