//! Oklab hue-preserving gamut mapping into linear Rec.2020 (REQ-R04-11, §3.7).
#![allow(clippy::cast_possible_truncation)]

use std::sync::OnceLock;

use literaw_color::oklab::OklabWork;

/// Number of bisection steps mandated by `feature-color-math.md` §3.7.
const BISECT_STEPS: usize = 12;

static SHARED_OKLAB: OnceLock<OklabWork> = OnceLock::new();

fn shared_oklab() -> Option<&'static OklabWork> {
    if let Some(ok) = SHARED_OKLAB.get() {
        return Some(ok);
    }
    let ok = OklabWork::new().ok()?;
    Some(SHARED_OKLAB.get_or_init(|| ok))
}

/// Checks whether an Oklab pixel converts to non-negative linear Rec.2020 (`all >= 0.0`).
/// Channels `> 1.0` are valid in scene-referred working space.
#[must_use]
pub fn is_in_work_gamut(oklab: &OklabWork, lab: [f32; 3]) -> bool {
    let rgb = oklab.to_work(lab.map(f64::from)).map(|c| c as f32);
    rgb.into_iter().all(|c| c.is_finite() && c >= 0.0)
}

/// Maps an Oklab color into non-negative linear Rec.2020 by 12-step chroma bisection
/// at fixed `L` and `h` (REQ-R04-11, `feature-color-math.md` §3.7).
///
/// Returns `(mapped, was_clamped)`. In-gamut inputs return `(lab, false)` bit-identically.
#[must_use]
pub fn gamut_map_chroma_work(oklab: &OklabWork, lab: [f32; 3]) -> ([f32; 3], bool) {
    if is_in_work_gamut(oklab, lab) {
        return (lab, false);
    }
    if !lab[0].is_finite() || lab[0] <= 0.0 {
        return ([0.0, 0.0, 0.0], true);
    }
    let mut best = [lab[0], 0.0, 0.0];
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..BISECT_STEPS {
        let mid = 0.5 * (lo + hi);
        let cand = [
            lab[0],
            (f64::from(lab[1]) * mid) as f32,
            (f64::from(lab[2]) * mid) as f32,
        ];
        if is_in_work_gamut(oklab, cand) {
            lo = mid;
            best = cand;
        } else {
            hi = mid;
        }
    }
    (best, true)
}

/// Pure contract helper (`feature_types.rs`): 12-step chroma bisection into linear Rec.2020.
#[must_use]
pub fn gamut_map_chroma(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let Some(oklab) = shared_oklab() else {
        return (l, a, b);
    };
    let ([ml, ma, mb], _) = gamut_map_chroma_work(oklab, [l, a, b]);
    (ml, ma, mb)
}

/// Fits a lightness-only candidate (`orig` → `[target_l, orig[1], orig[2]]`) into non-negative
/// linear Rec.2020 while keeping Oklab `(a, b)` bit-identical by bisecting `ΔL` toward `orig[0]`
/// (REQ-R04-04, `feature-color-math.md` §3.2 & §3.7).
///
/// Returns `(fitted_l, was_clamped)`.
#[must_use]
pub fn fit_iris_lightness_gamut(oklab: &OklabWork, orig: [f32; 3], target_l: f32) -> (f32, bool) {
    if target_l.to_bits() == orig[0].to_bits() {
        return (orig[0], false);
    }
    if is_in_work_gamut(oklab, [target_l, orig[1], orig[2]]) {
        return (target_l, false);
    }
    if !is_in_work_gamut(oklab, orig) {
        return (orig[0], true);
    }
    let mut best_l = orig[0];
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    let base = f64::from(orig[0]);
    let delta = f64::from(target_l) - base;
    for _ in 0..BISECT_STEPS {
        let mid = 0.5 * (lo + hi);
        let cand_l = (base + delta * mid) as f32;
        if is_in_work_gamut(oklab, [cand_l, orig[1], orig[2]]) {
            lo = mid;
            best_l = cand_l;
        } else {
            hi = mid;
        }
    }
    (best_l, true)
}
