//! SPEC-L03 T-L03-03 — `ViewCoordMap`: S → V in L0 pixels before the export resize
//! (contracts/effects-math.md §2).
//!
//! Not called by the Develop chain yet: T-L03-06 wires it in.

// Grid indices are tiny and non-negative; the grid is stored as the RG32F the GPU samples.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use crate::geom::GeomMap;
use crate::graph::develop::geom_map_key_ext;
use crate::nodes::geometry::WarpFilter;
use crate::optics::{DistortionModel, LensResolved, TcaModel};

pub const VIEW_COORD_GRID: u32 = 129;

const CELLS: usize = VIEW_COORD_GRID as usize - 1;
const MAX_ERROR_PX: f64 = 0.5;

/// S → V lookup for one geometry. Pass an L0 [`GeomMap`] without the P12 resize.
pub struct ViewCoordMap {
    /// Only the green channel matters here, so TCA and vignetting are dropped.
    map: GeomMap,
    /// `VIEW_COORD_GRID²` points over the whole of S, row by row. A NaN node marks cells where
    /// the exact map has no value or interpolation misses `MAX_ERROR_PX` (distortion fold,
    /// horizon): use the exact map there.
    pub data: Vec<[f32; 2]>,
    pub view_size_px: [f32; 2],
}

impl ViewCoordMap {
    #[must_use]
    pub fn new(map: &GeomMap) -> Self {
        let map = green_only(map);
        let mut coords = Self {
            data: Vec::new(),
            view_size_px: [map.out_size.0 as f32, map.out_size.1 as f32],
            map,
        };
        coords.data = coords.build_grid();
        coords
    }

    /// Cache key of the grid: only what changes S → V, so `lens.ca` keeps it.
    #[must_use]
    pub fn key(map: &GeomMap) -> [u8; 32] {
        geom_map_key_ext(&green_only(map), WarpFilter::Bilinear)
    }

    /// V of the S point `s` (L0 px); `None` where the exact map has no value.
    #[must_use]
    pub fn source_to_view(&self, s: [f64; 2]) -> Option<[f64; 2]> {
        let size = self.source_size();
        // The last pixel of an odd-sized pyramid level is centred just outside S.
        let s = [s[0].clamp(0.0, size[0]), s[1].clamp(0.0, size[1])];
        let v = sample(&self.data, s, size);
        if v.iter().all(|v| v.is_finite()) {
            Some(v)
        } else {
            self.map.source_to_view(s)
        }
    }

    fn source_size(&self) -> [f64; 2] {
        [
            f64::from(self.map.src_size.0),
            f64::from(self.map.src_size.1),
        ]
    }

    /// Evaluates the exact map at half steps: even points are the nodes, the others check the
    /// interpolation error at cell centres and edge midpoints.
    fn build_grid(&self) -> Vec<[f32; 2]> {
        const FINE: usize = CELLS * 2 + 1;
        const NODES: usize = CELLS + 1;
        let size = self.source_size();
        let point = |i: usize, j: usize| {
            [
                size[0] * i as f64 / (FINE - 1) as f64,
                size[1] * j as f64 / (FINE - 1) as f64,
            ]
        };
        let exact: Vec<[f64; 2]> = (0..FINE * FINE)
            .map(|k| {
                let v = self.map.source_to_view(point(k % FINE, k / FINE));
                v.unwrap_or([f64::NAN; 2])
            })
            .collect();
        let mut data: Vec<[f32; 2]> = (0..NODES * NODES)
            .map(|k| exact[2 * (k / NODES) * FINE + 2 * (k % NODES)].map(|v| v as f32))
            .collect();
        let bad: Vec<(usize, usize)> = (0..CELLS * CELLS)
            .map(|c| (c % CELLS, c / CELLS))
            .filter(|&(i, j)| {
                (0..9).any(|n| {
                    let (x, y) = (2 * i + n % 3, 2 * j + n / 3);
                    let (got, want) = (sample(&data, point(x, y), size), exact[y * FINE + x]);
                    let error = (got[0] - want[0]).hypot(got[1] - want[1]);
                    error.is_nan() || error > MAX_ERROR_PX
                })
            })
            .collect();
        for (i, j) in bad {
            for k in [j * NODES + i, (j + 1) * NODES + i] {
                data[k] = [f32::NAN; 2];
                data[k + 1] = [f32::NAN; 2];
            }
        }
        data
    }
}

/// Bilinear lookup of `s ∈ [0, size]`.
fn sample(data: &[[f32; 2]], s: [f64; 2], size: [f64; 2]) -> [f64; 2] {
    let cell = |axis: usize| {
        let t = s[axis] / size[axis] * CELLS as f64;
        let i = (t as usize).min(CELLS - 1);
        (i, t - i as f64)
    };
    let ((i, fx), (j, fy)) = (cell(0), cell(1));
    let at = |i: usize, j: usize| data[j * (CELLS + 1) + i].map(f64::from);
    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        top + (bottom - top) * fy
    })
}

/// Copy of `map` holding only what moves the green channel.
fn green_only(map: &GeomMap) -> GeomMap {
    let lens = map
        .lens
        .as_ref()
        .filter(|l| !matches!(l.distortion, DistortionModel::None))
        .map(|l| LensResolved {
            tca: TcaModel::None,
            vignette: None,
            ..l.clone()
        });
    GeomMap {
        lens,
        src_size: map.src_size,
        out_size: map.out_size,
        out_scale: map.out_scale,
        orient: map.orient,
        h: map.h,
        h_inv: map.h_inv,
        crop: map.crop,
    }
}
