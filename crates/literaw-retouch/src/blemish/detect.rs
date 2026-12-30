//! SPEC-R02 detector and CPU reference.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::f32::consts::SQRT_2;

use literaw_ai::{face::FaceId, parsing::smoothstep};
use literaw_gpu::nodes::retouch_blemish::{BlemishLog, LogError};

use crate::skin::gauss::normalized_gaussian;

const SCALES: [f32; 5] = [0.003, 0.005, 0.008, 0.012, 0.018];
const MAX_CANDIDATES: usize = 400;

/// Channel that supplied the winning extremum.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Dark blob in Oklab L.
    Dark,
    /// Red blob in CIELAB D50 a*.
    Red,
}

/// Detector output for classification and ID assignment. Contains private coordinates.
#[derive(Clone, Copy, PartialEq)]
pub struct BlemishCandidate {
    /// Face owning the center.
    pub face_id: FaceId,
    /// Horizontal pixel center normalized to frame O.
    pub x: f32,
    /// Vertical pixel center normalized to frame O.
    pub y: f32,
    /// Radius in units of face width.
    pub r: f32,
    /// Absolute disk-to-ring contrast divided by local dispersion.
    pub contrast: f32,
    /// Ratio of the smaller to the larger signed Hessian eigenvalue magnitude.
    pub roundness: f32,
    /// Channel used to locate and measure the candidate.
    pub channel: Channel,
}

/// One face ROI, with row-major planes aligned to the chosen detection level in frame O.
/// Choose a pyramid level with face width 512–1024 px, or L0 for a smaller face.
/// Include the R01 support margin (three coarse sigmas) where available.
#[derive(Clone, Copy)]
pub struct BlemishFace<'a> {
    /// M03 face id.
    pub face_id: FaceId,
    /// Face width in pixels at this level.
    pub face_width: f32,
    /// Index of this face in the M04 ownership map.
    pub owner_index: u8,
    /// Top-left ROI pixel in the detection level.
    pub origin: [u32; 2],
    /// ROI width and height.
    pub size: [u32; 2],
    /// Full frame width and height at this level.
    pub frame_size: [u32; 2],
    /// Oklab L of the pre-retouch frame.
    pub luminance: &'a [f32],
    /// CIELAB D50 a* of the pre-retouch frame.
    pub redness: &'a [f32],
    /// A04 face-skin alpha, 0–255.
    pub face_skin: &'a [u8],
    /// M04 face indices, sampled by nearest neighbor (255 means unowned).
    pub face_owner: &'a [u8],
    /// A04 protect plane. Positive coverage participates in the dilation.
    pub protect: &'a [u8],
    /// A04 left under-eye plane. Positive coverage excludes the pixel.
    pub under_eye_l: &'a [u8],
    /// A04 right under-eye plane. Positive coverage excludes the pixel.
    pub under_eye_r: &'a [u8],
    /// Optional A04 hair alpha, absent in Reduced mode.
    pub hair: Option<&'a [u8]>,
}

/// Invalid detector input or GPU LoG failure.
#[derive(Debug, thiserror::Error)]
pub enum DetectError {
    /// The ROI, planes, face width or owner index is invalid.
    #[error("invalid blemish detection grid")]
    InvalidGrid,
    /// Sensitivity is outside 0–100.
    #[error("blemish sensitivity out of range")]
    InvalidSensitivity,
    /// The GPU LoG pass could not complete.
    #[error(transparent)]
    Gpu(#[from] LogError),
}

impl BlemishFace<'_> {
    fn validate(self) -> Result<(), DetectError> {
        let [w, h] = self.size.map(|n| n as usize);
        let pixels = w.checked_mul(h).ok_or(DetectError::InvalidGrid)?;
        let fits = (0..2).all(|i| {
            self.origin[i]
                .checked_add(self.size[i])
                .is_some_and(|end| end <= self.frame_size[i])
        });
        if pixels == 0
            || !fits
            || !(self.face_width > 0.0 && self.face_width <= 1024.0)
            || self.owner_index == 255
            || [
                self.luminance.len(),
                self.redness.len(),
                self.face_skin.len(),
                self.face_owner.len(),
                self.protect.len(),
                self.under_eye_l.len(),
                self.under_eye_r.len(),
                self.hair.map_or(pixels, <[u8]>::len),
            ]
            .iter()
            .any(|&n| n != pixels)
            || self
                .luminance
                .iter()
                .chain(self.redness)
                .any(|v| !v.is_finite())
        {
            return Err(DetectError::InvalidGrid);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Peak {
    index: usize,
    radius: f32,
    contrast: f32,
    roundness: f32,
    channel: Channel,
}

/// Find, filter, and merge candidates for each face (one ROI per face).
/// The result is ordered by face id, descending contrast, then row and column.
///
/// # Errors
/// Returns an error for an invalid grid or sensitivity.
pub fn detect(
    faces: &[BlemishFace<'_>],
    sensitivity: u8,
) -> Result<Vec<BlemishCandidate>, DetectError> {
    detect_with(faces, sensitivity, None)
}

/// Detect with WGSL LoG responses and extrema. Uses the same normalized
/// Gaussian planes and CPU measurements as [detect].
/// Run on the detection worker, since each face's extrema are read back.
///
/// # Errors
/// Returns an error for invalid input or a failed GPU LoG pass.
pub fn detect_gpu(
    faces: &[BlemishFace<'_>],
    sensitivity: u8,
    gpu: &BlemishLog,
) -> Result<Vec<BlemishCandidate>, DetectError> {
    detect_with(faces, sensitivity, Some(gpu))
}

fn detect_with(
    faces: &[BlemishFace<'_>],
    sensitivity: u8,
    gpu: Option<&BlemishLog>,
) -> Result<Vec<BlemishCandidate>, DetectError> {
    if sensitivity > 100 {
        return Err(DetectError::InvalidSensitivity);
    }
    let threshold = 3.2 - 0.02 * f32::from(sensitivity);
    let mut faces: Vec<_> = faces.iter().collect();
    faces.sort_by_key(|face| face.face_id.0);
    let mut candidates = Vec::new();
    for &face in faces {
        face.validate()?;
        let domain = Domain::new(face);
        if !domain.allowed.iter().any(|&allowed| allowed) {
            continue;
        }
        let mut peaks = domain.peaks(face, Channel::Dark, threshold, gpu)?;
        peaks.extend(domain.peaks(face, Channel::Red, threshold, gpu)?);
        peaks.sort_by(|a, b| {
            b.contrast
                .total_cmp(&a.contrast)
                .then_with(|| a.index.cmp(&b.index))
        });

        let [w, _] = face.size.map(|n| n as usize);
        let mut kept: Vec<Peak> = Vec::new();
        for peak in peaks {
            let (x, y) = (peak.index % w, peak.index / w);
            if kept.iter().any(|other| {
                let dx = x.abs_diff(other.index % w) as f32;
                let dy = y.abs_diff(other.index / w) as f32;
                dx * dx + dy * dy < peak.radius.max(other.radius).powi(2)
            }) {
                continue;
            }
            kept.push(peak);
            candidates.push(BlemishCandidate {
                face_id: face.face_id,
                x: (face.origin[0] as f32 + x as f32 + 0.5) / face.frame_size[0] as f32,
                y: (face.origin[1] as f32 + y as f32 + 0.5) / face.frame_size[1] as f32,
                r: peak.radius / face.face_width,
                contrast: peak.contrast,
                roundness: peak.roundness,
                channel: peak.channel,
            });
            if kept.len() == MAX_CANDIDATES {
                break;
            }
        }
    }
    Ok(candidates)
}

struct Domain {
    w: usize,
    h: usize,
    support: Vec<f32>,
    allowed: Vec<bool>,
}

impl Domain {
    fn new(face: BlemishFace<'_>) -> Self {
        let [w, h] = face.size.map(|n| n as usize);
        let mut support = Vec::with_capacity(w * h);
        let mut allowed = Vec::with_capacity(w * h);
        for (i, (&skin, &owner)) in face.face_skin.iter().zip(face.face_owner).enumerate() {
            let owned = owner == face.owner_index;
            support.push(if owned {
                smoothstep(0.3, 0.7, f32::from(skin) / 255.0)
            } else {
                0.0
            });
            allowed.push(
                owned
                    && skin >= 128
                    && face.under_eye_l[i] == 0
                    && face.under_eye_r[i] == 0
                    && face.hair.is_none_or(|hair| hair[i] < 77),
            );
        }
        exclude_protect(&mut allowed, face.protect, w, h, 0.01 * face.face_width);
        Self {
            w,
            h,
            support,
            allowed,
        }
    }

    fn peaks(
        &self,
        face: BlemishFace<'_>,
        channel: Channel,
        threshold: f32,
        gpu: Option<&BlemishLog>,
    ) -> Result<Vec<Peak>, DetectError> {
        let (plane, sign, mad_factor) = match channel {
            Channel::Dark => (face.luminance, 1.0, 1.4826),
            Channel::Red => (face.redness, -1.0, 1.0),
        };
        let [w, h] = face.size;
        let residual = |scale: f32| -> Vec<_> {
            let blur = normalized_gaussian(plane, &self.support, w, h, scale * face.face_width);
            plane
                .iter()
                .zip(blur)
                .map(|(&value, base)| value - base)
                .collect()
        };
        let signal = residual(0.08); // X - B2
        let noise = residual(0.016); // L - B1 = P + T; same NG width for a*.
        let sigmas = SCALES.map(|scale| scale * face.face_width);
        let smooth = sigmas.map(|sigma| normalized_gaussian(&signal, &self.support, w, h, sigma));
        let scales = sigmas.map(|sigma| sign * sigma.powi(2));
        let extrema = match gpu {
            Some(gpu) => gpu.extrema(
                face.size,
                std::array::from_fn(|k| smooth[k].as_slice()),
                scales,
            )?,
            None => self.cpu_extrema(&smooth, scales),
        };

        let mut peaks = Vec::new();
        let mut deviations = Vec::new();
        for (k, (smoothed, sigma)) in smooth.iter().zip(sigmas).enumerate() {
            let radius = SQRT_2 * sigma;
            if !(0.004..=0.03).contains(&(radius / face.face_width)) {
                continue;
            }
            for &i in &extrema[k] {
                if !self.allowed[i] {
                    continue;
                }
                let roundness = roundness(smoothed, i, self.w, sign);
                if roundness < 0.35 {
                    continue;
                }
                let (x, y) = (i % self.w, i / self.w);
                let Some(contrast) =
                    self.contrast([x, y], radius, plane, &noise, mad_factor, &mut deviations)
                else {
                    continue;
                };
                if contrast >= threshold {
                    peaks.push(Peak {
                        index: i,
                        radius,
                        contrast,
                        roundness,
                        channel,
                    });
                }
            }
        }
        Ok(peaks)
    }

    fn cpu_extrema(
        &self,
        smooth: &[Vec<f32>; SCALES.len()],
        scales: [f32; SCALES.len()],
    ) -> [Vec<usize>; SCALES.len()] {
        let interior = || {
            (1..self.h.saturating_sub(1))
                .flat_map(|y| (1..self.w.saturating_sub(1)).map(move |x| y * self.w + x))
        };
        let response = std::array::from_fn(|k| {
            let mut log = vec![0.0; self.w * self.h];
            for i in interior() {
                let [xx, yy] = second_derivatives(&smooth[k], i, self.w);
                log[i] = scales[k] * (xx + yy);
            }
            log
        });
        std::array::from_fn(|k| {
            interior()
                .filter(|&i| self.allowed[i] && is_maximum(&response, k, i, self.w))
                .collect()
        })
    }

    fn contrast(
        &self,
        [x, y]: [usize; 2],
        r: f32,
        plane: &[f32],
        noise: &[f32],
        mad_factor: f32,
        deviations: &mut Vec<f32>,
    ) -> Option<f32> {
        deviations.clear();
        let [disk_end, ring_start, ring_end] = [r, 1.5 * r, 2.5 * r].map(|radius| radius.powi(2));
        let bound = (2.5 * r).floor() as isize;
        let (mut disk_area, mut covered, mut disk_n, mut ring_n) = (0, 0, 0, 0);
        let (mut disk_sum, mut ring_sum) = (0.0, 0.0);
        for dy in -bound..=bound {
            for dx in -bound..=bound {
                let d2 = (dx * dx + dy * dy) as f32;
                let in_disk = d2 <= disk_end;
                if !in_disk && !(ring_start..=ring_end).contains(&d2) {
                    continue;
                }
                disk_area += u32::from(in_disk);
                let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                else {
                    continue;
                };
                if x >= self.w || y >= self.h {
                    continue;
                }
                let i = y * self.w + x;
                if in_disk {
                    covered += u32::from(self.allowed[i]);
                    disk_n += 1;
                    disk_sum += f64::from(plane[i]);
                } else {
                    ring_n += 1;
                    ring_sum += f64::from(plane[i]);
                    if self.support[i] >= 0.5 {
                        deviations.push(noise[i]);
                    }
                }
            }
        }
        if 10 * covered < 9 * disk_area || ring_n == 0 || deviations.is_empty() {
            return None;
        }
        let delta = (disk_sum / f64::from(disk_n) - ring_sum / f64::from(ring_n)).abs() as f32;
        let center = median(deviations);
        for value in &mut *deviations {
            *value = (*value - center).abs();
        }
        let sigma = mad_factor * median(deviations);
        // A flat ring gives infinite contrast only if there is a disk-to-ring difference.
        (delta > 0.0).then(|| (delta / sigma).min(f32::MAX))
    }
}

fn exclude_protect(allowed: &mut [bool], protect: &[u8], w: usize, h: usize, radius: f32) {
    let ry = radius.floor() as usize;
    let reach: Vec<_> = (0..=ry)
        .map(|dy| (radius * radius - (dy * dy) as f32).sqrt().floor() as usize)
        .collect();
    // Dilate each nonzero row run by the horizontal cross-section of the disk.
    for (y, row) in protect.chunks_exact(w).enumerate() {
        let mut start = 0;
        while let Some(skip) = row[start..].iter().position(|&a| a > 0) {
            start += skip;
            let end = row[start..]
                .iter()
                .position(|&a| a == 0)
                .map_or(w, |n| start + n);
            for yy in y.saturating_sub(ry)..=(y + ry).min(h - 1) {
                let dx = reach[y.abs_diff(yy)];
                allowed[yy * w + start.saturating_sub(dx)..yy * w + (end + dx).min(w)].fill(false);
            }
            start = end;
        }
    }
}

fn second_derivatives(plane: &[f32], i: usize, w: usize) -> [f32; 2] {
    let center = plane[i];
    [
        (plane[i - 1] - center) + (plane[i + 1] - center),
        (plane[i - w] - center) + (plane[i + w] - center),
    ]
}

fn roundness(plane: &[f32], i: usize, w: usize, sign: f32) -> f32 {
    let [xx, yy] = second_derivatives(plane, i, w);
    let xy = 0.25 * ((plane[i + w + 1] - plane[i + w - 1]) - (plane[i - w + 1] - plane[i - w - 1]));
    let trace = sign * (xx + yy);
    let gap = (xx - yy).hypot(2.0 * xy);
    (trace - gap) / (trace + gap)
}

fn is_maximum(response: &[Vec<f32>; SCALES.len()], k: usize, i: usize, w: usize) -> bool {
    let current = response[k][i];
    if current <= 0.0 {
        return false;
    }
    // At either end of the scale stack only the available neighbor is compared.
    // Equal values go to the lower scale, then to the earliest pixel in row order.
    let first = k.saturating_sub(1);
    let last = (k + 1).min(SCALES.len() - 1);
    response[first..=last]
        .iter()
        .enumerate()
        .all(|(offset, plane)| {
            let level = first + offset;
            [i - w, i, i + w].into_iter().all(|row| {
                (row - 1..=row + 1)
                    .all(|j| current > plane[j] || (current >= plane[j] && (k, i) <= (level, j)))
            })
        })
}

fn median(values: &mut [f32]) -> f32 {
    let even = values.len().is_multiple_of(2);
    let middle = values.len() / 2;
    let (lower, &mut upper, _) = values.select_nth_unstable_by(middle, f32::total_cmp);
    if even {
        let lower = lower
            .iter()
            .copied()
            .max_by(f32::total_cmp)
            .unwrap_or(upper);
        f32::midpoint(lower, upper)
    } else {
        upper
    }
}
