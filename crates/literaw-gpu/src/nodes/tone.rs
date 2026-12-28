//! SPEC-P05 N08 fast guided tone. Build the full-level coefficient grid once and
//! reuse it across tiles and slider changes. The caller owns the grid's cache lifetime.
#![cfg(feature = "patent-review-filters")]

use wgpu::util::DeviceExt;
use wgpu::{BindingResource, ComputePipeline, Texture, TextureFormat};

const MAX_RADIUS: f64 = 16.0;
const CONTRAST_OFFSET: usize = 12;
const GRID_OFFSET: usize = 20;
const ROI_OFFSET: usize = 24;

#[derive(Debug, thiserror::Error)]
pub enum ToneError {
    #[error("expected a 112-byte ToneParamsGpu uniform")]
    Uniform,
    #[error("guided radius must be finite and nonnegative and epsilon must be finite and positive")]
    GridParameters,
    #[error("highlights and shadows require the full-image coefficient grid")]
    MissingGrid,
    #[error("tone tile extends beyond the full image")]
    TileBounds,
}

/// The smoothed RG32F coefficients and geometry of their source image level.
pub struct GuidedGrid {
    texture: Texture,
    source: wgpu::Extent3d,
    step: f32,
}

/// N08 compute pipelines for one device.
pub struct GuidedTone {
    luma: ComputePipeline,
    box_h: ComputePipeline,
    box_v: ComputePipeline,
    coef: ComputePipeline,
    apply: ComputePipeline,
    sampler: Option<wgpu::Sampler>,
}

impl GuidedTone {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let filtering = device
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE);
        Self {
            luma: pipeline(
                device,
                "main",
                concat!(
                    include_str!("../../shaders/tone/common.wgsl"),
                    include_str!("../../shaders/tone/luma.wgsl"),
                ),
            ),
            box_h: pipeline(
                device,
                "main",
                include_str!("../../shaders/common/box_h.wgsl"),
            ),
            box_v: pipeline(
                device,
                "main",
                include_str!("../../shaders/common/box_v.wgsl"),
            ),
            coef: pipeline(
                device,
                "main",
                include_str!("../../shaders/tone/guided_coef.wgsl"),
            ),
            apply: pipeline(
                device,
                if filtering { "filtered" } else { "manual" },
                concat!(
                    include_str!("../../shaders/tone/common.wgsl"),
                    include_str!("../../shaders/tone/tone_apply.wgsl"),
                ),
            ),
            sampler: filtering.then(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                })
            }),
        }
    }

    /// Build the self-guided coefficient grid for a full image level, using the luma
    /// weights from the shared `ToneParamsGpu` contract. Radius is in level pixels.
    ///
    /// # Errors
    /// Incorrect uniform size or invalid radius or epsilon.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn encode_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        radius_px: f32,
        epsilon: f32,
    ) -> Result<GuidedGrid, ToneError> {
        let mut words = uniform_words(params)?;
        if !radius_px.is_finite() || radius_px < 0.0 || !epsilon.is_finite() || epsilon <= 0.0 {
            return Err(ToneError::GridParameters);
        }
        let ratio = (f64::from(radius_px) / MAX_RADIUS).max(1.0);
        let step = 1u32 << ratio.log2().ceil().clamp(0.0, 20.0) as u32;
        let radius = (f64::from(radius_px) / f64::from(step))
            .round()
            .min(MAX_RADIUS) as u32;
        let source = src.size();
        let size = wgpu::Extent3d {
            width: source.width.div_ceil(step),
            height: source.height.div_ceil(step),
            depth_or_array_layers: 1,
        };
        let [a, b] = [(); 2].map(|()| texture(device, size, TextureFormat::Rg32Float));
        let [input, av, bv] =
            [src, &a, &b].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        words[GRID_OFFSET + 2] = (step as f32).to_bits();
        let luma = uniform(device, &words);
        let radius = uniform(device, &radius);
        let eps = uniform(device, &epsilon);
        let square = [size.width.div_ceil(16), size.height.div_ceil(16)];
        let row = [size.width.div_ceil(256), size.height];
        for (pipeline, params, src, dst, groups) in [
            (&self.luma, &luma, &input, &av, square),
            (&self.box_h, &radius, &av, &bv, row),
            (&self.box_v, &radius, &bv, &av, square),
            (&self.coef, &eps, &av, &bv, square),
            (&self.box_h, &radius, &bv, &av, row),
            (&self.box_v, &radius, &av, &bv, square),
        ] {
            dispatch(
                device,
                enc,
                pipeline,
                groups,
                &[
                    (0, params.as_entire_binding()),
                    (1, BindingResource::TextureView(src)),
                    (2, BindingResource::TextureView(dst)),
                ],
            );
        }
        Ok(GuidedGrid {
            texture: b,
            source,
            step: step as f32,
        })
    }

    /// Apply guided tone to a level tile. In the shared `ToneParamsGpu` uniform,
    /// `roi.xy` is the tile origin at this level. The grid may be omitted for
    /// pointwise sliders, and neutral sliders return the input texture handle.
    ///
    /// # Errors
    /// Incorrect uniform size, missing required grid, or tile outside the grid's source.
    #[allow(clippy::cast_precision_loss)]
    pub fn encode_tile<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        grid: Option<&GuidedGrid>,
    ) -> Result<Texture, ToneError> {
        let mut words = uniform_words(params)?;
        let local = words[..2].iter().any(|&v| f32::from_bits(v) != 0.0);
        let pointwise = [words[2], words[3], words[CONTRAST_OFFSET]]
            .into_iter()
            .any(|v| f32::from_bits(v) != 0.0);
        if !local && !pointwise {
            return Ok(src.clone());
        }
        let (coef, step) = if local {
            let grid = grid.ok_or(ToneError::MissingGrid)?;
            let [x, y] = [words[ROI_OFFSET], words[ROI_OFFSET + 1]];
            if x.saturating_add(src.width()) > grid.source.width
                || y.saturating_add(src.height()) > grid.source.height
            {
                return Err(ToneError::TileBounds);
            }
            (&grid.texture, grid.step)
        } else {
            (src, 1.0)
        };
        let scale = [1.0 / coef.width() as f32, 1.0 / coef.height() as f32, step];
        words[GRID_OFFSET..GRID_OFFSET + 3].copy_from_slice(&scale.map(f32::to_bits));
        let params = uniform(device, &words);
        let out = texture(device, src.size(), TextureFormat::Rgba16Float);
        let [input, coef, dst] =
            [src, coef, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let mut entries = vec![
            (0, params.as_entire_binding()),
            (1, BindingResource::TextureView(&input)),
            (2, BindingResource::TextureView(&coef)),
            (4, BindingResource::TextureView(&dst)),
        ];
        if let Some(sampler) = &self.sampler {
            entries.push((3, BindingResource::Sampler(sampler)));
        }
        let groups = [src.width().div_ceil(16), src.height().div_ceil(16)];
        dispatch(device, enc, &self.apply, groups, &entries);
        Ok(out)
    }
}

fn uniform_words(params: &impl bytemuck::Pod) -> Result<[u32; 28], ToneError> {
    // ToneParamsGpu belongs to literaw-core, which already depends on this crate.
    bytemuck::try_pod_read_unaligned(bytemuck::bytes_of(params)).map_err(|_| ToneError::Uniform)
}

fn uniform<T: bytemuck::Pod>(device: &wgpu::Device, value: &T) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("guided tone uniform"),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn texture(device: &wgpu::Device, size: wgpu::Extent3d, format: TextureFormat) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guided tone texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn pipeline(device: &wgpu::Device, entry: &str, source: &'static str) -> ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("guided tone"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("guided tone"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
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
        label: Some("guided tone"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(groups[0], groups[1], 1);
}
