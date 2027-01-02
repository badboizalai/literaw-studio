//! SPEC-P11 T-P11-21 (CHG-0085) — the preview Develop chain on the GPU: N05…N13, N17, N18 with one
//! submit and one readback at the end. The CPU executor of literaw-core is the reference; it
//! resolves the params into a [`DevelopFrame`] and renders every frame this chain cannot.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use literaw_color::dcp::DcpTables;
use wgpu::util::DeviceExt;

use crate::adapters::{Api, WARP_ID};
use crate::heal::{HealGpu, HealPatch, HealRoi};
use crate::megapass::{CURVE_LUT_LEN, GRADING_PARAMS_SIZE, HSL_PARAMS_SIZE, Look, MegaPass};
use crate::nodes::color_base::ColorBase;
use crate::nodes::demosaic::{Hq, Markesteijn, Normalize, Rcd, ZoomKernel};
use crate::nodes::detail::{AtrousDenoise, Sharpen, SharpenView};
use crate::nodes::effects::{EffectsGpu, EffectsStage};
use crate::nodes::geometry::Warp;
use crate::nodes::output::Output;
use crate::nodes::presence::{CoefGrid, PresenceGpu};
use crate::nodes::tone_bilateral::{BilateralGrid, BilateralTone};
use crate::selftest::{AdapterSummary, SelftestConfig, SelftestError, acquire_adapter, block_on};

/// A `#[repr(C)]` uniform of literaw-core, `N` × 16 bytes.
pub type Uniform<const N: usize> = [[u32; 4]; N];

/// N10D works on storage buffers, the other nodes on textures.
const COPY_WGSL: &str = "
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> px: array<vec4<f32>>;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16)
fn to_buffer(@builtin(global_invocation_id) id: vec3<u32>) {
  let size = textureDimensions(src);
  if (all(id.xy < size)) { px[id.y * size.x + id.x] = textureLoad(src, id.xy, 0); }
}

@compute @workgroup_size(16, 16)
fn to_texture(@builtin(global_invocation_id) id: vec3<u32>) {
  let size = textureDimensions(dst);
  if (all(id.xy < size)) { textureStore(dst, id.xy, vec4<f32>(px[id.y * size.x + id.x].rgb, 1.0)); }
}
";
const WG: u32 = 16;
/// A frame takes milliseconds; a GPU that needs longer than this hangs.
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
/// L2 and L3 of the open image.
const MAX_SOURCES: usize = 2;
/// Failed devices in a row before the GPU stays off.
const MAX_FAILURES: u32 = 3;

/// Resolved pre-N17 GPU stages shared between preview and tiled export.
#[derive(Clone)]
pub struct DevelopWorking {
    /// `ColorBaseParamsGpu`: N05, N06 and N07 in one pass.
    pub color: Uniform<14>,
    /// Packed DCP / LrProfile tables for N06.
    pub dcp: Option<Arc<DcpTables>>,
    pub tone: Option<ToneStage>,
    /// N09 LUT.
    pub curve: Option<Box<[f32; CURVE_LUT_LEN]>>,
    pub presence: Option<PresenceStage>,
    /// `SharpenParamsGpu`.
    pub sharpen: Option<Uniform<2>>,
    /// `HslParamsGpu`.
    pub hsl: Option<[u8; HSL_PARAMS_SIZE]>,
    /// `GradingParamsGpu`.
    pub grading: Option<[u8; GRADING_PARAMS_SIZE]>,
    /// N13 without a LUT: skin protection of the colour stack, 0…1.
    pub color_stack_skin: f32,
    pub effects: Option<EffectsStage>,
}

/// Image-wide 3D grids shared across all tiles of one GPU export.
#[derive(Default)]
pub struct ExportGrids {
    pub tone: Option<BilateralGrid>,
    pub clarity: Option<CoefGrid>,
}

/// Resolved params of one frame. A `None` stage is neutral and does not run.
#[derive(Clone)]
pub struct DevelopFrame {
    /// `ColorBaseParamsGpu`: N05, N06 and N07 in one pass.
    pub color: Uniform<14>,
    /// Packed DCP / `.lrprofile.json` HSM and LookTable when active (`intensity > 0`).
    pub dcp: Option<Arc<DcpTables>>,
    pub tone: Option<ToneStage>,
    /// N09 LUT.
    pub curve: Option<Box<[f32; CURVE_LUT_LEN]>>,
    pub presence: Option<PresenceStage>,
    /// `SharpenParamsGpu`.
    pub sharpen: Option<Uniform<2>>,
    /// `HslParamsGpu`.
    pub hsl: Option<[u8; HSL_PARAMS_SIZE]>,
    /// `GradingParamsGpu`.
    pub grading: Option<[u8; GRADING_PARAMS_SIZE]>,
    /// N13 without a LUT: skin protection of the colour stack, 0…1.
    pub color_stack_skin: f32,
    pub effects: Option<EffectsStage>,
    /// `WarpParamsGpu`.
    pub warp: Uniform<12>,
    pub out_size: [u32; 2],
    /// `OutputParamsGpu` of an analytic 8-bit target.
    pub output: Uniform<18>,
}

/// N08.
#[derive(Clone)]
pub struct ToneStage {
    /// `ToneParamsGpu`.
    pub params: Uniform<7>,
    /// Radius of the bilateral grid relative to the long edge; `None` for pointwise sliders.
    pub grid_radius: Option<f32>,
}

/// N10 without dehaze, whose statistics come from the CPU.
#[derive(Clone)]
pub struct PresenceStage {
    /// `PresenceParamsGpu`.
    pub params: Uniform<10>,
    /// Radius in level pixels and ε of the clarity grid.
    pub clarity: Option<(f64, f32)>,
}

/// A camera-native linear RGBA level of the preview pyramid.
pub struct DevelopSource<'a> {
    /// Names the pixels: equal keys are uploaded once.
    pub key: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [[f32; 4]],
}

/// Linear working RGB inside the chain, for the sampling commands.
pub struct Taps {
    /// After N05…N07, so with the exposure gain.
    pub base: Vec<f32>,
    /// After N08.
    pub tone: Vec<f32>,
}

pub struct Rendered {
    /// RGBA8 sRGB, `out_size`.
    pub rgba8: Vec<u8>,
    /// N17 sampled outside the source image (REQ-P10-14).
    pub out_of_bounds: bool,
    /// NaN/Inf components replaced at N16.
    pub effects_non_finite: u32,
    /// Pixels whose Orton decode was clamped in N16.
    pub effects_orton_clamped: u32,
    pub taps: Option<Taps>,
}

#[derive(Debug, thiserror::Error)]
pub enum DevelopError {
    /// Too large for this device; the device is fine.
    #[error("frame exceeds a device limit: {0}")]
    Limit(&'static str),
    #[error("GPU device lost")]
    Lost,
    #[error("GPU frame failed: {0}")]
    Failed(String),
}

pub(crate) fn failed(e: impl std::fmt::Display) -> DevelopError {
    DevelopError::Failed(e.to_string())
}

/// Interpolation kernel selected by the shared N04 resolver.
#[derive(Clone, Copy)]
pub enum DemosaicKernel<'a, T> {
    Rcd,
    Hq,
    XTrans { header: [u32; 4], taps: &'a [T] },
}

struct InFlightTile {
    readback: wgpu::Buffer,
    submission: Option<wgpu::SubmissionIndex>,
    rx: std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    rect: [u32; 4],
    row: u32,
}

/// The compiled chain of one device.
pub struct DevelopGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    lost: Arc<AtomicBool>,
    normalize: OnceLock<Normalize>,
    rcd: OnceLock<Rcd>,
    hq: OnceLock<Hq>,
    markesteijn: OnceLock<Markesteijn>,
    denoise: OnceLock<AtrousDenoise>,
    color: ColorBase,
    tone: OnceLock<BilateralTone>,
    presence: OnceLock<PresenceGpu>,
    sharpen: OnceLock<Sharpen>,
    mega: MegaPass,
    effects: Option<EffectsGpu>,
    warp: Warp,
    output: Output,
    heal: OnceLock<HealGpu>,
    to_buffer: wgpu::ComputePipeline,
    to_texture: wgpu::ComputePipeline,
    /// Uploaded levels, oldest first.
    sources: Vec<(u64, wgpu::Texture)>,
}

impl DevelopGpu {
    /// Takes over the device-lost callback of `device`.
    #[must_use]
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("develop copy"),
            source: wgpu::ShaderSource::Wgsl(COPY_WGSL.into()),
        });
        let [to_buffer, to_texture] = ["to_buffer", "to_texture"].map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        });
        Self {
            normalize: OnceLock::new(),
            rcd: OnceLock::new(),
            hq: OnceLock::new(),
            markesteijn: OnceLock::new(),
            denoise: OnceLock::new(),
            color: ColorBase::new(&device),
            tone: OnceLock::new(),
            presence: OnceLock::new(),
            sharpen: OnceLock::new(),
            mega: MegaPass::new(&device, &queue, wgpu::TextureFormat::Rgba16Float),
            effects: None,
            warp: Warp::new(&device),
            output: Output::new(&device, &queue),
            heal: OnceLock::new(),
            to_buffer,
            to_texture,
            sources: Vec::new(),
            lost,
            device,
            queue,
        }
    }

    fn open(choice: &GpuChoice) -> Result<Self, SelftestError> {
        let (adapter, _) = preview_adapter(choice)?;
        let info = adapter.get_info();
        tracing::info!(
            name = %info.name, backend = ?info.backend, kind = ?info.device_type,
            driver = %info.driver_info, "develop GPU adapter chosen"
        );
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("develop"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|err| {
            tracing::warn!(error = %err, "develop GPU device not created");
            SelftestError::DeviceLost
        })?;
        Ok(Self::new(device, queue))
    }

    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    #[must_use]
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// Builds the full-image bilateral tone and clarity grids for tiled export using disjoint
    /// chunks (bounded VRAM regardless of megapixel count).
    ///
    /// # Errors
    /// Returns an error if a chunk exceeds device limits, memory is exhausted, or the device fails.
    #[allow(clippy::too_many_lines)]
    pub fn prepare_export_grids(
        &mut self,
        full_size: [u32; 2],
        working: &DevelopWorking,
        mut read_tile: impl FnMut([u32; 2], [u32; 2]) -> Result<Vec<[f32; 4]>, DevelopError>,
    ) -> Result<ExportGrids, DevelopError> {
        let device = self.device.clone();
        let queue = self.queue.clone();
        let lost = Arc::clone(&self.lost);
        Self::checked(&device, &lost, || {
            let limits = device.limits();
            let max_edge = 1024_u32.min(limits.max_texture_dimension_2d);
            let upload = |rgba: &[[f32; 4]], [w, h]: [u32; 2]| {
                device.create_texture_with_data(
                    &queue,
                    &source_texture_descriptor(
                        wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        wgpu::TextureUsages::TEXTURE_BINDING,
                    ),
                    wgpu::util::TextureDataOrder::LayerMajor,
                    bytemuck::cast_slice(rgba),
                )
            };

            let mut tone_grid = None;
            if let Some(stage) = &working.tone
                && let Some(radius) = stage.grid_radius
            {
                let bilateral = self.tone.get_or_init(|| BilateralTone::new(&device));
                let builder = bilateral
                    .begin_grid(&device, full_size, &stage.params, radius)
                    .map_err(failed)?;
                for (idx, chunk) in builder.chunks(max_edge).into_iter().enumerate() {
                    let pixels = read_tile(chunk.src_origin, chunk.src_size)?;
                    let src = upload(&pixels, chunk.src_size);
                    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("export tone grid chunk"),
                    });
                    let base = self
                        .color
                        .encode(
                            &device,
                            &mut enc,
                            &src,
                            &working.color,
                            working.dcp.as_deref(),
                        )
                        .map_err(failed)?;
                    builder.splat_chunk(bilateral, &device, &mut enc, &base, chunk);
                    let sub = queue.submit([enc.finish()]);
                    if idx % 4 == 3 {
                        device
                            .poll(wgpu::PollType::Wait {
                                submission_index: sub,
                                timeout: Some(FRAME_TIMEOUT),
                            })
                            .map_err(failed)?;
                    }
                }
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("export tone grid blur"),
                });
                let grid = builder.finish(bilateral, &device, &mut enc);
                let sub = queue.submit([enc.finish()]);
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: sub,
                        timeout: Some(FRAME_TIMEOUT),
                    })
                    .map_err(failed)?;
                tone_grid = Some(grid);
            }

            let mut clarity_grid = None;
            if let Some(stage) = &working.presence
                && let Some((radius, eps)) = stage.clarity
            {
                #[cfg(feature = "patent-review-filters")]
                {
                    let _ = (radius, eps);
                    return Err(DevelopError::Limit(
                        "clarity grid unavailable with patent-review-filters",
                    ));
                }
                #[cfg(not(feature = "patent-review-filters"))]
                {
                    let presence = self.presence.get_or_init(|| PresenceGpu::new(&device));
                    let builder = presence
                        .begin_clarity_grid(&device, full_size, &stage.params, radius, eps)
                        .map_err(failed)?;
                    for (idx, chunk) in builder.chunks(max_edge).into_iter().enumerate() {
                        let pixels = read_tile(chunk.src_origin, chunk.src_size)?;
                        let src = upload(&pixels, chunk.src_size);
                        let mut enc =
                            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("export clarity grid chunk"),
                            });
                        let mut x = self
                            .color
                            .encode(
                                &device,
                                &mut enc,
                                &src,
                                &working.color,
                                working.dcp.as_deref(),
                            )
                            .map_err(failed)?;
                        if let Some(tone_stage) = &working.tone {
                            let mut params = tone_stage.params;
                            params[6] = [chunk.src_origin[0], chunk.src_origin[1], 0, 0];
                            let bilateral = self.tone.get_or_init(|| BilateralTone::new(&device));
                            x = bilateral
                                .encode_tile(&device, &mut enc, &x, &params, tone_grid.as_ref())
                                .map_err(failed)?;
                        }
                        if let Some(lut) = working.curve.as_deref() {
                            self.mega.set_grading(None);
                            x = self
                                .mega
                                .encode(&device, &mut enc, &x, Some(lut), None, None);
                        }
                        builder
                            .splat_chunk(presence, &device, &mut enc, &x, chunk)
                            .map_err(failed)?;
                        let sub = queue.submit([enc.finish()]);
                        if idx % 4 == 3 {
                            device
                                .poll(wgpu::PollType::Wait {
                                    submission_index: sub,
                                    timeout: Some(FRAME_TIMEOUT),
                                })
                                .map_err(failed)?;
                        }
                    }
                    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("export clarity grid blur"),
                    });
                    let grid = builder.finish(presence, &device, &mut enc);
                    let sub = queue.submit([enc.finish()]);
                    device
                        .poll(wgpu::PollType::Wait {
                            submission_index: sub,
                            timeout: Some(FRAME_TIMEOUT),
                        })
                        .map_err(failed)?;
                    clarity_grid = Some(grid);
                }
            }

            Ok(ExportGrids {
                tone: tone_grid,
                clarity: clarity_grid,
            })
        })
    }

    /// Encodes N05…N13 (+ optional N16) for one export tile directly into `enc`, reusing
    /// [`ExportGrids`] built from the full image.
    ///
    /// # Errors
    /// Returns an error if tile dimensions exceed device limits or a GPU node fails.
    pub fn encode_export_tile(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        working: &DevelopWorking,
        roi_origin: [u32; 2],
        grids: &ExportGrids,
    ) -> Result<wgpu::Texture, DevelopError> {
        let device = self.device.clone();
        let queue = self.queue.clone();
        let lost = Arc::clone(&self.lost);
        Self::checked(&device, &lost, || {
            let limits = device.limits();
            let px = u64::from(src.width()) * u64::from(src.height());
            if working.sharpen.is_some() && px * 16 > limits.max_storage_buffer_binding_size {
                return Err(DevelopError::Limit("storage buffer size"));
            }
            let base = self
                .color
                .encode(&device, enc, src, &working.color, working.dcp.as_deref())
                .map_err(failed)?;
            let mut x = base;
            if let Some(stage) = &working.tone {
                let mut params = stage.params;
                params[6] = [roi_origin[0], roi_origin[1], 0, 0];
                let bilateral = self.tone.get_or_init(|| BilateralTone::new(&device));
                x = bilateral
                    .encode_tile(&device, enc, &x, &params, grids.tone.as_ref())
                    .map_err(failed)?;
            }
            let mut curve = working.curve.as_deref();
            if working.presence.is_some() || working.sharpen.is_some() {
                if let Some(lut) = curve.take() {
                    self.mega.set_grading(None);
                    x = self.mega.encode(&device, enc, &x, Some(lut), None, None);
                }
                if let Some(stage) = &working.presence {
                    let mut params = stage.params;
                    params[9] = [roi_origin[0], roi_origin[1], 0, 0];
                    let presence = self.presence.get_or_init(|| PresenceGpu::new(&device));
                    x = presence
                        .encode_tile(&device, enc, &x, &params, None, grids.clarity.as_ref())
                        .map_err(failed)?;
                }
                if let Some(params) = &working.sharpen {
                    x = self.encode_sharpen(enc, &x, params)?;
                }
            }
            let look = (working.color_stack_skin > 0.0).then_some(Look {
                first: None,
                second: None,
                amount: 0.0,
                skin_protect: working.color_stack_skin,
                skin_scope: 1,
                mask: None,
            });
            if curve.is_some()
                || working.hsl.is_some()
                || working.grading.is_some()
                || look.is_some()
            {
                self.mega.set_grading(working.grading.as_ref());
                x = self
                    .mega
                    .encode(&device, enc, &x, curve, working.hsl.as_ref(), look.as_ref());
            }
            if let Some(stage) = &working.effects {
                let mut stage = stage.clone();
                #[allow(clippy::cast_precision_loss)] // Source coordinates fit the f32 uniform.
                for (axis, origin) in roi_origin.into_iter().enumerate() {
                    stage.uniform.uv_origin[axis] += origin as f32 * stage.uniform.uv_scale[axis];
                }
                let (tex, _) = self
                    .effects
                    .get_or_insert_with(|| EffectsGpu::new(&device))
                    .encode(&device, &queue, enc, &x, &stage);
                x = tex;
            }
            Ok(x)
        })
    }

    /// Renders `frame` of `src`; `taps` also reads back [`Taps`]. Blocks until the GPU is done.
    ///
    /// # Errors
    /// After anything but [`DevelopError::Limit`] the device must not be used again.
    pub fn render(
        &mut self,
        src: &DevelopSource<'_>,
        frame: &DevelopFrame,
        taps: bool,
    ) -> Result<Rendered, DevelopError> {
        self.render_with_heal_patches(src, frame, taps, &[])
    }

    /// Applies resolved N04R patches in order before N05. The original pyramid
    /// texture is kept in the source cache for other edits and before/after.
    ///
    /// # Errors
    /// Returns an error for invalid patch bounds or if rendering fails.
    pub fn render_with_heal_patches(
        &mut self,
        src: &DevelopSource<'_>,
        frame: &DevelopFrame,
        taps: bool,
        patches: &[HealPatch<'_>],
    ) -> Result<Rendered, DevelopError> {
        let device = self.device.clone();
        let lost = Arc::clone(&self.lost);
        let result = Self::checked(&device, &lost, || self.run(src, frame, taps, patches));
        if result.is_err() {
            // A failed frame may have dropped the encoder before submitting its new fields.
            self.effects = None;
        }
        result
    }

    /// Computes a linear N04R patch before the Develop preview colour stages.
    ///
    /// # Errors
    /// Returns an error for invalid or unsupported ROIs, non-convergence or
    /// device failures. The caller can use the f64 CPU result in their place.
    pub fn heal_roi(&self, roi: &HealRoi<'_>) -> Result<Vec<[f32; 4]>, DevelopError> {
        let Some(bounds) = roi.bounds(&self.device.limits())? else {
            return Ok(roi.rgba.to_vec());
        };
        Self::checked(&self.device, &self.lost, || {
            self.heal
                .get_or_init(|| HealGpu::new(&self.device))
                .run(self, roi, bounds)
        })
    }

    /// Runs tiled N04N à trous wavelet denoising in-place on `image`, preserving alpha and keeping
    /// both VRAM and extra host RAM bounded (one band + halo strip).
    ///
    /// # Errors
    /// Returns an error if the device limits are exceeded, memory is short, or the device fails.
    #[allow(clippy::too_many_lines)]
    pub fn denoise_tiled<P: bytemuck::Pod>(
        &self,
        image: &mut [[f32; 4]],
        (width, height): (u32, u32),
        level: u32,
        halo: u32,
        params: impl Fn(u32, u32) -> P,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), DevelopError> {
        let (w, h) = (width as usize, height as usize);
        if w.checked_mul(h) != Some(image.len()) {
            return Err(DevelopError::Limit("denoise image size"));
        }
        if image.is_empty() {
            return Ok(());
        }
        let device = &self.device;
        let queue = &self.queue;
        Self::checked(device, &self.lost, || {
            let limits = device.limits();
            let max_bind = limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size);
            let decomp = u64::from(6_u32.saturating_sub(level).max(2));
            let tile_edge = [768_u32, 512, 256]
                .into_iter()
                .find(|&t| {
                    let side = u64::from(t.saturating_add(2 * halo));
                    side * side * decomp * 8 <= max_bind && side * side * 16 <= max_bind
                })
                .ok_or(DevelopError::Limit("denoise storage buffer"))?;
            let denoise = self
                .denoise
                .get_or_init(|| AtrousDenoise::new(device, true));

            let mut prev_bottom: Vec<[f32; 4]> = Vec::new();
            let mut prev_rows: u32 = 0;
            let mut band_out: Vec<[f32; 4]> = Vec::new();
            let mut tile_in: Vec<[f32; 4]> = Vec::new();
            let mut readback: Option<wgpu::Buffer> = None;

            for y0 in (0..height).step_by(tile_edge as usize) {
                if cancelled() {
                    return Err(failed("cancelled"));
                }
                let y1 = (y0 + tile_edge).min(height);
                let band_h = (y1 - y0) as usize;
                band_out.clear();
                band_out.try_reserve(w * band_h).map_err(failed)?;
                band_out.resize(w * band_h, [0.0; 4]);

                for x0 in (0..width).step_by(tile_edge as usize) {
                    if cancelled() {
                        return Err(failed("cancelled"));
                    }
                    let x1 = (x0 + tile_edge).min(width);
                    let left = x0.saturating_sub(halo);
                    let right = (x1 + halo).min(width);
                    let top = y0.saturating_sub(halo);
                    let bottom = (y1 + halo).min(height);
                    let (pw, ph) = (right - left, bottom - top);

                    tile_in.clear();
                    tile_in
                        .try_reserve(pw as usize * ph as usize)
                        .map_err(failed)?;
                    for py in top..bottom {
                        let row = if py < y0 {
                            let idx = (py - (y0 - prev_rows)) as usize;
                            &prev_bottom[idx * w..(idx + 1) * w]
                        } else {
                            &image[py as usize * w..(py as usize + 1) * w]
                        };
                        tile_in.extend_from_slice(&row[left as usize..right as usize]);
                    }

                    let src = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("N04N tile src"),
                        contents: bytemuck::cast_slice(&tile_in),
                        usage: wgpu::BufferUsages::STORAGE,
                    });
                    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("export N04N"),
                    });
                    let out = denoise
                        .encode(device, &mut enc, &src, (pw, ph), level, &params)
                        .map_err(failed)?;
                    let bytes_len = u64::from(pw) * u64::from(ph) * 16;
                    let rb = readback
                        .take()
                        .filter(|b| b.size() >= bytes_len)
                        .unwrap_or_else(|| {
                            device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("N04N readback"),
                                size: bytes_len,
                                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                                mapped_at_creation: false,
                            })
                        });
                    enc.copy_buffer_to_buffer(&out, 0, &rb, 0, bytes_len);
                    let submission = queue.submit([enc.finish()]);
                    let (tx, rx) = std::sync::mpsc::channel();
                    rb.slice(..bytes_len)
                        .map_async(wgpu::MapMode::Read, move |r| {
                            let _ = tx.send(r);
                        });
                    device
                        .poll(wgpu::PollType::Wait {
                            submission_index: submission,
                            timeout: Some(FRAME_TIMEOUT),
                        })
                        .map_err(failed)?;
                    rx.recv_timeout(FRAME_TIMEOUT)
                        .map_err(failed)?
                        .map_err(failed)?;
                    {
                        let mapped = rb.slice(..bytes_len).get_mapped_range().map_err(failed)?;
                        let pixels: &[[f32; 4]] = bytemuck::cast_slice(&mapped);
                        let dx = (x0 - left) as usize;
                        let cw = (x1 - x0) as usize;
                        for y in y0..y1 {
                            let src_y = (y - top) as usize;
                            let dst_y = (y - y0) as usize;
                            let src_row = &pixels[src_y * pw as usize + dx..][..cw];
                            let dst_row = &mut band_out[dst_y * w + x0 as usize..][..cw];
                            dst_row.copy_from_slice(src_row);
                        }
                    }
                    rb.unmap();
                    readback = Some(rb);
                }

                // Preserve unmodified bottom halo rows before writing denoised band back in-place.
                if y1 < height && halo > 0 {
                    let keep = y1.min(halo);
                    let keep_start = y1 - keep;
                    let mut next_prev = Vec::new();
                    next_prev.try_reserve(w * keep as usize).map_err(failed)?;
                    for py in keep_start..y1 {
                        let row = if py < y0 {
                            let idx = (py - (y0 - prev_rows)) as usize;
                            &prev_bottom[idx * w..(idx + 1) * w]
                        } else {
                            &image[py as usize * w..(py as usize + 1) * w]
                        };
                        next_prev.extend_from_slice(row);
                    }
                    prev_bottom = next_prev;
                    prev_rows = keep;
                }
                image[y0 as usize * w..y1 as usize * w].copy_from_slice(&band_out);
            }
            Ok(())
        })
    }

    /// Runs the N04 interpolation kernels on haloed tiles. Returns full-precision
    /// white-balanced RGB for the shared highlight and clip-mask processing.
    ///
    /// # Errors
    /// Returns an error if a tile cannot fit or the device fails.
    #[allow(clippy::too_many_lines)]
    pub fn demosaic<P: bytemuck::Pod, A: bytemuck::Pod, T: bytemuck::Pod>(
        &self,
        raw: &[u16],
        size: (u32, u32),
        kernel: DemosaicKernel<'_, T>,
        algo: &A,
        tiles: impl IntoIterator<Item = (P, [u32; 4], u32)>,
    ) -> Result<Vec<[f32; 3]>, DevelopError> {
        let device = &self.device;
        let queue = &self.queue;
        Self::checked(device, &self.lost, || {
            let norm = self.normalize.get_or_init(|| Normalize::new(device));
            let raw = norm.upload(device, queue, raw, size).map_err(failed)?;
            let mut image = Vec::new();
            let len = size.0 as usize * size.1 as usize;
            image.try_reserve_exact(len).map_err(failed)?;
            image.resize(len, [0.0; 3]);
            let tables;
            let kernel = match kernel {
                DemosaicKernel::Rcd => ZoomKernel::Rcd(self.rcd.get_or_init(|| Rcd::new(device))),
                DemosaicKernel::Hq => ZoomKernel::Hq(self.hq.get_or_init(|| Hq::new(device))),
                DemosaicKernel::XTrans { header, taps } => {
                    let mk = self.markesteijn.get_or_init(|| Markesteijn::new(device));
                    tables = mk.upload_tables(device, header, taps).map_err(failed)?;
                    if header[0] == 8 {
                        ZoomKernel::Markesteijn3(mk, &tables)
                    } else {
                        ZoomKernel::Markesteijn1(mk, &tables)
                    }
                }
            };
            let mut in_flight: Option<InFlightTile> = None;
            let drain = |pending: InFlightTile,
                         image: &mut [[f32; 3]]|
             -> Result<wgpu::Buffer, DevelopError> {
                let InFlightTile {
                    readback,
                    submission,
                    rx,
                    rect: [x, y, w, h],
                    row,
                } = pending;
                let need = u64::from(row) * u64::from(h);
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: submission,
                        timeout: Some(FRAME_TIMEOUT),
                    })
                    .map_err(failed)?;
                rx.recv_timeout(FRAME_TIMEOUT)
                    .map_err(failed)?
                    .map_err(failed)?;
                {
                    let bytes = readback.slice(..need).get_mapped_range().map_err(failed)?;
                    for (dy, src) in bytes.chunks_exact(row as usize).enumerate() {
                        let start = (y as usize + dy) * size.0 as usize + x as usize;
                        let rgba: &[[f32; 4]] = bytemuck::cast_slice(&src[..w as usize * 16]);
                        for (dst, &[r, g, b, _]) in
                            image[start..][..w as usize].iter_mut().zip(rgba)
                        {
                            *dst = [r, g, b];
                        }
                    }
                }
                readback.unmap();
                Ok(readback)
            };
            let mut spare: Option<wgpu::Buffer> = None;
            for (params, [x, y, w, h], halo) in tiles {
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("export N04"),
                });
                let mosaic = norm
                    .encode(device, &mut enc, &raw, &params)
                    .map_err(failed)?;
                let rgb = match kernel {
                    ZoomKernel::Rcd(shader) => {
                        shader.encode(device, &mut enc, &mosaic, &params, algo)
                    }
                    ZoomKernel::Hq(shader) => {
                        shader.encode(device, &mut enc, &mosaic, &params, algo)
                    }
                    ZoomKernel::Markesteijn1(shader, tables) => {
                        shader.encode_m1(device, &mut enc, &mosaic, &params, algo, tables)
                    }
                    ZoomKernel::Markesteijn3(shader, tables) => {
                        shader.encode_m3(device, &mut enc, &mosaic, &params, algo, tables)
                    }
                }
                .map_err(failed)?;
                if w == 0
                    || h == 0
                    || x.saturating_add(w) > size.0
                    || y.saturating_add(h) > size.1
                    || halo.saturating_add(w) > rgb.width()
                    || halo.saturating_add(h) > rgb.height()
                {
                    return Err(failed("invalid N04 tile"));
                }
                let row = (w * 16).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
                let need = u64::from(row) * u64::from(h);
                let readback = spare
                    .take()
                    .filter(|buf| buf.size() >= need)
                    .unwrap_or_else(|| {
                        device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("N04 readback"),
                            size: need,
                            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        })
                    });
                enc.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        origin: wgpu::Origin3d {
                            x: halo,
                            y: halo,
                            z: 0,
                        },
                        ..rgb.as_image_copy()
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &readback,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(row),
                            rows_per_image: None,
                        },
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                let submission = queue.submit([enc.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                readback
                    .slice(..need)
                    .map_async(wgpu::MapMode::Read, move |r| {
                        let _ = tx.send(r);
                    });
                if let Some(prev) = in_flight.replace(InFlightTile {
                    readback,
                    submission,
                    rx,
                    rect: [x, y, w, h],
                    row,
                }) {
                    spare = Some(drain(prev, &mut image)?);
                }
            }
            if let Some(last) = in_flight {
                let _ = drain(last, &mut image)?;
            }
            Ok(image)
        })
    }

    fn checked<T>(
        device: &wgpu::Device,
        lost: &AtomicBool,
        op: impl FnOnce() -> Result<T, DevelopError>,
    ) -> Result<T, DevelopError> {
        if lost.load(Ordering::Acquire) {
            return Err(DevelopError::Lost);
        }
        // Without scopes wgpu panics on these errors.
        let scopes = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::OutOfMemory,
            wgpu::ErrorFilter::Internal,
        ]
        .map(|filter| device.push_error_scope(filter));
        // wgpu also panics when it maps a new buffer of a device that was just lost.
        let result =
            catch_unwind(AssertUnwindSafe(op)).unwrap_or_else(|_| Err(failed("wgpu panicked")));
        // Scopes are a stack.
        let error = scopes
            .into_iter()
            .rev()
            .filter_map(|scope| block_on(scope.pop()))
            .last();
        if lost.load(Ordering::Acquire) {
            return Err(DevelopError::Lost);
        }
        match error {
            Some(e) => Err(failed(e)),
            None => result,
        }
    }

    #[allow(clippy::too_many_lines)] // one linear pass list and its readback layout
    fn run(
        &mut self,
        src: &DevelopSource<'_>,
        frame: &DevelopFrame,
        taps: bool,
        patches: &[HealPatch<'_>],
    ) -> Result<Rendered, DevelopError> {
        let limits = self.device.limits();
        let px = u64::from(src.width) * u64::from(src.height);
        if px == 0 || px != src.rgba.len() as u64 {
            return Err(DevelopError::Limit("source size"));
        }
        let [out_w, out_h] = frame.out_size;
        if [src.width, src.height, out_w, out_h]
            .iter()
            .any(|&n| n > limits.max_texture_dimension_2d)
        {
            return Err(DevelopError::Limit("texture size"));
        }
        if (taps || frame.sharpen.is_some()) && px * 16 > limits.max_storage_buffer_binding_size {
            return Err(DevelopError::Limit("storage buffer size"));
        }
        let row = (out_w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let image = u64::from(row) * u64::from(out_h);
        // Layout of the readback: image, out-of-bounds flag, N16 counters, taps.
        let taps_at = image + 16;
        let size = taps_at + if taps { 2 * px * 16 } else { 0 };
        if size > limits.max_buffer_size {
            return Err(DevelopError::Limit("buffer size"));
        }

        let source = self.source(src);
        let device = self.device.clone();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("develop"),
        });
        let source = self.apply_heal_patches(&mut enc, source, patches)?;
        let [base, tone, working] = self.encode_working(&mut enc, &source, frame)?;
        let effects = frame.effects.as_ref().map(|stage| {
            self.effects
                .get_or_insert_with(|| EffectsGpu::new(&device))
                .encode(&device, &self.queue, &mut enc, &working, stage)
        });
        let pre_warp = effects.as_ref().map_or(&working, |(texture, _)| texture);
        let warped = self
            .warp
            .encode(
                &device,
                &mut enc,
                pre_warp,
                &frame.warp,
                [0; 2],
                [0, 0, out_w, out_h],
            )
            .map_err(failed)?;
        let out = self
            .output
            .encode(&device, &mut enc, &warped.texture, None, &frame.output)
            .map_err(failed)?;

        // shortcut: a new readback buffer per frame; keep one per size if allocation shows up in
        // the Windows timings.
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("develop readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            out.size(),
        );
        enc.copy_buffer_to_buffer(&warped.out_of_bounds, 0, &readback, image, 4);
        if let Some((_, counters)) = effects {
            enc.copy_buffer_to_buffer(&counters, 0, &readback, image + 4, 8);
        }
        if taps {
            for (texture, at) in [(&base, taps_at), (&tone, taps_at + px * 16)] {
                let buffer = self.texture_to_buffer(&mut enc, texture);
                enc.copy_buffer_to_buffer(&buffer, 0, &readback, at, px * 16);
            }
        }
        self.submit_and_wait(enc, &readback)?;

        let mapped = readback.slice(..).get_mapped_range().map_err(failed)?;
        let bytes: &[u8] = &mapped;
        let (picture, rest) = bytes.split_at(row as usize * out_h as usize);
        let mut rgba8 = Vec::with_capacity(out_w as usize * out_h as usize * 4);
        for line in picture.chunks_exact(row as usize) {
            rgba8.extend_from_slice(&line[..out_w as usize * 4]);
        }
        let (flag, planes) = rest.split_at(16);
        let rgb = |plane: &[u8]| -> Vec<f32> {
            bytemuck::cast_slice::<u8, [f32; 4]>(plane)
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect()
        };
        Ok(Rendered {
            rgba8,
            out_of_bounds: flag[..4] != [0; 4],
            effects_non_finite: bytemuck::pod_read_unaligned(&flag[4..8]),
            effects_orton_clamped: bytemuck::pod_read_unaligned(&flag[8..12]),
            taps: taps.then(|| {
                let (base, tone) = planes.split_at(planes.len() / 2);
                Taps {
                    base: rgb(base),
                    tone: rgb(tone),
                }
            }),
        })
    }

    fn apply_heal_patches(
        &self,
        enc: &mut wgpu::CommandEncoder,
        source: wgpu::Texture,
        patches: &[HealPatch<'_>],
    ) -> Result<wgpu::Texture, DevelopError> {
        if patches.is_empty() {
            return Ok(source);
        }
        let image = self.device.create_texture(&source_texture_descriptor(
            source.size(),
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        enc.copy_texture_to_texture(source.as_image_copy(), image.as_image_copy(), source.size());
        for patch in patches {
            let [x, y] = patch.origin;
            let [width, height] = patch.size;
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            if width == 0
                || height == 0
                || x.saturating_add(width) > source.width()
                || y.saturating_add(height) > source.height()
                || u64::from(width) * u64::from(height) != patch.rgba.len() as u64
            {
                return Err(DevelopError::Limit("heal patch bounds"));
            }
            let texture = self.device.create_texture_with_data(
                &self.queue,
                &source_texture_descriptor(size, wgpu::TextureUsages::COPY_SRC),
                wgpu::util::TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(patch.rgba),
            );
            enc.copy_texture_to_texture(
                texture.as_image_copy(),
                wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    ..image.as_image_copy()
                },
                size,
            );
        }
        Ok(image)
    }

    /// N05…N13; returns the outputs of N07, N08 and N13.
    fn encode_working(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        frame: &DevelopFrame,
    ) -> Result<[wgpu::Texture; 3], DevelopError> {
        let device = self.device.clone();
        let base = self
            .color
            .encode(&device, enc, source, &frame.color, frame.dcp.as_deref())
            .map_err(failed)?;

        let mut tone = base.clone();
        if let Some(stage) = &frame.tone {
            let bilateral = self.tone.get_or_init(|| BilateralTone::new(&device));
            let grid = stage
                .grid_radius
                .map(|r| bilateral.encode_grid(&device, enc, &base, &stage.params, r))
                .transpose()
                .map_err(failed)?;
            tone = bilateral
                .encode_tile(&device, enc, &base, &stage.params, grid.as_ref())
                .map_err(failed)?;
        }

        let mut x = tone.clone();
        let mut curve = frame.curve.as_deref();
        // N10 and N10D lie between N09 and N11, so N09 cannot share the pass of N11…N13 then.
        if frame.presence.is_some() || frame.sharpen.is_some() {
            if let Some(lut) = curve.take() {
                self.mega.set_grading(None);
                x = self.mega.encode(&device, enc, &x, Some(lut), None, None);
            }
            if let Some(stage) = &frame.presence {
                x = self.encode_presence(enc, &x, stage)?;
            }
            if let Some(params) = &frame.sharpen {
                x = self.encode_sharpen(enc, &x, params)?;
            }
        }
        let look = (frame.color_stack_skin > 0.0).then_some(Look {
            first: None,
            second: None,
            amount: 0.0,
            skin_protect: frame.color_stack_skin,
            skin_scope: 1,
            mask: None,
        });
        if curve.is_some() || frame.hsl.is_some() || frame.grading.is_some() || look.is_some() {
            self.mega.set_grading(frame.grading.as_ref());
            x = self
                .mega
                .encode(&device, enc, &x, curve, frame.hsl.as_ref(), look.as_ref());
        }
        Ok([base, tone, x])
    }

    fn encode_presence(
        &self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        stage: &PresenceStage,
    ) -> Result<wgpu::Texture, DevelopError> {
        let (device, params) = (&self.device, &stage.params);
        let presence = self.presence.get_or_init(|| PresenceGpu::new(device));
        let clarity = stage
            .clarity
            .map(|(radius, eps)| {
                presence.encode_clarity_grid(device, enc, src, params, None, radius, eps)
            })
            .transpose()
            .map_err(failed)?;
        presence
            .encode_tile(device, enc, src, params, None, clarity.as_ref())
            .map_err(failed)
    }

    fn encode_sharpen(
        &self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        params: &Uniform<2>,
    ) -> Result<wgpu::Texture, DevelopError> {
        let size = (src.width(), src.height());
        let input = self.texture_to_buffer(enc, src);
        let sharpen = self.sharpen.get_or_init(|| Sharpen::new(&self.device));
        let sharpened = sharpen
            .encode(
                &self.device,
                enc,
                &input,
                size,
                params,
                SharpenView::Sharpened,
            )
            .map_err(failed)?;
        let Some(pixels) = sharpened else {
            return Ok(src.clone());
        };
        let out = self.mega.create_output(&self.device, src.size());
        self.copy(enc, &self.to_texture, size, &pixels, (2, &out));
        Ok(out)
    }

    fn texture_to_buffer(
        &self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
    ) -> wgpu::Buffer {
        let size = (src.width(), src.height());
        let out = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("develop pixels"),
            size: u64::from(size.0) * u64::from(size.1) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        self.copy(enc, &self.to_buffer, size, &out, (0, src));
        out
    }

    fn copy(
        &self,
        enc: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        (width, height): (u32, u32),
        pixels: &wgpu::Buffer,
        (binding, texture): (u32, &wgpu::Texture),
    ) {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("develop copy"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pixels.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(width.div_ceil(WG), height.div_ceil(WG), 1);
    }

    /// The texture of `src`, uploaded unless it is one of the last levels.
    fn source(&mut self, src: &DevelopSource<'_>) -> wgpu::Texture {
        if let Some((_, texture)) = self.sources.iter().find(|(key, tex)| {
            *key == src.key && tex.width() == src.width && tex.height() == src.height
        }) {
            return texture.clone();
        }
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &source_texture_descriptor(
                wgpu::Extent3d {
                    width: src.width,
                    height: src.height,
                    depth_or_array_layers: 1,
                },
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            ),
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(src.rgba),
        );
        if self.sources.len() == MAX_SOURCES {
            self.sources.remove(0);
        }
        self.sources.push((src.key, texture.clone()));
        texture
    }

    pub(crate) fn submit_and_wait(
        &self,
        enc: wgpu::CommandEncoder,
        readback: &wgpu::Buffer,
    ) -> Result<(), DevelopError> {
        let submission = self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: submission,
                timeout: Some(FRAME_TIMEOUT),
            })
            .map_err(failed)?;
        // Another thread polling this device may still be about to run the callback.
        rx.recv_timeout(FRAME_TIMEOUT)
            .map_err(failed)?
            .map_err(failed)
    }
}

fn source_texture_descriptor(
    size: wgpu::Extent3d,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("develop linear source"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

/// `settings.gpu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuChoice {
    /// `auto`, `warp` or `<vendor>:<device>:<n>`.
    pub adapter: String,
    pub backend: Api,
}

/// The adapter the preview renders on for `choice`. A software adapter must be chosen by name: the
/// CPU chain is the better fallback.
///
/// # Errors
/// [`SelftestError::GpuUnavailable`] if the preview stays on the CPU.
pub fn preview_adapter(
    choice: &GpuChoice,
) -> Result<(wgpu::Adapter, AdapterSummary), SelftestError> {
    let (adapter, summary) = acquire_adapter(&SelftestConfig {
        adapter: choice.adapter.clone(),
        backend: choice.backend,
        ..SelftestConfig::default()
    })?;
    let software = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    if software && choice.adapter != WARP_ID && choice.backend != Api::Warp {
        return Err(SelftestError::GpuUnavailable);
    }
    Ok((adapter, summary))
}

pub type SharedGpu = Arc<Mutex<DevelopGpu>>;

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Starting,
    Ready(SharedGpu),
    /// The adapter did not open or failed too often.
    Off,
}

#[derive(Default)]
struct Slot {
    choice: Option<GpuChoice>,
    failures: u32,
    state: State,
    /// An adapter exists but did not open, and no caller knows yet.
    unreported: bool,
}

/// The device all open images share. It opens in the background; until then, and whenever it fails,
/// the caller renders on the CPU.
#[derive(Clone, Default)]
pub struct DevelopHost(Arc<Mutex<Slot>>);

impl DevelopHost {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The device of `choice` if it is ready; otherwise starts to open it, unless it is off.
    #[must_use]
    pub fn get(&self, choice: &GpuChoice) -> Option<SharedGpu> {
        let mut slot = self.slot();
        if slot.choice.as_ref() != Some(choice) {
            *slot = Slot {
                choice: Some(choice.clone()),
                ..Slot::default()
            };
        }
        match &slot.state {
            State::Ready(gpu) => return Some(Arc::clone(gpu)),
            State::Starting | State::Off => return None,
            State::Idle => slot.state = State::Starting,
        }
        let (host, choice) = (self.clone(), choice.clone());
        let started = std::thread::Builder::new()
            .name("develop-gpu".into())
            .spawn(move || {
                let start = Instant::now();
                let mut unreported = false;
                let state = match catch_unwind(|| DevelopGpu::open(&choice)) {
                    Ok(Ok(gpu)) => {
                        let ms = start.elapsed().as_millis();
                        tracing::info!(ms, "develop GPU ready");
                        State::Ready(Arc::new(Mutex::new(gpu)))
                    }
                    Ok(Err(err)) => {
                        tracing::warn!(error = %err, "develop GPU not opened; rendering on the CPU");
                        unreported = err != SelftestError::GpuUnavailable;
                        State::Off
                    }
                    Err(_) => {
                        tracing::warn!("develop GPU open panicked; rendering on the CPU");
                        unreported = true;
                        State::Off
                    }
                };
                let mut slot = host.slot();
                // Another adapter may have been chosen meanwhile.
                if slot.choice.as_ref() == Some(&choice) && matches!(slot.state, State::Starting) {
                    slot.state = state;
                    slot.unreported = unreported;
                }
            });
        if started.is_err() {
            slot.state = State::Off;
        }
        None
    }

    /// Drops `gpu` after a failed render. The next [`Self::get`] opens a new device, until too many
    /// failed.
    pub fn discard(&self, gpu: &SharedGpu) {
        let mut slot = self.slot();
        if matches!(&slot.state, State::Ready(current) if Arc::ptr_eq(current, gpu)) {
            slot.failures += 1;
            slot.state = if slot.failures < MAX_FAILURES {
                State::Idle
            } else {
                State::Off
            };
        }
    }

    /// A host pre-populated with a ready GPU (for tests on software adapters or injected devices).
    #[must_use]
    pub fn with_ready(choice: GpuChoice, gpu: DevelopGpu) -> Self {
        Self(Arc::new(Mutex::new(Slot {
            choice: Some(choice),
            failures: 0,
            state: State::Ready(Arc::new(Mutex::new(gpu))),
            unreported: false,
        })))
    }

    /// A host whose adapter did not open (for tests without such hardware).
    #[must_use]
    pub fn with_open_failure(choice: GpuChoice) -> Self {
        Self(Arc::new(Mutex::new(Slot {
            choice: Some(choice),
            failures: 0,
            state: State::Off,
            unreported: true,
        })))
    }

    /// `true` once after an existing adapter did not open.
    #[must_use]
    pub fn take_open_failure(&self) -> bool {
        std::mem::take(&mut self.slot().unreported)
    }

    /// `true` once this adapter will not be tried again.
    #[must_use]
    pub fn is_off(&self) -> bool {
        matches!(self.slot().state, State::Off)
    }
}
