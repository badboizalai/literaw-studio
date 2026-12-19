//! SPEC-P05 T-P05-10 — Ánh xạ slider Tone vùng CPU (N08, plan §4.1, §4.3):
//! `log_lum`, `smoothstep`, `delta_hs`, `contrast_phi`, `pointwise`, `tone_gain`.
//!
//! Tham chiếu công thức: `specs/features/SPEC-P05-wb-exposure-tone-presence/plan.md` §4.1, §4.3
//! và `crates/literaw-gpu/shaders/tone/common.wgsl`.

use super::{GREY, ToneConsts, ToneResolved, Y_REC2020};

/// Sàn luminance tránh `log2(0)` (2⁻²⁰, plan §4.1 và `tone/common.wgsl`).
pub const LOG_LUM_FLOOR: f32 = 1.0 / 1_048_576.0;

/// Hermite smoothstep chuẩn (0 tại `a`, 1 tại `b`), khớp WGSL `smoothstep(a, b, x)`.
#[must_use]
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Log2 luminance tương đối so với xám 18,45% (`GREY`) theo hệ số Y Rec.2020 (plan §4.1).
#[must_use]
pub fn log_lum(rgb: [f32; 3]) -> f32 {
    let y = rgb[0] * Y_REC2020[0] + rgb[1] * Y_REC2020[1] + rgb[2] * Y_REC2020[2];
    (y.max(LOG_LUM_FLOOR) / GREY).log2()
}

/// Hàm `Φ(u)` của contrast (plan §4.3): tích phân của `1 − ss(lo, hi, ·)`, liên tục C¹ tại `lo` và `hi`.
#[must_use]
pub fn contrast_phi(u: f32, lo: f32, hi: f32) -> f32 {
    if u <= lo {
        return u;
    }
    let w = hi - lo;
    let t = ((u - lo) / w).min(1.0);
    let t3 = t * t * t;
    lo + w * (t - t3 + 0.5 * t3 * t)
}

/// Hệ số nhân tuyến tính `clamp(2^(l3 − l), 2^(−gain_clamp), 2^(+gain_clamp))` (plan §4.3).
#[must_use]
pub fn tone_gain(l: f32, l3: f32, k: &ToneConsts) -> f32 {
    let g = (l3 - l).clamp(-k.gain_clamp_log2, k.gain_clamp_log2);
    g.exp2()
}

/// Áp hệ số nhân đồng đều lên 3 kênh RGB tuyến tính (giữ tỉ lệ sắc độ).
#[must_use]
pub fn apply_gain(rgb: [f32; 3], gain: f32) -> [f32; 3] {
    [rgb[0] * gain, rgb[1] * gain, rgb[2] * gain]
}

impl ToneResolved {
    /// `Δ_hs(B) = A_h·w_h(B) + A_s·w_s(B)` — dùng chung cho cả guided và LLF (plan §4.3).
    #[must_use]
    pub fn delta_hs(&self, base: f32, k: &ToneConsts) -> f32 {
        self.a_h * smoothstep(k.w_h.0, k.w_h.1, base)
            + self.a_s * (1.0 - smoothstep(k.w_s.0, k.w_s.1, base))
    }

    /// Ánh xạ điểm `ℓ1 → ℓ3` (whites, blacks, contrast — plan §4.3).
    #[must_use]
    pub fn pointwise(&self, l1: f32, k: &ToneConsts) -> f32 {
        let l2 = l1
            + self.a_w * smoothstep(k.w_w.0, k.w_w.1, l1)
            + self.a_b * (1.0 - smoothstep(k.w_b.0, k.w_b.1, l1));
        let sgn = if l2 > 0.0 {
            1.0
        } else if l2 < 0.0 {
            -1.0
        } else {
            0.0
        };
        l2 + self.kappa * sgn * contrast_phi(l2.abs(), k.phi.0, k.phi.1)
    }

    /// Ánh xạ log-luminance đầy đủ `ℓ → ℓ3` với lớp nền `base`.
    #[must_use]
    pub fn map_log_lum(&self, l: f32, base: f32, k: &ToneConsts) -> f32 {
        let l1 = l + self.delta_hs(base, k);
        self.pointwise(l1, k)
    }

    /// Áp tone cho một pixel RGB tuyến tính với lớp nền `base` (identity trả nguyên bit).
    #[must_use]
    pub fn apply_rgb(&self, rgb: [f32; 3], base: f32, k: &ToneConsts) -> [f32; 3] {
        if self.is_identity() {
            return rgb;
        }
        let l = log_lum(rgb);
        let l3 = self.map_log_lum(l, base, k);
        let gain = tone_gain(l, l3, k);
        apply_gain(rgb, gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::tone::TONE_CONSTS_V1;
    use crate::params::Tone;
    use proptest::prelude::*;

    fn resolve(
        highlights: i16,
        shadows: i16,
        whites: i16,
        blacks: i16,
        contrast: i16,
    ) -> ToneResolved {
        ToneResolved::from_params(
            &Tone {
                highlights,
                shadows,
                whites,
                blacks,
                contrast,
                ..Tone::default()
            },
            &TONE_CONSTS_V1,
        )
    }

    // TC-UNIT-CURVE-014: contrast 0 = identity; mọi slider 0 = identity bit-identical
    #[test]
    fn tc_unit_curve_014_identity() {
        let id = resolve(0, 0, 0, 0, 0);
        assert!(id.is_identity());

        // Ramp log-luminance [-12, +10]
        for i in -120_i16..=100 {
            let l = f32::from(i) * 0.1;
            assert_eq!(id.delta_hs(l, &TONE_CONSTS_V1).to_bits(), 0.0_f32.to_bits());
            assert_eq!(id.pointwise(l, &TONE_CONSTS_V1).to_bits(), l.to_bits());
            assert_eq!(id.map_log_lum(l, l, &TONE_CONSTS_V1).to_bits(), l.to_bits());
            assert_eq!(
                tone_gain(l, l, &TONE_CONSTS_V1).to_bits(),
                1.0_f32.to_bits()
            );
        }

        // Pixel RGB (gồm 0, xám 18%, vùng sáng, âm nhỏ) phải giữ nguyên bit
        let samples = [
            [0.0_f32, 0.0, 0.0],
            [GREY, GREY, GREY],
            [0.4, 0.2, 0.05],
            [12.0, 8.5, 4.25],
            [-0.01, 0.1, 0.2],
        ];
        for rgb in samples {
            let out = id.apply_rgb(rgb, 0.0, &TONE_CONSTS_V1);
            for ch in 0..3 {
                assert_eq!(out[ch].to_bits(), rgb[ch].to_bits());
            }
        }
    }

    // TC-UNIT-CURVE-014: highlights = -100 không làm sáng hơn bất kỳ pixel nào
    #[test]
    fn tc_unit_curve_014_highlights_neg100_never_brightens() {
        let hl_min = resolve(-100, 0, 0, 0, 0);
        for i in -120_i16..=100 {
            let l = f32::from(i) * 0.1;
            let d = hl_min.delta_hs(l, &TONE_CONSTS_V1);
            assert!(d <= 0.0, "delta_hs({l}) = {d} > 0");
            let l3 = hl_min.map_log_lum(l, l, &TONE_CONSTS_V1);
            assert!(l3 <= l, "l3({l}) = {l3} > {l}");
            let g = tone_gain(l, l3, &TONE_CONSTS_V1);
            assert!(g <= 1.0, "gain({l}) = {g} > 1.0");
        }

        // Kiểm trực tiếp trên RGB vùng sáng (> xám)
        let bright = [2.0_f32, 1.5, 0.8];
        let base = log_lum(bright);
        let out = hl_min.apply_rgb(bright, base, &TONE_CONSTS_V1);
        for ch in 0..3 {
            assert!(out[ch] < bright[ch], "kênh {ch} không giảm ở vùng sáng");
        }
    }

    // TC-UNIT-COLOR-014: whites/blacks đơn điệu theo giá trị slider và theo độ sáng (không đảo thứ tự)
    #[test]
    fn tc_unit_color_014_whites_blacks_monotone() {
        let sliders: [i16; 9] = [-100, -75, -50, -25, 0, 25, 50, 75, 100];

        // Đơn điệu theo giá trị slider whites
        for i in -120_i16..=100 {
            let l = f32::from(i) * 0.1;
            let mut prev = f32::NEG_INFINITY;
            for &w in &sliders {
                let r = resolve(0, 0, w, 0, 0);
                let out = r.pointwise(l, &TONE_CONSTS_V1);
                assert!(
                    out >= prev,
                    "whites không đơn điệu tại l={l}, w={w}: {out} < {prev}"
                );
                prev = out;
            }
            // Vùng sáng thực sự (l > 2) phải tăng nghiêm ngặt từ -100 đến +100
            if l > 2.5 {
                let lo = resolve(0, 0, -100, 0, 0).pointwise(l, &TONE_CONSTS_V1);
                let hi = resolve(0, 0, 100, 0, 0).pointwise(l, &TONE_CONSTS_V1);
                assert!(hi > lo, "whites không tác động tại l={l}");
            }
        }

        // Đơn điệu theo giá trị slider blacks
        for i in -120_i16..=100 {
            let l = f32::from(i) * 0.1;
            let mut prev = f32::NEG_INFINITY;
            for &b in &sliders {
                let r = resolve(0, 0, 0, b, 0);
                let out = r.pointwise(l, &TONE_CONSTS_V1);
                assert!(
                    out >= prev,
                    "blacks không đơn điệu tại l={l}, b={b}: {out} < {prev}"
                );
                prev = out;
            }
            // Vùng tối thực sự (l < -3) phải tăng nghiêm ngặt từ -100 đến +100
            if l < -3.5 {
                let lo = resolve(0, 0, 0, -100, 0).pointwise(l, &TONE_CONSTS_V1);
                let hi = resolve(0, 0, 0, 100, 0).pointwise(l, &TONE_CONSTS_V1);
                assert!(hi > lo, "blacks không tác động tại l={l}");
            }
        }

        // Không đảo thứ tự độ sáng cho mọi cặp (w, b) cực biên
        for &w in &[-100, 0, 100] {
            for &b in &[-100, 0, 100] {
                let r = resolve(0, 0, w, b, 0);
                let mut prev = f32::NEG_INFINITY;
                for i in -120_i16..=100 {
                    let l = f32::from(i) * 0.1;
                    let out = r.pointwise(l, &TONE_CONSTS_V1);
                    assert!(
                        out > prev,
                        "đảo thứ tự tại w={w}, b={b}, l={l}: {out} <= {prev}"
                    );
                    prev = out;
                }
            }
        }
    }

    // TC-UNIT-TONE-002: lưới 5^5 trên ramp [-12, +10] EV — đơn điệu nghiêm ngặt, dốc >= 0.1
    #[test]
    fn tc_unit_tone_002_grid_5pow5_monotone_and_slope() {
        let levels: [i16; 5] = [-100, -50, 0, 50, 100];
        let step = 0.25_f32;
        let steps = 88_i16; // -12.0 .. +10.0 (22 / 0.25 = 88)

        for &h in &levels {
            for &s in &levels {
                for &w in &levels {
                    for &b in &levels {
                        for &c in &levels {
                            let r = resolve(h, s, w, b, c);
                            let mut prev_l = -12.0_f32;
                            let mut prev_y = r.map_log_lum(prev_l, prev_l, &TONE_CONSTS_V1);
                            for k in 1..=steps {
                                let l = -12.0 + f32::from(k) * step;
                                let y = r.map_log_lum(l, l, &TONE_CONSTS_V1);
                                let slope = (y - prev_y) / (l - prev_l);
                                assert!(
                                    y > prev_y && slope >= 0.1,
                                    "vi phạm dốc >= 0.1 tại ({h},{s},{w},{b},{c}) l={l}: slope={slope}"
                                );
                                prev_l = l;
                                prev_y = y;
                            }
                        }
                    }
                }
            }
        }
    }

    // TC-UNIT-TONE-002: từng slider riêng lẻ có độ dốc >= 0.4 trên [-12, +10] EV
    #[test]
    fn tc_unit_tone_002_single_slider_slope_ge_0_4() {
        let levels: [i16; 5] = [-100, -50, 0, 50, 100];
        let step = 0.05_f32;
        let steps = 440_i16; // 22 / 0.05 = 440

        let cases: Vec<(&str, ToneResolved)> = levels
            .iter()
            .flat_map(|&v| {
                [
                    ("highlights", resolve(v, 0, 0, 0, 0)),
                    ("shadows", resolve(0, v, 0, 0, 0)),
                    ("whites", resolve(0, 0, v, 0, 0)),
                    ("blacks", resolve(0, 0, 0, v, 0)),
                    ("contrast", resolve(0, 0, 0, 0, v)),
                ]
            })
            .collect();

        for (name, r) in cases {
            let mut prev_l = -12.0_f32;
            let mut prev_y = r.map_log_lum(prev_l, prev_l, &TONE_CONSTS_V1);
            for k in 1..=steps {
                let l = -12.0 + f32::from(k) * step;
                let y = r.map_log_lum(l, l, &TONE_CONSTS_V1);
                let slope = (y - prev_y) / (l - prev_l);
                assert!(
                    slope >= 0.4 - 1e-4,
                    "slider {name} vi phạm dốc >= 0.4 tại l={l}: slope={slope}"
                );
                prev_l = l;
                prev_y = y;
            }
        }
    }

    // TC-UNIT-TONE-002: Φ(u) liên tục C¹ tại u = 2 và u = 6
    #[test]
    fn tc_unit_tone_002_contrast_phi_c1() {
        let (lo, hi) = TONE_CONSTS_V1.phi;
        assert_eq!(lo.to_bits(), 2.0_f32.to_bits());
        assert_eq!(hi.to_bits(), 6.0_f32.to_bits());

        // Giá trị biên
        assert!((contrast_phi(0.0, lo, hi) - 0.0).abs() < 1e-6);
        assert!((contrast_phi(1.5, lo, hi) - 1.5).abs() < 1e-6);
        assert!((contrast_phi(2.0, lo, hi) - 2.0).abs() < 1e-6);
        assert!((contrast_phi(6.0, lo, hi) - 4.0).abs() < 1e-6);
        assert!((contrast_phi(10.0, lo, hi) - 4.0).abs() < 1e-6);

        // Liên tục giá trị + đạo hàm bậc nhất tại u = 2 (Φ'(2-) = Φ'(2+) = 1)
        let h = 1e-3_f32;
        let phi_2 = contrast_phi(2.0, lo, hi);
        let d2_left = (phi_2 - contrast_phi(2.0 - h, lo, hi)) / h;
        let d2_right = (contrast_phi(2.0 + h, lo, hi) - phi_2) / h;
        assert!((d2_left - 1.0).abs() < 1e-3, "Φ'(2-) = {d2_left}");
        assert!((d2_right - 1.0).abs() < 1e-3, "Φ'(2+) = {d2_right}");
        assert!((d2_left - d2_right).abs() < 1e-3);

        // Liên tục giá trị + đạo hàm bậc nhất tại u = 6 (Φ'(6-) = Φ'(6+) = 0)
        let phi_6 = contrast_phi(6.0, lo, hi);
        let d6_left = (phi_6 - contrast_phi(6.0 - h, lo, hi)) / h;
        let d6_right = (contrast_phi(6.0 + h, lo, hi) - phi_6) / h;
        assert!(d6_left.abs() < 1e-3, "Φ'(6-) = {d6_left}");
        assert!(d6_right.abs() < 1e-3, "Φ'(6+) = {d6_right}");
        assert!((d6_left - d6_right).abs() < 1e-3);
    }

    // TC-UNIT-TONE-002: Shadows +100: l = -4 => +>= 1.5 EV, l = +3 => <= 0.1 EV
    #[test]
    fn tc_unit_tone_002_shadows_pos100_response() {
        let sh = resolve(0, 100, 0, 0, 0);
        let d_dark = sh.map_log_lum(-4.0, -4.0, &TONE_CONSTS_V1) - (-4.0);
        assert!(
            d_dark >= 1.5,
            "S +100 tại l=-4 phải tăng >= 1.5 EV, thực tế {d_dark}"
        );

        let d_bright = (sh.map_log_lum(3.0, 3.0, &TONE_CONSTS_V1) - 3.0).abs();
        assert!(
            d_bright <= 0.1,
            "S +100 tại l=+3 phải đổi <= 0.1 EV, thực tế {d_bright}"
        );
    }

    // Kiểm tra log_lum, gain clamp và giữ chromaticity + 0 NaN trên stress input
    #[test]
    fn tc_unit_tone_002_log_lum_gain_and_stress() {
        // Xám 18.45% => l = 0 EV
        let l_grey = log_lum([GREY, GREY, GREY]);
        assert!(l_grey.abs() < 1e-6, "log_lum(GREY) = {l_grey}");

        // Nhân đôi tuyến tính => +1 EV
        let l_2x = log_lum([2.0 * GREY, 2.0 * GREY, 2.0 * GREY]);
        assert!((l_2x - 1.0).abs() < 1e-5, "log_lum(2*GREY) = {l_2x}");

        // Gain kẹp trong [2^-8, 2^8]
        let min_g = (-TONE_CONSTS_V1.gain_clamp_log2).exp2();
        let max_g = TONE_CONSTS_V1.gain_clamp_log2.exp2();
        assert_eq!(
            tone_gain(0.0, 20.0, &TONE_CONSTS_V1).to_bits(),
            max_g.to_bits()
        );
        assert_eq!(
            tone_gain(0.0, -20.0, &TONE_CONSTS_V1).to_bits(),
            min_g.to_bits()
        );

        // Giữ tỉ lệ sắc độ (R:G:B)
        let r = resolve(-60, 80, 30, -40, 25);
        let rgb = [0.6_f32, 0.3, 0.15];
        let base = log_lum(rgb);
        let out = r.apply_rgb(rgb, base, &TONE_CONSTS_V1);
        assert!((out[0] / out[1] - 2.0).abs() < 1e-5);
        assert!((out[1] / out[2] - 2.0).abs() < 1e-5);

        // Stress inputs: âm nhỏ, 0, 2^16 => không NaN/Inf
        for stress in [
            [-1e-3_f32, -1e-3, -1e-3],
            [0.0, 0.0, 0.0],
            [65536.0, 65536.0, 65536.0],
        ] {
            let l = log_lum(stress);
            assert!(l.is_finite());
            let out = r.apply_rgb(stress, l, &TONE_CONSTS_V1);
            assert!(out.iter().all(|v| v.is_finite()));
        }
    }

    // TC-UNIT-TONE-002: 10^4 tổ hợp ngẫu nhiên — đơn điệu nghiêm ngặt và độ dốc >= 0.1
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        #[test]
        fn tc_unit_tone_002_proptest_10k_monotone_and_slope(
            h in -100_i16..=100,
            s in -100_i16..=100,
            w in -100_i16..=100,
            b in -100_i16..=100,
            c in -100_i16..=100,
            l in -12.0_f32..9.9_f32,
        ) {
            let r = resolve(h, s, w, b, c);
            let dl = 0.05_f32;
            let y0 = r.map_log_lum(l, l, &TONE_CONSTS_V1);
            let y1 = r.map_log_lum(l + dl, l + dl, &TONE_CONSTS_V1);
            prop_assert!(y0.is_finite() && y1.is_finite());
            prop_assert!(y1 > y0, "không đơn điệu: y0={y0}, y1={y1}");
            let slope = (y1 - y0) / dl;
            prop_assert!(slope >= 0.1, "độ dốc {slope} < 0.1 tại ({h},{s},{w},{b},{c}) l={l}");
            let g = tone_gain(l, y0, &TONE_CONSTS_V1);
            prop_assert!(g.is_finite() && g >= (-TONE_CONSTS_V1.gain_clamp_log2).exp2() && g <= TONE_CONSTS_V1.gain_clamp_log2.exp2());
        }
    }
}
