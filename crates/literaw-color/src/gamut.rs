//! N06 soft gamut compression in linear Rec.2020 (SPEC-P04 plan §3.4, REQ-P04-08, CHG-011).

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
    use proptest::prelude::*;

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
