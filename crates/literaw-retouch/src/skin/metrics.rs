//! Texture retention score and skin metrics of one face (skin-common.md §5).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_ai::face::{
    LANDMARK_COUNT,
    regions::{FACE_OVAL, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
};
use literaw_color::{ColorError, measure::Mt0, oklab::OklabWork};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{SkinMode, bands::decompose, gauss::normalized_gaussian, stats::robust_sigma};

/// Face width of the measurement scale, in pixels.
pub const MEASURE_FACE_WIDTH: f32 = 384.0;
const ENTROPY_BINS: usize = 64;

/// Per-face measurements read by R06. [`measure_skin`] fills the image-based fields
/// up to `mean_dlab`; `face_neck_de`, the layer parameters and the R02/R03 fields
/// keep their defaults until their owners set them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkinMetrics {
    pub face_id: String,
    /// `E(P_out) / E(P_in)` on the cheeks.
    pub trs: f32,
    /// False when the sample is unfit for a gate: small face, no cheek or no texture.
    pub trs_reliable: bool,
    pub entropy_ratio: f32,
    pub chroma_var_ratio: f32,
    pub uneven_reduction: f32,
    /// Mean Oklab L change.
    pub mean_dl: f32,
    /// ΔL*, `Δh_ab` (degrees) and ΔC*ab of the mean skin colour, Lab D50.
    pub mean_dlab: [f32; 3],
    /// ΔE00 between face and neck, before and after.
    pub face_neck_de: Option<[f32; 2]>,
    pub smoothing_pct: u8,
    pub level_effective: u8,
    pub mode: Option<SkinMode>,
    pub blemish_healed: u32,
    pub heal_area_pct: f32,
    pub wrinkle_factor: f32,
    pub dark_circle_dl: f32,
    pub tone_preset: Option<String>,
    pub tone_amount: u8,
}

/// One face cropped from pyramid level [`measurement_level`].
#[derive(Debug, Clone, Copy)]
pub struct FaceCrop<'a> {
    pub width: u32,
    pub height: u32,
    /// N15 input, linear Rec.2020.
    pub before: &'a [[f32; 3]],
    /// Result of all skin layers, before R04/R05.
    pub after: &'a [[f32; 3]],
    /// Face-skin alpha, already zero on pixels owned by other faces.
    pub face_skin: &'a [f32],
    /// Crop pixels; pixel centres are at +0.5.
    pub landmarks: &'a [[f32; 2]; LANDMARK_COUNT],
    /// `W_f` at this level.
    pub face_width: f32,
}

/// Coarsest pyramid level whose face width is still at least 384 px, or 0.
#[must_use]
pub fn measurement_level(native_face_width: f32) -> u32 {
    let mut level = 0;
    let mut width = native_face_width / 2.0;
    while width.is_finite() && width >= MEASURE_FACE_WIDTH {
        level += 1;
        width /= 2.0;
    }
    level
}

/// Weighted mean amplitude of `p_out` over that of `p_in`. `None` without weight or
/// when the input has no texture (at most 1e-6).
///
/// # Panics
/// Panics if the planes differ in length.
#[must_use]
pub fn trs(p_in: &[f32], p_out: &[f32], weight: &[f32]) -> Option<f32> {
    let before = mean(p_in, weight, f64::abs)?;
    let after = mean(p_out, weight, f64::abs)?;
    (before > 1e-6).then(|| (after / before) as f32)
}

/// Measures one face at `W_f` = 384 px, or at the crop's scale when the face is smaller.
///
/// # Errors
/// [`ColorError`] if a colour matrix cannot be built.
///
/// # Panics
/// Panics if a plane disagrees with the dimensions or the face width is not positive.
pub fn measure_skin(face_id: &str, crop: &FaceCrop) -> Result<SkinMetrics, ColorError> {
    let pixels = crop.width as usize * crop.height as usize;
    assert_eq!(crop.before.len(), pixels);
    assert_eq!(crop.after.len(), pixels);
    assert_eq!(crop.face_skin.len(), pixels);
    assert!(crop.face_width.is_finite() && crop.face_width > 0.0);
    let (oklab, mt) = (OklabWork::new()?, Mt0::new()?);
    let mut metrics = SkinMetrics {
        face_id: face_id.to_owned(),
        trs: 1.0,
        entropy_ratio: 1.0,
        chroma_var_ratio: 1.0,
        ..SkinMetrics::default()
    };

    let scale = f64::from(MEASURE_FACE_WIDTH / crop.face_width).min(1.0);
    let Some(grid) = Grid::new(crop, scale) else {
        return Ok(metrics);
    };
    let face_width = (f64::from(crop.face_width) * scale) as f32;
    let (before, after, mut alpha) = std::thread::scope(|scope| {
        let before = scope.spawn(|| grid.resample(|i| crop.before[i]));
        let after = scope.spawn(|| grid.resample(|i| crop.after[i]));
        let alpha = grid.resample(|i| [crop.face_skin[i]]);
        (join(before), join(after), alpha)
    });
    // Zero weight keeps out nonfinite pixels and pixels the bands are undefined on.
    for ((alpha, before), after) in alpha.iter_mut().zip(&before).zip(&after) {
        let usable = before.iter().chain(after).all(|v| v.is_finite()) && support(alpha[0]) > 0.0;
        alpha[0] = if usable { alpha[0].min(1.0) } else { 0.0 };
    }
    let alpha = alpha.as_flattened();
    let skin: Vec<_> = alpha.iter().map(|&a| support(a)).collect();
    let analyze = |rgb: &[[f32; 3]]| {
        let lab = oklab_planes(rgb, alpha, &oklab);
        Planes::new(lab, &skin, &grid, face_width)
    };
    let (before, after, lab_before, lab_after) = std::thread::scope(|scope| {
        let lab_before = scope.spawn(|| mean_lab(&before, alpha, &mt));
        let lab_after = scope.spawn(|| mean_lab(&after, alpha, &mt));
        let before = scope.spawn(|| analyze(&before));
        let after = analyze(&after);
        (join(before), after, join(lab_before), join(lab_after))
    });

    let cheek = grid.cheek_weight(crop.landmarks, alpha);
    if let Some(value) = trs(&before.p, &after.p, &cheek) {
        metrics.trs = value;
        metrics.trs_reliable = crop.face_width >= MEASURE_FACE_WIDTH;
    }
    let range = 4.0 * robust_sigma(&before.p, &skin);
    if range > 0.0 {
        let [a, b] = [&before.p, &after.p].map(|p| entropy(p, alpha, range));
        metrics.entropy_ratio = ratio(b, a).unwrap_or(1.0);
    }
    let [a, b] =
        [&before, &after].map(|x| x.chroma.iter().map(|c| variance(c, alpha)).sum::<f64>());
    metrics.chroma_var_ratio = ratio(b, a).unwrap_or(1.0);
    let [a, b] = [&before.uneven, &after.uneven].map(|x| variance(x, alpha).sqrt());
    metrics.uneven_reduction = ratio(b, a).map_or(0.0, |r| 1.0 - r);
    let [a, b] = [&before.l, &after.l].map(|l| mean(l, alpha, |v| v).unwrap_or(0.0));
    metrics.mean_dl = (b - a) as f32;
    metrics.mean_dlab = lch_difference(lab_before, lab_after);
    Ok(metrics)
}

/// The skin support of skin-common.md §3.
fn support(alpha: f32) -> f32 {
    let t = ((alpha - 0.3) / 0.4).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn join<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Oklab planes, zero outside the skin.
fn oklab_planes(rgb: &[[f32; 3]], alpha: &[f32], oklab: &OklabWork) -> [Vec<f32>; 3] {
    let mut planes = [(); 3].map(|()| vec![0.0; rgb.len()]);
    for (i, (&rgb, &alpha)) in rgb.iter().zip(alpha).enumerate() {
        if alpha > 0.0 {
            for (plane, v) in planes.iter_mut().zip(oklab.from_work(rgb.map(f64::from))) {
                plane[i] = v as f32;
            }
        }
    }
    planes
}

/// Mean Lab D50 colour of the skin.
fn mean_lab(rgb: &[[f32; 3]], alpha: &[f32], mt: &Mt0) -> [f64; 3] {
    let (mut sum, mut total) = ([0.0; 3], 0.0);
    for (&rgb, &alpha) in rgb.iter().zip(alpha) {
        if alpha > 0.0 {
            for (sum, v) in sum.iter_mut().zip(mt.lab(rgb, 1.0)) {
                *sum += f64::from(alpha) * v;
            }
            total += f64::from(alpha);
        }
    }
    sum.map(|v| if total > 0.0 { v / total } else { 0.0 })
}

/// Bands of one image on the measurement grid.
struct Planes {
    l: Vec<f32>,
    p: Vec<f32>,
    /// T + M.
    uneven: Vec<f32>,
    /// M band of Oklab a and b.
    chroma: [Vec<f32>; 2],
}

impl Planes {
    fn new([l, a, b]: [Vec<f32>; 3], skin: &[f32], grid: &Grid, face_width: f32) -> Self {
        let (width, height) = (grid.width as u32, grid.height as u32);
        let medium = |x: &[f32]| -> Vec<f32> {
            let blur = |k: f32| normalized_gaussian(x, skin, width, height, k * face_width);
            let (b1, b2) = (blur(0.016), blur(0.08));
            b1.iter().zip(b2).map(|(b1, b2)| b1 - b2).collect()
        };
        let (bands, chroma) = std::thread::scope(|scope| {
            let a = scope.spawn(|| medium(&a));
            let b = scope.spawn(|| medium(&b));
            let bands = decompose(&l, skin, width, height, face_width, 1.0);
            (bands, [join(a), join(b)])
        });
        Self {
            l,
            uneven: bands.t.iter().zip(&bands.m).map(|(t, m)| t + m).collect(),
            p: bands.p,
            chroma,
        }
    }
}

fn mean(x: &[f32], weight: &[f32], f: impl Fn(f64) -> f64) -> Option<f64> {
    assert_eq!(x.len(), weight.len());
    let (mut sum, mut total) = (0.0, 0.0);
    for (&x, &w) in x.iter().zip(weight) {
        if w > 0.0 {
            sum += f64::from(w) * f(f64::from(x));
            total += f64::from(w);
        }
    }
    (total > 0.0).then(|| sum / total)
}

fn variance(x: &[f32], weight: &[f32]) -> f64 {
    let center = mean(x, weight, |v| v).unwrap_or(0.0);
    mean(x, weight, |v| (v - center).powi(2)).unwrap_or(0.0)
}

/// Shannon entropy of a histogram over ±range, with the tails in the end bins.
fn entropy(x: &[f32], weight: &[f32], range: f32) -> f64 {
    let mut bins = [0.0; ENTROPY_BINS];
    for (&x, &w) in x.iter().zip(weight) {
        let position = f32::midpoint((x / range).clamp(-1.0, 1.0), 1.0);
        bins[((position * ENTROPY_BINS as f32) as usize).min(ENTROPY_BINS - 1)] += f64::from(w);
    }
    let total: f64 = bins.iter().sum();
    bins.iter()
        .filter(|&&hits| hits > 0.0)
        .map(|hits| hits / total)
        .map(|p| -p * p.log2())
        .sum()
}

/// `None` when the denominator is zero up to f32 rounding of the planes.
fn ratio(numerator: f64, denominator: f64) -> Option<f32> {
    (denominator > 1e-12).then(|| (numerator / denominator) as f32)
}

/// ΔL, Δh in degrees within ±180, and ΔC. A neutral colour has no hue to compare.
fn lch_difference(before: [f64; 3], after: [f64; 3]) -> [f32; 3] {
    let [c0, c1] = [before, after].map(|lab| lab[1].hypot(lab[2]));
    let hue = if c0.min(c1) > 1e-3 {
        let [h0, h1] = [before, after].map(|lab| lab[2].atan2(lab[1]).to_degrees());
        (h1 - h0 + 180.0).rem_euclid(360.0) - 180.0
    } else {
        0.0
    };
    [after[0] - before[0], hue, c1 - c0].map(|v| v as f32)
}

/// Measurement grid over the bounding box of the skin.
struct Grid {
    stride: usize,
    x: usize,
    y: usize,
    source_width: usize,
    source_height: usize,
    width: usize,
    height: usize,
    scale: f64,
}

impl Grid {
    fn new(crop: &FaceCrop, scale: f64) -> Option<Self> {
        let stride = crop.width as usize;
        let (mut x, mut y, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
        for (i, &alpha) in crop.face_skin.iter().enumerate() {
            if alpha > 0.0 {
                x = x.min(i % stride);
                right = right.max(i % stride + 1);
                y = y.min(i / stride);
                bottom = i / stride + 1;
            }
        }
        if right == 0 {
            return None;
        }
        // Keep the resampling footprint of the outermost skin pixels.
        let margin = (2.0 / scale).ceil() as usize;
        (x, y) = (x.saturating_sub(margin), y.saturating_sub(margin));
        let source_width = (right + margin).min(stride) - x;
        let source_height = (bottom + margin).min(crop.height as usize) - y;
        let scaled = |n: usize| ((n as f64 * scale).round() as usize).max(1);
        Some(Self {
            stride,
            x,
            y,
            source_width,
            source_height,
            width: scaled(source_width),
            height: scaled(source_height),
            scale,
        })
    }

    /// Separable Lanczos2 with the footprint widened for downsampling.
    fn resample<const N: usize>(&self, source: impl Fn(usize) -> [f32; N]) -> Vec<[f32; N]> {
        let row = |y: usize| (self.y + y) * self.stride + self.x;
        if self.scale >= 1.0 {
            return (0..self.source_height)
                .flat_map(|y| row(y)..row(y) + self.source_width)
                .map(source)
                .collect();
        }
        let columns = lanczos2(self.source_width, self.width, self.scale);
        let mut narrow = Vec::with_capacity(self.width * self.source_height);
        for y in 0..self.source_height {
            for (first, taps) in &columns {
                let mut sum = [0.0; N];
                for (i, &tap) in taps.iter().enumerate() {
                    for (sum, v) in sum.iter_mut().zip(source(row(y) + first + i)) {
                        *sum += tap * v;
                    }
                }
                narrow.push(sum);
            }
        }
        let mut output = vec![[0.0; N]; self.width * self.height];
        for (out, (first, taps)) in output.chunks_exact_mut(self.width).zip(lanczos2(
            self.source_height,
            self.height,
            self.scale,
        )) {
            for (line, tap) in narrow.chunks_exact(self.width).skip(first).zip(taps) {
                for (out, pixel) in out.iter_mut().zip(line) {
                    for (out, v) in out.iter_mut().zip(pixel) {
                        *out += tap * v;
                    }
                }
            }
        }
        output
    }

    /// Alpha inside both cheek patches, doubled about their centres and cut by the oval.
    fn cheek_weight(&self, landmarks: &[[f32; 2]; LANDMARK_COUNT], alpha: &[f32]) -> Vec<f32> {
        let origin = [self.x as f64, self.y as f64];
        let polygon = |indices: &[u16]| -> Vec<[f64; 2]> {
            let points = indices.iter().map(|&i| landmarks[usize::from(i)]);
            points
                .map(|p| std::array::from_fn(|k| (f64::from(p[k]) - origin[k]) * self.scale))
                .collect()
        };
        let oval = polygon(FACE_OVAL);
        let patches = [SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT].map(|indices| {
            let mut patch = polygon(indices);
            let center: [f64; 2] = std::array::from_fn(|k| {
                patch.iter().map(|p| p[k]).sum::<f64>() / patch.len() as f64
            });
            for point in &mut patch {
                *point = std::array::from_fn(|k| 2.0 * point[k] - center[k]);
            }
            patch
        });
        let weight = |(i, &alpha): (usize, &f32)| {
            let point = [i % self.width, i / self.width].map(|v| v as f64 + 0.5);
            let cheek = alpha > 0.0
                && patches.iter().any(|patch| inside(patch, point))
                && inside(&oval, point);
            if cheek { alpha } else { 0.0 }
        };
        alpha.iter().enumerate().map(weight).collect()
    }
}

/// First source index and normalized taps of every output sample.
fn lanczos2(source: usize, output: usize, scale: f64) -> Vec<(usize, Vec<f32>)> {
    let sinc = |x: f64| {
        let x = std::f64::consts::PI * x;
        if x == 0.0 { 1.0 } else { x.sin() / x }
    };
    let radius = 2.0 / scale;
    (0..output)
        .map(|i| {
            let center = (i as f64 + 0.5) / scale;
            let first = (center - radius).max(0.0) as usize;
            let last = ((center + radius).ceil() as usize).min(source);
            let taps: Vec<f64> = (first..last)
                .map(|j| (j as f64 + 0.5 - center) * scale)
                .map(|x| {
                    if x.abs() < 2.0 {
                        sinc(x) * sinc(x / 2.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let sum: f64 = taps.iter().sum();
            (first, taps.iter().map(|t| (t / sum) as f32).collect())
        })
        .collect()
}

/// Even–odd rule.
fn inside(polygon: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let next = polygon.iter().cycle().skip(1);
    let crossings = polygon.iter().zip(next).filter(|(a, b)| {
        (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    });
    crossings.count() % 2 == 1
}
