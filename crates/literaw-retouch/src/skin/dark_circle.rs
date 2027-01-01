//! CPU reference of the `dark_circle` layer (REQ-R02-14, blemish-rules.md §7).
//! Eye sides are in `[left, right]` order of the subject, as in M03.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_ai::parsing::signed_distance_polygon;
use literaw_color::oklab::OklabWork;

use super::gauss::normalized_gaussian;

/// Largest rise of Oklab L.
const MAX_LIFT: f32 = 0.10;

/// `(B1, a_low, b_low)`: the Oklab plane blurred at `0.016·W_f` inside `s_f`.
///
/// # Panics
/// Panics if a plane disagrees with the dimensions or the face width is invalid.
#[must_use]
pub fn low_band(
    lab: &[[f32; 3]],
    support: &[f32],
    width: u32,
    height: u32,
    face_width: f32,
) -> Vec<[f32; 3]> {
    let [l, a, b] = [0, 1, 2].map(|c| {
        let plane: Vec<_> = lab.iter().map(|p| p[c]).collect();
        normalized_gaussian(&plane, support, width, height, 0.016 * face_width)
    });
    l.into_iter()
        .zip(a)
        .zip(b)
        .map(|((l, a), b)| [l, a, b])
        .collect()
}

/// Median `(B1, a, b)` of the cheek patch on each side. A patch with less than half of
/// its area on this face's skin takes the other side's colour; `None` when both fail
/// (`no_reference`). `support` is `s_f`, zero on other faces. Pass an empty polygon for
/// a patch that cannot be placed, and skip the layer if `face_skin` is `low_confidence`.
///
/// # Panics
/// Panics if a plane disagrees with the dimensions.
#[must_use]
pub fn cheek_references(
    lab: &[[f32; 3]],
    low: &[[f32; 3]],
    support: &[f32],
    [width, height]: [u32; 2],
    patches: [&[[f32; 2]]; 2],
) -> Option<[[f32; 3]; 2]> {
    assert_eq!(lab.len(), width as usize * height as usize);
    assert_eq!(low.len(), lab.len());
    assert_eq!(support.len(), lab.len());
    let [left, right] = patches.map(|patch| {
        let next = patch.iter().cycle().skip(1);
        let twice_area: f32 = patch
            .iter()
            .zip(next)
            .map(|(p, q)| p[0] * q[1] - q[0] * p[1])
            .sum();
        // The float-to-integer casts clamp the bounds to the image.
        let range = |axis: usize, limit: u32| {
            let (lo, hi) = patch
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p[axis]), hi.max(p[axis]))
                });
            lo as u32..(hi.ceil() as u32).min(limit)
        };
        let columns = range(0, width);
        // `smoothstep(0.3, 0.7, 0.5) = 0.5`, so this is `face_skin ≥ 0.5`.
        let samples: Vec<_> = range(1, height)
            .flat_map(|y| columns.clone().map(move |x| [x, y]))
            .filter(|&[x, y]| {
                support[(y * width + x) as usize] >= 0.5
                    && signed_distance_polygon(patch, [x as f32 + 0.5, y as f32 + 0.5]) <= 0.0
            })
            .map(|[x, y]| (y * width + x) as usize)
            .collect();
        if samples.is_empty() || (samples.len() as f32) < 0.25 * twice_area.abs() {
            return None;
        }
        let median = |value: &dyn Fn(usize) -> f32| {
            let mut values: Vec<_> = samples.iter().map(|&i| value(i)).collect();
            let middle = values.len() / 2;
            *values.select_nth_unstable_by(middle, f32::total_cmp).1
        };
        Some([
            median(&|i| low[i][0]),
            median(&|i| lab[i][1]),
            median(&|i| lab[i][2]),
        ])
    });
    Some([left.or(right)?, right.or(left)?])
}

/// Oklab change of one pixel before layer opacity. `low` comes from [`low_band`] and
/// `alpha` is the under-eye mask inside the face skin. Only the low band moves, so
/// texture stays, and L never rises above the reference.
#[must_use]
pub fn dark_circle_delta(low: [f32; 3], reference: [f32; 3], amount: u8, alpha: f32) -> [f32; 3] {
    let strength = f32::from(amount) / 100.0 * alpha;
    let lift = strength * 0.8 * (reference[0] - low[0]).max(0.0);
    [
        lift.min(MAX_LIFT),
        strength * 0.6 * (reference[1] - low[1]),
        strength * 0.6 * (reference[2] - low[2]),
    ]
}

/// Apply an enabled layer to linear Rec.2020 pixels in place. `alpha` holds both eye
/// masks; where they meet, the stronger side decides, which keeps the caps.
/// Pixels without a masked change keep every bit.
///
/// # Panics
/// Panics if a plane length differs from the pixel count.
pub fn apply_dark_circle(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    low: &[[f32; 3]],
    alpha: &[[f32; 2]],
    references: [[f32; 3]; 2],
    amount: u8,
    opacity: f32,
) {
    assert_eq!(low.len(), pixels.len());
    assert_eq!(alpha.len(), pixels.len());
    if amount == 0 || opacity == 0.0 {
        return;
    }
    for ((pixel, &low), &[left, right]) in pixels.iter_mut().zip(low).zip(alpha) {
        let side = usize::from(right > left);
        let alpha = left.max(right);
        if alpha <= 0.0 {
            continue;
        }
        let delta = dark_circle_delta(low, references[side], amount, alpha);
        if delta.iter().all(|&d| d == 0.0) {
            continue;
        }
        let mut lab = oklab.from_work(pixel.map(f64::from));
        for (value, delta) in lab.iter_mut().zip(delta) {
            *value += f64::from(opacity * delta);
        }
        *pixel = oklab.to_work(lab).map(|c| c as f32);
    }
}
