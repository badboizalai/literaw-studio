//! Giải mã output BlazeFace thành hộp + 6 keypoint (SPEC-M03 plan §2.3).
#![forbid(unsafe_code)]

/// Điểm chuẩn hóa 0..1, gốc trên-trái, y xuống.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointN {
    pub x: f32,
    pub y: f32,
}

/// Hộp chuẩn hóa; `(x, y)` là góc trên-trái.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectN {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Thứ tự MediaPipe, theo chủ thể: 0 mắt phải, 1 mắt trái, 2 đỉnh mũi, 3 giữa miệng, 4 tai phải,
/// 5 tai trái.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keypoints6(pub [PointN; 6]);

/// Cố ý không có `Debug`: hộp/keypoint của khuôn mặt không được lọt vào log (REQ-M03-11).
#[derive(Clone, Copy, PartialEq)]
pub struct Detection {
    pub bbox: RectN,
    pub score: f32,
    pub keypoints: Keypoints6,
}

/// Số giá trị hồi quy mỗi anchor: cx, cy, w, h + 6 keypoint × (x, y).
const COORDS: usize = 16;

fn sigmoid(logit: f32) -> f32 {
    1.0 / (1.0 + (-logit.clamp(-100.0, 100.0)).exp())
}

/// `reg` là `[anchors.len(), 16]` theo pixel đầu vào, `scores` là logit; kết quả chuẩn hóa theo
/// đầu vào `input`², giữ thứ tự anchor. Bỏ hàng có `score < thr`, w/h âm hoặc giá trị không hữu hạn.
#[must_use]
pub fn decode_blazeface(
    reg: &[f32],
    scores: &[f32],
    anchors: &[PointN],
    input: u32,
    thr: f32,
) -> Vec<Detection> {
    #[allow(clippy::cast_precision_loss)] // cạnh đầu vào model: 128 hoặc 192
    let size = input as f32;
    reg.chunks_exact(COORDS)
        .zip(scores)
        .zip(anchors)
        .filter_map(|((r, &logit), a)| {
            let score = sigmoid(logit);
            let valid = r.iter().all(|v| v.is_finite()) && r[2] >= 0.0 && r[3] >= 0.0;
            // `score >= thr` sai với NaN nên logit NaN cũng bị loại.
            if !(valid && score >= thr) {
                return None;
            }
            let point = |i: usize| PointN {
                x: r[i] / size + a.x,
                y: r[i + 1] / size + a.y,
            };
            let (center, w, h) = (point(0), r[2] / size, r[3] / size);
            Some(Detection {
                bbox: RectN {
                    x: center.x - w / 2.0,
                    y: center.y - h / 2.0,
                    w,
                    h,
                },
                score,
                keypoints: Keypoints6(std::array::from_fn(|k| point(4 + 2 * k))),
            })
        })
        .collect()
}
