//! SPEC-P06 T-P06-08 — Khóa Mega-Pass cho N09: `blake3(lut)` + `drt-v1.0` + `crv-v1.0` (plan §2.10, REQ-P06-10).

use literaw_color::drt::IMPL_VERSION as DRT_IMPL_VERSION;

use super::CURVE_CONSTS;
use super::CURVE_IMPL_VERSION;
use super::bake::CurveResolved;
use crate::params::Curve;

/// key_ext của N09 cho Mega-Pass; rỗng khi trung tính (không thêm gì vào khóa).
/// `shortcut: băm toàn bộ LUT 3×4096 mỗi lần tính khóa, nâng lên cache theo tham số nếu profiling cho thấy chậm`.
#[must_use]
pub fn key_ext(c: &Curve) -> Vec<u8> {
    let cur = CurveResolved::from_params(c, &CURVE_CONSTS);
    if cur.is_identity() {
        return Vec::new();
    }
    let mut h = blake3::Hasher::new();
    for v in cur.bake().iter() {
        h.update(&v.to_le_bytes());
    }
    // drt/crv được ghi vào khóa vì Π phụ thuộc DRT và đổi version có thể đổi kết quả dù LUT giữ nguyên.
    let mut ext = h.finalize().as_bytes().to_vec();
    ext.extend_from_slice(DRT_IMPL_VERSION.as_bytes());
    ext.extend_from_slice(CURVE_IMPL_VERSION.as_bytes());
    ext
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DevelopParams;

    fn curve_with_r(pts: Vec<[f32; 2]>) -> Curve {
        let mut c = DevelopParams::default().curve;
        c.r = pts;
        c
    }

    // TC-INT-CRV-001: A→B→A trúng cache (khóa A khôi phục đúng; B khác A).
    #[test]
    fn a_b_a_restores_same_key() {
        let a = curve_with_r(vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]]);
        let b = curve_with_r(vec![[0.0, 0.0], [0.5, 0.3], [1.0, 1.0]]);
        let ka = key_ext(&a);
        assert!(!ka.is_empty());
        assert_ne!(ka, key_ext(&b));
        assert_eq!(ka, key_ext(&a));
    }

    // TC-INT-CRV-001: đổi splits khi parametric = 0 ⇒ cùng khóa (LUT không đổi).
    #[test]
    fn splits_ignored_when_parametric_zero() {
        let mut a = curve_with_r(vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]]);
        let mut b = a.clone();
        a.parametric.splits = [0.2, 0.5, 0.8];
        b.parametric.splits = [0.1, 0.4, 0.9];
        assert_eq!(key_ext(&a), key_ext(&b));
    }

    // TC-INT-CRV-001: trung tính ⇒ không thêm gì vào khóa (REQ-P06-10).
    #[test]
    fn neutral_adds_nothing() {
        assert!(key_ext(&DevelopParams::default().curve).is_empty());
    }
}
