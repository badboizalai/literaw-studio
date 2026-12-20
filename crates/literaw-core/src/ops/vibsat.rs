//! Vibrance / Saturation trên OkLCh (SPEC-P05 REQ-P05-17b, plan §6); N11 (P07) gọi trước HSL.
use super::skin::{SkinBand, weight_oklch};
pub use crate::nodes::presence::{VIBSAT_CONSTS_V1, VibSatConsts};
use literaw_color::oklab::OklabWork;

/// Thứ tự vibrance → saturation trên rgb Rec.2020 tuyến tính; `L`, `h` giữ nguyên.
/// `vibrance`, `saturation` trong −100..100.
#[must_use]
#[allow(clippy::many_single_char_names, clippy::cast_possible_truncation)] // ký hiệu plan §6; f32 là đủ
pub fn apply(
    work: &OklabWork,
    rgb: [f32; 3],
    vibrance: i16,
    saturation: i16,
    k: &VibSatConsts,
    skin: &SkinBand,
) -> [f32; 3] {
    if vibrance == 0 && saturation == 0 {
        return rgb;
    }
    let [l, c, h] = work.lch_from_work(rgb.map(f64::from));
    let c32 = c as f32;
    let w = weight_oklch(l as f32, c32, h.to_degrees() as f32, skin);
    let v = f32::from(vibrance) / 100.0
        * (1.0 - (c32 / k.c_ref).min(1.0)).powf(k.vib_pow)
        * (1.0 - k.vib_skin_protect * w);
    let s = f32::from(saturation) / 100.0;
    let c1 = (c * f64::from((1.0 + v) * (1.0 + s))).max(0.0);
    work.work_from_lch([l, c1, h]).map(|x| x as f32)
}
