//! SPEC-M04 T-M04-08 — A04 CPU reference and tile preparation shared with WGSL.

use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};

use literaw_ai::face::FaceError;
pub use literaw_ai::face::{Affine2, FaceId};
pub use literaw_ai::parsing::{Capability, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError};
use literaw_gpu::nodes::mask_refine::MaskRefineInput;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use super::exposure::{self, Encoder};
use super::{PyramidSource, parsing::srgb8_to_oklab, sample};
use crate::graph::{CacheKey, NodeId, Roi, default_registry, develop::FeatureAnalysis, mask_key};
use crate::mask::{
    coord::{CoordMap, RenderRegion},
    refine::{JointBilateral, joint_bilateral_multi},
    stroke::GuideSource,
};
use crate::nodes::color_base::{ColorBaseParamsGpu, color_base_px};
use crate::params::mask::MaskError;
use crate::pyramid::{LinearImage, PreviewPyramid, downsample2x};

const TILE_SIDE: u32 = 1024;

impl FeatureAnalysis {
    /// Dispatch A04 for the R8 region requested by a pixel node. A04 has no resident cache;
    /// the key identifies the tile independently of creative Develop parameters.
    ///
    /// # Errors
    /// Returns an error if A04 is absent from the registry, or refinement fails or is cancelled.
    pub fn mask_at(
        &self,
        class: MaskClass,
        face: Option<&FaceId>,
        region: RenderRegion,
        cancel: &CancellationToken,
    ) -> Result<(CacheKey, Vec<u8>), ParseError> {
        let node = default_registry()
            .get(NodeId("A04"))
            .ok_or_else(|| FaceError::Source("node A04 not registered".into()))?;
        let face_idx = face.map_or(u32::MAX, |id| {
            self.masks
                .faces
                .iter()
                .position(|f| f.face_id == *id)
                .and_then(|idx| u32::try_from(idx).ok())
                .unwrap_or(u32::MAX - 1)
        });
        let RenderRegion { level, x, y, w, h } = region;
        let key = mask_key(
            node,
            &CacheKey(self.key),
            class.as_snake_case(),
            face_idx,
            level,
            Roi { x, y, w, h },
        );
        let refine = MaskRefine::new(
            self.coords.as_ref(),
            self.source_size_l0,
            self.guide.as_ref(),
        );
        let span = debug_span!(
            "node",
            id = node.id.0,
            level,
            cache = "miss",
            ms = field::Empty
        );
        let start = Instant::now();
        let result = span.in_scope(|| refine.mask_at(&self.masks, class, face, region, cancel));
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        result.map(|alpha| (key, alpha))
    }
}

pub struct MaskRefine<'a> {
    coords: &'a dyn CoordMap,
    /// Dimensions of the S frame at L0, before orientation.
    source_size: [u32; 2],
    guide: &'a dyn GuideSource,
}

impl<'a> MaskRefine<'a> {
    #[must_use]
    pub fn new(
        coords: &'a dyn CoordMap,
        source_size: [u32; 2],
        guide: &'a dyn GuideSource,
    ) -> Self {
        Self {
            coords,
            source_size,
            guide,
        }
    }

    /// Halo per plane, in destination pixels.
    #[must_use]
    pub fn halo_px(&self, plane: &MaskPlane, level: u8) -> u32 {
        halo(sigma_s(plane, self.scale(plane, level)))
    }

    /// Render the requested R8 region. An absent class or face returns a transparent region.
    ///
    /// # Errors
    /// Returns a parsing error on cancellation, malformed plane/ROI, or unavailable guide.
    pub fn mask_at(
        &self,
        set: &MaskSet,
        class: MaskClass,
        face: Option<&FaceId>,
        region: RenderRegion,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, ParseError> {
        check_cancel(cancel)?;
        let frame = self.frame(region)?;
        let mut out = vec![0; area([region.w, region.h])];
        let Some(plane) = set.plane(class, face) else {
            return Ok(out);
        };
        let plane = PlaneSampling::new(&plane, self.scale(&plane, region.level), cancel)?;
        for dy in (0..region.h).step_by(TILE_SIDE as usize) {
            for dx in (0..region.w).step_by(TILE_SIDE as usize) {
                let tile = RenderRegion {
                    x: region.x + dx,
                    y: region.y + dy,
                    w: (region.w - dx).min(TILE_SIDE),
                    h: (region.h - dy).min(TILE_SIDE),
                    ..region
                };
                let prepared = self.tile(&plane, tile, frame, cancel)?;
                prepared.render_cpu(&mut out, region.w, [dx, dy]);
            }
        }
        check_cancel(cancel)?;
        Ok(out)
    }

    /// Prepare one destination tile for the GPU. The caller can use the CPU path for a tile
    /// rejected by the GPU's working-set limit.
    ///
    /// # Errors
    /// Returns a parsing error on cancellation, malformed plane/ROI, or unavailable guide.
    pub fn prepare_tile(
        &self,
        set: &MaskSet,
        class: MaskClass,
        face: Option<&FaceId>,
        region: RenderRegion,
        cancel: &CancellationToken,
    ) -> Result<Option<PreparedTile>, ParseError> {
        check_cancel(cancel)?;
        let frame = self.frame(region)?;
        let Some(plane) = set.plane(class, face) else {
            return Ok(None);
        };
        let plane = PlaneSampling::new(&plane, self.scale(&plane, region.level), cancel)?;
        self.tile(&plane, region, frame, cancel).map(Some)
    }

    #[allow(clippy::cast_possible_truncation)] // scale stays f32 on both backends
    fn scale(&self, plane: &MaskPlane, level: u8) -> f32 {
        // The longest step of the affine in O pixels also handles rotated local planes.
        let affine = plane.to_analysis.m.map(|row| row.map(f64::from));
        let step = sample::step_px(&affine, self.coords.o_pixel_size().map(f64::from));
        let scale = step * 2f64.powi(-i32::from(level));
        let rounded = scale.round();
        // Ignore round-off in nominal integer scales (e.g. a stored affine with step 1/7).
        if (scale - rounded).abs() <= scale * 1e-6 {
            rounded as f32
        } else {
            scale as f32
        }
    }

    fn frame(&self, r: RenderRegion) -> Result<[u32; 2], ParseError> {
        let frame = self
            .source_size
            .map(|n| n.div_ceil(1u32 << r.level.min(31)));
        if r.level > 31 || !inside_frame(r, frame) {
            return Err(FaceError::Source("invalid mask render region".into()).into());
        }
        Ok(frame)
    }

    #[allow(clippy::cast_precision_loss)] // pixel centers in the supported image sizes
    fn tile(
        &self,
        plane: &PlaneSampling,
        region: RenderRegion,
        frame: [u32; 2],
        cancel: &CancellationToken,
    ) -> Result<PreparedTile, ParseError> {
        check_cancel(cancel)?;
        let halo = halo(plane.sigma_s);
        let x = region.x.saturating_sub(halo);
        let y = region.y.saturating_sub(halo);
        let padded = RenderRegion {
            x,
            y,
            w: (region.x + region.w).saturating_add(halo).min(frame[0]) - x,
            h: (region.y + region.h).saturating_add(halo).min(frame[1]) - y,
            ..region
        };
        let guide = if halo == 0 {
            Vec::new()
        } else {
            let guide = self
                .guide
                .oklab(padded)
                .map_err(|e| FaceError::Source(e.to_string()))?;
            if guide.len() != area([padded.w, padded.h]) {
                return Err(FaceError::Source("invalid mask guide size".into()).into());
            }
            guide
        };
        check_cancel(cancel)?;
        let positions = (padded.y..padded.y + padded.h)
            .flat_map(|y| {
                (padded.x..padded.x + padded.w).map(move |x| [x as f32 + 0.5, y as f32 + 0.5])
            })
            .map(|px| plane.position(self.coords.s_to_o(region.level, px)))
            .collect();
        Ok(PreparedTile {
            source: Arc::clone(&plane.source),
            source_size: plane.size,
            positions,
            guide,
            padded_size: [padded.w, padded.h],
            out_offset: [region.x - x, region.y - y],
            out_size: [region.w, region.h],
            sigma_s: plane.sigma_s,
        })
    }
}

pub struct PreparedTile {
    source: Arc<[u8]>,
    source_size: [u32; 2],
    positions: Vec<[f32; 2]>,
    guide: Vec<[f32; 3]>,
    padded_size: [u32; 2],
    out_offset: [u32; 2],
    out_size: [u32; 2],
    sigma_s: f32,
}

impl PreparedTile {
    #[must_use]
    pub fn gpu_input(&self) -> MaskRefineInput<'_> {
        MaskRefineInput {
            source: &self.source,
            source_size: self.source_size,
            positions: &self.positions,
            guide: &self.guide,
            padded_size: self.padded_size,
            out_offset: self.out_offset,
            out_size: self.out_size,
            sigma_s: self.sigma_s,
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamp to R8 before rounding
    fn render_cpu(&self, out: &mut [u8], stride: u32, [dx, dy]: [u32; 2]) {
        let mut alpha: Vec<f32> = self.positions.iter().map(|&p| self.bilinear(p)).collect();
        let [w, h] = self.padded_size;
        if self.sigma_s > 0.0 {
            joint_bilateral_multi(&mut [&mut alpha], &self.guide, w, h, self.sigma_s);
        }
        for row in 0..self.out_size[1] {
            let start =
                ((self.out_offset[1] + row) as usize * w as usize) + self.out_offset[0] as usize;
            let dst = (dy + row) as usize * stride as usize + dx as usize;
            for col in 0..self.out_size[0] as usize {
                let i = start + col;
                out[dst + col] = if self.positions[i][0] < 0.0 {
                    0 // Keep the space outside a local plane transparent after filtering.
                } else {
                    (alpha[i].clamp(0.0, 1.0) * 255.0).round() as u8
                };
            }
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn bilinear(&self, p: [f32; 2]) -> f32 {
        if p[0] < 0.0 {
            return 0.0;
        }
        let axis = |px: f32, n: u32| {
            let px = (px - 0.5).clamp(0.0, (n - 1) as f32);
            let i = px as usize;
            (i, (i + 1).min(n as usize - 1), px.fract())
        };
        let (x0, x1, fx) = axis(p[0], self.source_size[0]);
        let (y0, y1, fy) = axis(p[1], self.source_size[1]);
        let at = |x, y: usize| f32::from(self.source[y * self.source_size[0] as usize + x]) / 255.0;
        let lerp = |a, b, t| a + (b - a) * t;
        lerp(
            lerp(at(x0, y0), at(x1, y0), fx),
            lerp(at(x0, y1), at(x1, y1), fx),
            fy,
        )
    }
}

struct PlaneSampling {
    source: Arc<[u8]>,
    size: [u32; 2],
    extent: [f32; 2],
    from_o: [[f64; 2]; 2],
    origin: [f64; 2],
    mip_step: f32,
    sigma_s: f32,
}

impl PlaneSampling {
    #[allow(clippy::cast_precision_loss)] // validated plane dimensions are at most 8192
    fn new(plane: &MaskPlane, scale: f32, cancel: &CancellationToken) -> Result<Self, ParseError> {
        let mut size = [plane.w, plane.h];
        let [[a, b, ox], [c, d, oy]] = plane.to_analysis.m.map(|r| r.map(f64::from));
        let det = a * d - b * c;
        if size.into_iter().any(|n| n == 0 || n > 8192)
            || plane.data.len() != area(size)
            || ![ox, oy, det].into_iter().all(f64::is_finite)
            || det == 0.0
            || !scale.is_finite()
            || scale <= 0.0
        {
            return Err(ParseError::BadCache(
                "invalid mask plane for refinement".into(),
            ));
        }
        let mut source = Arc::clone(&plane.data);
        let mut mip_step = 1.0;
        // Choose the coarsest 2× mip whose texels are still no larger than the destination step.
        while scale * mip_step * 2.0 <= 1.0 + 1e-6 && size != [1, 1] {
            let (next, next_size) = box_mip(&source, size, cancel)?;
            source = next.into();
            size = next_size;
            mip_step *= 2.0;
        }
        Ok(Self {
            source,
            size,
            extent: [plane.w as f32, plane.h as f32],
            from_o: [[d / det, -b / det], [-c / det, a / det]],
            origin: [ox, oy],
            mip_step,
            sigma_s: sigma_s(plane, scale),
        })
    }

    #[allow(clippy::cast_possible_truncation)] // coordinates passed to WGSL are f32
    fn position(&self, uv: [f32; 2]) -> [f32; 2] {
        let [u, v] = std::array::from_fn(|i| f64::from(uv[i]) - self.origin[i]);
        let mut p = self.from_o.map(|row| (row[0] * u + row[1] * v) as f32);
        for (pos, extent) in p.iter_mut().zip(self.extent) {
            // Round-off in the f32 affine must not erase the last pixel of an odd-sized mip.
            if !(-1e-6..=extent + extent * 1e-6).contains(pos) {
                return [-1.0; 2];
            }
            *pos = pos.clamp(0.0, extent) / self.mip_step;
        }
        p
    }
}

fn sigma_s(plane: &MaskPlane, scale: f32) -> f32 {
    if scale > 1.0
        && matches!(
            plane.source,
            MaskSource::Multiclass | MaskSource::Segmenter | MaskSource::Classic
        )
    {
        scale
    } else {
        0.0
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // radius in destination pixels
fn halo(sigma_s: f32) -> u32 {
    if sigma_s > 0.0 {
        ((2.0 * sigma_s).ceil() as u32).saturating_add(1)
    } else {
        0
    }
}

fn area([w, h]: [u32; 2]) -> usize {
    w as usize * h as usize
}

fn inside_frame(r: RenderRegion, [w, h]: [u32; 2]) -> bool {
    r.w > 0 && r.h > 0 && r.w <= w.saturating_sub(r.x) && r.h <= h.saturating_sub(r.y)
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), ParseError> {
    if cancel.is_cancelled() {
        Err(ParseError::Cancelled)
    } else {
        Ok(())
    }
}

fn box_mip(
    src: &[u8],
    [w, h]: [u32; 2],
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, [u32; 2]), ParseError> {
    let size = [w.div_ceil(2), h.div_ceil(2)];
    let mut out = Vec::with_capacity(area(size));
    let at =
        |x: u32, y: u32| u16::from(src[y.min(h - 1) as usize * w as usize + x.min(w - 1) as usize]);
    for y in 0..size[1] {
        check_cancel(cancel)?;
        for x in 0..size[0] {
            let [x, y] = [2 * x, 2 * y];
            let sum = at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1);
            #[allow(clippy::cast_possible_truncation)] // average of four R8 texels
            out.push(((sum + 2) / 4) as u8);
        }
    }
    Ok((out, size))
}

/// The image a render starts from.
pub(crate) enum BaseImage<'a> {
    Borrowed(&'a LinearImage),
    Shared(Arc<LinearImage>),
}

/// The post-N04 image of a render at its own and every coarser level, reduced on demand.
pub(crate) struct SourceLevels<'a> {
    base: BaseImage<'a>,
    base_level: u8,
    pyramid: Option<&'a PreviewPyramid>,
    coarse: [OnceLock<LinearImage>; 16],
}

impl<'a> SourceLevels<'a> {
    pub fn new(base: BaseImage<'a>, level: u8, pyramid: Option<&'a PreviewPyramid>) -> Self {
        Self {
            base,
            base_level: level,
            pyramid,
            coarse: Default::default(),
        }
    }

    /// `None` for a level finer than the render that the pyramid does not hold.
    pub fn get(&self, level: u8) -> Option<&LinearImage> {
        if level == self.base_level {
            return Some(match &self.base {
                BaseImage::Borrowed(image) => image,
                BaseImage::Shared(image) => image,
            });
        }
        if let Some(image) = self.pyramid.and_then(|p| p.level(level)) {
            return Some(image);
        }
        if level < self.base_level {
            return None;
        }
        let slot = self.coarse.get(usize::from(level))?;
        let finer = self.get(level - 1)?;
        Some(slot.get_or_init(|| downsample2x(finer)))
    }

    /// The image at `level`, or the next coarser one there is.
    fn nearest(&self, level: u8) -> Option<(&LinearImage, u8)> {
        (level..=level.max(self.base_level)).find_map(|l| Some((self.get(l)?, l)))
    }
}

/// A01's neutral rendering (as-shot white balance, auto gain, sRGB8) of the develop source, read
/// per region. Independent of every develop setting (REQ-M01-09).
pub(crate) struct NeutralGuide<'a> {
    pub levels: SourceLevels<'a>,
    /// Camera RGB to working RGB with default params; `None` when the source is working RGB.
    color: Option<ColorBaseParamsGpu>,
    encoder: Encoder,
    gain: OnceLock<f32>,
}

impl<'a> NeutralGuide<'a> {
    /// Preview levels and export measure the gain on the same reduced image.
    const GAIN_LEVEL: u8 = 2;

    pub fn new(
        levels: SourceLevels<'a>,
        color: Option<ColorBaseParamsGpu>,
    ) -> Result<Self, literaw_color::ColorError> {
        Ok(Self {
            levels,
            color,
            encoder: Encoder::new()?,
            gain: OnceLock::new(),
        })
    }

    fn working(&self, [r, g, b, _]: [f32; 4]) -> [f32; 3] {
        self.color
            .as_ref()
            .map_or([r, g, b], |color| color_base_px([r, g, b], color))
    }

    /// Gain of A01, from the central 60 % of the frame.
    fn gain(&self) -> f32 {
        *self.gain.get_or_init(|| {
            let Some((image, _)) = self.levels.nearest(Self::GAIN_LEVEL) else {
                return 1.0;
            };
            let (w, h) = (image.w as usize, image.h as usize);
            let luma = image
                .data
                .par_chunks_exact(w.max(1))
                .skip(h / 5)
                .take(h - 2 * (h / 5))
                .flat_map_iter(|row| &row[w / 5..w - w / 5])
                .map(|&px| exposure::luminance(self.working(px)))
                .collect();
            exposure::auto_gain(luma)
        })
    }
}

impl GuideSource for NeutralGuide<'_> {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        let missing = || MaskError::InvalidArg {
            path: "guide".into(),
            reason: "guide region outside image".into(),
            max: None,
        };
        let (image, level) = self.levels.nearest(region.level).ok_or_else(missing)?;
        // shortcut: a level finer than the source holds is read with nearest sampling; only Auto
        // Mask dab centres in a preview coarser than L2 without a resident L2 ask for it.
        let shift = level - region.level;
        let last = |n: u32, len: u32| n.checked_add(len).and_then(|end| end.checked_sub(1));
        if last(region.x, region.w).is_none_or(|x| x >> shift >= image.w)
            || last(region.y, region.h).is_none_or(|y| y >> shift >= image.h)
        {
            return Err(missing());
        }
        let gain = self.gain();
        let mut guide = vec![[0.0; 3]; area([region.w, region.h])];
        guide
            .par_chunks_mut(region.w as usize)
            .zip(region.y..region.y + region.h)
            .for_each(|(row, y)| {
                let start = (y >> shift) as usize * image.w as usize;
                for (out, x) in row.iter_mut().zip(region.x..) {
                    let px = image.data[start + (x >> shift) as usize];
                    *out = srgb8_to_oklab(self.encoder.srgb8(self.working(px), gain));
                }
            });
        Ok(guide)
    }
}

impl GuideSource for PyramidSource<'_> {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        let error = |reason: &str| MaskError::InvalidArg {
            path: "guide".into(),
            reason: reason.into(),
            max: None,
        };
        let image = if region.level == 0 {
            self.l0
        } else {
            self.pyramid.level(region.level)
        }
        .ok_or_else(|| error("neutral guide level not resident"))?;
        if !inside_frame(region, [image.w, image.h]) {
            return Err(error("guide region outside image"));
        }
        let gain = self
            .gain(&CancellationToken::new())
            .map_err(|e| error(&e.to_string()))?;
        let mut guide = vec![[0.0; 3]; area([region.w, region.h])];
        guide
            .par_chunks_mut(region.w as usize)
            .zip(region.y..region.y + region.h)
            .for_each(|(row, y)| {
                let start = y as usize * image.w as usize + region.x as usize;
                for (out, &[r, g, b, _]) in row
                    .iter_mut()
                    .zip(&image.data[start..][..region.w as usize])
                {
                    *out = srgb8_to_oklab(self.encoder.srgb8([r, g, b], gain));
                }
            });
        Ok(guide)
    }
}

// The GPU uses the same range kernel as M01.
const _: () = assert!(JointBilateral::SIGMA_R.to_bits() == 0.04f32.to_bits());
