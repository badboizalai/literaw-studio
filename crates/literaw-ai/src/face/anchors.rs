//! Anchor SSD của BlazeFace short-range. Tham số lấy từ graph `face_detection_short_range.pbtxt`
//! của MediaPipe (Copyright The MediaPipe Authors, Apache-2.0, commit 79bd85e).
#![forbid(unsafe_code)]

use super::PointN;

const INPUT: u16 = 128;
/// (stride, số anchor mỗi ô): strides `[8, 16, 16, 16]`, 2 anchor/ô mỗi lớp, lớp cùng stride gộp lại.
const LAYERS: [(u16, usize); 2] = [(8, 2), (16, 6)];

/// 896 tâm anchor chuẩn hóa theo đầu vào 128², đúng thứ tự hàng của output model; w = h = 1.
#[must_use]
pub fn ssd_anchors_short_range() -> Vec<PointN> {
    let mut anchors = Vec::with_capacity(896);
    for (stride, per_cell) in LAYERS {
        let n = INPUT / stride;
        let center = |i: u16| (f32::from(i) + 0.5) / f32::from(n);
        for y in 0..n {
            for x in 0..n {
                let c = PointN {
                    x: center(x),
                    y: center(y),
                };
                anchors.extend(std::iter::repeat_n(c, per_cell));
            }
        }
    }
    anchors
}
