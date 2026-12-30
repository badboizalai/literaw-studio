//! REQ-M06-05 — linear RGB Dirichlet editing, from Pérez et al. (2003).

use super::{
    CancelToken, HealError, PoissonParams, RoiAlpha, RoiImage,
    clone::{Source, bilinear, copy_roi, invalid},
};

const DOMAIN_ALPHA: f32 = 0.01;
const COARSE_SIDE: usize = 8;
const COARSE_PIXELS: usize = COARSE_SIDE * COARSE_SIDE;
const EDGE_LEFT: u8 = 1 << 0;
const EDGE_RIGHT: u8 = 1 << 1;
const EDGE_UP: u8 = 1 << 2;
const EDGE_DOWN: u8 = 1 << 3;
type Rgb = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoissonStats {
    pub vcycles: u32,
    /// Largest channel L2 residual divided by that channel's initial residual.
    pub relative_residual: f64,
}

/// Solve for the replacement inside `alpha > 0.01`, then blend it into the ROI.
///
/// The five-point stencil fixes the exterior to the original destination. Pass
/// a one-pixel halo around the destination and source at interior crops. Image
/// edge samples are extended by replication when the stencil crosses the ROI.
///
/// # Errors
/// Returns an error for invalid inputs, cancellation, allocation failure or
/// failure to meet the residual tolerance within the cycle limit.
pub fn heal(
    img: &RoiImage,
    alpha: &RoiAlpha,
    offset_px: [f32; 2],
    params: &PoissonParams,
    cancel: &dyn CancelToken,
) -> Result<(RoiImage, PoissonStats), HealError> {
    check_cancel(cancel)?;
    if !(params.rel_tol > 0.0 && params.rel_tol <= 1e-4 && (1..=20).contains(&params.max_vcycles)) {
        return Err(invalid("poisson", "invalid_solver_limits"));
    }
    let source = Source::new(img, alpha, offset_px)?;
    let mut stats = PoissonStats {
        vcycles: 0,
        relative_residual: 0.0,
    };
    let Some((mut fine, [x0, y0])) = assemble(alpha, &source, cancel)? else {
        return Ok((copy_roi(img)?, stats));
    };

    let baseline = norm_squared(&fine.rhs);
    if baseline.iter().all(|&v| v <= 0.0) {
        return Ok((copy_roi(img)?, stats));
    }
    let mut coarse = Vec::new();
    let mut level = &fine;
    while level.w.max(level.h) > COARSE_SIDE {
        coarse.push(level.coarsen()?);
        level = &coarse[coarse.len() - 1];
    }
    let coarsest_n = coarse
        .last()
        .map_or(fine.w * fine.h, |grid| grid.w * grid.h);
    let mut scratch = CoarseScratch::new(coarsest_n)?;
    for cycle in 1..=params.max_vcycles {
        fine.v_cycle(&mut coarse, &mut scratch, cancel)?;
        fine.update_residual();
        let norm = norm_squared(&fine.residual);
        stats = PoissonStats {
            vcycles: cycle,
            relative_residual: (0..3)
                .filter(|&c| baseline[c] > 0.0)
                .map(|c| (norm[c] / baseline[c]).sqrt())
                .fold(0.0, f64::max),
        };
        if stats.relative_residual <= params.rel_tol {
            break;
        }
    }
    if stats.relative_residual > params.rel_tol {
        return Err(invalid("poisson", "did_not_converge"));
    }
    check_cancel(cancel)?;
    let mut out = copy_roi(img)?;
    for y in 0..fine.h {
        for x in 0..fine.w {
            let i = fine.index(x, y);
            if fine.active[i] {
                let p = (y0 + y) * img.w as usize + x0 + x;
                let a = f64::from(alpha.a[p]);
                for (dst, correction) in out.px[3 * p..][..3].iter_mut().zip(fine.value[i]) {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        *dst = (f64::from(*dst) + a * correction) as f32;
                    }
                }
            }
        }
    }
    Ok((out, stats))
}

fn check_cancel(cancel: &dyn CancelToken) -> Result<(), HealError> {
    if cancel.is_cancelled() {
        return Err(HealError::Cancelled);
    }
    Ok(())
}

/// With u = f - I, solve -Δu = -Δ(g - I) and fix u = 0 outside the mask.
fn assemble(
    alpha: &RoiAlpha,
    source: &Source<'_>,
    cancel: &dyn CancelToken,
) -> Result<Option<(Grid, [usize; 2])>, HealError> {
    let width = alpha.w as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (alpha.w, alpha.h, 0u32, 0u32);
    for y in 0..alpha.h {
        for x in 0..alpha.w {
            if alpha.a[y as usize * width + x as usize] > DOMAIN_ALPHA {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 == 0 {
        return Ok(None);
    }

    let mut fine = Grid::new((x1 - x0) as usize, (y1 - y0) as usize)?;
    for y in y0..y1 {
        check_cancel(cancel)?;
        for x in x0..x1 {
            if alpha.a[y as usize * width + x as usize] <= DOMAIN_ALPHA {
                continue;
            }
            let i = fine.index((x - x0) as usize, (y - y0) as usize);
            source.check_center(x, y)?;
            let center = source.difference(x, y, 0, 0);
            let left = source.difference(x, y, -1, 0);
            let right = source.difference(x, y, 1, 0);
            let up = source.difference(x, y, 0, -1);
            let down = source.difference(x, y, 0, 1);
            fine.rhs[i] =
                std::array::from_fn(|c| 4.0 * center[c] - left[c] - right[c] - up[c] - down[c]);
            fine.active[i] = true;
        }
    }
    fine.init_fine_edges();
    Ok(Some((fine, [x0 as usize, y0 as usize])))
}

fn norm_squared(pixels: &[Rgb]) -> Rgb {
    let mut sum = [0.0; 3];
    for p in pixels {
        for c in 0..3 {
            sum[c] += p[c] * p[c];
        }
    }
    sum
}

/// Heap workspace for the direct coarse-grid solver (at most 64 unknowns).
struct CoarseScratch {
    matrix: Vec<[f64; COARSE_PIXELS]>,
    rhs: Vec<Rgb>,
}

impl CoarseScratch {
    fn new(n: usize) -> Result<Self, HealError> {
        Ok(Self {
            matrix: filled(n, [0.0; COARSE_PIXELS])?,
            rhs: filled(n, [0.0; 3])?,
        })
    }
}

/// Each grid has a one-cell zero border and zero corrections at inactive cells.
/// Coarse grids use vertex-centered 2x+1 alignment with Shortley-Weller 5-point
/// boundary diagonals and symmetric active-bridge edges so V-cycles stay SPD
/// and mesh-independent on arbitrary masks.
struct Grid {
    w: usize,
    h: usize,
    stride: usize,
    active: Vec<bool>,
    edges: Vec<u8>,
    diag: Vec<f64>,
    inv_diag: Vec<f64>,
    rhs: Vec<Rgb>,
    value: Vec<Rgb>,
    residual: Vec<Rgb>,
}

fn filled<T: Clone>(len: usize, value: T) -> Result<Vec<T>, HealError> {
    let mut data = Vec::new();
    data.try_reserve_exact(len).map_err(|_| HealError::Oom)?;
    data.resize(len, value);
    Ok(data)
}

impl Grid {
    fn new(w: usize, h: usize) -> Result<Self, HealError> {
        let stride = w + 2;
        let len = stride.checked_mul(h + 2).ok_or(HealError::Oom)?;
        Ok(Self {
            w,
            h,
            stride,
            active: filled(len, false)?,
            edges: filled(len, 0)?,
            diag: filled(len, 4.0)?,
            inv_diag: filled(len, 0.25)?,
            rhs: filled(len, [0.0; 3])?,
            value: filled(len, [0.0; 3])?,
            residual: filled(len, [0.0; 3])?,
        })
    }

    fn index(&self, x: usize, y: usize) -> usize {
        (y + 1) * self.stride + x + 1
    }

    fn init_fine_edges(&mut self) {
        let s = self.stride;
        for y in 0..self.h {
            for x in 0..self.w {
                let i = self.index(x, y);
                if !self.active[i] {
                    continue;
                }
                let mut mask = 0u8;
                if self.active[i - 1] {
                    mask |= EDGE_LEFT;
                }
                if self.active[i + 1] {
                    mask |= EDGE_RIGHT;
                }
                if self.active[i - s] {
                    mask |= EDGE_UP;
                }
                if self.active[i + s] {
                    mask |= EDGE_DOWN;
                }
                self.edges[i] = mask;
            }
        }
    }

    fn coarsen(&self) -> Result<Self, HealError> {
        let cw = (self.w / 2).max(1);
        let ch = (self.h / 2).max(1);
        let mut coarse = Self::new(cw, ch)?;
        let a = &self.active;
        let s = self.stride;
        for cy in 0..ch {
            for cx in 0..cw {
                // Coarse (cx, cy) aligns with fine (2*cx + 1, 2*cy + 1) so the
                // coarse Dirichlet border sits at fine index -1 (distance 2h).
                let fi = (2 * cy + 2) * s + (2 * cx + 2);
                let ci = coarse.index(cx, cy);
                if !a[fi] {
                    continue;
                }
                coarse.active[ci] = true;
                let mut d = 0.0;
                let mut mask = 0u8;
                if a[fi - 1] {
                    d += 1.0;
                    if cx > 0 && a[fi - 2] {
                        mask |= EDGE_LEFT;
                    }
                } else {
                    d += 2.0;
                }
                if a[fi + 1] {
                    d += 1.0;
                    if cx + 1 < cw && a[fi + 2] {
                        mask |= EDGE_RIGHT;
                    }
                } else {
                    d += 2.0;
                }
                if a[fi - s] {
                    d += 1.0;
                    if cy > 0 && a[fi - 2 * s] {
                        mask |= EDGE_UP;
                    }
                } else {
                    d += 2.0;
                }
                if a[fi + s] {
                    d += 1.0;
                    if cy + 1 < ch && a[fi + 2 * s] {
                        mask |= EDGE_DOWN;
                    }
                } else {
                    d += 2.0;
                }
                let diag = d + (self.diag[fi] - 4.0);
                coarse.diag[ci] = diag;
                coarse.inv_diag[ci] = 1.0 / diag;
                coarse.edges[ci] = mask;
            }
        }
        Ok(coarse)
    }

    fn neighbors(&self, i: usize) -> Rgb {
        let mask = self.edges[i];
        let s = self.stride;
        let mut sum = [0.0; 3];
        for (bit, j) in [
            (EDGE_LEFT, i - 1),
            (EDGE_RIGHT, i + 1),
            (EDGE_UP, i - s),
            (EDGE_DOWN, i + s),
        ] {
            if mask & bit != 0 {
                for (acc, &v) in sum.iter_mut().zip(&self.value[j]) {
                    *acc += v;
                }
            }
        }
        sum
    }

    fn smooth(&mut self) {
        for _ in 0..2 {
            for color in 0..2 {
                for y in 0..self.h {
                    for x in ((color + y) % 2..self.w).step_by(2) {
                        let i = self.index(x, y);
                        if self.active[i] {
                            let neighbors = self.neighbors(i);
                            let inv = self.inv_diag[i];
                            self.value[i] =
                                std::array::from_fn(|c| inv * (self.rhs[i][c] + neighbors[c]));
                        }
                    }
                }
            }
        }
    }

    fn update_residual(&mut self) {
        for y in 0..self.h {
            for x in 0..self.w {
                let i = self.index(x, y);
                if self.active[i] {
                    let neighbors = self.neighbors(i);
                    let diag = self.diag[i];
                    self.residual[i] = std::array::from_fn(|c| {
                        self.rhs[i][c] + neighbors[c] - diag * self.value[i][c]
                    });
                }
            }
        }
    }

    fn restrict(&self, coarse: &mut Self) {
        coarse.value.fill([0.0; 3]);
        let r = &self.residual;
        let s = self.stride;
        for cy in 0..coarse.h {
            for cx in 0..coarse.w {
                let j = coarse.index(cx, cy);
                if coarse.active[j] {
                    let i = (2 * cy + 2) * s + (2 * cx + 2);
                    // Full weighting (1/16 [1 2 1; 2 4 2; 1 2 1]) times 4
                    // since the unscaled Laplacian's grid spacing doubles.
                    coarse.rhs[j] = std::array::from_fn(|c| {
                        r[i][c]
                            + 0.5 * (r[i - 1][c] + r[i + 1][c] + r[i - s][c] + r[i + s][c])
                            + 0.25
                                * (r[i - s - 1][c]
                                    + r[i - s + 1][c]
                                    + r[i + s - 1][c]
                                    + r[i + s + 1][c])
                    });
                }
            }
        }
    }

    fn prolongate(&mut self, coarse: &Self) {
        let s = coarse.stride;
        let v = &coarse.value;
        for y in 0..self.h {
            let cy0 = y.div_ceil(2);
            let ty = if y.is_multiple_of(2) { 0.5 } else { 0.0 };
            for x in 0..self.w {
                let i = self.index(x, y);
                if self.active[i] {
                    let cx0 = x.div_ceil(2);
                    let tx = if x.is_multiple_of(2) { 0.5 } else { 0.0 };
                    let j = cy0 * s + cx0;
                    let correction = bilinear(v[j], v[j + 1], v[j + s], v[j + s + 1], [tx, ty]);
                    for (value, delta) in self.value[i].iter_mut().zip(correction) {
                        *value += delta;
                    }
                }
            }
        }
    }

    fn v_cycle(
        &mut self,
        levels: &mut [Self],
        scratch: &mut CoarseScratch,
        cancel: &dyn CancelToken,
    ) -> Result<(), HealError> {
        check_cancel(cancel)?;
        let Some((coarse, rest)) = levels.split_first_mut() else {
            self.solve_direct(scratch);
            return Ok(());
        };
        self.smooth();
        self.update_residual();
        self.restrict(coarse);
        coarse.v_cycle(rest, scratch, cancel)?;
        self.prolongate(coarse);
        self.smooth();
        Ok(())
    }

    fn solve_direct(&mut self, scratch: &mut CoarseScratch) {
        let n = self.w * self.h;
        let matrix = &mut scratch.matrix[..n];
        let rhs = &mut scratch.rhs[..n];
        matrix.fill([0.0; COARSE_PIXELS]);
        rhs.fill([0.0; 3]);
        for y in 0..self.h {
            for x in 0..self.w {
                let p = y * self.w + x;
                let i = self.index(x, y);
                if !self.active[i] {
                    matrix[p][p] = 1.0;
                    continue;
                }
                matrix[p][p] = self.diag[i];
                rhs[p] = self.rhs[i];
                let mask = self.edges[i];
                if mask & EDGE_LEFT != 0 {
                    matrix[p][p - 1] = -1.0;
                }
                if mask & EDGE_RIGHT != 0 {
                    matrix[p][p + 1] = -1.0;
                }
                if mask & EDGE_UP != 0 {
                    matrix[p][p - self.w] = -1.0;
                }
                if mask & EDGE_DOWN != 0 {
                    matrix[p][p + self.w] = -1.0;
                }
            }
        }

        // The Dirichlet matrix is positive definite, so elimination needs no pivoting.
        for i in 0..n {
            let pivot = matrix[i];
            let value = rhs[i];
            for (row, b) in matrix[i + 1..n].iter_mut().zip(&mut rhs[i + 1..n]) {
                let factor = row[i] / pivot[i];
                if factor != 0.0 {
                    for (cell, coeff) in row[i + 1..n].iter_mut().zip(&pivot[i + 1..n]) {
                        *cell -= factor * coeff;
                    }
                    for c in 0..3 {
                        b[c] -= factor * value[c];
                    }
                }
            }
        }
        for i in (0..n).rev() {
            let mut value = rhs[i];
            for (&coeff, known) in matrix[i][i + 1..n].iter().zip(&rhs[i + 1..n]) {
                for c in 0..3 {
                    value[c] -= coeff * known[c];
                }
            }
            rhs[i] = value.map(|v| v / matrix[i][i]);
            let j = self.index(i % self.w, i / self.w);
            self.value[j] = rhs[i];
        }
    }
}
