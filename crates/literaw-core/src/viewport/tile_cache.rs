//! L0 textures for one session. Keep one version per position, in LRU order.
//! Under memory pressure (`DegradeStep::LowerLevel` and above), shrink the tile grid
//! from 512² / 64 tiles to 256² / 32 tiles, and restore when the budget recovers.

use std::collections::VecDeque;

use literaw_gpu::nodes::demosaic::wgpu::Texture;

use crate::memory::DegradeStep;

pub(super) const NORMAL_TILE_SIZE: u16 = 512;
const DEGRADED_TILE_SIZE: u16 = 256;
const NORMAL_CAPACITY: usize = 64;
const DEGRADED_CAPACITY: usize = 32;

pub(super) struct Tile {
    pub pos: [u32; 2],
    pub version: u32,
    pub texture: Texture,
}

pub(super) struct TileCache {
    tiles: VecDeque<Tile>,
    tile_size: u16,
    capacity: usize,
    visible: usize,
}

impl Default for TileCache {
    fn default() -> Self {
        Self {
            tiles: VecDeque::new(),
            tile_size: NORMAL_TILE_SIZE,
            capacity: NORMAL_CAPACITY,
            visible: 0,
        }
    }
}

impl TileCache {
    pub fn tile_size(&self) -> u16 {
        self.tile_size
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    pub fn contains(&self, pos: [u32; 2]) -> bool {
        self.tiles.iter().any(|tile| tile.pos == pos)
    }

    pub fn touch(&mut self, pos: [u32; 2]) -> Option<&Tile> {
        let index = self.tiles.iter().position(|tile| tile.pos == pos)?;
        let tile = self.tiles.remove(index)?;
        self.tiles.push_front(tile);
        self.tiles.front()
    }

    /// Tiles the current viewport needs; a degraded cache never holds fewer.
    pub fn set_visible(&mut self, visible: usize) {
        self.visible = visible;
    }

    pub fn insert(&mut self, tile: Tile) {
        if let Some(index) = self.tiles.iter().position(|old| old.pos == tile.pos) {
            self.tiles.remove(index);
        } else {
            let limit = if self.tile_size == DEGRADED_TILE_SIZE {
                self.capacity.max(self.visible)
            } else {
                self.capacity
            };
            self.tiles.truncate(limit - 1);
        }
        self.tiles.push_front(tile);
    }

    /// Apply a degradation step (REQ-P11-11). A grid size change drops the cached tiles.
    pub fn apply_degrade(&mut self, step: DegradeStep) {
        let (size, capacity) = if step >= DegradeStep::LowerLevel {
            (DEGRADED_TILE_SIZE, DEGRADED_CAPACITY)
        } else {
            (NORMAL_TILE_SIZE, NORMAL_CAPACITY)
        };
        if size != self.tile_size {
            self.tiles.clear();
            self.tile_size = size;
            self.capacity = capacity;
        }
    }
}
