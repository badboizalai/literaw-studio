//! Per-face colour references of the R03 layers (REQ-R03-02, REQ-R03-18). Planes cover
//! the canonical face ROI (skin-common.md §4), except the landmark masks, which can be
//! built on any grid; pixel centres are at +0.5.
#![allow(clippy::cast_precision_loss)]

use literaw_ai::{
    face::{
        LANDMARK_COUNT,
        regions::{
            CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT,
            SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
        },
    },
    parsing::{signed_distance_polygon, smoothstep},
};

use crate::skin::{gauss::normalized_gaussian, stats::robust_sigma};

/// Oklab `(a, b)` blurred at `0.02·W_f` and `0.08·W_f` inside the face skin.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromaBands {
    /// `(A1, B1)`.
    pub fine: Vec<[f32; 2]>,
    /// `(A2, B2)`.
    pub coarse: Vec<[f32; 2]>,
    /// False where a blur has too little support to be a colour.
    pub valid: Vec<bool>,
}

impl ChromaBands {
    /// Blurs the Oklab plane of one face; `support` is `s_f`.
    ///
    /// # Panics
    /// Panics if a plane disagrees with the dimensions or the face width is invalid.
    #[must_use]
    pub fn new(lab: &[[f32; 3]], support: &[f32], width: u32, height: u32, face_w: f32) -> Self {
        // A blurred plane of ones drops below 1 exactly where the NG denominator is floored.
        let planes = [
            lab.iter().map(|p| p[1]).collect::<Vec<_>>(),
            lab.iter().map(|p| p[2]).collect(),
            vec![1.0; lab.len()],
        ];
        let blur = |sigma: f32| {
            let [a, b, cover] = std::thread::scope(|scope| {
                planes
                    .each_ref()
                    .map(|x| {
                        scope.spawn(move || {
                            normalized_gaussian(x, support, width, height, sigma * face_w)
                        })
                    })
                    .map(|blur| {
                        blur.join()
                            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                    })
            });
            let ab: Vec<_> = a.into_iter().zip(b).map(|(a, b)| [a, b]).collect();
            (ab, cover)
        };
        let ((fine, cover1), (coarse, cover2)) = (blur(0.02), blur(0.08));
        let valid = cover1
            .iter()
            .zip(cover2)
            .map(|(c1, c2)| c1.min(c2) > 0.999)
            .collect();
        Self {
            fine,
            coarse,
            valid,
        }
    }
}

/// Colour references of one face in Oklab. Kept in memory only, never logged (REQ-R03-23).
#[derive(Debug, Clone, PartialEq)]
pub struct SkinColorStats {
    /// Face the numbers belong to.
    pub face_id: String,
    /// Reference `a`: median of `A1` over the three skin patches.
    pub a_r: f32,
    /// Reference `b`.
    pub b_r: f32,
    /// Robust σ of `a` over the face skin.
    pub sigma_a: f32,
    /// Median face L.
    pub l_face_med: f32,
    /// 90th percentile of face L.
    pub q90_l: f32,
    /// Median `[L, a, b]` of this face's neck; `None` without a usable neck plane.
    pub neck: Option<[f32; 3]>,
}

impl SkinColorStats {
    /// Measures one face. `patches` comes from [`skin_patch_mask`] and `neck` is the alpha of
    /// this face's reliable neck plane. `None` when no skin patch has support: the layer then
    /// renders as identity.
    ///
    /// # Panics
    /// Panics if the planes differ in length.
    #[must_use]
    pub fn measure(
        face_id: &str,
        lab: &[[f32; 3]],
        support: &[f32],
        bands: &ChromaBands,
        patches: &[bool],
        neck: Option<&[f32]>,
    ) -> Option<Self> {
        assert_eq!(support.len(), lab.len());
        assert_eq!(bands.fine.len(), lab.len());
        assert_eq!(patches.len(), lab.len());
        let reference = |channel: usize| {
            let samples = (0..lab.len())
                .filter(|&i| patches[i] && bands.valid[i])
                .map(|i| (bands.fine[i][channel], support[i]));
            weighted_quantile(samples, 0.5)
        };
        let quantile = |channel: usize, weight: &[f32], q: f64| {
            assert_eq!(weight.len(), lab.len());
            weighted_quantile(lab.iter().zip(weight).map(|(p, &w)| (p[channel], w)), q)
        };
        let a: Vec<f32> = lab.iter().map(|p| p[1]).collect();
        Some(Self {
            face_id: face_id.to_owned(),
            a_r: reference(0)?,
            b_r: reference(1)?,
            sigma_a: robust_sigma(&a, support),
            l_face_med: quantile(0, support, 0.5)?,
            q90_l: quantile(0, support, 0.9)?,
            neck: neck.and_then(|n| {
                Some([
                    quantile(0, n, 0.5)?,
                    quantile(1, n, 0.5)?,
                    quantile(2, n, 0.5)?,
                ])
            }),
        })
    }
}

/// Smallest value whose cumulative weight reaches the share `q`; skips nonfinite values.
pub(super) fn weighted_quantile(samples: impl Iterator<Item = (f32, f32)>, q: f64) -> Option<f32> {
    let mut samples: Vec<_> = samples.filter(|&(x, w)| x.is_finite() && w > 0.0).collect();
    samples.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let target = q * samples.iter().map(|s| f64::from(s.1)).sum::<f64>();
    let mut seen = 0.0;
    samples
        .iter()
        .find(|s| {
            seen += f64::from(s.1);
            seen >= target
        })
        .map(|s| s.0)
}

fn point(landmarks: &[[f32; 2]; LANDMARK_COUNT], index: u16) -> [f32; 2] {
    landmarks[usize::from(index)]
}

/// Unit vector along the eye line, towards the image right of an upright face.
pub(super) fn eye_axis(landmarks: &[[f32; 2]; LANDMARK_COUNT]) -> [f32; 2] {
    let [r, l] = [EYE_CORNER_OUTER_RIGHT, EYE_CORNER_OUTER_LEFT].map(|i| point(landmarks, i));
    let (dx, dy) = (l[0] - r[0], l[1] - r[1]);
    let length = dx.hypot(dy);
    if length > 0.0 {
        [dx / length, dy / length]
    } else {
        [1.0, 0.0]
    }
}

/// Evaluates `f` at every pixel centre, row by row.
pub(super) fn raster<T>(width: u32, height: u32, f: impl Fn([f32; 2]) -> T) -> Vec<T> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
        .map(f)
        .collect()
}

/// Pixels in the M03 regions `skin_patch_left`, `skin_patch_right` and `skin_patch_forehead`.
#[must_use]
pub fn skin_patch_mask(
    landmarks: &[[f32; 2]; LANDMARK_COUNT],
    width: u32,
    height: u32,
) -> Vec<bool> {
    let polygons = [SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT, SKIN_PATCH_FOREHEAD]
        .map(|ids| ids.iter().map(|&i| point(landmarks, i)).collect::<Vec<_>>());
    raster(width, height, |p| {
        polygons
            .iter()
            .any(|poly| signed_distance_polygon(poly, p) <= 0.0)
    })
}

/// `m_flush` (REQ-R03-03): ellipses of `0.12 × 0.09·W_f` halfway between `cheek_*` and the
/// eye corner of M03, turned with the eye line. The `0.04·W_f` feather straddles the edge.
#[must_use]
pub fn flush_mask(
    landmarks: &[[f32; 2]; LANDMARK_COUNT],
    width: u32,
    height: u32,
    face_w: f32,
) -> Vec<f32> {
    let [ux, uy] = eye_axis(landmarks);
    let centers = [
        (CHEEK_LEFT, EYE_CORNER_OUTER_LEFT),
        (CHEEK_RIGHT, EYE_CORNER_OUTER_RIGHT),
    ]
    .map(|(cheek, eye)| {
        let (c, e) = (point(landmarks, cheek), point(landmarks, eye));
        [f32::midpoint(c[0], e[0]), f32::midpoint(c[1], e[1])]
    });
    let (rx, ry, half) = (0.12 * face_w, 0.09 * face_w, 0.02 * face_w);
    raster(width, height, |[x, y]| {
        centers
            .iter()
            .map(|c| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let (u, v) = ((dx * ux + dy * uy) / rx, (dy * ux - dx * uy) / ry);
                let radius = u.hypot(v);
                let slope = (u / rx).hypot(v / ry);
                // First-order distance to the edge; the centre itself is deep inside.
                let distance = if slope > 0.0 {
                    radius * (radius - 1.0) / slope
                } else {
                    -ry
                };
                1.0 - smoothstep(-half, half, distance)
            })
            .fold(0.0, f32::max)
    })
}
