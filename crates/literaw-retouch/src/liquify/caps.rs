use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::fold::largest_lambda;
use super::{LiquifyFaceParams, LiquifyMetrics};

/// Absolute displacement and safety limits from the R05 contract.
pub mod abs_caps {
    pub const EYE_SIZE: f32 = 0.15;
    pub const EYE_DISTANCE_IOD: f32 = 0.03;
    /// Mỗi bên viền mặt, theo độ rộng tại τ = 0,5 và τ = 0,8.
    pub const FACE_WIDTH_W: f32 = 0.05;
    pub const JAW_VLINE_W: f32 = 0.05;
    /// Theo khoảng `subnasale` → `chin_tip`.
    pub const CHIN_LC: f32 = 0.09;
    pub const NOSE_WIDTH: f32 = 0.12;
    pub const NOSE_LENGTH: f32 = 0.06;
    pub const MOUTH_SIZE: f32 = 0.10;
    pub const SMILE_MW: f32 = 0.04;
    pub const ID_DRIFT_MAX: f32 = 0.05; // DEC-081
    pub const JACOBIAN_MIN: f32 = 0.25;
    pub const JACOBIAN_MAX: f32 = 4.0;
    pub const MANUAL_MAX_SHORT_EDGE: f32 = 0.15;
}
/// Trần tuyệt đối của số đo từng bộ phận, % (REQ-R05-04); áp cả cho tổ hợp slider.
const PART_CAPS: [(&str, f32); 9] = [
    ("eye_size", 15.0),
    ("eye_distance", 6.0),
    ("face_width", 10.0),
    ("jaw_vline", 10.0),
    ("chin", 9.0),
    ("nose_width", 12.0),
    ("nose_length", 6.0),
    ("mouth_size", 10.0),
    ("smile", 4.0),
];
/// Trần theo level cho nguồn tự động (DEC-080, DEC-081, spec §6.1): [disp_max_pct (IOD), eye_pct, id_drift].
pub const LEVEL_CAPS: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [2.0, 3.0, 0.015],
    [4.0, 5.0, 0.025],
    [5.0, 6.0, 0.035],
];

/// Optional limits for automatic sources (SPEC-R05 §6.1).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Caps {
    pub disp_max_pct: Option<f32>,
    pub eye_pct: Option<f32>,
    /// Khóa là tên slider (`jaw_vline`, `mouth_size`…).
    pub part_pct: Vec<(String, f32)>,
    pub id_drift: Option<f32>,
}

/// Slider trước và sau khi nhân λ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScaleResult {
    pub lambda: f32,
    pub before: LiquifyFaceParams,
    pub after: LiquifyFaceParams,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScaleError {
    #[error("unknown part in caps: {0}")]
    UnknownPart(String),
}

/// Hệ số λ ∈ [0, 1] lớn nhất để mọi số đo của mặt ≤ trần (REQ-R05-10, `liquify-models.md` §5).
///
/// Trần tuyệt đối từng bộ phận luôn áp cùng `caps`, vì hai slider có thể cộng dồn lên một bộ phận
/// (`mouth_size` và `smile`).
///
/// `measure` trả số đo của một bộ tham số sau bộ giữ hình học, gồm `lambda_eff`. Kết quả không còn
/// cần bộ giữ đó: λ ≤ `lambda_eff`.
///
/// # Errors
/// [`ScaleError::UnknownPart`] khi `caps.part_pct` có tên không phải slider, để trần không bị bỏ qua.
pub fn scale_to_caps(
    params: &LiquifyFaceParams,
    caps: &Caps,
    measure: impl Fn(&LiquifyFaceParams) -> LiquifyMetrics,
) -> Result<ScaleResult, ScaleError> {
    let full = measure(params);
    let guard = f64::from(full.lambda_eff);
    // Số đo đã bị bộ giữ nhân lambda_eff nên phải chia lại mới tuyến tính theo λ.
    let mut closed = guard;
    for (value, cap) in limits(&full, caps)? {
        if value > cap {
            closed = closed.min(guard * cap / value);
        }
    }
    let fits = |lambda: f64| {
        let m = measure(&scaled(params, lambda));
        m.lambda_eff >= 1.0
            && limits(&m, caps).is_ok_and(|l| l.iter().all(|&(value, cap)| value <= cap))
    };
    // Dạng đóng chỉ ước lượng trường TPS và bỏ qua bước cắt slider về 0.
    let (lo, hi) = if closed > 0.0 && closed < guard && fits(closed) {
        (closed, guard)
    } else {
        (0.0, closed)
    };
    let span = hi - lo;
    let lambda = lo + span * largest_lambda(|k| fits(lo + span * k));
    #[allow(clippy::cast_possible_truncation)] // contract trả f32
    Ok(ScaleResult {
        lambda: lambda as f32,
        before: *params,
        after: scaled(params, lambda),
    })
}

/// Cặp (|số đo|, trần) cho mọi trần được đặt và mọi trần tuyệt đối.
fn limits(m: &LiquifyMetrics, caps: &Caps) -> Result<Vec<(f64, f64)>, ScaleError> {
    let mut out: Vec<(f32, f32)> = [
        (m.disp_max_pct, caps.disp_max_pct),
        (m.eye_pct[2], caps.eye_pct),
        (m.id_drift, caps.id_drift),
    ]
    .into_iter()
    .filter_map(|(value, cap)| Some((value, cap?)))
    .collect();
    let parts = caps
        .part_pct
        .iter()
        .map(|(part, cap)| (part.as_str(), *cap));
    for (part, cap) in parts.chain(PART_CAPS) {
        let value = match part {
            "eye_size" => m.eye_pct[2],
            "eye_distance" => m.eye_distance_pct,
            "face_width" => m.face_width_pct,
            "jaw_vline" => m.jaw_pct,
            "chin" => m.chin_pct,
            "nose_width" => m.nose_width_pct,
            "nose_length" => m.nose_length_pct,
            "mouth_size" => m.mouth_pct,
            "smile" => m.smile_pct,
            _ => return Err(ScaleError::UnknownPart(part.to_owned())),
        };
        out.push((value, cap));
    }
    Ok(out
        .into_iter()
        .map(|(value, cap)| (f64::from(value.abs()), f64::from(cap.max(0.0))))
        .collect())
}

/// Nhân mọi slider với λ, làm tròn về 0.
fn scaled(p: &LiquifyFaceParams, lambda: f64) -> LiquifyFaceParams {
    #[allow(clippy::cast_possible_truncation)] // |λ·v| ≤ |v|, `as` cắt về 0
    let k = |v: i8| (lambda * f64::from(v)) as i8;
    LiquifyFaceParams {
        eye_size: k(p.eye_size),
        eye_distance: k(p.eye_distance),
        face_width: k(p.face_width),
        jaw_vline: k(p.jaw_vline),
        chin: k(p.chin),
        nose_width: k(p.nose_width),
        nose_length: k(p.nose_length),
        mouth_size: k(p.mouth_size),
        smile: k(p.smile),
        protect_lines: p.protect_lines,
    }
}
