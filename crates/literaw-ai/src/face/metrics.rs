//! Thước đo, tư thế ước lượng và `face_id` của một khuôn mặt (SPEC-M03 REQ-M03-07, plan §2.4).
#![forbid(unsafe_code)]

use super::{
    AnalysisSpace, Detection, LANDMARK_COUNT, Point3N, PointN, RectN,
    regions::{
        CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, FACE_OVAL,
        IRIS_LEFT_CENTER, IRIS_RIGHT_CENTER,
    },
    roi::to_px,
};

/// Đỉnh mũi và cằm: `nose_tip`, `chin` của `regions::NME34` (test đối chiếu).
const NOSE_TIP: u16 = 4;
const CHIN: u16 = 152;

/// Hình học mặt chuẩn (`canonical_face_model.obj` của MediaPipe, Apache-2.0; test đối chiếu), cm.
/// Đỉnh mũi nhô khỏi đường hai gò má, tính theo nửa khoảng cách hai gò má.
const NOSE_DEPTH: f32 = 1.307_7;
/// (y, z) từ cằm lên đỉnh mũi và từ đỉnh mũi lên giữa hai khóe mắt ngoài.
const CHIN_NOSE: [f32; 2] = [8.940_2, 3.322_1];
const NOSE_EYE: [f32; 2] = [3.127_2, -4.413_2];

/// Mã vị trí của mặt trong một ảnh; **không** phải danh tính.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FaceId(pub u64);

fn hash(bytes: &[u8]) -> FaceId {
    let mut id = [0; 8];
    id.copy_from_slice(&blake3::hash(bytes).as_bytes()[..8]);
    FaceId(u64::from_le_bytes(id))
}

/// Tâm lượng tử 1/64 và bề rộng 1/32 khung O, nên cùng ảnh luôn cho cùng mã.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // tọa độ chuẩn hóa × 64
pub fn face_id_of(b: &RectN) -> FaceId {
    let cell = |v: f32, n: f32| ((v * n).round() as i32).to_le_bytes();
    let cells = [
        cell(b.x + b.w / 2.0, 64.0),
        cell(b.y + b.h / 2.0, 64.0),
        cell(b.w, 32.0),
    ];
    hash(cells.as_flattened())
}

impl FaceId {
    /// Mã khác `taken`: hai mặt nhỏ cạnh nhau trong ảnh nhóm có thể rơi vào cùng một ô.
    pub(super) fn distinct_from(mut self, taken: impl Fn(Self) -> bool) -> Self {
        while taken(self) {
            self = hash(&self.0.to_le_bytes());
        }
        self
    }
}

/// Ước lượng ±10°. Mặt quay pitch, rồi yaw, rồi roll, nên roll chính là góc đường mắt trên ảnh.
/// Cố ý không có `Debug` (REQ-M03-11).
#[derive(Clone, Copy, PartialEq)]
pub struct Pose {
    /// Dương = đầu nghiêng ngược chiều kim đồng hồ trên ảnh.
    pub roll_deg: f32,
    /// Dương = quay về bên phải của chủ thể (bên trái ảnh).
    pub yaw_deg: f32,
    /// Dương = ngửa lên.
    pub pitch_deg: f32,
}

/// Thước đo trên khung O ở độ phân giải ảnh gốc.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Metrics {
    pub iod_px: f32,
    pub face_w_px: f32,
    pub face_h_px: f32,
    pub pose: Pose,
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    let [x, y] = sub(a, b);
    x.hypot(y)
}

/// `eyes`: vectơ mắt phải → mắt trái trên ảnh.
fn roll_deg(eyes: [f32; 2]) -> f32 {
    (-eyes[1].atan2(eyes[0])).to_degrees()
}

/// Khi không có landmark: từ hộp và keypoint của detector, yaw = pitch = 0.
pub(super) fn from_detection(d: &Detection, space: &AnalysisSpace) -> Metrics {
    let [right, left] = [0, 1].map(|k| to_px(d.keypoints.0[k], space));
    let size = to_px(
        PointN {
            x: d.bbox.w,
            y: d.bbox.h,
        },
        space,
    );
    Metrics {
        iod_px: dist(left, right),
        face_w_px: size[0],
        face_h_px: size[1],
        pose: Pose {
            roll_deg: roll_deg(sub(left, right)),
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
    }
}

pub(super) fn from_landmarks(points: &[Point3N; LANDMARK_COUNT], space: &AnalysisSpace) -> Metrics {
    let at = |i: u16| to_px(points[usize::from(i)].xy(), space);
    let (nose, chin) = (at(NOSE_TIP), at(CHIN));
    let (cheek_l, cheek_r) = (at(CHEEK_LEFT), at(CHEEK_RIGHT));
    let (eye_l, eye_r) = (at(EYE_CORNER_OUTER_LEFT), at(EYE_CORNER_OUTER_RIGHT));
    let face_w_px = dist(cheek_l, cheek_r);

    // Plan §2.4: yaw từ chênh lệch mũi–gò má trái/phải. Chiếu lên đường hai gò má và chia cho độ
    // nhô thật của mũi thay cho asin(chênh/face_w): asin sai ≈ 20° khi quay 30°, quá mức ±10°.
    let across = sub(cheek_l, cheek_r);
    let turn = dot(sub(cheek_l, nose), across) - dot(sub(nose, cheek_r), across);
    let yaw = turn.atan2(NOSE_DEPTH * dot(across, across));

    // Pitch từ tỉ lệ (mũi–cằm)/(mắt–mũi) theo trục dọc của mặt, giải ngược phép chiếu mặt chuẩn.
    let eyes = sub(eye_l, eye_r);
    let up = [eyes[1], -eyes[0]];
    let mid = [
        f32::midpoint(eye_l[0], eye_r[0]),
        f32::midpoint(eye_l[1], eye_r[1]),
    ];
    let (lower, upper) = (dot(sub(nose, chin), up), dot(sub(mid, nose), up));
    let pitch = (NOSE_EYE[0] * lower - CHIN_NOSE[0] * upper)
        .atan2(CHIN_NOSE[1] * upper - NOSE_EYE[1] * lower);

    Metrics {
        iod_px: dist(at(IRIS_LEFT_CENTER), at(IRIS_RIGHT_CENTER)),
        face_w_px,
        // FACE_OVAL bắt đầu ở giữa trán.
        face_h_px: dist(at(FACE_OVAL[0]), chin),
        pose: Pose {
            roll_deg: roll_deg(eyes),
            yaw_deg: yaw.to_degrees(),
            pitch_deg: pitch.to_degrees(),
        },
    }
}
