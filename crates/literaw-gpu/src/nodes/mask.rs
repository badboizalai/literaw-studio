//! SPEC-M01 T-M01-08 — GPU mask passes: analytic + combine (`mask_analytic.wgsl`),
//! tile-binned brush dabs (`mask_dabs.wgsl`), and refine/feather/resample (`mask_feather.wgsl`).
//!
//! Contract structs [`DabGpu`] (48 B) and [`MaskGpuParams`] (128 B) match
//! `specs/features/SPEC-M01-mask-engine/contracts/mask_types.rs` and are verified via Naga in
//! `tests/mask_layout.rs`.

use std::sync::Arc;

use wgpu::util::DeviceExt;
use wgpu::{BindingResource, BufferUsages, ComputePipeline, Texture, TextureFormat, TextureUsages};

pub const MASK_ANALYTIC_WGSL: &str = concat!(
    include_str!("../../shaders/color/oklab.wgsl"),
    "\n",
    include_str!("../../shaders/mask/mask_analytic.wgsl"),
);
pub const MASK_DABS_WGSL: &str = include_str!("../../shaders/mask/mask_dabs.wgsl");
pub const MASK_FEATHER_WGSL: &str = include_str!("../../shaders/mask/mask_feather.wgsl");

/// Edge of one dab bin tile in output pixels (SPEC-M01 plan §2.3).
pub const DAB_BIN_SIZE: u32 = 64;

/// `DabGpu::flags` bit 0: erase stroke.
pub const DAB_FLAG_ERASE: u32 = 1 << 0;
/// `DabGpu::flags` bit 1: Auto Mask enabled.
pub const DAB_FLAG_AUTO_MASK: u32 = 1 << 1;

// ---------- Contract GPU structs (bytemuck; offsets checked in tests/mask_layout.rs) ----------

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DabGpu {
    pub c: [f32; 2], // khung O, đơn vị ℓ
    pub r_eff: f32,  // ℓ
    pub flow_eff: f32,
    pub density: f32,
    pub feather: f32,
    pub stroke_idx: u32,
    pub flags: u32,      // bit0 erase, bit1 auto_mask
    pub c_ref: [f32; 4], // Oklab (w = 0)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaskGpuParams {
    pub kind: u32, // 0 linear 1 radial 2 luminance 3 color 4 raster-tex
    pub op: u32,   // 0 add 1 subtract 2 intersect
    pub invert: u32,
    pub opacity: f32,
    pub p: [f32; 8], // tham số theo kind (p0,p1 | c,rx,ry,cos,sin,f | lo,hi,s | r,s,n)
    pub samples: [[f32; 4]; 5],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AnalyticView {
    pub size: [u32; 2],
    pub o_scale: [f32; 2],
    pub is_base: u32,
    pub raster_is_u16: u32,
    #[allow(clippy::pub_underscore_fields)] // matches WGSL layout
    pub _pad: [u32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DabsView {
    pub size: [u32; 2],
    pub o_scale: [f32; 2],
    pub bins_x: u32,
    pub row_words: u32,
    pub level_scale: f32,
    pub has_guide: u32,
    pub base_size: [u32; 2],
    pub guide_size: [u32; 2],
    pub guide_offset: [u32; 2],
    #[allow(clippy::pub_underscore_fields)] // matches WGSL layout
    pub _pad: [u32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaskFeatherParams {
    pub src_size: [u32; 2],
    pub roi_origin: [u32; 2],
    pub roi_size: [u32; 2],
    pub contrast: f32,
    pub spatial_exp: f32,
    pub smooth_radius: u32,
    pub blur_radius: u32,
    pub from_level: u32,
    pub to_level: u32,
    pub invert: u32,
    pub opacity: f32,
    #[allow(clippy::pub_underscore_fields)] // matches WGSL layout
    pub _pad: [u32; 2],
}

impl MaskGpuParams {
    /// Pack a linear gradient (`REQ-M01-04`). Precomputes `d_l / |d_l|^2` in f64.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn linear(
        p0: [f32; 2],
        p1: [f32; 2],
        o_pixel_size: [u32; 2],
        op: u32,
        invert: u32,
        opacity: f32,
    ) -> Self {
        let long = f64::from(o_pixel_size[0].max(o_pixel_size[1]).max(1));
        let d = [
            (f64::from(p1[0]) - f64::from(p0[0])) * f64::from(o_pixel_size[0]) / long,
            (f64::from(p1[1]) - f64::from(p0[1])) * f64::from(o_pixel_size[1]) / long,
        ];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let (dir_x, dir_y, valid) = if len2 == 0.0 {
            (0.0, 0.0, 0.0)
        } else {
            ((d[0] / len2) as f32, (d[1] / len2) as f32, 1.0)
        };
        Self {
            kind: 0,
            op,
            invert,
            opacity,
            p: [p0[0], p0[1], p1[0], p1[1], dir_x, dir_y, valid, 0.0],
            samples: [[0.0; 4]; 5],
        }
    }

    /// Pack a radial gradient (`REQ-M01-05`). Precomputes `(cos, sin, f)` in f64.
    #[must_use]
    #[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
    pub fn radial(
        c: [f32; 2],
        r: [f32; 2],
        angle_deg: f32,
        edge: f32,
        o_pixel_size: [u32; 2],
        level: u8,
        op: u32,
        invert: u32,
        opacity: f32,
    ) -> Self {
        let [rx, ry] = r.map(f64::from);
        let long = f64::from(o_pixel_size[0].max(o_pixel_size[1]).max(1));
        let w_aa = 2f64.powi(level.into()) / long;
        let f = f64::from(edge).max(w_aa / rx.min(ry));
        let (sin, cos) = f64::from(angle_deg).to_radians().sin_cos();
        Self {
            kind: 1,
            op,
            invert,
            opacity,
            p: [
                c[0], c[1], r[0], r[1], cos as f32, sin as f32, f as f32, 0.0,
            ],
            samples: [[0.0; 4]; 5],
        }
    }

    /// Pack a luminance range (`REQ-M01-06`).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn luminance(lo: f32, hi: f32, smooth: f32, op: u32, invert: u32, opacity: f32) -> Self {
        let s = (0.5 * f64::from(smooth)).max(1e-9) as f32;
        Self {
            kind: 2,
            op,
            invert,
            opacity,
            p: [lo, hi, s, 0.0, 0.0, 0.0, 0.0, 0.0],
            samples: [[0.0; 4]; 5],
        }
    }

    /// Pack a color range (`REQ-M01-07`), up to 5 Oklab samples.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn color(
        samples: &[[f32; 3]],
        range: f32,
        smooth: f32,
        op: u32,
        invert: u32,
        opacity: f32,
    ) -> Self {
        let r = (0.30 * f64::from(range)) as f32;
        let s = (0.15 * f64::from(smooth) + 0.005) as f32;
        let n = samples.len().min(5);
        let mut packed = [[0.0; 4]; 5];
        for (dst, &src) in packed.iter_mut().zip(samples.iter().take(n)) {
            *dst = [src[0], src[1], src[2], 0.0];
        }
        Self {
            kind: 3,
            op,
            invert,
            opacity,
            p: [r, s, n as f32, 0.0, 0.0, 0.0, 0.0, 0.0],
            samples: packed,
        }
    }

    /// Pack a raster texture reference (`kind = 4`, brush R16 or AI R8/R32F).
    #[must_use]
    pub fn raster_tex(op: u32, invert: u32, opacity: f32) -> Self {
        Self {
            kind: 4,
            op,
            invert,
            opacity,
            p: [0.0; 8],
            samples: [[0.0; 4]; 5],
        }
    }
}

// ---------- Cache key & NodeCache hook (REQ-M01-19) ----------

/// Canonical payload for the REQ-M01-19 mask atlas cache key:
/// `blake3(mask_geom_hash ‖ level ‖ tile ‖ guide_ctx)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaskAtlasKeyInput {
    pub mask_geom_hash: [u8; 32],
    pub level: u8,
    pub tile: [u32; 4],
    pub guide_ctx: [u8; 32],
}

impl MaskAtlasKeyInput {
    /// Fixed-width little-endian byte payload to hash with `blake3`.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 81] {
        let mut out = [0u8; 81];
        out[0..32].copy_from_slice(&self.mask_geom_hash);
        out[32] = self.level;
        for (i, v) in self.tile.iter().enumerate() {
            out[33 + i * 4..37 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        out[49..81].copy_from_slice(&self.guide_ctx);
        out
    }
}

/// Texture cache bound to the pass's device and queue. The graph supplies the REQ-M01-19
/// digest and stores entries in the "mask atlas (A04/N14)" priority group.
pub trait MaskAtlasCache: Send + Sync {
    fn get(&self, key: &[u8; 32]) -> Option<Arc<Texture>>;
    fn insert(&self, key: [u8; 32], texture: Arc<Texture>, bytes: u64, level: u8);
}

// ---------- Pass inputs & errors ----------

#[derive(Debug, thiserror::Error)]
pub enum MaskGpuError {
    #[error("invalid mask pass dimensions or buffer length")]
    InvalidInput,
    #[error("mask texture exceeds device max dimension ({max} px)")]
    DimensionLimit { max: u32 },
    #[error("unsupported raster texture format: {0:?}")]
    UnsupportedRasterFormat(TextureFormat),
}

/// Raster texture bound to `mask_analytic.wgsl` when `params.kind == 4`.
#[derive(Clone, Copy)]
pub enum MaskRasterSource<'a> {
    /// `R8Unorm`, `R16Unorm`, or `R32Float`.
    Float(&'a Texture),
    /// `R16Uint` (0..=65535 normalized by 1/65535).
    Uint16(&'a Texture),
}

impl<'a> MaskRasterSource<'a> {
    /// Wraps a texture according to its format (`R16Uint` vs float-sampled formats).
    #[must_use]
    pub fn from_texture(tex: &'a Texture) -> Self {
        if tex.format() == TextureFormat::R16Uint {
            Self::Uint16(tex)
        } else {
            Self::Float(tex)
        }
    }
}

#[derive(Clone, Copy)]
pub struct MaskDabGuide<'a> {
    pub pixels: &'a [[f32; 3]],
    pub size: [u32; 2],
    pub offset: [u32; 2],
}

#[derive(Clone, Copy)]
pub struct MaskDabsInput<'a> {
    pub size: [u32; 2],
    pub o_pixel_size: [u32; 2],
    pub level: u8,
    /// Per-pixel frame-O coordinates `u = CoordMap::s_to_o(level, [x + 0.5, y + 0.5])`.
    pub uv_o: &'a [[f32; 2]],
    /// Dabs in strictly non-decreasing `(stroke_idx, dab_order)` order.
    pub dabs: &'a [DabGpu],
    /// Optional merged R8 raster `A₀` (`(bytes, [w, h])`, REQ-M01-18).
    pub base_r8: Option<(&'a [u8], [u32; 2])>,
    /// Optional neutral Oklab guide with a 1px halo at interior tile edges.
    pub guide: Option<MaskDabGuide<'a>>,
}

#[derive(Clone, Copy)]
pub struct MaskFeatherInput<'a> {
    /// Combined mask alpha (`R32Float`) at `from_level`.
    pub alpha: &'a Texture,
    /// Neutral Oklab guide matching `alpha` dimensions; required when `smooth_sigma_px >= 0.1`.
    pub guide: Option<&'a [[f32; 3]]>,
    pub contrast: f32,
    /// Spatial sigma (px at `from_level`) for JointBilateral; `< 0.1` skips smoothing.
    pub smooth_sigma_px: f32,
    /// Gaussian feather sigma (px at `from_level`); `<= 0` skips blur.
    pub blur_sigma_px: f32,
    pub from_level: u8,
    pub to_level: u8,
    pub roi_origin: [u32; 2],
    pub roi_size: [u32; 2],
    pub invert: bool,
    /// Mask opacity in `[0, 1]`.
    pub opacity: f32,
}

// ---------- GPU Pass Host ----------

pub struct MaskPass {
    analytic: ComputePipeline,
    dabs: ComputePipeline,
    refine: ComputePipeline,
    blur_h: ComputePipeline,
    blur_v: ComputePipeline,
    resample_finalize: ComputePipeline,
    dummy_alpha: Texture,
    dummy_integer: Texture,
    use_r16_unorm: bool,
}

impl MaskPass {
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let mk = |label, src: &'static str, entry| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let feather_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mask feather"),
            source: wgpu::ShaderSource::Wgsl(MASK_FEATHER_WGSL.into()),
        });
        let feather_pipe = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &feather_module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let one = wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        };
        let dummy_alpha = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mask dummy f32"),
            size: one,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::R32Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let dummy_integer = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mask dummy u16"),
            size: one,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::R16Uint,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self {
            analytic: mk("mask analytic", MASK_ANALYTIC_WGSL, "main"),
            dabs: mk("mask dabs", MASK_DABS_WGSL, "main"),
            refine: feather_pipe("refine_pass"),
            blur_h: feather_pipe("blur_h"),
            blur_v: feather_pipe("blur_v"),
            resample_finalize: feather_pipe("resample_finalize"),
            dummy_alpha,
            dummy_integer,
            use_r16_unorm: device
                .features()
                .contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM),
        }
    }

    /// Texture format produced by [`Self::encode_dabs`] (`R16Unorm` if supported, else `R16Uint`).
    #[must_use]
    pub fn dabs_format(&self) -> TextureFormat {
        if self.use_r16_unorm {
            TextureFormat::R16Unorm
        } else {
            TextureFormat::R16Uint
        }
    }

    /// Evaluate one analytic/range/raster component and optionally combine it onto `prev_alpha`.
    /// Returns an `R32Float` texture of dimensions `size`.
    ///
    /// # Errors
    /// Returns an error if dimensions are zero, exceed device limits, or buffer sizes mismatch.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_analytic(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        o_pixel_size: [u32; 2],
        uv_o: &[[f32; 2]],
        n14_input: &Texture,
        params: MaskGpuParams,
        prev_alpha: Option<&Texture>,
        raster: Option<MaskRasterSource<'_>>,
    ) -> Result<Texture, MaskGpuError> {
        validate_size(device, size)?;
        if o_pixel_size.contains(&0) || uv_o.len() != pixel_count(size) {
            return Err(MaskGpuError::InvalidInput);
        }
        if let Some(prev) = prev_alpha
            && [prev.width(), prev.height()] != size
        {
            return Err(MaskGpuError::InvalidInput);
        }
        let (normalized, integer, raster_is_u16) = match raster {
            Some(MaskRasterSource::Float(t)) => {
                if !matches!(
                    t.format(),
                    TextureFormat::R8Unorm | TextureFormat::R16Unorm | TextureFormat::R32Float
                ) {
                    return Err(MaskGpuError::UnsupportedRasterFormat(t.format()));
                }
                if [t.width(), t.height()] != size {
                    return Err(MaskGpuError::InvalidInput);
                }
                (t, &self.dummy_integer, 0u32)
            }
            Some(MaskRasterSource::Uint16(t)) => {
                if t.format() != TextureFormat::R16Uint {
                    return Err(MaskGpuError::UnsupportedRasterFormat(t.format()));
                }
                if [t.width(), t.height()] != size {
                    return Err(MaskGpuError::InvalidInput);
                }
                (&self.dummy_alpha, t, 1u32)
            }
            None => (&self.dummy_alpha, &self.dummy_integer, 0u32),
        };

        let view = AnalyticView {
            size,
            o_scale: o_scale(o_pixel_size),
            is_base: u32::from(prev_alpha.is_none()),
            raster_is_u16,
            _pad: [0; 2],
        };
        let params_buf = upload(
            device,
            "mask analytic params",
            bytemuck::bytes_of(&params),
            BufferUsages::UNIFORM,
        );
        let view_buf = upload(
            device,
            "mask analytic view",
            bytemuck::bytes_of(&view),
            BufferUsages::UNIFORM,
        );
        let uv_buf = upload(
            device,
            "mask uv_o",
            bytemuck::cast_slice(uv_o),
            BufferUsages::STORAGE,
        );
        let dst = r32f_texture(device, "mask alpha", size);
        let n14_view = n14_input.create_view(&wgpu::TextureViewDescriptor::default());
        let prev_view = prev_alpha
            .unwrap_or(&self.dummy_alpha)
            .create_view(&wgpu::TextureViewDescriptor::default());
        let normalized_view = normalized.create_view(&wgpu::TextureViewDescriptor::default());
        let integer_view = integer.create_view(&wgpu::TextureViewDescriptor::default());
        let dst_view = dst.create_view(&wgpu::TextureViewDescriptor::default());

        dispatch(
            device,
            enc,
            &self.analytic,
            [size[0].div_ceil(8), size[1].div_ceil(8)],
            &[
                (0, params_buf.as_entire_binding()),
                (1, view_buf.as_entire_binding()),
                (2, uv_buf.as_entire_binding()),
                (3, BindingResource::TextureView(&n14_view)),
                (4, BindingResource::TextureView(&prev_view)),
                (5, BindingResource::TextureView(&normalized_view)),
                (6, BindingResource::TextureView(&integer_view)),
                (7, BindingResource::TextureView(&dst_view)),
            ],
        );
        Ok(dst)
    }

    /// Rasterize brush dabs into an R16 texture (`R16Unorm` if supported, else `R16Uint`).
    /// Uses 64×64 pixel tile binning with fixed stroke/dab traversal order (no atomics).
    ///
    /// # Errors
    /// Returns an error if dimensions or buffer lengths are invalid.
    #[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // one dispatch and its bindings
    pub fn encode_dabs(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        input: MaskDabsInput<'_>,
    ) -> Result<Texture, MaskGpuError> {
        validate_size(device, input.size)?;
        if input.o_pixel_size.contains(&0) || input.uv_o.len() != pixel_count(input.size) {
            return Err(MaskGpuError::InvalidInput);
        }
        let (base_bytes, base_size) = match input.base_r8 {
            Some((bytes, sz)) => {
                if sz.contains(&0) || bytes.len() != pixel_count(sz) {
                    return Err(MaskGpuError::InvalidInput);
                }
                (bytes, sz)
            }
            None => (&[][..], [0, 0]),
        };
        let (guide_slice, guide_size, guide_offset, has_guide) = match input.guide {
            Some(MaskDabGuide {
                pixels: g,
                size: sz,
                offset: off,
            }) => {
                if sz.contains(&0)
                    || g.len() != pixel_count(sz)
                    || (0..2).any(|i| input.size[i] > sz[i].saturating_sub(off[i]))
                {
                    return Err(MaskGpuError::InvalidInput);
                }
                (g, sz, off, 1u32)
            }
            None => (&[[0.0; 3]][..], [1, 1], [0, 0], 0u32),
        };

        let scale = o_scale(input.o_pixel_size);
        let (bins_x, bin_starts, bin_indices) = bin_dabs(input.size, input.uv_o, scale, input.dabs);

        let row_bytes = (input.size[0] * 2).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let row_words = row_bytes / 4;
        let long = input.o_pixel_size[0].max(input.o_pixel_size[1]) as f32;
        let level_scale = long * 2f32.powi(-i32::from(input.level));

        let view = DabsView {
            size: input.size,
            o_scale: scale,
            bins_x,
            row_words,
            level_scale,
            has_guide,
            base_size,
            guide_size,
            guide_offset,
            _pad: [0; 2],
        };
        let view_buf = upload(
            device,
            "mask dabs view",
            bytemuck::bytes_of(&view),
            BufferUsages::UNIFORM,
        );
        let uv_buf = upload(
            device,
            "mask dabs uv_o",
            bytemuck::cast_slice(input.uv_o),
            BufferUsages::STORAGE,
        );
        let dummy_dab = [DabGpu {
            c: [0.0; 2],
            r_eff: 0.0,
            flow_eff: 0.0,
            density: 0.0,
            feather: 0.0,
            stroke_idx: 0,
            flags: 0,
            c_ref: [0.0; 4],
        }];
        let dabs_slice = if input.dabs.is_empty() {
            &dummy_dab[..]
        } else {
            input.dabs
        };
        let dabs_buf = upload(
            device,
            "mask dabs",
            bytemuck::cast_slice(dabs_slice),
            BufferUsages::STORAGE,
        );
        let starts_buf = upload(
            device,
            "mask bin starts",
            bytemuck::cast_slice(&bin_starts),
            BufferUsages::STORAGE,
        );
        let indices_buf = upload(
            device,
            "mask bin indices",
            bytemuck::cast_slice(&bin_indices),
            BufferUsages::STORAGE,
        );
        let mut padded_base = Vec::new();
        let base_words_bytes: &[u8] = if base_bytes.is_empty() {
            &[0u8; 4]
        } else if base_bytes.len().is_multiple_of(4) {
            base_bytes
        } else {
            padded_base.extend_from_slice(base_bytes);
            padded_base.resize(base_bytes.len().next_multiple_of(4), 0);
            &padded_base
        };
        let base_buf = upload(
            device,
            "mask base r8",
            base_words_bytes,
            BufferUsages::STORAGE,
        );
        let guide_buf = upload(
            device,
            "mask dabs guide",
            bytemuck::cast_slice(guide_slice),
            BufferUsages::STORAGE,
        );
        let packed = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mask dabs packed r16"),
            size: u64::from(row_bytes) * u64::from(input.size[1]),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        dispatch(
            device,
            enc,
            &self.dabs,
            [input.size[0].div_ceil(16), input.size[1].div_ceil(8)],
            &[
                (0, view_buf.as_entire_binding()),
                (1, uv_buf.as_entire_binding()),
                (2, dabs_buf.as_entire_binding()),
                (3, starts_buf.as_entire_binding()),
                (4, indices_buf.as_entire_binding()),
                (5, base_buf.as_entire_binding()),
                (6, guide_buf.as_entire_binding()),
                (7, packed.as_entire_binding()),
            ],
        );

        let extent = wgpu::Extent3d {
            width: input.size[0],
            height: input.size[1],
            depth_or_array_layers: 1,
        };
        let output = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mask dabs r16"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.dabs_format(),
            usage: TextureUsages::COPY_DST
                | TextureUsages::COPY_SRC
                | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        enc.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &packed,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: None,
                },
            },
            output.as_image_copy(),
            extent,
        );
        Ok(output)
    }

    /// Look up a brush raster, or submit its GPU work before publishing it to the shared cache.
    ///
    /// # Errors
    /// Propagates [`Self::encode_dabs`] validation errors.
    pub fn render_dabs_cached(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: MaskDabsInput<'_>,
        cache: &dyn MaskAtlasCache,
        key: [u8; 32],
    ) -> Result<Arc<Texture>, MaskGpuError> {
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let tex = Arc::new(self.encode_dabs(device, &mut enc, input)?);
        let bytes = u64::from(input.size[0]) * u64::from(input.size[1]) * 2;
        queue.submit([enc.finish()]);
        cache.insert(key, Arc::clone(&tex), bytes, input.level);
        Ok(tex)
    }

    /// Run `contrast → joint bilateral smooth → separable Gaussian feather → resample → invert →
    /// opacity` (`REQ-M01-11`, `REQ-M01-12`). Returns an `R32Float` texture of `roi_size`.
    ///
    /// # Errors
    /// Returns an error for empty/oversized regions, non-finite parameters, or missing guide.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::too_many_lines // keep the ordered passes and their bindings together
    )]
    pub fn encode_feather(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        input: MaskFeatherInput<'_>,
    ) -> Result<Texture, MaskGpuError> {
        let src_size = [input.alpha.width(), input.alpha.height()];
        validate_size(device, src_size)?;
        validate_size(device, input.roi_size)?;
        if !input.contrast.is_finite()
            || !input.smooth_sigma_px.is_finite()
            || input.smooth_sigma_px < 0.0
            || !input.blur_sigma_px.is_finite()
            || input.blur_sigma_px < 0.0
            || !input.opacity.is_finite()
        {
            return Err(MaskGpuError::InvalidInput);
        }
        let (smooth_radius, spatial_exp, guide_slice) = if input.smooth_sigma_px >= 0.1 {
            let Some(g) = input.guide else {
                return Err(MaskGpuError::InvalidInput);
            };
            if g.len() != pixel_count(src_size) {
                return Err(MaskGpuError::InvalidInput);
            }
            let r = (2.0 * input.smooth_sigma_px).ceil() as u32;
            (r, -0.5 / input.smooth_sigma_px.powi(2), g)
        } else {
            (0, 0.0, &[[0.0; 3]][..])
        };

        let blur_radius = if input.blur_sigma_px > 0.0 {
            (3.0 * input.blur_sigma_px).ceil() as u32
        } else {
            0
        };
        let weights = gaussian_kernel(input.blur_sigma_px, blur_radius);

        let params = MaskFeatherParams {
            src_size,
            roi_origin: input.roi_origin,
            roi_size: input.roi_size,
            contrast: input.contrast,
            spatial_exp,
            smooth_radius,
            blur_radius,
            from_level: u32::from(input.from_level),
            to_level: u32::from(input.to_level),
            invert: u32::from(input.invert),
            opacity: input.opacity,
            _pad: [0; 2],
        };
        let params_buf = upload(
            device,
            "mask feather params",
            bytemuck::bytes_of(&params),
            BufferUsages::UNIFORM,
        );
        let guide_buf = upload(
            device,
            "mask feather guide",
            bytemuck::cast_slice(guide_slice),
            BufferUsages::STORAGE,
        );
        let weights_buf = upload(
            device,
            "mask feather weights",
            bytemuck::cast_slice(&weights),
            BufferUsages::STORAGE,
        );

        let refined = r32f_texture(device, "mask refined", src_size);
        let src_view = input
            .alpha
            .create_view(&wgpu::TextureViewDescriptor::default());
        let refined_view = refined.create_view(&wgpu::TextureViewDescriptor::default());
        let work_groups = [src_size[0].div_ceil(8), src_size[1].div_ceil(8)];
        dispatch(
            device,
            enc,
            &self.refine,
            work_groups,
            &[
                (0, params_buf.as_entire_binding()),
                (1, BindingResource::TextureView(&src_view)),
                (2, guide_buf.as_entire_binding()),
                (4, BindingResource::TextureView(&refined_view)),
            ],
        );

        let blurred_tex = if blur_radius > 0 {
            let horiz = r32f_texture(device, "mask blur h", src_size);
            let vert = r32f_texture(device, "mask blur v", src_size);
            let horiz_view = horiz.create_view(&wgpu::TextureViewDescriptor::default());
            let vert_view = vert.create_view(&wgpu::TextureViewDescriptor::default());
            dispatch(
                device,
                enc,
                &self.blur_h,
                work_groups,
                &[
                    (0, params_buf.as_entire_binding()),
                    (1, BindingResource::TextureView(&refined_view)),
                    (3, weights_buf.as_entire_binding()),
                    (4, BindingResource::TextureView(&horiz_view)),
                ],
            );
            dispatch(
                device,
                enc,
                &self.blur_v,
                work_groups,
                &[
                    (0, params_buf.as_entire_binding()),
                    (1, BindingResource::TextureView(&horiz_view)),
                    (3, weights_buf.as_entire_binding()),
                    (4, BindingResource::TextureView(&vert_view)),
                ],
            );
            vert
        } else {
            refined
        };

        let blurred_view = blurred_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let output = r32f_texture(device, "mask final", input.roi_size);
        let output_view = output.create_view(&wgpu::TextureViewDescriptor::default());
        dispatch(
            device,
            enc,
            &self.resample_finalize,
            [input.roi_size[0].div_ceil(8), input.roi_size[1].div_ceil(8)],
            &[
                (0, params_buf.as_entire_binding()),
                (1, BindingResource::TextureView(&blurred_view)),
                (4, BindingResource::TextureView(&output_view)),
            ],
        );
        Ok(output)
    }

    /// Look up a feathered tile, or submit its GPU work before publishing it to the shared cache.
    /// Submit any work producing `input.alpha` on the same queue before calling this method.
    ///
    /// # Errors
    /// Propagates [`Self::encode_feather`] validation errors.
    pub fn render_feather_cached(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: MaskFeatherInput<'_>,
        cache: &dyn MaskAtlasCache,
        key: [u8; 32],
    ) -> Result<Arc<Texture>, MaskGpuError> {
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let tex = Arc::new(self.encode_feather(device, &mut enc, input)?);
        let bytes = u64::from(input.roi_size[0]) * u64::from(input.roi_size[1]) * 4;
        queue.submit([enc.finish()]);
        cache.insert(key, Arc::clone(&tex), bytes, input.to_level);
        Ok(tex)
    }
}

// ---------- Helpers ----------

fn validate_size(device: &wgpu::Device, size: [u32; 2]) -> Result<(), MaskGpuError> {
    if size.contains(&0) {
        return Err(MaskGpuError::InvalidInput);
    }
    let max = device.limits().max_texture_dimension_2d;
    if size[0] > max || size[1] > max {
        return Err(MaskGpuError::DimensionLimit { max });
    }
    Ok(())
}

fn pixel_count([w, h]: [u32; 2]) -> usize {
    w as usize * h as usize
}

#[allow(clippy::cast_precision_loss)]
fn o_scale(o: [u32; 2]) -> [f32; 2] {
    let long = o[0].max(o[1]) as f32;
    [o[0] as f32 / long, o[1] as f32 / long]
}

#[allow(clippy::cast_precision_loss)]
fn gaussian_kernel(sigma: f32, r: u32) -> Vec<f32> {
    if r == 0 {
        return vec![1.0];
    }
    let rf = r as f32;
    let mut k: Vec<f32> = (0..=2 * r)
        .map(|i| (-0.5 * ((i as f32 - rf) / sigma).powi(2)).exp())
        .collect();
    let sum: f32 = k.iter().sum();
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// Bin dabs into 64×64 pixel tiles preserving exact `(stroke_idx, dab_order)` order.
#[allow(clippy::cast_possible_truncation)]
fn bin_dabs(
    size: [u32; 2],
    uv_o: &[[f32; 2]],
    scale: [f32; 2],
    dabs: &[DabGpu],
) -> (u32, Vec<u32>, Vec<u32>) {
    let bins_x = size[0].div_ceil(DAB_BIN_SIZE);
    let bins_y = size[1].div_ceil(DAB_BIN_SIZE);
    let n_bins = (bins_x * bins_y) as usize;
    let mut bboxes = vec![
        [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        n_bins
    ];
    let w = size[0] as usize;
    for y in 0..size[1] {
        let by = (y / DAB_BIN_SIZE) as usize;
        let row = &uv_o[y as usize * w..(y as usize + 1) * w];
        for (x, u) in row.iter().enumerate() {
            let bx = x / DAB_BIN_SIZE as usize;
            let b = &mut bboxes[by * bins_x as usize + bx];
            let px = u[0] * scale[0];
            let py = u[1] * scale[1];
            b[0] = b[0].min(px);
            b[1] = b[1].min(py);
            b[2] = b[2].max(px);
            b[3] = b[3].max(py);
        }
    }
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); n_bins];
    for (k, d) in dabs.iter().enumerate() {
        let r_pad = d.r_eff + 1e-5;
        let r2 = r_pad * r_pad;
        for (b, list) in bboxes.iter().zip(&mut bins) {
            let nx = d.c[0].clamp(b[0], b[2]);
            let ny = d.c[1].clamp(b[1], b[3]);
            let dx = nx - d.c[0];
            let dy = ny - d.c[1];
            if dx * dx + dy * dy <= r2 {
                list.push(k as u32);
            }
        }
    }
    let mut starts = Vec::with_capacity(n_bins + 1);
    let mut total = 0u32;
    starts.push(0);
    for b in &bins {
        total += b.len() as u32;
        starts.push(total);
    }
    let mut indices = Vec::with_capacity((total as usize).max(1));
    for b in bins {
        indices.extend(b);
    }
    if indices.is_empty() {
        indices.push(0);
    }
    (bins_x, starts, indices)
}

fn upload(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

fn r32f_texture(device: &wgpu::Device, label: &str, size: [u32; 2]) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::R32Float,
        usage: TextureUsages::STORAGE_BINDING
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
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
        label: Some("mask pass bind"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(groups[0], groups[1], 1);
}
