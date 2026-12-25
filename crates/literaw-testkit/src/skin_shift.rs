//! Đo độ lệch tông da theo mục tiêu DEC-037(1) (SPEC-P07 plan §2.12, BR-013).
//!
//! Dùng cho kiểm thử golden da (`TC-GOLD-HSL-001`) và guardrail da (`SPEC-R06`).

use literaw_color::ColorError;
use literaw_color::measure::{Mt0, image_stats};
use thiserror::Error;

/// Ranh giới mục tiêu đánh giá da DEC-037(1) trong CIELAB D50:
/// góc sắc `h_ab ∈ [42°, 55°]` và độ bão hòa `C* ∈ [18, 28]`.
pub const DEC037_HUE_MIN_DEG: f64 = 42.0;
pub const DEC037_HUE_MAX_DEG: f64 = 55.0;
pub const DEC037_CHROMA_MIN: f64 = 18.0;
pub const DEC037_CHROMA_MAX: f64 = 28.0;

/// Kết quả đo độ lệch tông da giữa ảnh `before` và `after` (contracts `hsl_types.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinShift {
    /// Độ lệch góc sắc `h_ab` trung bình tuyệt đối (độ) trên các pixel da được chọn.
    pub d_hue_deg: f32,
    /// Độ lệch độ bão hòa `C*` trung bình tuyệt đối trên các pixel da được chọn.
    pub d_chroma: f32,
    /// Phân vị thứ 95 (nearest-rank) của ΔE2000 trên các pixel da được chọn.
    pub de00_p95: f32,
    /// Số pixel da đã đo.
    pub pixels: u32,
}

#[derive(Debug, Error, PartialEq)]
pub enum SkinShiftError {
    #[error("kích thước ảnh không khớp: before {before} px, after {after} px")]
    Size { before: usize, after: usize },
    #[error("kích thước mask không khớp: mask {mask} px, ảnh {image} px")]
    MaskSize { mask: usize, image: usize },
    #[error("lỗi biến đổi không gian màu: {0}")]
    Color(#[from] ColorError),
}

/// Kiểm tra một điểm CIELAB D50 `[L*, a*, b*]` có thuộc mục tiêu da DEC-037(1) không.
#[must_use]
pub fn is_dec037_skin(lab: [f64; 3]) -> bool {
    // Biên đóng: sin/cos/atan2/hypot làm tròn khác nhau giữa các libm.
    const EPS: f64 = 1e-9;
    if !lab.iter().all(|v| v.is_finite()) {
        return false;
    }
    let chroma = lab[1].hypot(lab[2]);
    let hue = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
    (DEC037_HUE_MIN_DEG - EPS..=DEC037_HUE_MAX_DEG + EPS).contains(&hue)
        && (DEC037_CHROMA_MIN - EPS..=DEC037_CHROMA_MAX + EPS).contains(&chroma)
}

/// Khoảng cách góc nhỏ nhất trên vòng tròn `[0°, 180°]`.
fn circular_hue_diff_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    let ha = a[2].atan2(a[1]).to_degrees();
    let hb = b[2].atan2(b[1]).to_degrees();
    ((hb - ha + 540.0).rem_euclid(360.0) - 180.0).abs()
}

/// Đo độ lệch tông da trên hai bộ đệm CIELAB D50 `[L*, a*, b*]`.
///
/// Khi `skin_mask` là `Some`, đo trên các pixel có `mask[i] == true`; ngược lại tự lọc theo
/// mục tiêu DEC-037(1) trên `before_lab`.
///
/// # Errors
/// Trả về [`SkinShiftError::Size`] hoặc [`SkinShiftError::MaskSize`] khi kích thước không khớp.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn skin_shift_lab(
    before_lab: &[[f64; 3]],
    after_lab: &[[f64; 3]],
    skin_mask: Option<&[bool]>,
) -> Result<SkinShift, SkinShiftError> {
    if before_lab.len() != after_lab.len() {
        return Err(SkinShiftError::Size {
            before: before_lab.len(),
            after: after_lab.len(),
        });
    }
    if let Some(mask) = skin_mask
        && mask.len() != before_lab.len()
    {
        return Err(SkinShiftError::MaskSize {
            mask: mask.len(),
            image: before_lab.len(),
        });
    }

    let selected: Vec<bool> = match skin_mask {
        Some(mask) => mask.to_vec(),
        None => before_lab.iter().map(|&lab| is_dec037_skin(lab)).collect(),
    };

    let mut hue_sum = 0.0_f64;
    let mut chroma_sum = 0.0_f64;
    let mut count = 0_usize;
    for ((&b, &a), &keep) in before_lab.iter().zip(after_lab).zip(&selected) {
        if !keep {
            continue;
        }
        let cb = b[1].hypot(b[2]);
        let ca = a[1].hypot(a[2]);
        hue_sum += circular_hue_diff_deg(b, a);
        chroma_sum += (ca - cb).abs();
        count += 1;
    }

    if count == 0 {
        return Ok(SkinShift {
            d_hue_deg: 0.0,
            d_chroma: 0.0,
            de00_p95: 0.0,
            pixels: 0,
        });
    }

    let stats = image_stats(before_lab, after_lab, Some(&selected));
    Ok(SkinShift {
        d_hue_deg: (hue_sum / count as f64) as f32,
        d_chroma: (chroma_sum / count as f64) as f32,
        de00_p95: stats.p95 as f32,
        pixels: u32::try_from(count).unwrap_or(u32::MAX),
    })
}

/// Đo độ lệch tông da giữa hai ảnh working linear Rec.2020 (chuyển sang CIELAB D50 qua MT-1).
///
/// Khi `skin_mask` là `Some`, đo trên các pixel có `mask[i] == true`; ngược lại tự lọc theo
/// mục tiêu DEC-037(1) (`h_ab ∈ [42°, 55°]`, `C* ∈ [18, 28]`) trên `before`.
///
/// # Errors
/// Trả về lỗi khi kích thước không khớp hoặc không khởi tạo được ma trận MT-1.
pub fn skin_shift(
    before: &[[f32; 3]],
    after: &[[f32; 3]],
    skin_mask: Option<&[bool]>,
) -> Result<SkinShift, SkinShiftError> {
    if before.len() != after.len() {
        return Err(SkinShiftError::Size {
            before: before.len(),
            after: after.len(),
        });
    }
    if let Some(mask) = skin_mask
        && mask.len() != before.len()
    {
        return Err(SkinShiftError::MaskSize {
            mask: mask.len(),
            image: before.len(),
        });
    }

    let mt = Mt0::new()?;
    let before_lab: Vec<[f64; 3]> = before.iter().map(|&p| mt.mt1(p)).collect();
    let after_lab: Vec<[f64; 3]> = after.iter().map(|&p| mt.mt1(p)).collect();
    skin_shift_lab(&before_lab, &after_lab, skin_mask)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn lab_from_lch(l: f64, c: f64, h_deg: f64) -> [f64; 3] {
        let (s, co) = h_deg.to_radians().sin_cos();
        [l, c * co, c * s]
    }

    #[test]
    fn dec037_filter_accepts_skin_and_rejects_outside() {
        assert!(is_dec037_skin(lab_from_lch(65.0, 23.0, 48.0)));
        assert!(is_dec037_skin(lab_from_lch(50.0, 18.0, 42.0)));
        assert!(is_dec037_skin(lab_from_lch(80.0, 28.0, 55.0)));

        assert!(!is_dec037_skin(lab_from_lch(65.0, 23.0, 41.9)));
        assert!(!is_dec037_skin(lab_from_lch(65.0, 23.0, 55.1)));
        assert!(!is_dec037_skin(lab_from_lch(65.0, 17.9, 48.0)));
        assert!(!is_dec037_skin(lab_from_lch(65.0, 28.1, 48.0)));
        assert!(!is_dec037_skin([f64::NAN, 15.0, 17.0]));
    }

    #[test]
    fn skin_shift_lab_measures_exact_hue_and_chroma_deltas() {
        let before = [
            lab_from_lch(65.0, 22.0, 48.0),  // trong DEC-037(1)
            lab_from_lch(70.0, 25.0, 50.0),  // trong DEC-037(1)
            lab_from_lch(60.0, 40.0, 140.0), // nền lục — bị loại
        ];
        let after = [
            lab_from_lch(65.0, 19.0, 53.0),  // Δh = 5°, ΔC = 3
            lab_from_lch(70.0, 24.0, 47.0),  // Δh = 3°, ΔC = 1
            lab_from_lch(60.0, 10.0, 200.0), // nền đổi mạnh nhưng không tính
        ];

        let s = skin_shift_lab(&before, &after, None).expect("skin_shift_lab");
        assert_eq!(s.pixels, 2);
        assert!((s.d_hue_deg - 4.0).abs() < 1e-4, "{s:?}");
        assert!((s.d_chroma - 2.0).abs() < 1e-4, "{s:?}");
        assert!(s.de00_p95 > 1.0, "{s:?}");
    }

    #[test]
    fn skin_shift_lab_respects_explicit_mask_and_empty_selection() {
        let before = [
            lab_from_lch(65.0, 22.0, 48.0),
            lab_from_lch(60.0, 35.0, 220.0),
        ];
        let after = [
            lab_from_lch(65.0, 22.0, 48.0),
            lab_from_lch(60.0, 30.0, 226.0),
        ];

        let s = skin_shift_lab(&before, &after, Some(&[false, true])).expect("masked");
        assert_eq!(s.pixels, 1);
        assert!((s.d_hue_deg - 6.0).abs() < 1e-4, "{s:?}");
        assert!((s.d_chroma - 5.0).abs() < 1e-4, "{s:?}");

        let empty = skin_shift_lab(&before, &after, Some(&[false, false])).expect("empty");
        assert_eq!(
            empty,
            SkinShift {
                d_hue_deg: 0.0,
                d_chroma: 0.0,
                de00_p95: 0.0,
                pixels: 0,
            }
        );
    }

    #[test]
    fn skin_shift_rejects_mismatched_lengths() {
        let px = [[0.18_f32; 3]; 2];
        assert_eq!(
            skin_shift(&px, &px[..1], None),
            Err(SkinShiftError::Size {
                before: 2,
                after: 1
            })
        );
        assert_eq!(
            skin_shift(&px, &px, Some(&[true])),
            Err(SkinShiftError::MaskSize { mask: 1, image: 2 })
        );
    }
}
