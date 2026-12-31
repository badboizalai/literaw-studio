//! Inverse N17 mapping from output-space tiles to source-space ROIs (REQ-P11-14, plan §2.6).
//!
//! Delegates the nonlinear V → S bounding box (crop, rotate, perspective, EXIF orientation,
//! lens distortion/TCA, output resize scale, and adaptive Lanczos-3 support) to
//! [`GeomMap::source_bbox`], then expands by the aligned pre-N17 halo and any overlapping
//! N04R heal/clone source regions (CHG-006).

use super::plan::{Tile, TilePlan, plan_tiles, roundup16};
use crate::geom::{GeomMap, Orientation};
use crate::graph::Roi;
use crate::graph::registry::roi_intersects;

/// Destination and source bounding boxes of an N04R heal/clone operation in source (S) pixels
/// (REQ-P11-14, CHG-006).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpSourceRegion {
    pub dst_bbox: Roi,
    pub src_bbox: Roi,
}

/// Output-space tile paired with the source-space ROIs required to evaluate it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportTile {
    /// Output-space tile (core + post-N17 halo clamped to `map.out_size`).
    pub tile: Tile,
    /// Exact source-space (S) bounding box sampled by N17 for `tile.with_halo`
    /// (includes output-space halo scaled by N17's Jacobian and Lanczos-3 support).
    pub n17_source_roi: Roi,
    /// Full source-space (S) ROI required by pre-N17 nodes: `n17_source_roi` expanded by
    /// `source_halo` (clamped to `map.src_size`), unioned with any overlapping `OpSourceRegion`
    /// target and source patches (also expanded by `source_halo`).
    pub source_roi: Roi,
    /// Pre-N17 halo in source pixels (`roundup16(pre_n17_halo)`).
    pub source_halo: u32,
    /// Combined source EXIF and user orientation, as used by N17.
    pub orientation: Orientation,
}

/// Plans output-space tiles for `map.out_size` and maps each tile back to its source-space ROI.
///
/// - `post_n17_halo`: halo required after N17 in output pixels (e.g. N19 output sharpening `3σ`).
/// - `pre_n17_halo`: max halo required before N17 in source pixels (e.g. N04N NR = 126 px -> 128).
/// - `heal_ops`: ordered N04R regions for renderers that request a contiguous read footprint.
///   Cached patch renderers can request their patch windows directly and pass an empty slice.
#[must_use]
pub fn plan_export_tiles(
    map: &GeomMap,
    tile_size: u32,
    post_n17_halo: u32,
    pre_n17_halo: u32,
    heal_ops: &[OpSourceRegion],
) -> (TilePlan, Vec<ExportTile>) {
    let (plan, tiles) = plan_tiles(map.out_size.0, map.out_size.1, tile_size, post_n17_halo);
    let mapped = tiles
        .iter()
        .map(|tile| map_tile_to_source(map, tile, pre_n17_halo, heal_ops))
        .collect();
    (plan, mapped)
}

/// Maps a single output-space [`Tile`] back through N17 (`GeomMap`) into source-space (S) ROIs.
#[must_use]
pub fn map_tile_to_source(
    map: &GeomMap,
    tile: &Tile,
    pre_n17_halo: u32,
    heal_ops: &[OpSourceRegion],
) -> ExportTile {
    let source_halo = roundup16(pre_n17_halo);
    let (sw, sh) = map.src_size;
    if sw == 0 || sh == 0 || tile.with_halo.w == 0 || tile.with_halo.h == 0 {
        let empty = Roi {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        };
        return ExportTile {
            tile: *tile,
            n17_source_roi: empty,
            source_roi: empty,
            source_halo,
            orientation: map.orient,
        };
    }

    // `tile.with_halo` already incorporates the clamped post-N17 output halo; `source_bbox`
    // maps its perimeter through crop/rotate/perspective/lens/scale and adds Lanczos-3 support.
    let out_rect = [
        tile.with_halo.x,
        tile.with_halo.y,
        tile.with_halo.w,
        tile.with_halo.h,
    ];
    let bbox = map.source_bbox(out_rect, 0);
    let n17_source_roi = bbox_to_clamped_roi(bbox, sw, sh);

    let mut source_roi = expand_and_clamp(n17_source_roi, source_halo, sw, sh);
    let base_footprint = source_roi;
    let mut required = Vec::new();
    for op in heal_ops.iter().rev() {
        if roi_intersects(base_footprint, op.dst_bbox)
            || required.iter().any(|&roi| roi_intersects(roi, op.dst_bbox))
        {
            for bbox in [op.dst_bbox, op.src_bbox] {
                let bbox = clamp_roi(bbox, sw, sh);
                required.push(bbox);
                source_roi = union_roi(source_roi, expand_and_clamp(bbox, source_halo, sw, sh));
            }
        }
    }

    ExportTile {
        tile: *tile,
        n17_source_roi,
        source_roi,
        source_halo,
        orientation: map.orient,
    }
}

fn bbox_to_clamped_roi(bbox: [i64; 4], max_w: u32, max_h: u32) -> Roi {
    let x0 = bbox[0].clamp(0, i64::from(max_w));
    let y0 = bbox[1].clamp(0, i64::from(max_h));
    let x1 = bbox[0].saturating_add(bbox[2]).clamp(x0, i64::from(max_w));
    let y1 = bbox[1].saturating_add(bbox[3]).clamp(y0, i64::from(max_h));
    Roi {
        x: u32::try_from(x0).unwrap_or(0),
        y: u32::try_from(y0).unwrap_or(0),
        w: u32::try_from(x1 - x0).unwrap_or(0),
        h: u32::try_from(y1 - y0).unwrap_or(0),
    }
}

fn clamp_roi(r: Roi, max_w: u32, max_h: u32) -> Roi {
    let x0 = r.x.min(max_w);
    let y0 = r.y.min(max_h);
    let x1 = r.x.saturating_add(r.w).min(max_w);
    let y1 = r.y.saturating_add(r.h).min(max_h);
    Roi {
        x: x0,
        y: y0,
        w: x1.saturating_sub(x0),
        h: y1.saturating_sub(y0),
    }
}

pub(crate) fn expand_and_clamp(r: Roi, halo: u32, max_w: u32, max_h: u32) -> Roi {
    if r.w == 0 || r.h == 0 {
        return r;
    }
    let x0 = r.x.saturating_sub(halo).min(max_w);
    let y0 = r.y.saturating_sub(halo).min(max_h);
    let x1 = r.x.saturating_add(r.w).saturating_add(halo).min(max_w);
    let y1 = r.y.saturating_add(r.h).saturating_add(halo).min(max_h);
    Roi {
        x: x0,
        y: y0,
        w: x1.saturating_sub(x0),
        h: y1.saturating_sub(y0),
    }
}

pub(crate) fn union_roi(a: Roi, b: Roi) -> Roi {
    if a.w == 0 || a.h == 0 {
        return b;
    }
    if b.w == 0 || b.h == 0 {
        return a;
    }
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.x.saturating_add(a.w).max(b.x.saturating_add(b.w));
    let y1 = a.y.saturating_add(a.h).max(b.y.saturating_add(b.h));
    Roi {
        x: x0,
        y: y0,
        w: x1.saturating_sub(x0),
        h: y1.saturating_sub(y0),
    }
}
