//! R02 blemish pass for N15. Each patch reads the unchanged input to the layer.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use literaw_retouch::{
    blemish::{
        BlemishLayerParams, BlemishSpot, SpotSource,
        apply::{BlemishPatch, apply_spot},
        source::FaceGrid,
    },
    heal::{CancelToken, HealEngine, HealError, RoiImage},
};

use crate::graph::{CacheKey, Roi, registry::roi_intersects};

const IMPL_VERSION: u32 = 1;
const CACHE_BYTES: usize = 64 << 20;
const CACHE_ENTRIES: usize = 1024;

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
