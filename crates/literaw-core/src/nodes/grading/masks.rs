//! SPEC-P07 T-P07-06 — mặt nạ vùng sáng và hướng tint của Color grading (plan §2.7–§2.8).

use literaw_color::oklab::oklab_from_linear_srgb;
use literaw_color::transfer::Transfer;

/// Hằng số provisional của grading; đổi ⇒ tăng phiên bản (hiện `cg-v1.1`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradingConsts {
    pub kappa: f64,
    pub lum_ev: f64,
    pub tau_min: f64,
    pub tau_span: f64,
}

pub const GRADING_CONSTS: GradingConsts = GradingConsts {
    kappa: 0.15,
    lum_ev: 0.5,
    tau_min: 0.22,
    tau_span: 0.2,
};

/// `(m_shadows, m_mids, m_highlights)` theo `L_p`, Σ = 1 (REQ-P07-12).
#[must_use]
pub fn zone_masks(lp: f64, blending: i16, balance: i16, k: &GradingConsts) -> [f64; 3] {
    let pivot = 0.5 - 0.25 * f64::from(balance) / 100.0;
    let tau = k.tau_min + k.tau_span * f64::from(blending) / 100.0;
    let ramp = |c: f64| {
        let x = ((lp - (c - tau)) / (2.0 * tau)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let shadows = 1.0 - ramp(0.6 * pivot);
    let highlights = ramp(pivot + 0.4 * (1.0 - pivot));
    let mids = (1.0 - shadows - highlights).max(0.0);
    let sum = shadows + mids + highlights;
    [shadows / sum, mids / sum, highlights / sum]
}

/// Vector đơn vị Oklab (a, b) của màu sRGB HSV(hue, 1, 1) (REQ-P07-13).
#[must_use]
pub fn wheel_dir(hue_deg: f64) -> [f64; 2] {
    let h = hue_deg.rem_euclid(360.0) / 60.0;
    // HSV với S = V = 1: mỗi kênh là một hình thang lệch pha theo hue
    let channel = |n: f64| {
        let t = (n + h) % 6.0;
        Transfer::Srgb.decode(1.0 - t.min(4.0 - t).clamp(0.0, 1.0))
    };
    let [_, a, b] = oklab_from_linear_srgb([channel(5.0), channel(3.0), channel(1.0)]);
    let chroma = a.hypot(b);
    [a / chroma, b / chroma]
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // so bằng tuyệt đối là chủ đích: vùng phẳng cho đúng 0 và 1
mod tests {
    use super::*;
    use literaw_color::oklab::OklabWork;

    const K: &GradingConsts = &GRADING_CONSTS;

    // TC-UNIT-CURVE-013: Σ = 1, m ∈ [0, 1], |dm/dL_p| ≤ 1,5/(2τ) trên lưới 1e-4
    #[test]
    fn masks_partition_unity_with_bounded_slope() {
        for blending in [0, 50, 100] {
            let bound = 1.5 / (2.0 * (0.22 + 0.2 * f64::from(blending) / 100.0)) + 1e-3;
            for balance in [-100, 0, 100] {
                let mut prev = zone_masks(0.0, blending, balance, K);
                for i in 0..=10_000 {
                    let m = zone_masks(f64::from(i) * 1e-4, blending, balance, K);
                    let at = format!("B={blending} β={balance} i={i} {m:?}");
                    assert!((m.iter().sum::<f64>() - 1.0).abs() < 1e-5, "{at}");
                    for (now, before) in m.iter().zip(prev) {
                        assert!((0.0..=1.0).contains(now), "{at}");
                        assert!((now - before).abs() / 1e-4 <= bound, "{at}");
                    }
                    prev = m;
                }
            }
        }
    }

    // TC-UNIT-CURVE-013: giá trị mặc định (plan §2.7) và balance dịch biên mids/highlights
    #[test]
    fn balance_moves_zone_borders() {
        // τ = 0,32: ss(0,1875) = 0,09228515625 chia cho vùng kề (CHG-0048)
        let (near, far) = (0.907_714_843_75, 0.092_285_156_25);
        for (lp, want) in [
            (0.1, [near, far, 0.0]),
            (0.5, [far, 1.0 - 2.0 * far, far]),
            (0.9, [0.0, far, near]),
        ] {
            let got = zone_masks(lp, 50, 0, K);
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 1e-12, "{lp}: {got:?}");
            }
        }
        let border = |balance| {
            (0..=10_000)
                .map(|i| f64::from(i) * 1e-4)
                .find(|&lp| {
                    let [_, mids, high] = zone_masks(lp, 50, balance, K);
                    high > mids
                })
                .unwrap()
        };
        assert!(border(100) < border(0) && border(0) < border(-100));
    }

    fn angle_diff(a: [f64; 2], b: [f64; 2]) -> f64 {
        let d = (a[1].atan2(a[0]) - b[1].atan2(b[0])).to_degrees();
        (d + 180.0).rem_euclid(360.0) - 180.0
    }

    // TC-UNIT-CG-001: đơn vị; hue khớp giá trị Oklab công bố của sRGB đỏ/lục/lam và HSV 210°
    #[test]
    fn wheel_dir_follows_hsv_wheel() {
        // linear sRGB của HSV(210°) = (0, 0.5, 1)
        let azure = oklab_from_linear_srgb([0.0, 0.214_041_140_482, 1.0]);
        for (hue, want) in [
            (0.0, [0.224_863, 0.125_846]),
            (120.0, [-0.233_888, 0.179_498]),
            (240.0, [-0.032_457, -0.311_528]),
            (210.0, [azure[1], azure[2]]),
            (360.0, [0.224_863, 0.125_846]),
            (-120.0, [-0.032_457, -0.311_528]),
        ] {
            let d = wheel_dir(hue);
            assert!((d[0].hypot(d[1]) - 1.0).abs() < 1e-12, "{hue}");
            assert!(angle_diff(d, want).abs() < 0.01, "{hue}: {d:?}");
        }
    }

    // TC-UNIT-CG-001: tint L·κ·m_s·dir trên xám giữ hướng ± 0,5°, kể cả khi phơi sáng ×4
    #[test]
    fn tint_hue_is_exposure_invariant() {
        let ok = OklabWork::new().unwrap();
        let dir = wheel_dir(210.0);
        for lightness in [0.2_f64, 0.5, 0.8] {
            for exposure in [1.0, 4.0] {
                let grey = [lightness.powi(3) * exposure; 3];
                let [l, a, b] = ok.from_work(grey);
                let t = l * K.kappa * zone_masks(0.1, 50, 0, K)[0];
                let back = ok.from_work(ok.to_work([l, a + t * dir[0], b + t * dir[1]]));
                let delta = [back[1] - a, back[2] - b];
                assert!(
                    angle_diff(delta, dir).abs() <= 0.5,
                    "L={lightness} ×{exposure}"
                );
            }
        }
    }
}
