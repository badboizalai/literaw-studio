//! Phơi sáng tự chuẩn hóa và mã hóa sRGB8 của ảnh phân tích (plan §2.2 bước 2–3).

use literaw_color::ColorError;
use literaw_color::primaries::{Mat3, REC2020, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;

use crate::nodes::tone::Y_REC2020;

const MID_GREY: f32 = 0.18;
const GAIN_RANGE: (f32, f32) = (0.25, 8.0);
/// Đầu vai nén highlight.
const KNEE: f64 = 0.9;

pub(super) fn luminance(rgb: [f32; 3]) -> f32 {
    rgb.iter().zip(Y_REC2020).map(|(c, k)| c * k).sum()
}

/// `clamp(0,18 / median, 0,25, 8)`; median sau khi bỏ 1% mẫu sáng nhất.
pub(super) fn auto_gain(mut luma: Vec<f32>) -> f32 {
    let mid = (luma.len() - luma.len() / 100) / 2;
    if mid >= luma.len() {
        return 1.0; // không có mẫu
    }
    let (_, &mut median, _) = luma.select_nth_unstable_by(mid, f32::total_cmp);
    (MID_GREY / median.max(f32::MIN_POSITIVE)).clamp(GAIN_RANGE.0, GAIN_RANGE.1)
}

/// Vai `0,9 + 0,1·t/(1+t)`, `t = (x − 0,9)/0,1`: liên tục tới đạo hàm bậc 1, tiệm cận 1.
fn shoulder(x: f64) -> f64 {
    if x <= KNEE {
        x
    } else {
        let t = (x - KNEE) / (1.0 - KNEE);
        1.0 - (1.0 - KNEE) / (1.0 + t)
    }
}

pub(super) struct Encoder {
    to_srgb: Mat3,
}

impl Encoder {
    pub(super) fn new() -> Result<Self, ColorError> {
        Ok(Self {
            to_srgb: mat_mul(&SRGB.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?),
        })
    }

    /// Linear Rec.2020 → sRGB8. Cắt gamut về [0, 1] có chủ đích: chỉ áp cho ảnh phân tích,
    /// không nằm trên đường ảnh người dùng (Hiến chương 4.3).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // đã kẹp [0, 255]; NaN → 0
    pub(super) fn srgb8(&self, rgb: [f32; 3], gain: f32) -> [u8; 3] {
        let v = rgb.map(|c| shoulder(f64::from(c) * f64::from(gain)));
        mat_vec(&self.to_srgb, v)
            .map(|c| (Transfer::Srgb.encode(c.clamp(0.0, 1.0)) * 255.0).round() as u8)
    }
}
