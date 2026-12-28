//! CPU reference for CIELAB D50 classification and proposal scoring (blemish-rules §3–4).

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use literaw_ai::parsing::smoothstep;

use super::{
    BlemishKind::{self, Acne, DarkSpot, FreckleField, Mole, Scar},
    BlemishProposal,
    detect::{BlemishCandidate, BlemishFace, DetectError},
    freckle, spot_id,
};
use crate::skin::gauss::fine_gaussian;

/// User settings and resolved selection policy for one detection.
#[derive(Clone, Copy)]
pub struct ClassificationOptions<'a> {
    /// Sensitivity used by the detector, 0–100.
    pub sensitivity: u8,
    /// Set the keep flag on moles.
    pub keep_moles: bool,
    /// Set the keep flag on freckle fields.
    pub keep_freckles: bool,
    /// Automatically selectable kinds for the effective level and context.
    pub auto_kinds: &'a [BlemishKind],
    /// Whether the fairness gate permits automatic selection.
    pub fairness_passed: bool,
}

impl Default for ClassificationOptions<'_> {
    fn default() -> Self {
        Self {
            sensitivity: 50,
            keep_moles: true,
            keep_freckles: true,
            auto_kinds: &[Acne],
            fairness_passed: false,
        }
    }
}

pub(super) struct Measurement<'a> {
    pub candidate: &'a BlemishCandidate,
    pub center: [f64; 2],
    pub delta: [f64; 3],
    sharp: bool,
    different_texture: bool,
}

impl Measurement<'_> {
    fn kind(&self) -> Option<BlemishKind> {
        let [lightness, redness, yellowness] = self.delta;
        let point = self.candidate;
        if lightness <= -8.0 && point.roundness >= 0.7 && self.sharp && point.r >= 0.006 {
            Some(Mole)
        } else if point.roundness < 0.5 || (lightness > 3.0 && self.different_texture) {
            Some(Scar)
        } else if redness >= 2.5 && lightness <= 1.0 {
            Some(Acne)
        } else if lightness <= -3.0 && redness.abs() < 2.5 && yellowness >= -1.0 {
            Some(DarkSpot)
        } else {
            None
        }
    }
}

/// Classify the candidates belonging to one face in their detector order.
/// `lab` is the pre-retouch CIELAB D50 plane aligned with the face ROI.
/// A candidate with no matching rule is omitted from the proposals.
///
/// # Errors
/// Returns an error for invalid sensitivity or misaligned measurement planes.
pub fn classify(
    face: BlemishFace<'_>,
    lab: &[[f64; 3]],
    candidates: &[BlemishCandidate],
    options: &ClassificationOptions<'_>,
) -> Result<Vec<BlemishProposal>, DetectError> {
    if options.sensitivity > 100 {
        return Err(DetectError::InvalidSensitivity);
    }
    let [w, h] = face.size.map(|n| n as usize);
    let pixels = w.checked_mul(h).ok_or(DetectError::InvalidGrid)?;
    let fits = (0..2).all(|i| {
        face.origin[i]
            .checked_add(face.size[i])
            .is_some_and(|end| end <= face.frame_size[i])
    });
    if pixels == 0
        || !fits
        || !(face.face_width > 0.0 && face.face_width <= 1024.0)
        || face.owner_index == 255
        || [
            lab.len(),
            face.luminance.len(),
            face.face_skin.len(),
            face.face_owner.len(),
        ]
        .iter()
        .any(|&len| len != pixels)
        || lab.iter().flatten().any(|value| !value.is_finite())
        || face.luminance.iter().any(|value| !value.is_finite())
    {
        return Err(DetectError::InvalidGrid);
    }
    let points = candidates
        .iter()
        .filter(|point| point.face_id == face.face_id);
    if points.clone().next().is_none() {
        return Ok(Vec::new());
    }
    let support: Vec<_> = face
        .face_skin
        .iter()
        .zip(face.face_owner)
        .map(|(&skin, &owner)| {
            if owner == face.owner_index {
                smoothstep(0.3, 0.7, f32::from(skin) / 255.0)
            } else {
                0.0
            }
        })
        .collect();
    let mut pore_band = fine_gaussian(
        face.luminance,
        &support,
        face.size[0],
        face.size[1],
        0.006 * face.face_width,
    );
    for (base, &value) in pore_band.iter_mut().zip(face.luminance) {
        *base = value - *base;
    }
    let measured: Vec<_> = points
        .filter_map(|point| measure(face, lab, &pore_band, point))
        .collect();
    let fields = freckle::fields(&measured, face.face_width);
    let face_id = format!("{:016x}", face.face_id.0);
    let threshold = 3.2 - 0.02 * f32::from(options.sensitivity);
    Ok(measured
        .iter()
        .zip(fields)
        .filter_map(|(sample, field)| {
            let kind = if field { FreckleField } else { sample.kind()? };
            let (factor, keep_default) = match kind {
                Acne => (1.0, false),
                DarkSpot => (0.9, false),
                Mole => (0.0, options.keep_moles),
                Scar => (0.0, false),
                FreckleField => (0.0, options.keep_freckles),
            };
            let point = sample.candidate;
            let score = factor / (1.0 + (-1.5 * (point.contrast - threshold)).exp());
            Some(BlemishProposal {
                id: spot_id(&face_id, point.x, point.y, kind),
                face_id: face_id.clone(),
                x: point.x,
                y: point.y,
                r: point.r,
                kind,
                score,
                keep_default,
                selected: options.fairness_passed
                    && score >= 0.5
                    && !keep_default
                    && options.auto_kinds.contains(&kind),
            })
        })
        .collect())
}

#[derive(Default)]
struct Region {
    lab: [f64; 3],
    energy: f64,
    count: u32,
}

impl Region {
    fn add(&mut self, lab: [f64; 3], p: f32) {
        for (sum, value) in self.lab.iter_mut().zip(lab) {
            *sum += value;
        }
        self.energy += f64::from(p).powi(2);
        self.count += 1;
    }
}

fn measure<'a>(
    face: BlemishFace<'_>,
    lab: &[[f64; 3]],
    pore_band: &[f32],
    point: &'a BlemishCandidate,
) -> Option<Measurement<'a>> {
    let [width, height] = face.size.map(|n| n as usize);
    let center = std::array::from_fn(|i| {
        (f64::from([point.x, point.y][i]) * f64::from(face.frame_size[i])).floor()
            - f64::from(face.origin[i])
    });
    let [x, y] = center;
    if !(0.0..f64::from(face.size[0])).contains(&x)
        || !(0.0..f64::from(face.size[1])).contains(&y)
        || !(0.004..=0.03).contains(&point.r)
        || !(0.0..=1.0).contains(&point.roundness)
        || !point.contrast.is_finite()
    {
        return None;
    }
    let (x, y) = (x as usize, y as usize);
    let radius = f64::from(point.r) * f64::from(face.face_width);
    let disk_end = radius.powi(2);
    let ring_range = (1.5 * radius).powi(2)..=(2.5 * radius).powi(2);
    let edge_range = (radius - 0.5).max(0.0).powi(2)..=(radius + 0.5).powi(2);
    let bound = (2.5 * radius).max(radius + 0.5).floor() as usize;
    let (mut disk, mut ring) = (Region::default(), Region::default());
    let (mut edge_sum, mut edge_n) = (0.0, 0_u32);
    let mut ring_gradients = Vec::new();
    for row in y.saturating_sub(bound)..=y.saturating_add(bound).min(height - 1) {
        for col in x.saturating_sub(bound)..=x.saturating_add(bound).min(width - 1) {
            // Offsets are bounded by the search radius (at most 77 px).
            let d2 = f64::from((col.abs_diff(x).pow(2) + row.abs_diff(y).pow(2)) as u32);
            let index = row * width + col;
            let in_ring = ring_range.contains(&d2);
            let on_edge = edge_range.contains(&d2);
            if d2 <= disk_end {
                disk.add(lab[index], pore_band[index]);
            } else if in_ring {
                ring.add(lab[index], pore_band[index]);
            }
            if (in_ring || on_edge) && col > 0 && col + 1 < width && row > 0 && row + 1 < height {
                let dx = lab[index + 1][0] - lab[index - 1][0];
                let dy = lab[index + width][0] - lab[index - width][0];
                let gradient = 0.5 * dx.hypot(dy);
                if in_ring {
                    ring_gradients.push(gradient);
                }
                if on_edge {
                    edge_sum += gradient;
                    edge_n += 1;
                }
            }
        }
    }
    if ring.count == 0 {
        return None;
    }
    let (disk_n, ring_n) = (f64::from(disk.count), f64::from(ring.count));
    let delta = std::array::from_fn(|i| disk.lab[i] / disk_n - ring.lab[i] / ring_n);
    let disk_energy = disk.energy / disk_n;
    let ring_energy = ring.energy / ring_n;
    let different_texture = !(0.6 * ring_energy..=1.6 * ring_energy).contains(&disk_energy);
    let sharp = if ring_gradients.is_empty() || edge_sum <= 0.0 {
        false
    } else {
        ring_gradients.sort_unstable_by(f64::total_cmp);
        let middle = ring_gradients.len() / 2;
        let lower_middle = (ring_gradients.len() - 1) / 2;
        let median = f64::midpoint(ring_gradients[lower_middle], ring_gradients[middle]);
        edge_sum / f64::from(edge_n) >= 2.0 * median
    };
    Some(Measurement {
        candidate: point,
        center,
        delta,
        sharp,
        different_texture,
    })
}
