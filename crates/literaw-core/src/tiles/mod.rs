//! SPEC-P11 T-P11-11 — Output-space tile planning, halo alignment, and N17 inverse mapping
//! to source ROIs (REQ-P11-14, AC-P11-12).

pub mod inverse_map;
pub mod plan;

pub use inverse_map::{ExportTile, OpSourceRegion, map_tile_to_source, plan_export_tiles};
pub use plan::{
    HALO_ALIGN, TILE_SIZE_DEFAULT, TILE_SIZE_SMALL, Tile, TilePlan, choose_tile_size, plan_tiles,
    roundup16,
};
