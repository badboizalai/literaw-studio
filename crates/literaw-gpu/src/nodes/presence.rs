//! SPEC-P05 N10 presence: dehaze, clarity, texture (plan §5). The caller computes `S` and `A`
//! on the CPU, and owns the lifetime of the coefficient grids.
//!
//! CHG-0076: default builds use bilateral clarity and luminance-percentile dehaze.

use std::sync::OnceLock;

use wgpu::util::DeviceExt;
use wgpu::{BindingResource, ComputePipeline, Texture, TextureFormat, TextureView};

/// Border that a tile's source needs on each side that is not an image edge (plan §10.2).
pub const HALO_PX: u32 = 32;

#[cfg(feature = "patent-review-filters")]
const MAX_RADIUS: u32 = 16;
const KERNEL_STD_DEVS: f64 = 3.0;

// Word offsets in `PresenceParamsGpu`.
const TEX: usize = 4;
const HAZE: usize = 12;
const HAZE_STEP: usize = 19;
#[cfg(not(feature = "patent-review-filters"))]
const VEIL_GEOMETRY: usize = 32;
const CLARITY_STEP: usize = 34;
const ROI: usize = 36;

#[cfg(not(feature = "patent-review-filters"))]
const VEIL_SHADER: &str = concat!(
    include_str!("../../shaders/presence/common.wgsl"),
    include_str!("../../shaders/presence/light.wgsl"),
    include_str!("../../shaders/presence/veil_grid.wgsl"),
);

#[cfg(feature = "patent-review-filters")]
const GRID_SLICE: &str = include_str!("../../shaders/presence/guided_slice.wgsl");
#[cfg(not(feature = "patent-review-filters"))]
const GRID_SLICE: &str = concat!(
    include_str!("../../shaders/presence/grid_slice.wgsl"),
    include_str!("../../shaders/presence/clarity_splat.wgsl"),
);

#[cfg(not(feature = "patent-review-filters"))]
struct GridConsts;

#[cfg(not(feature = "patent-review-filters"))]
impl GridConsts {
    const RANGE_VERTICES: u32 = 46; // NZ in the N08 splat shader
    const MIN_CLARITY_STEP: u32 = 2;
    const HAZE_LEVEL: u8 = 3;
    const MIN_L3_EDGE: u32 = 16;
    const MIN_VEIL_CELL: u32 = 4;
    // Same relative radii as PresenceConsts in literaw-core.
    const PATCH_REL: f32 = 0.0075;
    const REFINE_REL: f32 = 0.02;
}

#[derive(Debug, thiserror::Error)]
pub enum PresenceError {
    #[error("expected a 160-byte PresenceParamsGpu uniform")]
    Uniform,
    #[error("presence sigma, normalization, radius, or epsilon is out of range")]
    Parameters,
    #[error("clarity and positive dehaze require their full-image coefficient grid")]
    MissingGrid,
    #[error("presence tile extends beyond the full image")]
    TileBounds,
}

/// A full-level RG32F grid and its source geometry, reusable across tiles.
pub struct CoefGrid {
    texture: Texture,
    source: wgpu::Extent3d,
    step: u32,
}

/// Incremental builder for a full-image clarity [`CoefGrid`] splatted from disjoint tiles.
#[cfg(not(feature = "patent-review-filters"))]
pub struct ClarityGridBuilder {
    splat_tex: Texture,
    source: wgpu::Extent3d,
    size: wgpu::Extent3d,
    step: u32,
    words: [u32; 40],
}

#[cfg(not(feature = "patent-review-filters"))]
impl ClarityGridBuilder {
    #[must_use]
    pub fn chunks(&self, max_edge: u32) -> Vec<crate::nodes::tone_bilateral::GridChunk> {
        crate::nodes::tone_bilateral::grid_chunks(
            [self.source.width, self.source.height],
            self.step,
            max_edge,
        )
    }

    /// Splats one disjoint source tile into its clarity grid cells.
    ///
    /// # Errors
    /// Invalid parameters in `Stage::new`.
    pub fn splat_chunk(
        &self,
        presence: &PresenceGpu,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        chunk: crate::nodes::tone_bilateral::GridChunk,
    ) -> Result<(), PresenceError> {
        let mut words = self.words;
        words[ROI..ROI + 4].copy_from_slice(&[
            chunk.src_origin[0],
            chunk.src_origin[1],
            chunk.grid_origin[0],
            chunk.grid_origin[1],
        ]);
        let stage = Stage::new(
            device,
            src,
            words,
            None,
            None,
            DEHAZE,
            presence.empty_clarity.as_ref().unwrap_or(src),
        )?;
        let splat = presence.variant(
            device,
            &presence.grids.splat,
            "splat_clarity",
            stage.variant,
        );
        let av = view(&self.splat_tex);
        let mut entries = stage.entries();
        entries[3] = (7, tex(&av));
        let dispatch_groups = [
            chunk.grid_count[0].div_ceil(8),
            chunk.grid_count[1].div_ceil(8),
            1,
        ];
        dispatch(device, enc, splat, dispatch_groups, &entries);
        Ok(())
    }

    /// Blurs the accumulated clarity grid along X, Y, Z and returns the finished [`CoefGrid`].
    #[must_use]
    pub fn finish(
        self,
        presence: &PresenceGpu,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
    ) -> CoefGrid {
        let grid = grid_texture(device, self.size);
        let [av, gv] = [&self.splat_tex, &grid].map(view);
        let cells = [
            self.size.width,
            self.size.height,
            self.size.depth_or_array_layers,
        ]
        .map(|n| n.div_ceil(4));
        for (axis, src, dst) in [
            ([1_i32, 0, 0, 0], &av, &gv),
            ([0, 1, 0, 0], &gv, &av),
            ([0, 0, 1, 0], &av, &gv),
        ] {
            filter(
                device,
                enc,
                presence.grids.blur(device),
                cells,
                &uniform(device, &axis),
                src,
                dst,
            );
        }
        CoefGrid {
            texture: grid,
            source: self.source,
            step: self.step,
        }
    }
}

/// N10 compute pipelines for one device.
pub struct PresenceGpu {
    module: wgpu::ShaderModule,
    /// `main` by slider bits; a variant compiles on first use.
    apply: [OnceLock<ComputePipeline>; 16],
    /// `ell` by slider bits.
    ell: [OnceLock<ComputePipeline>; 16],
    gauss_h: OnceLock<ComputePipeline>,
    gauss_v: OnceLock<ComputePipeline>,
    empty_clarity: Option<Texture>,
    #[cfg(not(feature = "patent-review-filters"))]
    grids: DefaultGrids,
    #[cfg(feature = "patent-review-filters")]
    guided: Guided,
}

#[cfg(not(feature = "patent-review-filters"))]
struct DefaultGrids {
    veil: OnceLock<[ComputePipeline; 3]>,
    splat: [OnceLock<ComputePipeline>; 2],
    blur: OnceLock<ComputePipeline>,
}

#[cfg(feature = "patent-review-filters")]
struct Guided {
    ratio: ComputePipeline,
    haze_moments: ComputePipeline,
    haze_coef: ComputePipeline,
    min_h: ComputePipeline,
    min_v: ComputePipeline,
    moments: ComputePipeline,
    coef: ComputePipeline,
    box_h: ComputePipeline,
    box_v: ComputePipeline,
}

const DEHAZE: usize = 1;
const CLARITY: usize = 2;
const TEXTURE: usize = 4;
const SKIN_PROTECT: usize = 8;

impl PresenceGpu {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            module: shader(
                device,
                &[
                    concat!(
                        include_str!("../../shaders/color/common.wgsl"),
                        include_str!("../../shaders/color/oklab.wgsl"),
                        include_str!("../../shaders/presence/common.wgsl"),
                        include_str!("../../shaders/presence/light.wgsl"),
                        include_str!("../../shaders/presence/presence_apply.wgsl"),
                    ),
                    GRID_SLICE,
                ]
                .concat(),
            ),
            apply: Default::default(),
            ell: Default::default(),
            gauss_h: OnceLock::new(),
            gauss_v: OnceLock::new(),
            #[cfg(feature = "patent-review-filters")]
            empty_clarity: None,
            #[cfg(not(feature = "patent-review-filters"))]
            empty_clarity: Some(grid_texture(device, wgpu::Extent3d::default())),
            #[cfg(feature = "patent-review-filters")]
            guided: Guided::new(device),
            #[cfg(not(feature = "patent-review-filters"))]
            grids: DefaultGrids::new(),
        }
    }

    /// Build a slider-independent luminance-percentile veil from a full level. The caller supplies
    /// L3 statistics `S` and `A` in `params` and may reuse the grid at other dehaze settings.
    ///
    /// # Errors
    /// Incorrect uniform size or invalid statistics or long edge.
    #[cfg(not(feature = "patent-review-filters"))]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn encode_veil_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        long_edge_px: f64,
        level: u8,
    ) -> Result<CoefGrid, PresenceError> {
        let mut words = uniform_words(params)?;
        if !valid_haze_stats(&words) || !(0.0..=f64::from(u32::MAX)).contains(&long_edge_px) {
            return Err(PresenceError::Parameters);
        }
        let source = src.size();
        let target_step = 1 << GridConsts::HAZE_LEVEL.saturating_sub(level);
        let mut step = 1;
        while step < target_step
            && source.width.div_ceil(step * 2) >= GridConsts::MIN_L3_EDGE
            && source.height.div_ceil(step * 2) >= GridConsts::MIN_L3_EDGE
        {
            step *= 2;
        }
        let l3_edge = long_edge_px / f64::from(step);
        let cell = ((l3_edge * f64::from(GridConsts::PATCH_REL)).round() as u32)
            .max(GridConsts::MIN_VEIL_CELL);
        let sigma = (l3_edge * f64::from(GridConsts::REFINE_REL)) as f32 / (2 * cell) as f32;
        words[VEIL_GEOMETRY..=CLARITY_STEP]
            .copy_from_slice(&[step as f32, cell as f32, sigma].map(f32::to_bits));
        let params = uniform(device, &words);
        let l3_size = grid_size(source, step);
        let size = grid_size(l3_size, cell);
        let [luma, raw, veil] =
            [l3_size, size, size].map(|size| texture(device, size, TextureFormat::Rg32Float));
        let [input, luma, raw, output] = [src, &luma, &raw, &veil].map(view);
        for (pipeline, (size, input, output)) in self.grids.veil(device).iter().zip([
            (l3_size, &input, &luma),
            (size, &luma, &raw),
            (size, &raw, &output),
        ]) {
            filter(
                device,
                enc,
                pipeline,
                groups(size, 16, 16),
                &params,
                input,
                output,
            );
        }
        Ok(CoefGrid {
            texture: veil,
            source,
            step: cell * step,
        })
    }

    /// Build the slider-independent `t̂` grid (plan §5.1) for a full image level. `S` and `A`
    /// come from `params`; the radii are in level pixels.
    ///
    /// # Errors
    /// Incorrect uniform size, or an invalid radius, epsilon, `S`, or `A`.
    #[cfg(feature = "patent-review-filters")]
    #[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
    pub fn encode_haze_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        patch_px: u32,
        refine_px: f32,
        epsilon: f32,
    ) -> Result<CoefGrid, PresenceError> {
        let mut words = uniform_words(params)?;
        if !valid_haze_stats(&words) {
            return Err(PresenceError::Parameters);
        }
        let (step, radius) = box_geometry(f64::from(refine_px), epsilon)?;
        words[HAZE_STEP] = (step as f32).to_bits();
        let params = uniform(device, &words);
        let g = &self.guided;
        let source = src.size();
        let input = view(src);

        // shortcut: the dark channel is full resolution (2 × R32F, 192 MB at 24 MP L0), above the
        // §5 limit of 48 MB there; build it in bands when N10 runs at L0 in the app.
        let [dark, tmp] = [(); 2].map(|()| view(&texture(device, source, TextureFormat::R32Float)));
        let square = groups(source, 16, 16);
        dispatch(
            device,
            enc,
            &g.ratio,
            square,
            &[
                (0, params.as_entire_binding()),
                (1, tex(&input)),
                (3, tex(&dark)),
            ],
        );
        // Successive windows add their radii, so larger patches stay exact.
        let mut left = patch_px;
        while left > 0 {
            let radius = uniform(device, &left.min(MAX_RADIUS));
            left -= left.min(MAX_RADIUS);
            filter(
                device,
                enc,
                &g.min_h,
                groups(source, 256, 1),
                &radius,
                &dark,
                &tmp,
            );
            filter(device, enc, &g.min_v, square, &radius, &tmp, &dark);
        }

        let size = grid_size(source, step);
        let [guide, cross] =
            [(); 2].map(|()| view(&texture(device, size, TextureFormat::Rg32Float)));
        let grid = texture(device, size, TextureFormat::Rg32Float);
        let out = view(&grid);
        let square = groups(size, 16, 16);
        dispatch(
            device,
            enc,
            &g.haze_moments,
            square,
            &[
                (0, params.as_entire_binding()),
                (1, tex(&input)),
                (2, tex(&dark)),
                (4, tex(&guide)),
                (5, tex(&cross)),
            ],
        );
        let radius = uniform(device, &radius);
        for moments in [&guide, &cross] {
            g.smooth(device, enc, size, &radius, moments, &out, moments);
        }
        let epsilon = uniform(device, &epsilon);
        // `cross` becomes the scratch texture once the coefficients are in `out`.
        dispatch(
            device,
            enc,
            &g.haze_coef,
            square,
            &[
                (0, epsilon.as_entire_binding()),
                (1, tex(&guide)),
                (2, tex(&out)),
                (3, tex(&cross)),
            ],
        );
        g.smooth(device, enc, size, &radius, &out, &cross, &out);
        Ok(CoefGrid {
            texture: grid,
            source,
            step,
        })
    }

    /// Starts a tiled clarity grid build for a full image level without a full-size source texture.
    ///
    /// # Errors
    /// Incorrect uniform size or invalid radius or epsilon.
    #[cfg(not(feature = "patent-review-filters"))]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn begin_clarity_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        full_size: [u32; 2],
        params: &P,
        radius_px: impl Into<f64>,
        epsilon: f32,
    ) -> Result<ClarityGridBuilder, PresenceError> {
        let radius_px = radius_px.into();
        if !radius_px.is_finite() || radius_px < 0.0 || !positive(epsilon) {
            return Err(PresenceError::Parameters);
        }
        let mut words = uniform_words(params)?;
        let step = ((radius_px / 2.0).ceil() as u32).max(GridConsts::MIN_CLARITY_STEP);
        words[CLARITY_STEP] = (step as f32).to_bits();
        let source = wgpu::Extent3d {
            width: full_size[0],
            height: full_size[1],
            depth_or_array_layers: 1,
        };
        let size = wgpu::Extent3d {
            width: source.width.div_ceil(step) + 1,
            height: source.height.div_ceil(step) + 1,
            depth_or_array_layers: GridConsts::RANGE_VERTICES,
        };
        Ok(ClarityGridBuilder {
            splat_tex: grid_texture(device, size),
            source,
            size,
            step,
            words,
        })
    }

    /// Build the clarity base grid (plan §5.2) from ℓ of the dehazed full image level. The grid
    /// depends on the dehaze slider in `params`, not on clarity. Radius is in level pixels.
    ///
    /// # Errors
    /// Incorrect uniform size, invalid radius or epsilon, or a missing or mismatched haze grid.
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(
        not(feature = "patent-review-filters"),
        allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )
    )]
    pub fn encode_clarity_grid<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        haze: Option<&CoefGrid>,
        radius_px: impl Into<f64>,
        epsilon: f32,
    ) -> Result<CoefGrid, PresenceError> {
        let radius_px = radius_px.into();
        #[cfg(feature = "patent-review-filters")]
        let (step, radius) = box_geometry(radius_px, epsilon)?;
        #[cfg(not(feature = "patent-review-filters"))]
        if !radius_px.is_finite() || radius_px < 0.0 || !positive(epsilon) {
            return Err(PresenceError::Parameters);
        }
        #[cfg(not(feature = "patent-review-filters"))]
        {
            let mut words = uniform_words(params)?;
            let step = ((radius_px / 2.0).ceil() as u32).max(GridConsts::MIN_CLARITY_STEP);
            words[CLARITY_STEP] = (step as f32).to_bits();
            let stage = Stage::new(
                device,
                src,
                words,
                haze,
                None,
                DEHAZE,
                self.empty_clarity.as_ref().unwrap_or(src),
            )?;
            let splat = self.variant(device, &self.grids.splat, "splat_clarity", stage.variant);
            Ok(self.grids.encode_clarity(device, enc, &stage, step, splat))
        }
        #[cfg(feature = "patent-review-filters")]
        {
            let stage = Stage::new(device, src, uniform_words(params)?, haze, None, DEHAZE, src)?;
            let source = src.size();
            let ell = view(&texture(device, source, TextureFormat::R32Float));
            self.encode_ell(device, enc, &stage, &ell);
            let g = &self.guided;
            let size = grid_size(source, step);
            let grid = texture(device, size, TextureFormat::Rg32Float);
            let out = view(&grid);
            let tmp = view(&texture(device, size, TextureFormat::Rg32Float));
            let square = groups(size, 16, 16);
            let [step_uniform, radius] = [step, radius].map(|v| uniform(device, &v));
            let epsilon = uniform(device, &epsilon);
            filter(device, enc, &g.moments, square, &step_uniform, &ell, &tmp);
            g.smooth(device, enc, size, &radius, &tmp, &out, &tmp);
            filter(device, enc, &g.coef, square, &epsilon, &tmp, &out);
            g.smooth(device, enc, size, &radius, &out, &tmp, &out);
            Ok(CoefGrid {
                texture: grid,
                source,
                step,
            })
        }
    }

    /// Apply N10 to a level tile. `roi.xy` in `PresenceParamsGpu` is the origin of `src` at this
    /// level. Texture needs [`HALO_PX`] of real pixels around the part of the tile that is kept.
    /// Neutral sliders return the input texture handle.
    ///
    /// # Errors
    /// Incorrect uniform size or values, missing required grid, or tile outside a grid's source.
    pub fn encode_tile<P: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &Texture,
        params: &P,
        haze: Option<&CoefGrid>,
        clarity: Option<&CoefGrid>,
    ) -> Result<Texture, PresenceError> {
        let words = uniform_words(params)?;
        let stage = Stage::new(
            device,
            src,
            words,
            haze,
            clarity,
            usize::MAX,
            self.empty_clarity.as_ref().unwrap_or(src),
        )?;
        if stage.variant & (DEHAZE | CLARITY | TEXTURE) == 0 {
            return Ok(src.clone());
        }
        let size = src.size();
        let detail = if stage.variant & TEXTURE == 0 {
            stage.src.clone()
        } else {
            let kernel = uniform(device, &gauss_kernel([words[TEX], words[TEX + 1]])?);
            let ell = view(&texture(device, size, TextureFormat::R32Float));
            self.encode_ell(device, enc, &stage, &ell);
            let bands = view(&texture(device, size, TextureFormat::Rg32Float));
            let (row, square) = (groups(size, 256, 1), groups(size, 16, 16));
            let gauss_h = self.gauss_h.get_or_init(|| {
                pipeline(
                    device,
                    &shader(device, include_str!("../../shaders/presence/gauss_h.wgsl")),
                    "main",
                    &[],
                )
            });
            let gauss_v = self.gauss_v.get_or_init(|| {
                pipeline(
                    device,
                    &shader(device, include_str!("../../shaders/presence/gauss_v.wgsl")),
                    "main",
                    &[],
                )
            });
            filter(device, enc, gauss_h, row, &kernel, &ell, &bands);
            filter(device, enc, gauss_v, square, &kernel, &bands, &ell);
            ell
        };
        let out = texture(device, size, TextureFormat::Rgba16Float);
        let dst = view(&out);
        let mut entries = stage.entries();
        entries.extend([(4, tex(&detail)), (5, tex(&dst))]);
        let pipeline = self.variant(device, &self.apply, "main", stage.variant);
        dispatch(device, enc, pipeline, groups(size, 16, 16), &entries);
        Ok(out)
    }

    /// Write ℓ after the dehaze and clarity stages of `stage`.
    fn encode_ell(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        stage: &Stage,
        dst: &TextureView,
    ) {
        let mut entries = stage.entries();
        entries.push((6, tex(dst)));
        let pipeline = self.variant(device, &self.ell, "ell", stage.variant & !TEXTURE);
        let groups = groups(dst.texture().size(), 16, 16);
        dispatch(device, enc, pipeline, groups, &entries);
    }

    fn variant<'a>(
        &self,
        device: &wgpu::Device,
        cache: &'a [OnceLock<ComputePipeline>],
        entry: &str,
        variant: usize,
    ) -> &'a ComputePipeline {
        cache[variant].get_or_init(|| {
            let on = |bit| f64::from(u8::from(variant & bit != 0));
            pipeline(
                device,
                &self.module,
                entry,
                &[
                    ("HAS_DEHAZE", on(DEHAZE)),
                    ("HAS_CLARITY", on(CLARITY)),
                    ("HAS_TEXTURE", on(TEXTURE)),
                    ("SKIN_PROTECT", on(SKIN_PROTECT)),
                ],
            )
        })
    }
}

#[cfg(not(feature = "patent-review-filters"))]
impl DefaultGrids {
    fn new() -> Self {
        Self {
            veil: OnceLock::new(),
            splat: Default::default(),
            blur: OnceLock::new(),
        }
    }

    fn veil(&self, device: &wgpu::Device) -> &[ComputePipeline; 3] {
        self.veil.get_or_init(|| {
            let veil = shader(device, VEIL_SHADER);
            ["downsample", "percentile", "smooth_veil"]
                .map(|entry| pipeline(device, &veil, entry, &[]))
        })
    }

    fn blur(&self, device: &wgpu::Device) -> &ComputePipeline {
        self.blur.get_or_init(|| {
            let blur = shader(
                device,
                include_str!("../../shaders/tone/bilateral_blur.wgsl"),
            );
            pipeline(device, &blur, "main", &[])
        })
    }

    fn encode_clarity(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        stage: &Stage,
        step: u32,
        splat: &ComputePipeline,
    ) -> CoefGrid {
        let source = stage.src.texture().size();
        let size = wgpu::Extent3d {
            width: source.width.div_ceil(step) + 1,
            height: source.height.div_ceil(step) + 1,
            depth_or_array_layers: GridConsts::RANGE_VERTICES,
        };
        let [a, grid] = [(); 2].map(|()| grid_texture(device, size));
        let [av, gv] = [&a, &grid].map(view);
        let mut entries = stage.entries();
        entries[3] = (7, tex(&av));
        dispatch(device, enc, splat, groups(size, 8, 8), &entries);
        let cells = [size.width, size.height, size.depth_or_array_layers].map(|n| n.div_ceil(4));
        for (axis, src, dst) in [
            ([1_i32, 0, 0, 0], &av, &gv),
            ([0, 1, 0, 0], &gv, &av),
            ([0, 0, 1, 0], &av, &gv),
        ] {
            filter(
                device,
                enc,
                self.blur(device),
                cells,
                &uniform(device, &axis),
                src,
                dst,
            );
        }
        CoefGrid {
            texture: grid,
            source,
            step,
        }
    }
}

#[cfg(feature = "patent-review-filters")]
impl Guided {
    fn new(device: &wgpu::Device) -> Self {
        let compute = |src| pipeline(device, &shader(device, src), "main", &[]);
        let haze = shader(
            device,
            concat!(
                include_str!("../../shaders/presence/common.wgsl"),
                include_str!("../../shaders/presence/light.wgsl"),
                include_str!("../../shaders/presence/haze.wgsl"),
            ),
        );
        Self {
            ratio: pipeline(device, &haze, "ratio", &[]),
            haze_moments: pipeline(device, &haze, "moments", &[]),
            haze_coef: compute(include_str!("../../shaders/presence/haze_coef.wgsl")),
            min_h: compute(include_str!("../../shaders/common/min_h.wgsl")),
            min_v: compute(include_str!("../../shaders/common/min_v.wgsl")),
            moments: compute(include_str!("../../shaders/presence/moments.wgsl")),
            coef: compute(include_str!("../../shaders/tone/guided_coef.wgsl")),
            box_h: compute(include_str!("../../shaders/common/box_h.wgsl")),
            box_v: compute(include_str!("../../shaders/common/box_v.wgsl")),
        }
    }

    /// Box mean from `src` to `dst` (which may be the same texture) through `tmp`.
    #[allow(clippy::too_many_arguments)]
    fn smooth(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        size: wgpu::Extent3d,
        radius: &wgpu::Buffer,
        src: &TextureView,
        tmp: &TextureView,
        dst: &TextureView,
    ) {
        filter(
            device,
            enc,
            &self.box_h,
            groups(size, 256, 1),
            radius,
            src,
            tmp,
        );
        filter(
            device,
            enc,
            &self.box_v,
            groups(size, 16, 16),
            radius,
            tmp,
            dst,
        );
    }
}

/// Validated inputs of `presence_apply.wgsl` and its pipeline variant.
struct Stage {
    variant: usize,
    params: wgpu::Buffer,
    src: TextureView,
    haze: TextureView,
    clarity: TextureView,
}

impl Stage {
    /// `mask` limits the slider stages that run.
    #[allow(clippy::cast_precision_loss)] // steps are powers of two
    fn new(
        device: &wgpu::Device,
        src: &Texture,
        mut words: [u32; 40],
        haze: Option<&CoefGrid>,
        clarity: Option<&CoefGrid>,
        mask: usize,
        empty_clarity: &Texture,
    ) -> Result<Self, PresenceError> {
        let [k_tex, k_clar, d, skin] = [0, 1, 2, 3].map(|i| f32::from_bits(words[i]));
        let bit = |on, bit| if on { bit } else { 0 };
        let variant = mask
            & (bit(d != 0.0, DEHAZE)
                | bit(k_clar != 0.0, CLARITY)
                | bit(k_tex != 0.0, TEXTURE)
                | bit(skin != 0.0 && (k_tex > 0.0 || k_clar > 0.0), SKIN_PROTECT));
        if variant & DEHAZE != 0 && !positive(f32::from_bits(words[HAZE])) {
            return Err(PresenceError::Parameters);
        }
        let origin = [words[ROI], words[ROI + 1]];
        let mut bind = |needed: bool, grid: Option<&CoefGrid>, step: usize, empty: &Texture| {
            if !needed {
                return Ok(view(empty)); // the binding exists in every variant
            }
            let grid = grid.ok_or(PresenceError::MissingGrid)?;
            if origin[0].saturating_add(src.width()) > grid.source.width
                || origin[1].saturating_add(src.height()) > grid.source.height
            {
                return Err(PresenceError::TileBounds);
            }
            words[step] = (grid.step as f32).to_bits();
            Ok(view(&grid.texture))
        };
        let haze = bind(variant & DEHAZE != 0 && d > 0.0, haze, HAZE_STEP, src)?;
        let clarity = bind(variant & CLARITY != 0, clarity, CLARITY_STEP, empty_clarity)?;
        Ok(Self {
            variant,
            params: uniform(device, &words),
            src: view(src),
            haze,
            clarity,
        })
    }

    fn entries(&self) -> Vec<(u32, BindingResource<'_>)> {
        vec![
            (0, self.params.as_entire_binding()),
            (1, tex(&self.src)),
            (2, tex(&self.haze)),
            (3, tex(&self.clarity)),
        ]
    }
}

fn valid_haze_stats(words: &[u32; 40]) -> bool {
    positive(f32::from_bits(words[HAZE]))
        && words[HAZE + 4..HAZE + 7]
            .iter()
            .all(|&a| positive(f32::from_bits(a)))
}

fn positive(v: f32) -> bool {
    v.is_finite() && v > 0.0
}

fn uniform_words(params: &impl bytemuck::Pod) -> Result<[u32; 40], PresenceError> {
    // PresenceParamsGpu belongs to literaw-core, which already depends on this crate.
    bytemuck::try_pod_read_unaligned(bytemuck::bytes_of(params)).map_err(|_| PresenceError::Uniform)
}

/// Radius and one-sided weights `(G_σ1, G_σ2)` for `gauss_h/v.wgsl`, normalized like the CPU.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn gauss_kernel(sigma_bits: [u32; 2]) -> Result<[[u32; 4]; 34], PresenceError> {
    let sigmas = sigma_bits.map(f32::from_bits);
    if !sigmas.into_iter().all(positive) {
        return Err(PresenceError::Parameters);
    }
    let mut kernel = [[0; 4]; 34];
    for (band, sigma) in sigmas.map(f64::from).into_iter().enumerate() {
        // Long edges above 13 333 px need more than 32 px for 3σ₂; the halo cuts the tail there.
        let radius = (KERNEL_STD_DEVS * sigma).ceil().min(f64::from(HALO_PX)) as u32;
        let weight = |i: u32| (-0.5 * (f64::from(i) / sigma).powi(2)).exp();
        let sum = 1.0 + 2.0 * (1..=radius).map(weight).sum::<f64>();
        kernel[0][0] = kernel[0][0].max(radius);
        for i in 0..=radius {
            kernel[1 + i as usize][band] = ((weight(i) / sum) as f32).to_bits();
        }
    }
    Ok(kernel)
}

/// Cell size and box radius on the reduced grid (plan §4.2).
#[cfg(feature = "patent-review-filters")]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn box_geometry(radius_px: f64, epsilon: f32) -> Result<(u32, u32), PresenceError> {
    if !radius_px.is_finite() || radius_px < 0.0 || !positive(epsilon) {
        return Err(PresenceError::Parameters);
    }
    let (radius, max) = (radius_px, f64::from(MAX_RADIUS));
    let step = 1u32 << (radius / max).max(1.0).log2().ceil().clamp(0.0, 20.0) as u32;
    Ok((step, (radius / f64::from(step)).round().min(max) as u32))
}

fn grid_size(source: wgpu::Extent3d, step: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: source.width.div_ceil(step),
        height: source.height.div_ceil(step),
        depth_or_array_layers: 1,
    }
}

fn groups(size: wgpu::Extent3d, x: u32, y: u32) -> [u32; 3] {
    [size.width.div_ceil(x), size.height.div_ceil(y), 1]
}

fn view(texture: &Texture) -> TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn tex(view: &TextureView) -> BindingResource<'_> {
    BindingResource::TextureView(view)
}

fn uniform<T: bytemuck::Pod>(device: &wgpu::Device, value: &T) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("presence uniform"),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

fn texture(device: &wgpu::Device, size: wgpu::Extent3d, format: TextureFormat) -> Texture {
    texture_with_dimension(device, size, format, wgpu::TextureDimension::D2)
}

#[cfg(not(feature = "patent-review-filters"))]
fn grid_texture(device: &wgpu::Device, size: wgpu::Extent3d) -> Texture {
    texture_with_dimension(
        device,
        size,
        TextureFormat::Rg32Float,
        wgpu::TextureDimension::D3,
    )
}

fn texture_with_dimension(
    device: &wgpu::Device,
    size: wgpu::Extent3d,
    format: TextureFormat,
    dimension: wgpu::TextureDimension,
) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("presence texture"),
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

fn shader(device: &wgpu::Device, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("presence"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    constants: &[(&str, f64)],
) -> ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("presence"),
        layout: None,
        module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions {
            constants,
            ..Default::default()
        },
        cache: None,
    })
}

/// One pass with the uniform, source, and destination at bindings 0, 1, and 2.
fn filter(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    pipeline: &ComputePipeline,
    groups: [u32; 3],
    params: &wgpu::Buffer,
    src: &TextureView,
    dst: &TextureView,
) {
    let entries = [
        (0, params.as_entire_binding()),
        (1, tex(src)),
        (2, tex(dst)),
    ];
    dispatch(device, enc, pipeline, groups, &entries);
}

fn dispatch(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    pipeline: &ComputePipeline,
    groups: [u32; 3],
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
        label: Some("presence"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
}
