// @generated bởi tools/gen-landmark-regions — không sửa tay.
// Nguồn: MediaPipe (Apache-2.0, Copyright The MediaPipe Authors), commit 4cf89a70942ca3252e46ace7e4552f53be9bef2e.
//! Vùng landmark có tên trên 478 điểm Face Mesh; trái/phải theo chủ thể.

#[rustfmt::skip]
pub const FACE_OVAL: &[u16] = &[10, 109, 67, 103, 54, 21, 162, 127, 234, 93, 132, 58, 172, 136, 150, 149, 176, 148, 152, 377, 400, 378, 379, 365, 397, 288, 361, 323, 454, 356, 389, 251, 284, 332, 297, 338];

#[rustfmt::skip]
pub const EYE_LEFT: &[u16] = &[249, 263, 466, 388, 387, 386, 385, 384, 398, 362, 382, 381, 380, 374, 373, 390];

#[rustfmt::skip]
pub const EYE_RIGHT: &[u16] = &[7, 33, 246, 161, 160, 159, 158, 157, 173, 133, 155, 154, 153, 145, 144, 163];

#[rustfmt::skip]
pub const BROW_LEFT: &[u16] = &[300, 293, 334, 296, 336, 285, 295, 282, 283, 276];

#[rustfmt::skip]
pub const BROW_RIGHT: &[u16] = &[70, 63, 105, 66, 107, 55, 65, 52, 53, 46];

#[rustfmt::skip]
pub const LIPS_OUTER: &[u16] = &[0, 37, 39, 40, 185, 61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 409, 270, 269, 267];

#[rustfmt::skip]
pub const LIPS_INNER: &[u16] = &[13, 82, 81, 80, 191, 78, 95, 88, 178, 87, 14, 317, 402, 318, 324, 308, 415, 310, 311, 312];

#[rustfmt::skip]
pub const LIP_UPPER: &[u16] = &[61, 185, 40, 39, 37, 0, 267, 269, 270, 409, 291, 308, 415, 310, 311, 312, 13, 82, 81, 80, 191, 78];

#[rustfmt::skip]
pub const LIP_LOWER: &[u16] = &[61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 308, 324, 318, 402, 317, 14, 87, 178, 88, 95, 78];

#[rustfmt::skip]
pub const NOSE: &[u16] = &[48, 168, 278, 294, 327, 326, 2, 97, 98, 64];

#[rustfmt::skip]
pub const NOSTRIL_LEFT: &[u16] = &[250, 290, 305, 392, 309];

#[rustfmt::skip]
pub const NOSTRIL_RIGHT: &[u16] = &[20, 60, 75, 166, 79];

#[rustfmt::skip]
pub const SKIN_PATCH_LEFT: &[u16] = &[330, 280, 425];

#[rustfmt::skip]
pub const SKIN_PATCH_RIGHT: &[u16] = &[101, 50, 205];

#[rustfmt::skip]
pub const SKIN_PATCH_FOREHEAD: &[u16] = &[108, 151, 337, 9];

#[rustfmt::skip]
pub const POLYGONS: &[(&str, &[u16])] = &[("face_oval", FACE_OVAL), ("eye_left", EYE_LEFT), ("eye_right", EYE_RIGHT), ("brow_left", BROW_LEFT), ("brow_right", BROW_RIGHT), ("lips_outer", LIPS_OUTER), ("lips_inner", LIPS_INNER), ("lip_upper", LIP_UPPER), ("lip_lower", LIP_LOWER), ("nose", NOSE), ("nostril_left", NOSTRIL_LEFT), ("nostril_right", NOSTRIL_RIGHT), ("skin_patch_left", SKIN_PATCH_LEFT), ("skin_patch_right", SKIN_PATCH_RIGHT), ("skin_patch_forehead", SKIN_PATCH_FOREHEAD)];

#[rustfmt::skip]
pub const UNDER_EYE_LID_LEFT: &[u16] = &[362, 382, 381, 380, 374, 373, 390, 249, 263];

#[rustfmt::skip]
pub const IRIS_LEFT_CENTER: u16 = 473;

#[rustfmt::skip]
pub const IRIS_LEFT_RING: &[u16] = &[474, 475, 476, 477];

#[rustfmt::skip]
pub const CHEEK_LEFT: u16 = 454;

#[rustfmt::skip]
pub const EYE_CORNER_OUTER_LEFT: u16 = 263;

#[rustfmt::skip]
pub const UNDER_EYE_LID_RIGHT: &[u16] = &[33, 7, 163, 144, 145, 153, 154, 155, 133];

#[rustfmt::skip]
pub const IRIS_RIGHT_CENTER: u16 = 468;

#[rustfmt::skip]
pub const IRIS_RIGHT_RING: &[u16] = &[469, 470, 471, 472];

#[rustfmt::skip]
pub const CHEEK_RIGHT: u16 = 234;

#[rustfmt::skip]
pub const EYE_CORNER_OUTER_RIGHT: u16 = 33;

#[rustfmt::skip]
pub const NME34: &[(&str, u16)] = &[("eye_right_outer", 33), ("eye_right_inner", 133), ("eye_left_inner", 362), ("eye_left_outer", 263), ("lid_right_upper", 159), ("lid_right_lower", 145), ("lid_left_upper", 386), ("lid_left_lower", 374), ("iris_right", 468), ("iris_left", 473), ("brow_right_outer", 70), ("brow_right_mid", 105), ("brow_right_inner", 107), ("brow_left_outer", 300), ("brow_left_mid", 334), ("brow_left_inner", 336), ("mouth_corner_right", 61), ("mouth_corner_left", 291), ("lip_upper_outer_mid", 0), ("lip_upper_inner_mid", 13), ("lip_lower_inner_mid", 14), ("lip_lower_outer_mid", 17), ("nose_tip", 4), ("nose_ala_right", 48), ("nose_ala_left", 278), ("nasion", 168), ("subnasale", 2), ("chin", 152), ("cheek_right", 234), ("cheek_left", 454), ("jaw_right", 132), ("jaw_left", 361), ("jaw_low_right", 150), ("jaw_low_left", 379)];

#[rustfmt::skip]
pub const NME_EYE: &[u16] = &[33, 133, 362, 263, 159, 145, 386, 374];

#[rustfmt::skip]
pub const NME_LIPS: &[u16] = &[61, 291, 0, 13, 14, 17];

/// Dải dưới mắt (`under_eye_*`): mí dưới + chính nó dịch xuống 0,25·IOD theo trục "xuống" của mặt.
/// `points` là 478 landmark (pixel, y hướng xuống); `lid` là `UNDER_EYE_LID_*`.
#[must_use]
pub fn under_eye(points: &[[f32; 2]], lid: &[u16]) -> Vec<[f32; 2]> {
    let r = points[usize::from(IRIS_RIGHT_CENTER)];
    let l = points[usize::from(IRIS_LEFT_CENTER)];
    // vuông góc với đường hai mắt, độ dài = 0,25·IOD
    let down = [-(l[1] - r[1]) * 0.25, (l[0] - r[0]) * 0.25];
    let top = lid.iter().map(|&i| points[usize::from(i)]);
    let bottom = top.clone().rev().map(|p| [p[0] + down[0], p[1] + down[1]]);
    top.chain(bottom).collect()
}
