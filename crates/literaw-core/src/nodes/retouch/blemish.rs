//! R02 blemish pass for N15. Each patch reads the unchanged input to the layer.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use literaw_ai::{face::Face, parsing::MaskClass};
use literaw_retouch::{
    blemish::{
        BlemishLayerParams, BlemishSpot, SpotSource,
        apply::{BlemishPatch, apply_spot},
        source::FaceGrid,
    },
    heal::{CancelToken, CpuHealEngine, HealEngine, HealError, RoiImage},
    skin::SkinParamsError,
};
use tokio_util::sync::CancellationToken;

use super::skin::{SkinError, SkinInputs, SkinTarget, crop, level_scale, native_width};
use crate::{
    graph::{CacheKey, Roi, registry::roi_intersects},
    mask::coord::RenderRegion,
};

const IMPL_VERSION: u32 = 1;
const CACHE_BYTES: usize = 64 << 20;
const CACHE_ENTRIES: usize = 1024;
/// Smallest face R02 works on (REQ-R02-20).
const MIN_FACE_WIDTH: f32 = 96.0;
const PATCH_RADIUS: f64 = 1.6;
const RING_RADIUS: f64 = 2.6;

/// Linear Rec.2020 input and resolved skin support in the same frame-O window.
/// Supply the source and target disks with their filter margins before
/// cropping the output to a tile.
#[derive(Clone, Copy)]
pub struct BlemishInput<'a> {
    pub image: &'a RoiImage,
    pub grid: FaceGrid,
    /// Per-pixel skin coverage in [0, 1], with face ownership and protection resolved.
    pub support: &'a [f32],
    /// Identifies the unchanged layer input, including support and the heal engine used.
    pub input_key: CacheKey,
}

#[derive(Debug, thiserror::Error)]
pub enum BlemishError {
    #[error("invalid blemish region or plane dimensions")]
    Region,
    #[error("blemish amount and opacity must be in 0..=100")]
    Strength,
    #[error(transparent)]
    Heal(#[from] HealError),
}

/// Session-local patch cache shared by renders of the same layer input.
#[derive(Default)]
pub struct BlemishNode {
    cache: Mutex<PatchCache>,
}

pub struct PreparedBlemish<'a> {
    input: BlemishInput<'a>,
    strength: f32,
    patches: Vec<Arc<BlemishPatch>>,
}

#[derive(Default)]
struct PatchCache {
    entries: VecDeque<CachedPatch>,
    bytes: usize,
}

struct CachedPatch {
    key: CacheKey,
    patch: Option<Arc<BlemishPatch>>,
    bytes: usize,
}

impl PatchCache {
    /// `Some(None)` is a cached skipped spot (e.g., source outside the grid).
    #[allow(clippy::option_option)]
    fn get(&mut self, key: &CacheKey) -> Option<Option<Arc<BlemishPatch>>> {
        let pos = self.entries.iter().position(|entry| entry.key == *key)?;
        let entry = self.entries.remove(pos)?;
        let patch = entry.patch.clone();
        self.entries.push_back(entry);
        Some(patch)
    }

    fn insert(&mut self, key: CacheKey, patch: Option<Arc<BlemishPatch>>) {
        let bytes = patch.as_ref().map_or(0, |patch| {
            (patch.image.px.capacity() + patch.alpha.a.capacity()) * size_of::<f32>()
        });
        if bytes > CACHE_BYTES || self.get(&key).is_some() {
            return;
        }
        while self.bytes + bytes > CACHE_BYTES || self.entries.len() >= CACHE_ENTRIES {
            let Some(oldest) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= oldest.bytes;
        }
        self.bytes += bytes;
        self.entries.push_back(CachedPatch { key, patch, bytes });
    }
}

impl BlemishNode {
    /// Prepare full-strength patches in ascending ID order, reusing them when
    /// only the blend strength or selected subset changes.
    ///
    /// # Errors
    /// Invalid planes or strength, cancellation, or failure of the heal engine.
    pub fn prepare<'a>(
        &self,
        input: BlemishInput<'a>,
        params: &BlemishLayerParams,
        opacity: u8,
        enabled: bool,
        engine: &dyn HealEngine,
        cancel: &dyn CancelToken,
    ) -> Result<PreparedBlemish<'a>, BlemishError> {
        if cancel.is_cancelled() {
            return Err(HealError::Cancelled.into());
        }
        if params.amount > 100 || opacity > 100 {
            return Err(BlemishError::Strength);
        }
        let mut prepared = PreparedBlemish {
            input,
            strength: f32::from(params.amount) * f32::from(opacity) / 10_000.0,
            patches: Vec::new(),
        };
        if !enabled || prepared.strength == 0.0 {
            return Ok(prepared);
        }

        let [w, h] = input.grid.size.map(|n| n as usize);
        if w == 0
            || h == 0
            || !input.grid.face_width.is_finite()
            || input.grid.face_width <= 0.0
            || input.grid.size[0] > input.grid.frame_size[0].saturating_sub(input.grid.origin[0])
            || input.grid.size[1] > input.grid.frame_size[1].saturating_sub(input.grid.origin[1])
            || [input.image.w, input.image.h] != input.grid.size
            || w.checked_mul(h) != Some(input.support.len())
            || input.support.len().checked_mul(3) != Some(input.image.px.len())
        {
            return Err(BlemishError::Region);
        }

        let mut spots: Vec<_> = params.spots.iter().filter(|spot| spot.selected).collect();
        spots.sort_by(|a, b| a.id.cmp(&b.id));
        for spot in spots {
            let Some(src) = spot.src else {
                continue;
            };
            if cancel.is_cancelled() {
                return Err(HealError::Cancelled.into());
            }
            let key = patch_key(input, spot, src);
            let cached = self
                .cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key);
            let patch = if let Some(patch) = cached {
                patch
            } else {
                let patch =
                    apply_spot(input.image, input.grid, input.support, spot, engine, cancel)?
                        .map(Arc::new);
                if cancel.is_cancelled() {
                    return Err(HealError::Cancelled.into());
                }
                self.cache
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key, patch.clone());
                patch
            };
            prepared.patches.extend(patch);
        }
        Ok(prepared)
    }
}

fn patch_key(input: BlemishInput<'_>, spot: &BlemishSpot, src: SpotSource) -> CacheKey {
    let mut hash = blake3::Hasher::new();
    hash.update(b"N15.blemish.patch")
        .update(&IMPL_VERSION.to_le_bytes())
        .update(&input.input_key.0);
    let grid = input.grid;
    for value in grid
        .origin
        .into_iter()
        .chain(grid.size)
        .chain(grid.frame_size)
    {
        hash.update(&value.to_le_bytes());
    }
    for value in [grid.face_width, spot.x, spot.y, spot.r, src.x, src.y] {
        hash.update(&value.to_bits().to_le_bytes());
    }
    hash.update(spot.id.as_bytes());
    CacheKey(*hash.finalize().as_bytes())
}

impl PreparedBlemish<'_> {
    /// Bounding box in frame O enclosing every active patch, or `None` when no
    /// patch applies.
    #[must_use]
    pub fn affected_roi(&self) -> Option<Roi> {
        let mut left = u32::MAX;
        let mut top = u32::MAX;
        let mut right = 0u32;
        let mut bottom = 0u32;
        for patch in &self.patches {
            if patch.image.w == 0 || patch.image.h == 0 {
                continue;
            }
            left = left.min(patch.origin[0]);
            top = top.min(patch.origin[1]);
            right = right.max(patch.origin[0] + patch.image.w);
            bottom = bottom.max(patch.origin[1] + patch.image.h);
        }
        (right > left && bottom > top).then_some(Roi {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        })
    }

    /// Apply to unedited pixels of this layer input in a full frame or tile.
    /// Only intersections with the cached target disks are written.
    ///
    /// # Errors
    /// The region is outside frame O or disagrees with the pixel buffer.
    pub fn apply(&self, region: Roi, pixels: &mut [[f32; 3]]) -> Result<(), BlemishError> {
        let [frame_w, frame_h] = self.input.grid.frame_size;
        if region
            .x
            .checked_add(region.w)
            .is_none_or(|end| end > frame_w)
            || region
                .y
                .checked_add(region.h)
                .is_none_or(|end| end > frame_h)
            || (region.w as usize).checked_mul(region.h as usize) != Some(pixels.len())
        {
            return Err(BlemishError::Region);
        }

        for patch in &self.patches {
            self.composite(patch, region, pixels);
        }
        Ok(())
    }

    fn composite(&self, patch: &BlemishPatch, region: Roi, pixels: &mut [[f32; 3]]) {
        let bounds = Roi {
            x: patch.origin[0],
            y: patch.origin[1],
            w: patch.image.w,
            h: patch.image.h,
        };
        if !roi_intersects(bounds, region) {
            return;
        }
        let left = bounds.x.max(region.x);
        let right = (bounds.x + bounds.w).min(region.x + region.w);
        let top = bounds.y.max(region.y);
        let bottom = (bounds.y + bounds.h).min(region.y + region.h);
        let [source_x, source_y] = self.input.grid.origin;
        let source = self.input.image.px.as_chunks::<3>().0;
        let replacement = patch.image.px.as_chunks::<3>().0;
        let width = (right - left) as usize;
        for y in top..bottom {
            let patch_row =
                (y - bounds.y) as usize * bounds.w as usize + (left - bounds.x) as usize;
            let source_row =
                (y - source_y) as usize * self.input.image.w as usize + (left - source_x) as usize;
            let tile_row = (y - region.y) as usize * region.w as usize + (left - region.x) as usize;
            for (col, dst) in pixels[tile_row..tile_row + width].iter_mut().enumerate() {
                let alpha = patch.alpha.a[patch_row + col];
                let support = self.input.support[source_row + col];
                let strength = if support.is_finite() {
                    self.strength * support.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if alpha > 0.0 && strength > 0.0 {
                    let original = source[source_row + col];
                    let healed = replacement[patch_row + col];
                    for ((value, base), healed) in dst.iter_mut().zip(original).zip(healed) {
                        // The replacement already includes disk feather. Attenuate the prior
                        // patches' contribution here, then add this patch's scaled delta.
                        let prior = (1.0 - alpha) * (*value - base);
                        *value = base + (prior + strength * (healed - base));
                    }
                }
            }
        }
    }
}

/// One resolved document blemish layer for N15.
#[derive(Clone, Copy)]
pub struct BlemishEdit<'a> {
    pub face: &'a Face,
    pub params: &'a BlemishLayerParams,
    pub opacity: u8,
    pub enabled: bool,
}

struct MappedSpot {
    id: String,
    target_l0: [f64; 2],
    src_l0: [f64; 2],
    r: f32,
    kind: literaw_retouch::blemish::BlemishKind,
}

struct ResolvedBlemishLayer<'a> {
    face: &'a Face,
    amount: u8,
    opacity: u8,
    input_key: CacheKey,
    spots: Vec<MappedSpot>,
}

/// Prepared stack of R02 `blemish` layers in N15 (DEC-074: before `dark_circle` and R01).
pub struct PreparedBlemishStack<'a> {
    node: &'a BlemishNode,
    source: SkinInputs<'a>,
    key: CacheKey,
    layers: Vec<ResolvedBlemishLayer<'a>>,
}

struct TokioCancel<'a>(&'a CancellationToken);

impl CancelToken for TokioCancel<'_> {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

fn blemish_to_skin(err: BlemishError) -> SkinError {
    match err {
        BlemishError::Heal(HealError::Cancelled) => SkinError::Cancelled,
        BlemishError::Region => SkinError::Region,
        other => SkinError::Source(other.to_string()),
    }
}

impl BlemishNode {
    /// Prepare a stack of document `blemish` layers over [`SkinInputs`].
    ///
    /// # Errors
    /// Invalid layer parameters, cancellation, or missing/invalid face width.
    pub fn prepare_stack<'a>(
        &'a self,
        source: SkinInputs<'a>,
        edits: &[BlemishEdit<'a>],
    ) -> Result<PreparedBlemishStack<'a>, SkinError> {
        let mut stack = PreparedBlemishStack {
            node: self,
            source,
            key: source.input_key,
            layers: Vec::new(),
        };
        for edit in edits {
            source.check_cancel()?;
            edit.params
                .validate()
                .map_err(|e| SkinError::Source(e.to_string()))?;
            if edit.opacity > 100 {
                return Err(SkinParamsError::OutOfRange("opacity").into());
            }
            if !edit.enabled || edit.opacity == 0 || edit.params.amount == 0 {
                continue;
            }
            if edit.face.quality.too_small || edit.face.face_w_px < MIN_FACE_WIDTH {
                continue;
            }
            if !edit.face.face_w_px.is_finite() {
                return Err(SkinError::Region);
            }
            let Some(analysis) = source.analysis.filter(|a| {
                a.masks
                    .plane(MaskClass::FaceSkin, Some(&edit.face.face_id))
                    .is_some()
            }) else {
                continue;
            };
            let mut spots = Vec::new();
            for spot in &edit.params.spots {
                if !spot.selected {
                    continue;
                }
                let Some(src) = spot.src else {
                    continue;
                };
                let (Some(target_l0), Some(src_l0)) = (
                    source.coords.o_to_s_l0([spot.x, spot.y]),
                    source.coords.o_to_s_l0([src.x, src.y]),
                ) else {
                    continue;
                };
                if !target_l0.into_iter().chain(src_l0).all(f64::is_finite) {
                    continue;
                }
                spots.push(MappedSpot {
                    id: spot.id.clone(),
                    target_l0,
                    src_l0,
                    r: spot.r,
                    kind: spot.kind,
                });
            }
            if spots.is_empty() {
                continue;
            }
            spots.sort_by(|a, b| a.id.cmp(&b.id));
            let layer_input_key = stack.key;
            let mut hash = blake3::Hasher::new();
            hash.update(b"n15-r02-blemish-output")
                .update(&IMPL_VERSION.to_le_bytes())
                .update(&layer_input_key.0)
                .update(&analysis.key)
                .update(&edit.face.face_id.0.to_le_bytes())
                .update(&[edit.params.amount, edit.opacity])
                .update(&native_width(edit.face).to_bits().to_le_bytes());
            for spot in &spots {
                hash.update(spot.id.as_bytes());
                for v in [
                    spot.target_l0[0],
                    spot.target_l0[1],
                    spot.src_l0[0],
                    spot.src_l0[1],
                    f64::from(spot.r),
                ] {
                    hash.update(&v.to_bits().to_le_bytes());
                }
            }
            stack.key = CacheKey(*hash.finalize().as_bytes());
            stack.layers.push(ResolvedBlemishLayer {
                face: edit.face,
                amount: edit.params.amount,
                opacity: edit.opacity,
                input_key: layer_input_key,
                spots,
            });
        }
        source.check_cancel()?;
        Ok(stack)
    }
}

impl PreparedBlemishStack<'_> {
    /// Identity of the post-blemish image before choosing a level or ROI.
    #[must_use]
    pub fn key(&self) -> CacheKey {
        self.key
    }

    /// Render a destination region at any pyramid level.
    ///
    /// # Errors
    /// Invalid region, failure to read upstream pixels/masks, heal failure, or cancellation.
    pub fn render(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> {
        self.render_prefix(self.layers.len(), region)
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        clippy::too_many_lines
    )]
    fn render_prefix(
        &self,
        count: usize,
        region: RenderRegion,
    ) -> Result<Vec<[f32; 3]>, SkinError> {
        let frame = self.source.validate_region(region)?;
        let mut pixels = self.source.rgb(region)?;
        if count == 0 {
            return Ok(pixels);
        }
        let scale = f64::from(level_scale(region.level));
        let region_roi = Roi {
            x: region.x,
            y: region.y,
            w: region.w,
            h: region.h,
        };
        let cancel = TokioCancel(self.source.cancel);

        for idx in 0..count {
            self.source.check_cancel()?;
            let layer = &self.layers[idx];
            let face_width = native_width(layer.face) * level_scale(region.level);
            if !face_width.is_finite() || face_width <= 0.0 {
                continue;
            }
            let sigma_p = 0.006 * f64::from(face_width);
            let halo = (3.0 * sigma_p).ceil() + 2.0;
            let mut touches_region = false;
            let mut min_x = u32::MAX;
            let mut min_y = u32::MAX;
            let mut max_x = 0u32;
            let mut max_y = 0u32;
            for spot in &layer.spots {
                let radius = f64::from(spot.r) * f64::from(face_width);
                let disk_r = PATCH_RADIUS * radius;
                let ring_r = RING_RADIUS * radius;
                let t = [
                    spot.target_l0[0] * scale - 0.5,
                    spot.target_l0[1] * scale - 0.5,
                ];
                let s = [spot.src_l0[0] * scale - 0.5, spot.src_l0[1] * scale - 0.5];
                let tx0 = (t[0] - disk_r).floor().max(0.0) as u32;
                let ty0 = (t[1] - disk_r).floor().max(0.0) as u32;
                let tx1 = (t[0] + disk_r).ceil().min(f64::from(frame[0] - 1)) as u32 + 1;
                let ty1 = (t[1] + disk_r).ceil().min(f64::from(frame[1] - 1)) as u32 + 1;
                if roi_intersects(
                    Roi {
                        x: tx0,
                        y: ty0,
                        w: tx1.saturating_sub(tx0),
                        h: ty1.saturating_sub(ty0),
                    },
                    region_roi,
                ) {
                    touches_region = true;
                }
                let wx0 = ((t[0] - ring_r).min(s[0] - disk_r) - halo).floor().max(0.0) as u32;
                let wy0 = ((t[1] - ring_r).min(s[1] - disk_r) - halo).floor().max(0.0) as u32;
                let wx1 = ((t[0] + ring_r).max(s[0] + disk_r) + halo)
                    .ceil()
                    .min(f64::from(frame[0] - 1)) as u32
                    + 1;
                let wy1 = ((t[1] + ring_r).max(s[1] + disk_r) + halo)
                    .ceil()
                    .min(f64::from(frame[1] - 1)) as u32
                    + 1;
                min_x = min_x.min(wx0);
                min_y = min_y.min(wy0);
                max_x = max_x.max(wx1);
                max_y = max_y.max(wy1);
            }
            if !touches_region || max_x <= min_x || max_y <= min_y {
                continue;
            }
            let window = RenderRegion {
                level: region.level,
                x: min_x,
                y: min_y,
                w: max_x - min_x,
                h: max_y - min_y,
            };
            let window_pixels = if window.x >= region.x
                && window.y >= region.y
                && window.x + window.w <= region.x + region.w
                && window.y + window.h <= region.y + region.h
            {
                crop(&pixels, region, window)
            } else {
                self.render_prefix(idx, window)?
            };
            let mut support = self
                .source
                .alpha(SkinTarget::Face(layer.face), false, window)?;
            if let Some(analysis) = self.source.analysis {
                for class in [MaskClass::Protect, MaskClass::Hair] {
                    let (_, mask) = analysis.mask_at(
                        class,
                        Some(&layer.face.face_id),
                        window,
                        self.source.cancel,
                    )?;
                    self.source.check_cancel()?;
                    for (a, p) in support.iter_mut().zip(mask) {
                        *a = a.min(1.0 - f32::from(p) / 255.0).clamp(0.0, 1.0);
                    }
                }
            }
            let mut input_hash = blake3::Hasher::new();
            input_hash
                .update(b"n15-r02-blemish-window")
                .update(&IMPL_VERSION.to_le_bytes())
                .update(&layer.input_key.0)
                .update(&layer.face.face_id.0.to_le_bytes())
                .update(&[region.level]);
            if let Some(analysis) = self.source.analysis {
                input_hash.update(&analysis.key);
            }
            for v in [window.x, window.y, window.w, window.h, frame[0], frame[1]] {
                input_hash.update(&v.to_le_bytes());
            }
            let mapped_spots = layer
                .spots
                .iter()
                .map(|spot| BlemishSpot {
                    id: spot.id.clone(),
                    x: (spot.target_l0[0] * scale / f64::from(frame[0])) as f32,
                    y: (spot.target_l0[1] * scale / f64::from(frame[1])) as f32,
                    r: spot.r,
                    kind: spot.kind,
                    selected: true,
                    src: Some(SpotSource {
                        x: (spot.src_l0[0] * scale / f64::from(frame[0])) as f32,
                        y: (spot.src_l0[1] * scale / f64::from(frame[1])) as f32,
                    }),
                })
                .collect();
            let mapped_params = BlemishLayerParams {
                amount: layer.amount,
                sensitivity: 50,
                keep_moles: true,
                keep_freckles: true,
                spots: mapped_spots,
            };
            let roi_image = RoiImage {
                w: window.w,
                h: window.h,
                px: window_pixels.into_flattened(),
            };
            let input = BlemishInput {
                image: &roi_image,
                grid: FaceGrid {
                    origin: [window.x, window.y],
                    size: [window.w, window.h],
                    frame_size: frame,
                    face_width,
                },
                support: &support,
                input_key: CacheKey(*input_hash.finalize().as_bytes()),
            };
            let prepared = self
                .node
                .prepare(
                    input,
                    &mapped_params,
                    layer.opacity,
                    true,
                    &CpuHealEngine,
                    &cancel,
                )
                .map_err(blemish_to_skin)?;
            prepared
                .apply(region_roi, &mut pixels)
                .map_err(blemish_to_skin)?;
        }
        self.source.check_cancel()?;
        Ok(pixels)
    }
}
