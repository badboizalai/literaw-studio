//! Hole-aware 2× Gaussian pyramid, source mask and the region being rebuilt.

use std::borrow::Cow;

use rayon::prelude::*;

use super::{FORBIDDEN_ALPHA, HOLE_ALPHA, HealError, R, RoiAlpha, RoiImage, filled};

const HOLE: u8 = 1;
/// Never copied: the hole, forbidden regions and pixels beyond the source margin.
const BLOCKED: u8 = 2;
/// Centre of a usable source patch.
const SOURCE: u8 = 4;
const MIN_MARGIN: usize = 64;
/// Chamfer 3-4 distance: three steps per pixel.
const CHAMFER: u32 = 3;
/// The coarsest hole is about 3 px in radius, so this many sweeps settle it.
const LAPLACE_SWEEPS: usize = 128;

pub(super) struct Level<'a> {
    pub w: usize,
    pub h: usize,
    /// Interleaved RGB. Hole pixels hold no meaningful colour here; see [`Target`].
    pub px: Cow<'a, [f32]>,
    flags: Vec<u8>,
}

impl<'a> Level<'a> {
    /// `None` when the hole is empty.
    pub fn from_roi(
        img: &'a RoiImage,
        hole: &RoiAlpha,
        forbidden: Option<&RoiAlpha>,
    ) -> Result<Option<Self>, HealError> {
        let (w, h) = (img.w as usize, img.h as usize);
        let mut flags = filled(w * h, 0u8)?;
        for (flag, &a) in flags.iter_mut().zip(&hole.a) {
            if a > HOLE_ALPHA {
                *flag = HOLE | BLOCKED;
            }
        }
        let Some([x0, y0, x1, y1]) = hole_bounds(&flags, w) else {
            return Ok(None);
        };
        let margin = MIN_MARGIN.max(2 * (x1 - x0).max(y1 - y0));
        let columns = x0.saturating_sub(margin)..x1 + margin;
        let rows = y0.saturating_sub(margin)..y1 + margin;
        for (i, flag) in flags.iter_mut().enumerate() {
            if !columns.contains(&(i % w))
                || !rows.contains(&(i / w))
                || forbidden.is_some_and(|f| f.a[i] >= FORBIDDEN_ALPHA)
            {
                *flag |= BLOCKED;
            }
        }
        let mut level = Self {
            w,
            h,
            px: Cow::Borrowed(&img.px),
            flags,
        };
        level.mark_sources()?;
        Ok(Some(level))
    }

    pub fn has_source(&self) -> bool {
        self.flags.iter().any(|f| f & SOURCE != 0)
    }

    pub fn is_source(&self, p: usize) -> bool {
        self.flags.get(p).is_some_and(|f| f & SOURCE != 0)
    }

    /// Halve the size with a [1 3 3 1] filter that skips hole pixels. A coarse pixel is in
    /// the hole, or blocked, when any of its four children is.
    pub fn downsample(&self) -> Result<Level<'static>, HealError> {
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut px = filled(3 * w * h, 0.0f32)?;
        let mut flags = filled(w * h, 0u8)?;
        px.par_chunks_mut(3 * w)
            .zip(flags.par_chunks_mut(w))
            .enumerate()
            .for_each(|(y, (row, row_flags))| {
                for x in 0..w {
                    let (mut sum, mut total) = ([0.0f64; 3], 0.0f64);
                    for (ty, wy) in taps(y, self.h) {
                        for (tx, wx) in taps(x, self.w) {
                            let i = ty * self.w + tx;
                            if ty / 2 == y && tx / 2 == x {
                                row_flags[x] |= self.flags[i] & (HOLE | BLOCKED);
                            }
                            if self.flags[i] & HOLE == 0 {
                                total += wx * wy;
                                for (sum, &v) in sum.iter_mut().zip(&self.px[3 * i..]) {
                                    *sum += wx * wy * f64::from(v);
                                }
                            }
                        }
                    }
                    if total > 0.0 {
                        for (dst, sum) in row[3 * x..].iter_mut().zip(sum) {
                            *dst = (sum / total) as f32;
                        }
                    }
                }
            });
        let mut level = Level {
            w,
            h,
            px: Cow::Owned(px),
            flags,
        };
        level.mark_sources()?;
        Ok(level)
    }

    /// A source patch lies inside the image and is clean one pixel beyond its edge,
    /// because the gradient reads that far.
    fn mark_sources(&mut self) -> Result<(), HealError> {
        let (w, h) = (self.w, self.h);
        if w < 2 * R + 1 || h < 2 * R + 1 {
            return Ok(());
        }
        let reach = R + 1;
        let mut blocked = filled(w * h, false)?;
        blocked
            .par_chunks_mut(w)
            .zip(self.flags.par_chunks(w))
            .for_each(|(out, flags)| {
                // Unblocked run ending at `x`; pixels outside the image count as clean.
                let mut clean = reach;
                for x in 0..w + reach {
                    clean = if x < w && flags[x] & BLOCKED != 0 {
                        0
                    } else {
                        clean + 1
                    };
                    if x >= reach {
                        out[x - reach] = clean <= 2 * reach;
                    }
                }
            });
        self.flags
            .par_chunks_mut(w)
            .enumerate()
            .skip(R)
            .take(h - 2 * R)
            .for_each(|(y, flags)| {
                let rows = y.saturating_sub(reach)..(y + reach + 1).min(h);
                for x in R..w - R {
                    if !rows.clone().any(|row| blocked[row * w + x]) {
                        flags[x] |= SOURCE;
                    }
                }
            });
        Ok(())
    }
}

/// Fine positions and weights around coarse pixel `i`.
fn taps(i: usize, size: usize) -> impl Iterator<Item = (usize, f64)> {
    [(0, 1.0), (1, 3.0), (2, 3.0), (3, 1.0)]
        .into_iter()
        .filter_map(move |(k, weight)| {
            let p = (2 * i + k).checked_sub(1)?;
            (p < size).then_some((p, weight))
        })
}

/// Exclusive bounds `[x0, y0, x1, y1]` of the hole.
fn hole_bounds(flags: &[u8], w: usize) -> Option<[usize; 4]> {
    let mut bounds: Option<[usize; 4]> = None;
    for (y, row) in flags.chunks_exact(w).enumerate() {
        let Some(first) = row.iter().position(|f| f & HOLE != 0) else {
            continue;
        };
        let last = row.iter().rposition(|f| f & HOLE != 0).unwrap_or(first);
        let b = bounds.get_or_insert([first, y, last + 1, y + 1]);
        *b = [b[0].min(first), b[1], b[2].max(last + 1), y + 1];
    }
    bounds
}

/// The hole's bounding box grown by the patch radius, with the current estimate.
pub(super) struct Target {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    /// Known pixels keep the image colour; hole pixels hold the estimate.
    pub colour: Vec<[f32; 3]>,
    /// Chamfer distance to the nearest known pixel, zero outside the hole.
    pub distance: Vec<u32>,
}

impl Target {
    pub fn new(level: &Level<'_>) -> Result<Self, HealError> {
        let [x0, y0, x1, y1] = hole_bounds(&level.flags, level.w).unwrap_or([0; 4]);
        let (x0, y0) = (x0.saturating_sub(R), y0.saturating_sub(R));
        let (w, h) = ((x1 + R).min(level.w) - x0, (y1 + R).min(level.h) - y0);
        let mut target = Self {
            x0,
            y0,
            w,
            h,
            colour: filled(w * h, [0.0; 3])?,
            distance: filled(w * h, 0)?,
        };
        for i in 0..w * h {
            let p = target.pixel(i, level.w);
            if level.flags[p] & HOLE == 0 {
                target.colour[i].copy_from_slice(&level.px[3 * p..][..3]);
            } else {
                target.distance[i] = u32::MAX / 2;
            }
        }
        target.chamfer();
        Ok(target)
    }

    /// Index in the level of box pixel `i`.
    pub fn pixel(&self, i: usize, level_w: usize) -> usize {
        (self.y0 + i / self.w) * level_w + self.x0 + i % self.w
    }

    pub fn inscribed_radius(&self) -> f64 {
        f64::from(self.distance.iter().copied().max().unwrap_or(0)) / f64::from(CHAMFER)
    }

    /// Distance of box pixel `i` in pixels.
    pub fn distance_px(&self, i: usize) -> f64 {
        f64::from(self.distance[i]) / f64::from(CHAMFER)
    }

    /// Two raster passes; the second mirrors the first.
    fn chamfer(&mut self) {
        let last = self.distance.len() - 1;
        for mirrored in [false, true] {
            for k in 0..=last {
                let at = |k: usize| if mirrored { last - k } else { k };
                let (left, right) = (k % self.w > 0, k % self.w + 1 < self.w);
                let mut best = self.distance[at(k)];
                for (exists, back, step) in [
                    (left, 1, 3),
                    (left && k >= self.w, self.w + 1, 4),
                    (k >= self.w, self.w, 3),
                    (right && k >= self.w, self.w - 1, 4),
                ] {
                    if exists {
                        best = best.min(self.distance[at(k - back)] + step);
                    }
                }
                self.distance[at(k)] = best;
            }
        }
    }

    /// Membrane start for the coarsest level.
    pub fn laplace_fill(&mut self) {
        for _ in 0..LAPLACE_SWEEPS {
            for i in 0..self.colour.len() {
                if self.distance[i] == 0 {
                    continue;
                }
                let (x, y) = (i % self.w, i / self.w);
                let neighbours = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < self.w).then(|| i + 1),
                    (y > 0).then(|| i - self.w),
                    (y + 1 < self.h).then(|| i + self.w),
                ];
                let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
                for j in neighbours.into_iter().flatten() {
                    n += 1.0;
                    for (sum, v) in sum.iter_mut().zip(self.colour[j]) {
                        *sum += v;
                    }
                }
                self.colour[i] = sum.map(|v| v / n.max(1.0));
            }
        }
    }
}
