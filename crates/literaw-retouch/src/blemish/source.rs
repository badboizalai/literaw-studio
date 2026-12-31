//! Deterministic source selection for SPEC-R02.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::f64::consts::TAU;

use super::{BlemishProposal, SpotSource};

pub(super) const PATCH_RADIUS: f64 = 1.6;

/// Grid of a face ROI in frame O at the current pyramid level.
#[derive(Clone, Copy)]
pub struct FaceGrid {
    /// Top-left ROI pixel in frame O.
    pub origin: [u32; 2],
    /// ROI width and height.
    pub size: [u32; 2],
    /// Full frame width and height at this level.
    pub frame_size: [u32; 2],
    /// Face width in pixels at this level.
    pub face_width: f32,
}

impl FaceGrid {
    pub(super) fn pixel_count(self) -> Option<usize> {
        let [w, h] = self.size.map(|n| n as usize);
        (w > 0
            && h > 0
            && self.face_width.is_finite()
            && self.face_width > 0.0
            && (0..2).all(|i| self.size[i] <= self.frame_size[i].saturating_sub(self.origin[i])))
        .then(|| w.checked_mul(h))
        .flatten()
    }

    // Pixel centers are at integer indices in the ROI.
    pub(super) fn point(self, xy: [f32; 2]) -> [f64; 2] {
        std::array::from_fn(|i| {
            f64::from(xy[i]) * f64::from(self.frame_size[i]) - f64::from(self.origin[i]) - 0.5
        })
    }

    fn normalized(self, point: [f64; 2]) -> SpotSource {
        let [x, y] = std::array::from_fn(|i| {
            ((point[i] + f64::from(self.origin[i]) + 0.5) / f64::from(self.frame_size[i])) as f32
        });
        SpotSource { x, y }
    }

    pub(super) fn contains(self, center: [f64; 2], radius: f64) -> bool {
        (0..2).all(|i| {
            center[i] - radius >= -0.5 && center[i] + radius <= f64::from(self.size[i]) - 0.5
        })
    }

    pub(super) fn radius(self, r: f32) -> Option<f64> {
        (0.004..=0.03)
            .contains(&r)
            .then(|| f64::from(r) * f64::from(self.face_width))
    }
}

/// Row-major source selection planes aligned to the same face ROI.
/// Supply R01 B1 (normalized Gaussian of L at 0.016 face widths).
pub struct SourceFace<'a> {
    pub grid: FaceGrid,
    pub oklab: &'a [[f32; 3]],
    pub b1: &'a [f32],
    pub owner_index: u8,
    pub face_skin: &'a [u8],
    pub face_owner: &'a [u8],
    pub protect: &'a [u8],
}

/// Choose a source to store with the target. Pass all proposals for this face,
/// including unselected ones. Search integer pixel translations in [2r, 6r].
/// For equal costs, use the smallest angle from +x toward +y, then the nearest
/// center on that ray. B1 and its centered gradient are compared at the centers.
#[must_use]
pub fn choose_source(
    face: &SourceFace<'_>,
    target: &BlemishProposal,
    candidates: &[BlemishProposal],
) -> Option<SpotSource> {
    let grid = face.grid;
    let len = grid.pixel_count()?;
    let [w, h] = grid.size.map(i64::from);
    let radius = grid.radius(target.r)?;
    let center = grid.point([target.x, target.y]);
    if face.owner_index == 255
        || !grid.contains(center, 0.0)
        || [
            face.oklab.len(),
            face.b1.len(),
            face.face_skin.len(),
            face.face_owner.len(),
            face.protect.len(),
        ]
        .into_iter()
        .any(|n| n != len)
    {
        return None;
    }

    let patch_radius = PATCH_RADIUS * radius;
    if 2.0 * patch_radius > f64::from(grid.size[0].min(grid.size[1])) {
        return None;
    }
    let [cx, cy] = center;
    let ring_range = radius.powi(2)..=(1.5 * radius).powi(2);
    let mut disk = Vec::new();
    let mut ring = Vec::new();
    for y in (cy - patch_radius).ceil() as i64..=(cy + patch_radius).floor() as i64 {
        for x in (cx - patch_radius).ceil() as i64..=(cx + patch_radius).floor() as i64 {
            let d2 = squared_distance([x as f64, y as f64], center);
            if d2 <= patch_radius.powi(2) {
                disk.push([x, y]);
            }
            if ring_range.contains(&d2) && (0..w).contains(&x) && (0..h).contains(&y) {
                ring.push([x, y]);
            }
        }
    }
    if disk.is_empty() || ring.is_empty() {
        return None;
    }

    let others: Vec<_> = candidates
        .iter()
        .filter(|p| p.face_id == target.face_id && p.id != target.id)
        .filter_map(|p| Some((grid.point([p.x, p.y]), grid.radius(p.r)?)))
        .collect();
    let signature = base_signature(face, center);
    let reach = (6.0 * radius).floor() as i64;
    let annulus = (2.0 * radius).powi(2)..=(6.0 * radius).powi(2);
    let mut best: Option<([f64; 3], [f64; 2])> = None;
    for dy in -reach.min(h)..=reach.min(h) {
        for dx in -reach.min(w)..=reach.min(w) {
            let [fx, fy] = [dx as f64, dy as f64];
            let d2 = fx.mul_add(fx, fy * fy);
            let source = [cx + fx, cy + fy];
            if !annulus.contains(&d2)
                || !grid.contains(source, patch_radius)
                || others.iter().any(|&(point, r)| {
                    squared_distance(source, point) <= (patch_radius + r).powi(2)
                })
                || !disk.iter().all(|&[x, y]| {
                    let i = ((y + dy) * w + x + dx) as usize;
                    face.face_skin[i] >= 230
                        && face.face_owner[i] == face.owner_index
                        && face.protect[i] == 0
                })
            {
                continue;
            }
            let base = base_signature(face, source);
            let mut cost = 4.0 * (base[0] - signature[0]).abs()
                + 0.5 * (base[1] - signature[1]).hypot(base[2] - signature[2]);
            let limit = best.map_or(f64::INFINITY, |(key, _)| key[0]);
            for &[x, y] in &ring {
                let dst = face.oklab[(y * w + x) as usize];
                let src = face.oklab[((y + dy) * w + x + dx) as usize];
                cost += dst
                    .iter()
                    .zip(src)
                    .map(|(&a, b)| (f64::from(a) - f64::from(b)).powi(2))
                    .sum::<f64>();
                if cost > limit {
                    break;
                }
            }
            if cost.is_finite() && cost <= limit {
                let key = [cost, fy.atan2(fx).rem_euclid(TAU), d2];
                if best.is_none_or(|(previous, _)| key < previous) {
                    best = Some((key, source));
                }
            }
        }
    }
    best.map(|(_, source)| grid.normalized(source))
}

pub(super) fn squared_distance([x, y]: [f64; 2], [cx, cy]: [f64; 2]) -> f64 {
    (x - cx).mul_add(x - cx, (y - cy).powi(2))
}

fn base_signature(face: &SourceFace<'_>, [x, y]: [f64; 2]) -> [f64; 3] {
    let at = |x, y| bilinear(face.b1, face.grid.size, [x, y]);
    [
        at(x, y),
        0.5 * (at(x + 1.0, y) - at(x - 1.0, y)),
        0.5 * (at(x, y + 1.0) - at(x, y - 1.0)),
    ]
}

pub(super) fn bilinear(plane: &[f32], [w, h]: [u32; 2], [x, y]: [f64; 2]) -> f64 {
    let x = x.clamp(0.0, f64::from(w - 1));
    let y = y.clamp(0.0, f64::from(h - 1));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w as usize - 1), (y0 + 1).min(h as usize - 1));
    let at = |col: usize, row: usize| f64::from(plane[row * w as usize + col]);
    let lerp = |a, b, t| a + (b - a) * t;
    let top = lerp(at(x0, y0), at(x1, y0), x.fract());
    let bottom = lerp(at(x0, y1), at(x1, y1), x.fract());
    lerp(top, bottom, y.fract())
}
