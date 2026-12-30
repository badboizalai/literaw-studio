//! SPEC-M01 T-M01-11 — raster atlas cache and brush dirty rectangles.

use std::sync::Arc;

use literaw_gpu::nodes::mask::MaskAtlasKeyInput;

use super::coord::{CoordMap, RenderRegion};
use super::stroke::{CpuStrokes, Dab, GuideSource, StrokeRasterizer, dabs, dirty_rect};
use crate::graph::{CacheEntry, CacheKey, CachePayload, NodeCache, NodeId};
use crate::params::mask::{MaskError, RasterData, Shape, Stroke};

/// REQ-M01-19, with the same byte layout as the GPU atlas.
#[must_use]
pub fn raster_key(mask_geom_hash: [u8; 32], tile: RenderRegion, guide_ctx: [u8; 32]) -> CacheKey {
    let input = MaskAtlasKeyInput {
        mask_geom_hash,
        level: tile.level,
        tile: [tile.x, tile.y, tile.w, tile.h],
        guide_ctx,
    };
    CacheKey(*blake3::hash(&input.to_bytes()).as_bytes())
}

/// Raster planes stored in the shared N14 mask atlas priority group.
pub struct MaskCache<'a> {
    cache: &'a dyn NodeCache,
    session: &'a str,
    guide_ctx: [u8; 32],
}

impl<'a> MaskCache<'a> {
    /// `guide_ctx` identifies the source image, coordinate map, and neutral guide.
    /// Change it when any of these inputs changes. Global develop settings are independent.
    #[must_use]
    pub fn new(cache: &'a dyn NodeCache, session: &'a str, guide_ctx: [u8; 32]) -> Self {
        Self {
            cache,
            session,
            guide_ctx,
        }
    }

    /// Cache a tile of a raster component or a feather pass over raster geometry.
    /// Supply all shapes used by the pass, so a combined plane with luminance or color can
    /// be recomputed from the current N14 input while its brush and AI components are reused.
    ///
    /// `mask_geom_hash` identifies the stage and all its alpha inputs, including the AI plane
    /// revision and any composition, refine, or feather parameters used by the pass.
    /// A missing AI plane (`None`) is retried on the next call.
    ///
    /// # Errors
    /// Propagates evaluation errors from `render`.
    pub fn plane<'s>(
        &self,
        shapes: impl IntoIterator<Item = &'s Shape>,
        mask_geom_hash: [u8; 32],
        tile: RenderRegion,
        render: impl FnOnce() -> Result<Option<Vec<f32>>, MaskError>,
    ) -> Result<Option<Arc<[f32]>>, MaskError> {
        if !cacheable_plane(shapes) {
            return Ok(render()?.map(Arc::from));
        }
        let key = raster_key(mask_geom_hash, tile, self.guide_ctx);
        if let Some(entry) = self.cache.get(&key)
            && let CachePayload::Cpu(alpha) = &entry.payload
        {
            return Ok(Some(Arc::clone(alpha)));
        }
        let rendered = raster_span(tile).in_scope(render)?;
        Ok(rendered.map(|alpha| {
            let alpha: Arc<[f32]> = alpha.into();
            self.store(
                key,
                CachePayload::Cpu(Arc::clone(&alpha)),
                size_of_val(&*alpha),
                tile,
            );
            alpha
        }))
    }

    /// Cache the R16 brush raster, including the merged base if present. When the previous
    /// revision is cached, appending strokes or editing the last stroke only rerasterizes the
    /// changed dab bounds. Replaying the current strokes in that rectangle preserves stroke
    /// density and the order of paint and erasure.
    ///
    /// # Errors
    /// Propagates stroke decode and neutral guide errors from the CPU rasterizer.
    pub fn brush(
        &self,
        strokes: &[Stroke],
        base: Option<&RasterData>,
        tile: RenderRegion,
        map: &dyn CoordMap,
        guide: Option<&dyn GuideSource>,
        previous: Option<&[Stroke]>,
    ) -> Result<Arc<[u16]>, MaskError> {
        let render = |region| {
            raster_span(region)
                .in_scope(|| CpuStrokes { base }.rasterize(strokes, region, map, guide))
        };
        if guide.is_none() && strokes.iter().any(|stroke| stroke.auto_mask) {
            return Ok(render(tile)?.into());
        }
        let key = self.brush_key(strokes, base, tile)?;
        if let Some(alpha) = self.brush_hit(&key) {
            return Ok(alpha);
        }
        let alpha = if let Some(previous) = previous
            && let Some(old) = self.brush_hit(&self.brush_key(previous, base, tile)?)
            && let Some(changed) = changed_dabs(previous, strokes, map.o_pixel_size())?
        {
            if let Some(dirty) = dirty_rect(&changed, tile, map) {
                let patch = render(dirty)?;
                let mut updated = old.to_vec();
                let offset =
                    (dirty.y - tile.y) as usize * tile.w as usize + (dirty.x - tile.x) as usize;
                for (row, pixels) in patch.chunks_exact(dirty.w as usize).enumerate() {
                    let start = offset + row * tile.w as usize;
                    updated[start..start + pixels.len()].copy_from_slice(pixels);
                }
                updated.into()
            } else {
                old
            }
        } else {
            render(tile)?.into()
        };
        self.store(
            key,
            CachePayload::CpuU16(Arc::clone(&alpha)),
            size_of_val(&*alpha),
            tile,
        );
        Ok(alpha)
    }

    fn brush_key(
        &self,
        strokes: &[Stroke],
        base: Option<&RasterData>,
        tile: RenderRegion,
    ) -> Result<CacheKey, MaskError> {
        let mut geometry = blake3::Hasher::new();
        geometry.update(b"mask.brush.r16");
        serde_json::to_writer(&mut geometry, &(base, strokes)).map_err(|err| {
            MaskError::InvalidArg {
                path: "/strokes".into(),
                reason: err.to_string(),
                max: None,
            }
        })?;
        Ok(raster_key(
            *geometry.finalize().as_bytes(),
            tile,
            self.guide_ctx,
        ))
    }

    fn brush_hit(&self, key: &CacheKey) -> Option<Arc<[u16]>> {
        let entry = self.cache.get(key)?;
        match &entry.payload {
            CachePayload::CpuU16(alpha) => Some(Arc::clone(alpha)),
            _ => None,
        }
    }

    fn store(&self, key: CacheKey, payload: CachePayload, bytes: usize, tile: RenderRegion) {
        let entry = CacheEntry::new(
            payload,
            bytes as u64,
            NodeId("N14"),
            tile.level,
            self.session.into(),
        );
        // A cache budget refusal leaves the rendered plane available to the caller.
        let _ = self.cache.insert(key, entry);
    }
}

fn cacheable_plane<'s>(shapes: impl IntoIterator<Item = &'s Shape>) -> bool {
    let mut raster = false;
    for shape in shapes {
        match shape {
            Shape::Luminance { .. } | Shape::Color { .. } => return false,
            Shape::Brush { .. } | Shape::Ai { .. } => raster = true,
            Shape::Linear { .. } | Shape::Radial { .. } => {}
        }
    }
    raster
}

fn raster_span(region: RenderRegion) -> tracing::Span {
    tracing::debug_span!(
        "mask.rasterize",
        level = region.level,
        x = region.x,
        y = region.y,
        w = region.w,
        h = region.h
    )
}

/// `None` requests a full rebuild for edits to earlier layers. An empty list means the tile
/// can be reused as-is. Compare generated dabs for live edits because appending a point may
/// change the previous Catmull-Rom segment as well.
fn changed_dabs(
    previous: &[Stroke],
    strokes: &[Stroke],
    size: [u32; 2],
) -> Result<Option<Vec<Dab>>, MaskError> {
    if let Some(appended) = strokes.strip_prefix(previous) {
        let mut changed = Vec::new();
        for stroke in appended {
            changed.extend(dabs(stroke, size)?);
        }
        return Ok(Some(changed));
    }
    if let (Some((old, prefix)), Some((new, current_prefix))) =
        (previous.split_last(), strokes.split_last())
        && prefix == current_prefix
    {
        let before = dabs(old, size)?;
        let after = dabs(new, size)?;
        let mut adjusted = old.clone();
        adjusted.pts.clone_from(&new.pts);
        let common = if &adjusted == new {
            before
                .iter()
                .zip(&after)
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        return Ok(Some(
            before
                .into_iter()
                .skip(common)
                .chain(after.into_iter().skip(common))
                .collect(),
        ));
    }
    Ok(None)
}
