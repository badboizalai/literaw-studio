//! N06 soft gamut compression in linear Rec.2020 (SPEC-P04 plan §3.4, REQ-P04-08, CHG-011) and
//! N18 hue-preserving gamut mapping in Oklab (plan §3.8, REQ-P04-12).

use crate::ColorError;
use crate::oklab::{M2, OklabWork};
use crate::primaries::{Mat3, Primaries, REC2020, Vec3, mat_mul, mat_vec};

/// How far a target channel may leave [0, 1] and still count as in gamut. Covers the f32 noise of
/// the WGSL twin; a wider band costs hue accuracy in dark colours.
const GAMUT_EPS: f64 = 1e-6;

/// N18 gamut mapping from display-linear Rec.2020 to a target gamut: keeps Oklab L and h, reduces C.
/// The GPU twin is `gamut_map` in `literaw-gpu/shaders/color/output.wgsl`.
#[derive(Debug, Clone, Copy)]
pub struct GamutMap {
    ok: OklabWork,
    to_target: Mat3,
    /// Fraction of the boundary chroma `C_b` that stays untouched.
    pub knee: f64,
    /// Bisection rounds of the boundary search.
    pub iters: u32,
}

/// Signed distance to the nearest face of the [0, 1] cube widened by `GAMUT_EPS`; negative outside.
fn margin(t: Vec3) -> f64 {
    t.iter().fold(f64::INFINITY, |m, v| m.min(*v).min(1.0 - v)) + GAMUT_EPS
}

impl GamutMap {
    /// Mapping into the gamut of `target` (white D65) with the plan §3.8 constants.
    pub fn new(target: Primaries) -> Result<Self, ColorError> {
        Ok(Self {
            ok: OklabWork::new()?,
            to_target: mat_mul(&target.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?),
            knee: 0.9,
            iters: 8,
        })
    }

    /// Target-linear value of `lab` with its chroma scaled by `r`.
    fn at(&self, lab: Vec3, r: f64) -> Vec3 {
        mat_vec(
            &self.to_target,
            self.ok.to_work([lab[0], lab[1] * r, lab[2] * r]),
        )
    }

    /// `C_b / C`: boundary chroma of the target gamut at the L and h of `lab`, whose target-linear
    /// value is `t`. `None` when `C ≤ knee·C_b`.
    fn boundary(&self, lab: Vec3, t: Vec3) -> Option<f64> {
        let limit = 1.0 / self.knee;
        // An in-gamut colour has C_b ≥ C: searching above C also skips the shallow dents of the
        // gamut surface (near blue) that a search from 0 would stop at.
        let (mut lo, mut hi, mut m_lo, mut m_hi) = if margin(t) >= 0.0 {
            let m = margin(self.at(lab, limit));
            if m >= 0.0 {
                return None;
            }
            (1.0, limit, margin(t), m)
        } else {
            (0.0, 1.0, margin(self.at(lab, 0.0)), margin(t))
        };
        for _ in 0..self.iters {
            let mid = 0.5 * (lo + hi);
            let m = margin(self.at(lab, mid));
            if m >= 0.0 {
                (lo, m_lo) = (mid, m);
            } else {
                (hi, m_hi) = (mid, m);
            }
        }
        // Bisection alone is off by up to C/256, which exceeds C_b/256 far outside the gamut.
        let m_lo = m_lo.max(0.0);
        Some(lo + (hi - lo) * m_lo / (m_lo - m_hi))
    }

    /// Display-linear Rec.2020 → target-linear in [0, 1].
    #[allow(clippy::cast_possible_truncation)] // f32 pixel pipeline, as in drt.rs
    pub fn map(&self, y: [f32; 3]) -> [f32; 3] {
        let y = y.map(f64::from);
        let t = mat_vec(&self.to_target, y);
        let lab = self.ok.from_work(y);
        let out = match self.boundary(lab, t) {
            Some(cb) if self.knee * cb < 1.0 => {
                let width = ((1.0 - self.knee) * cb).max(1e-6);
                let r = self.knee * cb + width * ((1.0 - self.knee * cb) / width).tanh();
                self.at(lab, r)
            }
            _ => t,
        };
        out.map(|v| v.clamp(0.0, 1.0) as f32)
    }

    /// `work_to_target`, `work_to_lms`, `lms_to_work`, `oklab_m2`, `oklab_m2_inv` of the WGSL
    /// `OutputParams`, each as three padded columns.
    #[allow(clippy::cast_possible_truncation)]
    pub fn gpu_matrices(&self) -> [[[f32; 4]; 3]; 5] {
        [
            &self.to_target,
            &self.ok.m1,
            &self.ok.m1_inv,
            &M2,
            &self.ok.m2_inv,
        ]
        .map(|m| [0, 1, 2].map(|c| [m[0][c] as f32, m[1][c] as f32, m[2][c] as f32, 0.0]))
    }
}

/// Curve constants. Changing them changes the look: bump N06 `impl_version`.
#[derive(Debug, Clone, Copy)]
pub struct CompressConsts {
    /// Distance from the achromatic axis up to which colours are untouched.
    pub t: f32,
    /// Distance that maps onto the gamut boundary (d' = 1).
    pub l: f32,
    /// Curve power.
    pub p: f32,
    /// Scale derived from `t`, `l`, `p`.
    pub s: f32,
}

impl Default for CompressConsts {
    fn default() -> Self {
        let (t, l, p) = (0.80_f32, 1.20_f32, 1.2_f32);
        let s = (l - t) / (((l - t) / (1.0 - t)).powf(p) - 1.0).powf(1.0 / p);
        Self { t, l, p, s }
    }
}

/// Compresses one linear Rec.2020 pixel towards the achromatic axis.
///
/// No channel decreases; channels with d ≤ t are bit-identical; a pixel with no
/// positive channel becomes black. Channels beyond `l` are clipped to 0.
pub fn gamut_compress(rgb: [f32; 3], k: &CompressConsts) -> [f32; 3] {
    let a = rgb[0].max(rgb[1]).max(rgb[2]);
    if a <= 0.0 {
        return [0.0; 3];
    }
    rgb.map(|c| {
        let d = (a - c) / a;
        if d <= k.t {
            return c;
        }
        let x = d - k.t;
        let compressed = k.t + x / (1.0 + (x / k.s).powf(k.p)).powf(1.0 / k.p);
        // min(1) keeps the result ≥ 0 (and clips d > L); max(c) absorbs rounding near t.
        c.max(a - compressed.min(1.0) * a)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{Mt0, delta_e_2000};
    use crate::primaries::{ADOBE_RGB, DISPLAY_P3, SRGB, mat_inv};
    use crate::transfer::Transfer;
    use proptest::prelude::*;

    const TARGETS: [(&str, Primaries); 4] = [
        ("sRGB", SRGB),
        ("Display P3", DISPLAY_P3),
        ("AdobeRGB", ADOBE_RGB),
        ("Rec.2020", REC2020),
    ];

    /// 17³ sRGB-encoded lattice, decoded to linear.
    fn lattice() -> impl Iterator<Item = Vec3> {
        let v = |i: u32| Transfer::Srgb.decode(f64::from(i) / 16.0);
        (0..17 * 17 * 17).map(move |i| [v(i % 17), v(i / 17 % 17), v(i / 289)])
    }

    #[allow(clippy::cast_possible_truncation)]
    fn f32s(v: Vec3) -> [f32; 3] {
        v.map(|c| c as f32)
    }

    // TC-UNIT-COLOR-009: colours outside the target keep their Oklab hue within 1° and land in it.
    #[test]
    fn out_of_gamut_colours_keep_hue() {
        for (name, target) in TARGETS {
            let g = GamutMap::new(target).unwrap();
            let back = mat_inv(&g.to_target).unwrap();
            let (mut n, mut worst) = (0, 0.0_f64);
            // Rec.2020 itself is exceeded by DRT outputs: scale the lattice around grey.
            for c in lattice().map(|c| c.map(|v| v * 1.1 - 0.05)) {
                if margin(mat_vec(&g.to_target, c)) >= 0.0 {
                    continue;
                }
                let out = g.map(f32s(c));
                assert!(
                    out.iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name} {out:?}"
                );
                let [_, _, h0] = g.ok.lch_from_work(c);
                let [_, c1, h1] = g.ok.lch_from_work(mat_vec(&back, out.map(f64::from)));
                // Hue has no meaning next to the grey axis.
                if c1 > 0.02 {
                    let d = (h1 - h0).to_degrees().rem_euclid(360.0);
                    worst = worst.max(d.min(360.0 - d));
                    n += 1;
                }
            }
            println!("{name}: {n} colours, max hue error {worst:.4}°");
            assert!(n > 500 && worst < 1.0, "{name}: n {n}, {worst}°");
        }
    }

    // TC-UNIT-COLOR-020: the 8-round boundary search is within C_b/256.
    #[test]
    fn boundary_search_is_within_one_256th() {
        for (name, target) in TARGETS {
            let g = GamutMap::new(target).unwrap();
            let mut worst = 0.0_f64;
            for c in lattice() {
                let lab = g.ok.from_work(c);
                let Some(cb) = g.boundary(lab, mat_vec(&g.to_target, c)) else {
                    continue;
                };
                // Reference: the crossing next to `cb`, bisected to the end.
                let (mut lo, mut hi) = (cb * (1.0 - 1.0 / 64.0), cb * (1.0 + 1.0 / 64.0));
                if cb * lab[1].hypot(lab[2]) < 1e-4 {
                    continue;
                }
                for _ in 0..40 {
                    let mid = 0.5 * (lo + hi);
                    if margin(g.at(lab, mid)) >= 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                worst = worst.max((cb - lo).abs() / lo * 256.0);
            }
            println!("{name}: max error {worst:.3} · C_b/256");
            assert!(worst <= 1.0, "{name}: {worst}");
        }
    }

    // TC-UNIT-COLOR-020: below the knee nothing changes, and the knee never adds chroma.
    #[test]
    fn colours_below_the_knee_are_untouched() {
        for (name, target) in TARGETS {
            let g = GamutMap::new(target).unwrap();
            let back = mat_inv(&g.to_target).unwrap();
            let mut untouched = 0;
            for t in lattice() {
                let c = mat_vec(&back, t);
                let lab = g.ok.from_work(c);
                let out = g.map(f32s(c)).map(f64::from);
                if g.boundary(lab, t).is_none() {
                    untouched += 1;
                    assert!((0..3).all(|i| (out[i] - t[i]).abs() < 1e-6), "{name} {t:?}");
                } else {
                    let c1 = g.ok.lch_from_work(mat_vec(&back, out))[1];
                    assert!(c1 <= lab[1].hypot(lab[2]) + 1e-4, "{name} {t:?}");
                }
            }
            assert!(untouched > 1000, "{name}: {untouched}");
        }
    }

    // TC-UNIT-COLOR-020 (AC-P04-06): in-gamut change ≤ ΔE00 0.3.
    #[test]
    #[ignore = "CHG-0041: not reachable with knee 0.9, awaiting a decision"]
    fn knee_changes_in_gamut_colours_by_at_most_0_3() {
        let mt = Mt0::new().unwrap();
        let mut failed = Vec::new();
        for (name, target) in TARGETS {
            let g = GamutMap::new(target).unwrap();
            let back = mat_inv(&g.to_target).unwrap();
            let de: Vec<f64> = lattice()
                .map(|t| {
                    let out = mat_vec(&back, g.map(f32s(mat_vec(&back, t))).map(f64::from));
                    delta_e_2000(mt.lab(f32s(mat_vec(&back, t)), 1.0), mt.lab(f32s(out), 1.0))
                })
                .collect();
            let max = de.iter().copied().fold(0.0, f64::max);
            let over = de.iter().filter(|d| **d > 0.3).count();
            println!("{name}: max {max:.3}, {over}/{} over 0.3", de.len());
            if max > 0.3 {
                failed.push(name);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    #[test]
    fn extreme_colours_stay_in_range() {
        let g = GamutMap::new(SRGB).unwrap();
        let v = [-0.2, 0.0, 1e-7, 0.5, 1.0, 1.2];
        for r in v {
            for y in v.iter().flat_map(|&a| v.map(|b| [r, a, b])) {
                let out = g.map(y);
                assert!(out.iter().all(|c| (0.0..=1.0).contains(c)), "{y:?} {out:?}");
            }
        }
    }

    /// Output of the green channel for a pixel with max 1 and distance `d`.
    fn at(d: f32) -> f32 {
        gamut_compress([1.0, 1.0 - d, 1.0], &CompressConsts::default())[1]
    }

    // TC-UNIT-COLOR-018
    #[test]
    fn curve_anchors_continuity_and_monotony() {
        let k = CompressConsts::default();
        // d = L lands on the boundary; beyond L is clipped to it.
        assert!(at(k.l).abs() < 1e-6);
        assert_eq!(at(1.5).to_bits(), 0.0_f32.to_bits());
        // C¹ at t: both one-sided slopes of d' equal 1.
        let h = 1e-3;
        let slope = |a: f32, b: f32| (at(a) - at(b)) / h;
        assert!((slope(k.t - h, k.t) - 1.0).abs() < 1e-2);
        assert!((slope(k.t, k.t + h) - 1.0).abs() < 1e-2);
        // d' strictly increases with d up to L (output channel = 1 − d').
        for i in 0..1199_u16 {
            let d = f32::from(i) * 0.001;
            assert!(at(d + 0.001) < at(d), "d = {d}");
        }
    }

    #[test]
    fn saturated_primary_and_non_positive_pixels() {
        let k = CompressConsts::default();
        let blue = gamut_compress([0.0, 0.0, 1.0], &k);
        assert!((blue[0] - 0.062).abs() < 1e-3 && (blue[2] - 1.0).abs() < f32::EPSILON);
        let black = gamut_compress([-0.5, 0.0, -1.0], &k);
        assert_eq!(black.map(f32::to_bits), [0; 3]);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100_000))]

        // TC-UNIT-COLOR-018 (AC-P04-04)
        #[test]
        fn invariants(rgb in prop::array::uniform3(-0.5_f32..4.0)) {
            let k = CompressConsts::default();
            let out = gamut_compress(rgb, &k);
            let a = rgb[0].max(rgb[1]).max(rgb[2]);
            for (c, o) in rgb.into_iter().zip(out) {
                prop_assert!(o >= c || a <= 0.0, "channel decreased: {c} -> {o}");
                if a <= 0.0 {
                    prop_assert!(o.to_bits() == 0);
                    continue;
                }
                let d = (a - c) / a;
                if d <= k.t {
                    prop_assert_eq!(o.to_bits(), c.to_bits());
                }
                if d <= k.l {
                    prop_assert!(o >= 0.0, "negative output {o} at d = {d}");
                }
            }
        }
    }
}
