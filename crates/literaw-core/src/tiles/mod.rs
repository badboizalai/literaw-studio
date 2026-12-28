//! SPEC-P11 — Output-space tile planning and shared L3 global passes.

pub mod global;
pub mod inverse_map;
pub mod plan;

pub use inverse_map::{ExportTile, OpSourceRegion, map_tile_to_source, plan_export_tiles};
pub use plan::{
    HALO_ALIGN, TILE_SIZE_DEFAULT, TILE_SIZE_SMALL, Tile, TilePlan, choose_tile_size, plan_tiles,
    roundup16,
};
