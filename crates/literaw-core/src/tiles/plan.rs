//! Output-space tile planner (REQ-P11-14, `contracts/pyramid_types.rs`).

use crate::graph::Roi;
use crate::memory::DegradeStep;
use crate::pyramid::level::GpuTier;

/// Default export tile size in output pixels (REQ-P11-14).
pub const TILE_SIZE_DEFAULT: u32 = 1024;
/// Reduced export tile size when VRAM preview < 1 GiB, Tier C, or degrade >= step 3.
pub const TILE_SIZE_SMALL: u32 = 512;
/// Halo alignment in pixels (REQ-P11-14: `H = roundup16(max halo)`).
pub const HALO_ALIGN: u32 = 16;

const SMALL_TILE_VRAM_THRESHOLD: u64 = 1 << 30; // 1 GiB (`contracts/memory-budget.json`)

/// Summary of an output-space tile grid (REQ-P11-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilePlan {
    pub tile: u32,
    pub halo: u32,
    pub cols: u32,
    pub rows: u32,
}

/// One output-space tile in row-major band order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    /// Non-overlapping output region written by this tile.
    pub core: Roi,
    /// `core` expanded by `plan.halo` on all sides, clamped to `[0, w) × [0, h)`.
    pub with_halo: Roi,
    /// Zero-based horizontal band index (`0..plan.rows`).
    pub band: u32,
}

/// Rounds `halo_needed` up to the nearest multiple of 16 (`0 -> 0`, `126 -> 128`).
#[must_use]
pub const fn roundup16(halo_needed: u32) -> u32 {
    halo_needed.div_ceil(HALO_ALIGN).saturating_mul(HALO_ALIGN)
}

/// Selects export tile size per REQ-P11-14: `512` when `vram_preview_bytes < 1 GiB`,
/// `tier == GpuTier::C`, or `degrade >= DegradeStep::LowerLevel`; otherwise `1024`.
#[must_use]
pub fn choose_tile_size(vram_preview_bytes: u64, tier: GpuTier, degrade: DegradeStep) -> u32 {
    if vram_preview_bytes < SMALL_TILE_VRAM_THRESHOLD
        || tier == GpuTier::C
        || degrade >= DegradeStep::LowerLevel
    {
        TILE_SIZE_SMALL
    } else {
        TILE_SIZE_DEFAULT
    }
}

/// Pure output-space tile planner (REQ-P11-14, TC-UNIT-PIPE-004, TC-UNIT-PYR-005).
///
/// Partitions `[0, w) × [0, h)` into non-overlapping row-major bands of `tile × tile` cores,
/// with `halo = roundup16(halo_needed)` clamped to image bounds.
/// If `w == 0` or `h == 0`, returns an empty tile list. If `tile == 0` with non-empty image,
/// emits a single tile covering the whole image.
#[must_use]
pub fn plan_tiles(w: u32, h: u32, tile: u32, halo_needed: u32) -> (TilePlan, Vec<Tile>) {
    let halo = roundup16(halo_needed);
    if w == 0 || h == 0 {
        return (
            TilePlan {
                tile,
                halo,
                cols: 0,
                rows: 0,
            },
            Vec::new(),
        );
    }

    let step = if tile == 0 { w.max(h) } else { tile };
    let cols = w.div_ceil(step);
    let rows = h.div_ceil(step);
    let mut tiles = Vec::with_capacity((cols as usize).saturating_mul(rows as usize));

    for row in 0..rows {
        let y = row.saturating_mul(step);
        let ch = (h - y).min(step);
        for col in 0..cols {
            let x = col.saturating_mul(step);
            let cw = (w - x).min(step);
            let core = Roi { x, y, w: cw, h: ch };

            let hx0 = x.saturating_sub(halo);
            let hy0 = y.saturating_sub(halo);
            let hx1 = x.saturating_add(cw).saturating_add(halo).min(w);
            let hy1 = y.saturating_add(ch).saturating_add(halo).min(h);
            let with_halo = Roi {
                x: hx0,
                y: hy0,
                w: hx1.saturating_sub(hx0),
                h: hy1.saturating_sub(hy0),
            };

            tiles.push(Tile {
                core,
                with_halo,
                band: row,
            });
        }
    }

    (
        TilePlan {
            tile: step,
            halo,
            cols,
            rows,
        },
        tiles,
    )
}
