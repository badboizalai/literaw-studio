//! SPEC-P07 T-P07-12 — Amount (REQ-P07-16): lerp số và `lerp_wheel` (vector cực) cho bánh xe Color grading.
use crate::params::Wheel;

/// Lerp số theo Amount (%): `round(v0 + t·(v1 − v0))`, t = amount/100, kẹp vào [min, max].
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "clamped to [min, max] ⊂ i16 first"
)]
pub fn lerp_num(v0: i16, v1: i16, amount: i32, min: i16, max: i16) -> i16 {
    let t = f64::from(amount) / 100.0;
    let v = f64::from(v0) + t * (f64::from(v1) - f64::from(v0));
    v.round().clamp(f64::from(min), f64::from(max)) as i16
}

/// Lerp bánh xe theo Amount (%) trên vector cực; trả về `(h độ, s, l)` chưa làm tròn.
#[must_use]
pub fn lerp_wheel(w0: &Wheel, w1: &Wheel, amount: i32) -> (f64, f64, f64) {
    let t = f64::from(amount) / 100.0;
    let polar = |w: &Wheel| {
        let r = f64::from(w.h).to_radians();
        [f64::from(w.s) * r.cos(), f64::from(w.s) * r.sin()]
    };
    let (p0, p1) = (polar(w0), polar(w1));
    let px = p0[0] + t * (p1[0] - p0[0]);
    let py = p0[1] + t * (p1[1] - p0[1]);
    let norm = px.hypot(py);
    let s = norm.clamp(0.0, 100.0);
    // Dưới 0,5 đơn vị thì hướng không còn ý nghĩa: giữ h của đích.
    let h = if norm < 0.5 {
        f64::from(w1.h)
    } else {
        py.atan2(px).to_degrees().rem_euclid(360.0)
    };
    let l = (f64::from(w0.l) + t * (f64::from(w1.l) - f64::from(w0.l))).clamp(-100.0, 100.0);
    (h, s, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-HSL-005: Amount 50/200 cho số (Cam S 0 → −15).
    #[test]
    fn tc_unit_hsl_005_number_amount() {
        assert_eq!(lerp_num(0, -15, 50, -100, 100), -8);
        assert_eq!(lerp_num(0, -15, 200, -100, 100), -30);
    }

    // TC-UNIT-HSL-005: wheel (30°,10)→(190°,8) ở 50 % ⇒ (77,8°; 1,85).
    #[test]
    fn tc_unit_hsl_005_wheel_midpoint() {
        let w0 = Wheel { h: 30, s: 10, l: 0 };
        let w1 = Wheel { h: 190, s: 8, l: 0 };
        let (h, s, _) = lerp_wheel(&w0, &w1, 50);
        assert!((h - 77.8).abs() <= 0.5, "h = {h}");
        assert!((s - 1.85).abs() <= 0.05, "s = {s}");
    }

    // TC-UNIT-HSL-005: mặc định → (190°, 8) ở 50 % ⇒ (190°, 4).
    #[test]
    fn tc_unit_hsl_005_wheel_from_neutral() {
        let w1 = Wheel { h: 190, s: 8, l: 0 };
        let (h, s, _) = lerp_wheel(&Wheel::default(), &w1, 50);
        assert!((h - 190.0).abs() <= 0.5, "h = {h}");
        assert!((s - 4.0).abs() <= 0.05, "s = {s}");
    }
}
