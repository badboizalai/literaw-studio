//! SPEC-P11 T-P11-09 — fixed-grid L0 preview, per-session tile residency and GPU composition.

mod compose;
mod tile_cache;

use std::ops::Range;

use literaw_gpu::nodes::demosaic::wgpu;

use crate::graph::{NodeId, Quality, RenderRequest, RequestKind, Roi};
use tile_cache::{Tile, TileCache};

pub use compose::{ViewportComposer, ViewportFrame};

const TILE_SIZE: u16 = 512;
const TILE: u32 = TILE_SIZE as u32;

#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    /// Visible rectangle in post-crop L0 pixels. Its origin may lie outside the image.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Scale relative to 1:1 device pixels.
    pub zoom: f32,
    pub canvas_px_w: u32,
    pub canvas_px_h: u32,
    pub quality: Quality,
}

impl Viewport {
    fn valid(self) -> bool {
        [self.x, self.y, self.w, self.h, self.zoom]
            .into_iter()
            .all(f32::is_finite)
            && self.w > 0.0
            && self.h > 0.0
            && self.zoom >= 1.0
            && self.canvas_px_w > 0
            && self.canvas_px_h > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub session: String,
    pub tx: u32,
    pub ty: u32,
    pub size: u16,
    pub params_version: u32,
}

#[derive(Debug)]
pub struct TileWork {
    key: TileKey,
    /// L0 core ROI; P03 adds the demosaic/highlight halo around it.
    pub request: RenderRequest,
}

impl TileWork {
    #[must_use]
    pub fn key(&self) -> &TileKey {
        &self.key
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ViewportError {
    #[error("invalid L0 tile texture")]
    TileTexture,
    #[error("invalid L1 preview texture")]
    LevelOneTexture,
    #[error("invalid L0 viewport or canvas extent")]
    Extent,
}

pub struct ViewportRenderer {
    session: String,
    image: [u32; 2],
    version: u32,
    cache: TileCache,
    in_flight: Vec<TileKey>,
}

impl ViewportRenderer {
    #[must_use]
    pub fn new(session: String, image: [u32; 2], params_version: u32) -> Self {
        Self {
            session,
            image,
            version: params_version,
            cache: TileCache::default(),
            in_flight: Vec::with_capacity(2),
        }
    }

    /// Advance the revision. Old tiles remain drawable until individually replaced.
    pub fn invalidate_offscreen(&mut self, params_version: u32) {
        self.version = self.version.max(params_version);
    }

    #[must_use]
    pub fn cached_tiles(&self) -> usize {
        self.cache.len()
    }

    /// Visible cache misses, including outstanding work, nearest the viewport center first.
    pub fn plan(&mut self, vp: Viewport) -> Vec<TileKey> {
        let misses = self
            .visible(vp)
            .filter(|&pos| {
                self.cache
                    .touch(pos)
                    .is_none_or(|tile| tile.version != self.version)
            })
            .collect();
        self.prioritize(vp, misses)
    }

    /// Reserve one of two work slots. When idle and every visible tile is current, prefetch
    /// at most one row on either side of the viewport. Stale offscreen tiles wait for a pan.
    pub fn next_tile(
        &mut self,
        vp: Viewport,
        idle: bool,
        first_dirty: Option<NodeId>,
    ) -> Option<TileWork> {
        if self.in_flight.len() >= 2 {
            return None;
        }
        let mut ready = self.plan(vp);
        if ready.is_empty() && idle {
            let [cols, rows] = self.ranges(vp);
            if !cols.is_empty() && !rows.is_empty() {
                let adjacent = rows
                    .start
                    .checked_sub(1)
                    .into_iter()
                    .chain((rows.end < self.image[1].div_ceil(TILE)).then_some(rows.end));
                let uncached = adjacent
                    .flat_map(|y| cols.clone().map(move |x| [x, y]))
                    .filter(|&pos| !self.cache.contains(pos))
                    .collect();
                ready = self.prioritize(vp, uncached);
            }
        }
        let key = ready.into_iter().find(|k| !self.in_flight.contains(k))?;
        let pos = [key.tx, key.ty];
        // After skipped revisions, let P02 resolve reusable upstream outputs by their cache keys.
        let first_dirty = first_dirty.filter(|_| {
            self.version.checked_sub(1).is_some_and(|prev| {
                self.cache
                    .touch(pos)
                    .is_some_and(|tile| tile.version == prev)
            })
        });
        let _span = tracing::debug_span!(
            "viewport.tile", sessionId = %key.session, version = key.params_version, tx = key.tx, ty = key.ty
        ).entered();
        self.in_flight.push(key.clone());
        Some(TileWork {
            request: RenderRequest {
                kind: RequestKind::Render,
                session_id: key.session.clone(),
                rev: key.params_version,
                roi: self.roi(pos),
                level: 0,
                quality: Quality::Settled,
                first_dirty,
            },
            key,
        })
    }

    /// Complete a slot with a linear L0 core texture. Pass `None` on failure or cancellation.
    /// Results from superseded revisions are dropped.
    ///
    /// # Errors
    /// The current result is incompatible with its core ROI or with the compositor.
    pub fn complete_tile(
        &mut self,
        work: TileWork,
        texture: Option<wgpu::Texture>,
    ) -> Result<bool, ViewportError> {
        let key = work.key;
        let Some(index) = self.in_flight.iter().position(|pending| *pending == key) else {
            return Ok(false);
        };
        self.in_flight.swap_remove(index);
        let Some(texture) = texture.filter(|_| key.params_version == self.version) else {
            return Ok(false);
        };
        let pos = [key.tx, key.ty];
        let roi = self.roi(pos);
        if !compose::sampleable(&texture) || (texture.width(), texture.height()) != (roi.w, roi.h) {
            return Err(ViewportError::TileTexture);
        }
        self.cache.insert(Tile {
            pos,
            version: key.params_version,
            texture,
        });
        Ok(true)
    }

    fn visible(&self, vp: Viewport) -> impl Iterator<Item = [u32; 2]> + use<> {
        let [cols, rows] = self.ranges(vp);
        rows.flat_map(move |y| cols.clone().map(move |x| [x, y]))
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn ranges(&self, vp: Viewport) -> [Range<u32>; 2] {
        if !vp.valid() {
            return [0..0, 0..0];
        }
        let axis = |start: f32, extent: f32, image: u32| {
            let start = f64::from(start);
            let end = start + f64::from(extent);
            let lo = start.floor() as u32;
            let hi = (end.ceil() as u32).min(image);
            if lo < hi {
                lo / TILE..hi.div_ceil(TILE)
            } else {
                0..0
            }
        };
        [
            axis(vp.x, vp.w, self.image[0]),
            axis(vp.y, vp.h, self.image[1]),
        ]
    }

    fn roi(&self, [tx, ty]: [u32; 2]) -> Roi {
        let (x, y) = (tx * TILE, ty * TILE);
        Roi {
            x,
            y,
            w: TILE.min(self.image[0] - x),
            h: TILE.min(self.image[1] - y),
        }
    }

    fn prioritize(&self, vp: Viewport, mut positions: Vec<[u32; 2]>) -> Vec<TileKey> {
        let distance = |pos| {
            let Roi { x, y, w, h } = self.roi(pos);
            let dx = f64::from(x) - f64::from(vp.x) + 0.5 * (f64::from(w) - f64::from(vp.w));
            let dy = f64::from(y) - f64::from(vp.y) + 0.5 * (f64::from(h) - f64::from(vp.h));
            dx * dx + dy * dy
        };
        positions.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)));
        positions
            .into_iter()
            .map(|[tx, ty]| TileKey {
                session: self.session.clone(),
                tx,
                ty,
                size: TILE_SIZE,
                params_version: self.version,
            })
            .collect()
    }
}
