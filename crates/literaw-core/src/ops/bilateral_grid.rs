//! 3D bilateral grid (Chen, Paris and Durand 2007): splat, blur, slice.
//! Spatial and range coordinates are bounded by the image and EV range.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use tokio_util::sync::CancellationToken;

use crate::graph::exec_cpu::ExecError;

pub(crate) struct BilateralGridConsts;

impl BilateralGridConsts {
    const RANGE: [f32; 2] = [-12.0, 10.0];
    pub(crate) const RANGE_STEP: f32 = 0.5;
    const GAUSSIAN: [f32; 3] = [0.25, 0.5, 0.25];

    fn range_coordinate(luma: f32) -> f32 {
        let [min, max] = Self::RANGE;
        (luma.clamp(min, max) - min) / Self::RANGE_STEP
    }
}

/// Filtered luminance sums and weights. The grid is shared by all tiles of one image level.
pub struct BilateralGrid {
    pub(crate) size: [u32; 2],
    spacing: f32,
    stride_y: usize,
    stride_z: usize,
    cells: Vec<[f32; 2]>,
}

impl BilateralGrid {
    /// Splat finite log-luminance values at the nearest grid vertex and blur each axis.
    pub(crate) fn build(
        size: [u32; 2],
        step: u32,
        luma_at: impl Fn(u32, u32) -> f32,
        cancel: &CancellationToken,
    ) -> Result<Self, ExecError> {
        let step = step.max(1);
        let spacing = step as f32;
        let [width, height] = size;
        // Include the upper vertex for slices between the last occupied vertices.
        let [nx, ny] = size.map(|n| n.div_ceil(step) as usize + 1);
        let nz = BilateralGridConsts::range_coordinate(BilateralGridConsts::RANGE[1]) as usize + 2;
        let stride_z = nx.checked_mul(ny).ok_or(ExecError::Oom)?;
        let len = stride_z.checked_mul(nz).ok_or(ExecError::Oom)?;

        // Use f64 for the accumulation of many pixels in each cell, then filter in f32.
        let mut splats = vec![[0.0_f64; 2]; len];
        for y in 0..height {
            if cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            let gy = (y as f32 / spacing).round() as usize;
            for x in 0..width {
                let luma = luma_at(x, y);
                let gx = (x as f32 / spacing).round() as usize;
                let gz = BilateralGridConsts::range_coordinate(luma).round() as usize;
                let cell = &mut splats[gz * stride_z + gy * nx + gx];
                cell[0] += f64::from(luma);
                cell[1] += 1.0;
            }
        }

        let mut cells: Vec<_> = splats.into_iter().map(|v| v.map(|c| c as f32)).collect();
        let mut scratch = vec![[0.0; 2]; len];
        let [left, center, right] = BilateralGridConsts::GAUSSIAN;
        for (stride, span) in [(1, nx), (nx, ny), (stride_z, nz)] {
            if cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            for (i, output) in scratch.iter_mut().enumerate() {
                let axis = i / stride % span;
                let prev = if axis == 0 { i } else { i - stride };
                let next = if axis + 1 == span { i } else { i + stride };
                *output = [0, 1]
                    .map(|c| left * cells[prev][c] + center * cells[i][c] + right * cells[next][c]);
            }
            std::mem::swap(&mut cells, &mut scratch);
        }
        Ok(Self {
            size,
            spacing,
            stride_y: nx,
            stride_z,
            cells,
        })
    }

    /// Slice the base at a pixel inside the full image, using its finite log-luminance.
    #[must_use]
    pub fn slice(&self, x: u32, y: u32, luma: f32) -> f32 {
        let coords = [
            x as f32 / self.spacing,
            y as f32 / self.spacing,
            BilateralGridConsts::range_coordinate(luma),
        ];
        let [ix, iy, iz] = coords.map(|v| v as usize);
        let [fx, fy, fz] = coords.map(f32::fract);
        let origin = ix + iy * self.stride_y + iz * self.stride_z;
        let mut sum = 0.0;
        let mut weight = 0.0;
        for (dz, wz) in [(0, 1.0 - fz), (self.stride_z, fz)] {
            for (dy, wy) in [(0, 1.0 - fy), (self.stride_y, fy)] {
                for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
                    let [value, mass] = self.cells[origin + dx + dy + dz];
                    let w = wx * wy * wz;
                    sum += w * value;
                    weight += w * mass;
                }
            }
        }
        if weight > 0.0 { sum / weight } else { luma }
    }
}
