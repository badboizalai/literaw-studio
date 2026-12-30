//! SPEC-P11 T-P11-13 — full-resolution export by tiles (REQ-P11-16, -19, -20, -22).
//!
//! The caller renders the nodes before N17 through [`TileSource`]; [`TileExporter`] runs N17 and
//! N18 (and N19 through [`TilePost`]) and hands whole rows to a [`RowSink`].

mod row_sink;
mod stages;

use literaw_gpu::nodes::demosaic::wgpu;

use crate::geom::GeomMap;
use crate::nodes::output::OutputTransform;
use crate::tiles::{ExportTile, OpSourceRegion};

pub use crate::graph::{DevelopTileSource, ExportSource};
pub use row_sink::{RowInfo, RowSink, SinkErr};
pub use stages::TileExporter;

#[derive(Debug, thiserror::Error)]
pub enum PyrError {
    #[error("cancelled")]
    Cancelled,
    #[error("oom")]
    OutOfMemory,
    /// The sink is neither aborted nor restarted, so the caller can recover (REQ-P11-21).
    #[error("device lost")]
    DeviceLost,
    #[error("sink: {0}")]
    Sink(#[from] SinkErr),
    #[error("render: {0}")]
    Render(String),
}

/// The nodes before N17, for one region of the source image.
pub trait TileSource {
    /// Uploads what the tile needs with `queue.write_*` and records the nodes into `enc`.
    /// Returns linear working RGB that covers exactly `tile.source_roi`. Pixels must depend on
    /// image coordinates only, never on the tile, or tiles show seams.
    ///
    /// # Errors
    /// Any failure of a node; the export stops.
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError>;
}

/// N19, supplied by SPEC-P12.
pub trait TilePost {
    /// Output pixels read around each pixel.
    fn halo_px(&self) -> u32;
    /// `src` is the result of N18 with the halo; `origin` is its corner in the output image. The
    /// result has the same size and format, and `COPY_SRC`.
    ///
    /// # Errors
    /// Any failure of the node; the export stops.
    fn encode(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        origin: [u32; 2],
    ) -> Result<wgpu::Texture, PyrError>;
}

/// One image to export.
pub struct ExportRender<'a> {
    pub session: &'a str,
    /// Crop, rotation, lens and output resize; `map.out_size` is the size of the file.
    pub map: &'a GeomMap,
    /// N18 with 8 or 16 bits.
    pub output: &'a OutputTransform,
    /// `upload_lut` of the ICC target, `None` for the analytic ones.
    pub lut: Option<&'a wgpu::Texture>,
    /// Largest halo of the nodes before N17, in source pixels.
    pub pre_n17_halo: u32,
    pub heal_ops: &'a [OpSourceRegion],
    pub post: Option<&'a dyn TilePost>,
    /// From `choose_tile_size`; halved while a tile would need too much VRAM.
    pub tile: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct ExportStats {
    pub tiles: u32,
    pub tile_size: u32,
    pub render_ms: u32,
    /// Growth of the wgpu allocator report during the export; `None` if the backend has none.
    pub vram_peak: Option<u64>,
    /// Row bands and readback buffers.
    pub ram_peak_extra: u64,
}
