//! L0 textures for one session. Keep one version per position, in LRU order.

use std::collections::VecDeque;

use literaw_gpu::nodes::demosaic::wgpu::Texture;

const CAPACITY: usize = 64;

pub(super) struct Tile {
    pub pos: [u32; 2],
    pub version: u32,
    pub texture: Texture,
}

#[derive(Default)]
pub(super) struct TileCache(VecDeque<Tile>);

impl TileCache {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn contains(&self, pos: [u32; 2]) -> bool {
        self.0.iter().any(|tile| tile.pos == pos)
    }

    pub fn touch(&mut self, pos: [u32; 2]) -> Option<&Tile> {
        let index = self.0.iter().position(|tile| tile.pos == pos)?;
        let tile = self.0.remove(index)?;
        self.0.push_front(tile);
        self.0.front()
    }

    pub fn insert(&mut self, tile: Tile) {
        if let Some(index) = self.0.iter().position(|old| old.pos == tile.pos) {
            self.0.remove(index);
        } else if self.len() == CAPACITY {
            self.0.pop_back();
        }
        self.0.push_front(tile);
    }
}
