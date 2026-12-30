//! SPEC-M06 T-M06-02 — deterministic automatic source selection.
#![allow(clippy::float_cmp)] // Offsets are whole pixels and must match exactly.

use std::cell::Cell;

use literaw_color::oklab::oklab_from_linear_srgb;
use literaw_retouch::heal::{
    CancelToken, HealError, RoiAlpha, RoiImage, SourcePickParams,
    source_pick::{pick_again, pick_source},
};

const OP: &str = "01JGB2Q9Z6M8T4V7X1C3E5H9KN";

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Cancels after a fixed number of polls.
struct CancelAfter(Cell<u32>);

impl CancelToken for CancelAfter {
    fn is_cancelled(&self) -> bool {
        let left = self.0.get();
        self.0.set(left.saturating_sub(1));
        left == 0
    }
}

fn image(w: u16, h: u16, f: impl Fn(f32, f32) -> [f32; 3]) -> RoiImage {
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend(f(f32::from(x), f32::from(y)));
        }
    }
    RoiImage {
        w: u32::from(w),
        h: u32::from(h),
        px,
    }
}

/// 0.5 is forbidden, 0.49 is not.
fn mask(w: u16, h: u16, f: impl Fn(f32, f32) -> bool) -> RoiAlpha {
    let mut a = Vec::new();
    for y in 0..h {
        for x in 0..w {
            a.push(if f(f32::from(x), f32::from(y)) {
                0.5
            } else {
                0.49
            });
        }
    }
    RoiAlpha {
        w: u32::from(w),
        h: u32::from(h),
        a,
    }
}

/// Independent per-channel noise in [-0.5, 0.5).
fn noise(x: f32, y: f32) -> [f32; 3] {
    [1.0f32, 2.0, 3.0].map(|c| {
        let mut n = x.to_bits() ^ y.to_bits().rotate_left(11) ^ c.to_bits().rotate_left(23);
        for _ in 0..3 {
            n = (n ^ (n >> 16)).wrapping_mul(0x45d9_f3b5);
        }
        f32::from(n.to_be_bytes()[0]) / 256.0 - 0.5
    })
}

fn params(
    center_px: [f32; 2],
    radius_px: f32,
    forbidden: Option<&RoiAlpha>,
) -> SourcePickParams<'_> {
    SourcePickParams {
        op_id: OP,
        center_px,
        radius_px,
        forbidden,
    }
}

fn assert_invalid(result: Result<[f32; 2], HealError>, want_path: &str, want_reason: &str) {
    match result {
        Err(HealError::InvalidArg { path, reason, .. }) => {
            assert_eq!((path.as_str(), reason.as_str()), (want_path, want_reason));
        }
        other => panic!("expected {want_reason}, got {other:?}"),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn index(img: &RoiImage, x: f32, y: f32) -> Option<usize> {
    (x >= 0.0 && y >= 0.0 && x < img.w as f32 && y < img.h as f32)
        .then(|| y as usize * img.w as usize + x as usize)
}

/// Integer pixels around `center` with their distance to it.
fn pixels_near(center: [f32; 2], reach: i16) -> impl Iterator<Item = ([f32; 2], f32)> {
    (-reach..=reach).flat_map(move |dy| {
        (-reach..=reach).map(move |dx| {
            let t = [
                center[0].round() + f32::from(dx),
                center[1].round() + f32::from(dy),
            ];
            (t, (t[0] - center[0]).hypot(t[1] - center[1]))
        })
    })
}

/// Whether the source disc is in the annulus, inside the image and off `forbidden`.
fn is_legal(img: &RoiImage, p: &SourcePickParams<'_>, v: [f32; 2]) -> bool {
    let r = p.radius_px;
    let len = v[0].hypot(v[1]);
    len >= 2.0 * r - 1e-3
        && len <= 6.0 * r + 1e-3
        && pixels_near(p.center_px, 32)
            .filter(|&(_, d)| d <= r)
            .all(|(t, _)| {
                index(img, t[0] + v[0], t[1] + v[1])
                    .is_some_and(|i| p.forbidden.is_none_or(|f| f.a[i] < 0.5))
            })
}

/// Mean Oklab SSD over `ring`, given as target pixels.
fn ring_ssd(img: &RoiImage, lab: &[[f64; 3]], ring: &[[f32; 2]], v: [f32; 2]) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for t in ring {
        if let (Some(a), Some(b)) = (index(img, t[0], t[1]), index(img, t[0] + v[0], t[1] + v[1])) {
            sum += (0..3).map(|c| (lab[a][c] - lab[b][c]).powi(2)).sum::<f64>();
            n += 1.0;
        }
    }
    sum / n
}

// TC-UNIT-HEAL-003
#[test]
fn source_is_in_the_annulus_and_avoids_protected_and_other_targets() {
    // A dark blemish at the centre, an "eye" and the target of another op.
    let img = image(200, 180, |x, y| {
        let spot = if (x - 100.0).hypot(y - 90.0) < 8.0 {
            0.3
        } else {
            1.0
        };
        [0.45, 0.32, 0.25].map(|c| c * spot + 0.02 * noise(x, y)[0])
    });
    let forbidden = mask(200, 180, |x, y| {
        (x - 140.0).hypot(y - 90.0) < 25.0 || (x - 70.0).hypot(y - 60.0) < 12.0
    });
    for (center, radius) in [
        ([100.0, 90.0], 10.0),
        ([100.4, 89.7], 9.3),
        ([3.0, 90.0], 10.0),
        ([199.0, 179.0], 6.5),
        ([60.0, 100.0], 1.0),
    ] {
        let p = params(center, radius, Some(&forbidden));
        let v = pick_source(&img, &p, &Running).unwrap();
        assert!(is_legal(&img, &p, v), "{center:?} r={radius}: {v:?}");
        assert_eq!(v, pick_source(&img, &p, &Running).unwrap());
    }
}

// TC-UNIT-HEAL-003
#[test]
fn ring_ssd_is_within_1_2x_of_brute_force_on_a_dark_stripe() {
    let r = 20.0;
    let center = [150.0, 150.0];
    let half = std::f32::consts::FRAC_1_SQRT_2;
    // Stripe normal and its distance from the spot centre.
    for (normal, shift) in [
        ([0.0, 1.0], 0.0),
        ([1.0, 0.0], 0.0),
        ([half, half], 0.0),
        ([half, -half], 0.0),
        ([0.0, 1.0], 17.0),
        ([1.0, 0.0], -24.0),
    ] {
        let img = image(301, 301, |x, y| {
            let d = (x - center[0]) * normal[0] + (y - center[1]) * normal[1] - shift;
            let base = if d.abs() < 6.0 { 0.08 } else { 0.4 };
            let spot = if (x - center[0]).hypot(y - center[1]) < 0.8 * r {
                0.5
            } else {
                1.0
            };
            noise(x, y).map(|n| base * spot * (1.0 + 0.1 * n))
        });
        let forbidden = mask(301, 301, |x, y| (x - 225.0).hypot(y - 100.0) < 18.0);
        let p = params(center, r, Some(&forbidden));
        let lab: Vec<_> = img
            .px
            .chunks_exact(3)
            .map(|p| oklab_from_linear_srgb([p[0].into(), p[1].into(), p[2].into()]))
            .collect();
        let picked = pick_source(&img, &p, &Running).unwrap();
        assert!(is_legal(&img, &p, picked));
        let ring: Vec<_> = pixels_near(center, 26)
            .filter(|&(_, d)| d > r && d <= 1.25 * r)
            .map(|(t, _)| t)
            .collect();
        let mut best = f64::INFINITY;
        for (v, len) in pixels_near([0.0, 0.0], 120) {
            if (2.0 * r..=6.0 * r).contains(&len) {
                let ssd = ring_ssd(&img, &lab, &ring, v);
                if ssd < best && is_legal(&img, &p, v) {
                    best = ssd;
                }
            }
        }
        let ratio = ring_ssd(&img, &lab, &ring, picked) / best;
        println!("stripe {normal:?} shift {shift}: {picked:?}, SSD ratio {ratio:.3}");
        assert!(ratio <= 1.2, "{normal:?} {shift}: {ratio}");
    }
}

// TC-UNIT-HEAL-003
#[test]
fn equal_costs_choose_the_smallest_candidate_index() {
    // Every candidate costs zero on a flat image.
    let img = image(200, 200, |_, _| [0.137, 0.291, 0.533]);
    let p = params([100.0, 100.0], 10.0, None);
    assert_eq!(pick_source(&img, &p, &Running).unwrap(), [20.0, 0.0]);

    // Without the right half, the first legal direction on the 2r circle is 120 degrees.
    let forbidden = mask(200, 200, |x, _| x > 100.0);
    let p = params([100.0, 100.0], 10.0, Some(&forbidden));
    assert_eq!(pick_source(&img, &p, &Running).unwrap(), [-10.0, 18.0]);
}

// TC-UNIT-HEAL-003
#[test]
fn pick_again_excludes_the_current_offset() {
    let img = image(200, 200, |_, _| [0.4; 3]);
    let p = params([100.0, 100.0], 10.0, None);
    let first = pick_source(&img, &p, &Running).unwrap();
    let again = pick_again(&img, &p, first, &Running).unwrap();
    assert_eq!(again, [20.0, 6.0]);
    // An offset stored relative to the long edge returns with a small rounding error.
    let stored = first.map(|v| v / 6007.0 * 6007.0 + 1e-3);
    assert_eq!(pick_again(&img, &p, stored, &Running).unwrap(), again);
}

// TC-UNIT-HEAL-003
#[test]
fn random_candidates_are_seeded_by_the_op_id() {
    // The best match lies between grid candidates, so a nearby random one can win.
    let img = image(200, 200, |x, y| {
        let bump = |cx: f32, cy: f32| (-((x - cx).powi(2) + (y - cy).powi(2)) / 200.0).exp();
        [0.2 + 0.5 * (bump(100.0, 100.0) + bump(154.0, 107.0)); 3]
    });
    let picks = || -> Vec<[f32; 2]> {
        (0..20)
            .map(|i| {
                let id = format!("01JGB2Q9Z6M8T4V7X1C3E5H9{i:02}");
                let p = SourcePickParams {
                    op_id: &id,
                    ..params([100.0, 100.0], 10.0, None)
                };
                pick_source(&img, &p, &Running).unwrap()
            })
            .collect()
    };
    let first = picks();
    assert_eq!(first, picks());
    assert!(first.iter().any(|v| *v != first[0]), "{first:?}");
}

// TC-UNIT-HEAL-003
#[test]
fn exhausted_candidates_report_no_source() {
    let img = image(200, 200, |_, _| [0.4; 3]);
    let forbidden = mask(200, 200, |_, _| true);
    let p = params([100.0, 100.0], 10.0, Some(&forbidden));
    assert_invalid(pick_source(&img, &p, &Running), "source", "no_source");
    // No offset of at least 2r keeps the source disc inside the image.
    for r in [45.0, 1e9] {
        let p = params([100.0, 100.0], r, None);
        assert_invalid(pick_source(&img, &p, &Running), "source", "no_source");
    }
}

// TC-UNIT-HEAL-003
#[test]
fn invalid_input_and_cancellation_are_rejected() {
    let img = image(64, 64, |_, _| [0.4; 3]);
    let ok = [32.0, 32.0];
    for r in [0.0, -1.0, 0.99, f32::NAN, f32::INFINITY] {
        assert_invalid(
            pick_source(&img, &params(ok, r, None), &Running),
            "radius_px",
            "radius_out_of_range",
        );
    }
    for center in [[-1.0, 5.0], [5.0, 64.0], [f32::NAN, 5.0]] {
        assert_invalid(
            pick_source(&img, &params(center, 4.0, None), &Running),
            "center_px",
            "outside_image",
        );
    }
    let p = params(ok, 4.0, None);
    let mut bad = img.clone();
    bad.px[3 * (32 * 64 + 40)] = f32::NAN;
    assert_invalid(pick_source(&bad, &p, &Running), "image", "invalid_roi");
    bad = img.clone();
    bad.px.pop();
    assert_invalid(pick_source(&bad, &p, &Running), "image", "invalid_roi");
    let small = mask(63, 64, |_, _| false);
    assert_invalid(
        pick_source(&img, &params(ok, 4.0, Some(&small)), &Running),
        "forbidden",
        "invalid_roi_alpha",
    );
    assert_invalid(
        pick_again(&img, &p, [f32::NAN, 0.0], &Running),
        "offset_px",
        "non_finite",
    );
    for polls in [0, 5, 100] {
        assert_eq!(
            pick_source(&img, &p, &CancelAfter(Cell::new(polls))),
            Err(HealError::Cancelled)
        );
    }
}
