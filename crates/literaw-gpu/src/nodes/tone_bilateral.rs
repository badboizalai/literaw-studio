//! SPEC-P05 N08 default tone (CHG-0076): 3D bilateral grid. Build the full-level grid once and
//! reuse it across tiles and slider changes. The caller owns the grid's cache lifetime.

use wgpu::util::DeviceExt;
use wgpu::{BindingResource, ComputePipeline, Texture, TextureDimension, TextureFormat};

/// Vertices on the log-luminance axis, `NZ` in `bilateral_splat.wgsl`.
const RANGE_VERTICES: u32 = 46;
const MIN_STEP: u32 = 2;
const CONTRAST_OFFSET: usize = 12;
const GRID_STEP_OFFSET: usize = 22;
const ROI_OFFSET: usize = 24;

#[derive(Debug, thiserror::Error)]
pub enum BilateralToneError {
    #[error("expected a 112-byte ToneParamsGpu uniform")]
    Uniform,
    #[error("bilateral radius must be finite and nonnegative")]
    Radius,
    #[error("highlights and shadows require the full-image bilateral grid")]
    MissingGrid,
    #[error("tone tile extends beyond the full image")]
    TileBounds,
}

/// Blurred (log-luminance sum, weight) cells and the geometry of their source image level.
pub struct BilateralGrid {
    texture: Texture,
    source: wgpu::Extent3d,
    step: u32,
}

/// One disjoint image tile and the bilateral grid vertices it populates.
#[derive(Clone, Copy, Debug)]
pub struct GridChunk {
    pub src_origin: [u32; 2],
    pub src_size: [u32; 2],
    pub grid_origin: [u32; 2],
    pub grid_count: [u32; 2],
}

/// Partitions `full` into disjoint source tiles aligned to bilateral grid cells of `step`.
#[must_use]
pub fn grid_chunks(full: [u32; 2], step: u32, max_edge: u32) -> Vec<GridChunk> {
    let split = |len: u32| -> Vec<(u32, u32, u32, u32)> {
        let n_cells = len.div_ceil(step) + 1;
        let per = (max_edge / step).max(1);
        let hi = |g: u32| ((2 * g + 1) * step).div_ceil(2);
        let start = |g: u32| if g == 0 { 0 } else { hi(g) - step };
        let mut out = Vec::new();
        let mut g0 = 0;
        while g0 < n_cells {
            let g1 = (g0 + per).min(n_cells);
            let s0 = start(g0);
            if s0 >= len {
                break;
            }
            let s1 = hi(g1 - 1).min(len);
            if s1 > s0 {
                out.push((s0, s1 - s0, g0, g1 - g0));
            }
            g0 = g1;
        }
        out
    };
    let xs = split(full[0]);
    let ys = split(full[1]);
    let mut chunks = Vec::with_capacity(xs.len() * ys.len());
    for &(sy, sh, gy, gh) in &ys {
        for &(sx, sw, gx, gw) in &xs {
            chunks.push(GridChunk {
                src_origin: [sx, sy],
                src_size: [sw, sh],
                grid_origin: [gx, gy],
                grid_count: [gw, gh],
            });
        }
    }
    chunks
}

/// Incremental builder for a full-image [`BilateralGrid`] splatted from disjoint tiles.
pub struct BilateralGridBuilder {
    splat_tex: Texture,
    source: wgpu::Extent3d,
    size: wgpu::Extent3d,
    step: u32,
    words: [u32; 28],
}

impl BilateralGridBuilder {
    #[must_use]
    pub fn chunks(&self, max_edge: u32) -> Vec<GridChunk> {
        grid_chunks([self.source.width, self.source.height], self.step, max_edge)
    }

    /// Splats one disjoint source tile into its grid cells.
    pub fn splat_chunk(
        &self,
        tone: &BilateralTone,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        chunk: GridChunk,
    ) {
        let mut words = self.words;
        words[ROI_OFFSET..ROI_OFFSET + 4].copy_from_slice(&[
            chunk.src_origin[0],
            chunk.src_origin[1],
            chunk.grid_origin[0],
            chunk.grid_origin[1],
        ]);
        let params = uniform(device, &words);
        let [input, dst] =
            [src, &self.splat_tex].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let groups = [
            chunk.grid_count[0].div_ceil(8),
            chunk.grid_count[1].div_ceil(8),
            1,
        ];
        dispatch(
            device,
            enc,
            &tone.splat,
            groups,
            &[
                (0, params.as_entire_binding()),
                (1, BindingResource::TextureView(&input)),
                (2, BindingResource::TextureView(&dst)),
            ],
        );
    }

    /// Blurs the accumulated grid along X, Y, Z and returns the finished [`BilateralGrid`].
    #[must_use]
    pub fn finish(
        self,
        tone: &BilateralTone,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
    ) -> BilateralGrid {
        let b = grid_texture(device, self.size);
        let [av, bv] =
            [&self.splat_tex, &b].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let axes: [[i32; 4]; 3] = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
        let [blur_x, blur_y, blur_z] = axes.map(|axis| uniform(device, &axis));
        let cells = [self.size.width, self.size.height, RANGE_VERTICES].map(|n| n.div_ceil(4));
        for (params, src, dst) in [
            (&blur_x, &av, &bv),
            (&blur_y, &bv, &av),
            (&blur_z, &av, &bv),
        ] {
            dispatch(
                device,
                enc,
                &tone.blur,
                cells,
                &[
                    (0, params.as_entire_binding()),
                    (1, BindingResource::TextureView(src)),
                    (2, BindingResource::TextureView(dst)),
                ],
            );
        }
        BilateralGrid {
            texture: b,
            source: self.source,
            step: self.step,
        }
    }
}

/// N08 compute pipelines for one device.
pub struct BilateralTone {
    splat: ComputePipeline,
    blur: ComputePipeline,
    apply: ComputePipeline,
    sampler: Option<wgpu::Sampler>,
    /// One cell of zero weight, so the base is the pixel itself: for pointwise sliders.
    empty: Texture,
}

impl BilateralTone {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let filtering = device
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE);
        Self {
            splat: pipeline(
                device,
                "main",
                concat!(
                    include_str!("../../shaders/tone/common.wgsl"),
                    include_str!("../../shaders/tone/bilateral_splat.wgsl"),
                ),
            ),
            blur: pipeline(
                device,
                "main",
                include_str!("../../shaders/tone/bilateral_blur.wgsl"),
            ),
            apply: pipeline(
                device,
                if filtering { "filtered" } else { "manual" },
                concat!(
                    include_str!("../../shaders/tone/common.wgsl"),
                    include_str!("../../shaders/tone/tone_bilateral_apply.wgsl"),
                ),
            ),
            sampler: filtering.then(|| {
                device.create_sampler(&wgpu::SamplerDescriptor {
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                })
            }),
            empty: grid_texture(device, wgpu::Extent3d::default()),
        }
    }

    /// Starts a tiled grid build for a full image level without requiring a full-size source texture.
    ///
    /// # Errors
    /// Incorrect uniform size or invalid radius.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn begin_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        full_size: [u32; 2],
        params: &P,
        radius_rel: f32,
    ) -> Result<BilateralGridBuilder, BilateralToneError> {
        let mut words = uniform_words(params)?;
        if !radius_rel.is_finite() || radius_rel < 0.0 {
            return Err(BilateralToneError::Radius);
        }
        let source = wgpu::Extent3d {
            width: full_size[0],
            height: full_size[1],
            depth_or_array_layers: 1,
        };
        let radius = f64::from(radius_rel) * f64::from(source.width.max(source.height));
        let step = ((radius / 2.0).ceil() as u32).max(MIN_STEP);
        let size = wgpu::Extent3d {
            width: source.width.div_ceil(step) + 1,
            height: source.height.div_ceil(step) + 1,
            depth_or_array_layers: RANGE_VERTICES,
        };
        words[GRID_STEP_OFFSET] = (step as f32).to_bits();
        Ok(BilateralGridBuilder {
            splat_tex: grid_texture(device, size),
            source,
            size,
            step,
            words,
        })
    }

    /// Build the grid for a full image level, using the luma weights from the shared
    /// `ToneParamsGpu` contract. The filter radius is `radius_rel` of the level's long edge.
    ///
    /// # Errors
    /// Incorrect uniform size or invalid radius.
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
        radius_rel: f32,
    ) -> Result<BilateralGrid, BilateralToneError> {
        let mut words = uniform_words(params)?;
        if !radius_rel.is_finite() || radius_rel < 0.0 {
            return Err(BilateralToneError::Radius);
        }
        let source = src.size();
        // A grid step is half the filter radius, as in literaw-core.
        let radius = f64::from(radius_rel) * f64::from(source.width.max(source.height));
        let step = ((radius / 2.0).ceil() as u32).max(MIN_STEP);
        // Include the upper vertex for slices between the last occupied vertices.
        let size = wgpu::Extent3d {
            width: source.width.div_ceil(step) + 1,
            height: source.height.div_ceil(step) + 1,
            depth_or_array_layers: RANGE_VERTICES,
        };
        let [a, b] = [(); 2].map(|()| grid_texture(device, size));
        let [input, av, bv] =
            [src, &a, &b].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        words[GRID_STEP_OFFSET] = (step as f32).to_bits();
        let splat = uniform(device, &words);
        let axes: [[i32; 4]; 3] = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
        let [blur_x, blur_y, blur_z] = axes.map(|axis| uniform(device, &axis));
        let columns = [size.width.div_ceil(8), size.height.div_ceil(8), 1];
        let cells = [size.width, size.height, RANGE_VERTICES].map(|n| n.div_ceil(4));
        for (pipeline, params, src, dst, groups) in [
            (&self.splat, &splat, &input, &av, columns),
            (&self.blur, &blur_x, &av, &bv, cells),
            (&self.blur, &blur_y, &bv, &av, cells),
            (&self.blur, &blur_z, &av, &bv, cells),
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
        Ok(BilateralGrid {
            texture: b,
            source,
            step,
        })
    }

    /// Apply tone to a level tile. In the shared `ToneParamsGpu` uniform, `roi.xy` is the
    /// tile origin at this level. The grid may be omitted for pointwise sliders, and neutral
    /// sliders return the input texture handle.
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
        grid: Option<&BilateralGrid>,
    ) -> Result<Texture, BilateralToneError> {
        let mut words = uniform_words(params)?;
        let local = words[..2].iter().any(|&v| f32::from_bits(v) != 0.0);
        let pointwise = [words[2], words[3], words[CONTRAST_OFFSET]]
            .into_iter()
            .any(|v| f32::from_bits(v) != 0.0);
        if !local && !pointwise {
            return Ok(src.clone());
        }
        let (cells, step) = if local {
            let grid = grid.ok_or(BilateralToneError::MissingGrid)?;
            let [x, y] = [words[ROI_OFFSET], words[ROI_OFFSET + 1]];
            if x.saturating_add(src.width()) > grid.source.width
                || y.saturating_add(src.height()) > grid.source.height
            {
                return Err(BilateralToneError::TileBounds);
            }
            (&grid.texture, grid.step)
        } else {
            (&self.empty, 1)
        };
        words[GRID_STEP_OFFSET] = (step as f32).to_bits();
        let params = uniform(device, &words);
        let out = texture(
            device,
            src.size(),
            TextureDimension::D2,
            TextureFormat::Rgba16Float,
        );
        let [input, cells, dst] =
            [src, cells, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let mut entries = vec![
            (0, params.as_entire_binding()),
            (1, BindingResource::TextureView(&input)),
            (2, BindingResource::TextureView(&cells)),
            (4, BindingResource::TextureView(&dst)),
        ];
        if let Some(sampler) = &self.sampler {
            entries.push((3, BindingResource::Sampler(sampler)));
        }
        let groups = [src.width().div_ceil(16), src.height().div_ceil(16), 1];
        dispatch(device, enc, &self.apply, groups, &entries);
        Ok(out)
    }
}

fn uniform_words(params: &impl bytemuck::Pod) -> Result<[u32; 28], BilateralToneError> {
    // ToneParamsGpu belongs to literaw-core, which already depends on this crate.
    bytemuck::try_pod_read_unaligned(bytemuck::bytes_of(params))
        .map_err(|_| BilateralToneError::Uniform)
}

fn uniform<T: bytemuck::Pod>(device: &wgpu::Device, value: &T) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("bilateral tone uniform"),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn grid_texture(device: &wgpu::Device, size: wgpu::Extent3d) -> Texture {
    texture(device, size, TextureDimension::D3, TextureFormat::Rg32Float)
}

fn texture(
    device: &wgpu::Device,
    size: wgpu::Extent3d,
    dimension: TextureDimension,
    format: TextureFormat,
) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bilateral tone texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension,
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
        label: Some("bilateral tone"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("bilateral tone"),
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
    [x, y, z]: [u32; 3],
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
        label: Some("bilateral tone"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(x, y, z);
}
