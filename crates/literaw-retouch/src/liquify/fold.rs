//! Chống gập theo det J và hệ số λ của mặt (`warp-math.md` §4–5).
use super::abs_caps::{ID_DRIFT_MAX, JACOBIAN_MAX, JACOBIAN_MIN};
use super::{ControlSet, FaceFrame, FieldGrid, FieldSpline, Limited, V2, id_drift, jacobians};

/// det J ∈ [0,25; 4] tại mọi điểm của lưới mịn 257².
#[must_use]
pub fn jacobian_ok(grid: &FieldGrid) -> bool {
    let range = f64::from(JACOBIAN_MIN)..=f64::from(JACOBIAN_MAX);
    jacobians(grid).all(|det| range.contains(&det))
}

/// λ ∈ [0, 1] lớn nhất thỏa `ok`, nhị phân 10 bước; 0 khi không bước nào thỏa.
pub(super) fn largest_lambda(mut ok: impl FnMut(f64) -> bool) -> f64 {
    if ok(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..10 {
        let mid = f64::midpoint(lo, hi);
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Trường của một mặt sau bộ giữ hình học; slider đã lưu không đổi.
#[derive(Debug, Clone, PartialEq)]
pub struct Guarded {
    pub grid: FieldGrid,
    /// Tập điều khiển đã nhân `lambda_eff`, để đo số đo.
    pub controls: ControlSet,
    pub lambda_eff: f64,
    pub limited: Vec<Limited>,
}

/// Nhân mọi dịch của mặt với λ_eff lớn nhất thỏa cả det J và `id_drift` (REQ-R05-07, REQ-R05-08).
///
/// `field` trả trường tổng cần kiểm cho một tập điều khiển; người gọi tự ghép đường thẳng nền,
/// liquify tay và mặt khác vào hàm này. 478 landmark sau warp là nghịch đảo số của chính trường đó,
/// nên `id_drift` chỉ được đo khi trường không gập.
pub fn guard(
    frame: &FaceFrame,
    px: &[V2],
    c: &ControlSet,
    field: impl Fn(&ControlSet) -> FieldGrid,
) -> Guarded {
    let (mut fold, mut identity, mut best) = (false, false, None);
    let lambda_eff = largest_lambda(|lambda| {
        let controls = scaled(c, lambda);
        let grid = field(&controls);
        if !jacobian_ok(&grid) {
            fold = true;
            return false;
        }
        let spline = FieldSpline::new(&grid);
        let warped: Vec<V2> = px.iter().map(|&p| spline.forward(p)).collect();
        if id_drift(frame, px, &warped) > f64::from(ID_DRIFT_MAX) {
            identity = true;
            return false;
        }
        best = Some((controls, grid));
        true
    });
    let (controls, grid) = best.unwrap_or_else(|| {
        let controls = scaled(c, 0.0);
        let grid = field(&controls);
        (controls, grid)
    });
    let mut limited = Vec::new();
    if fold {
        limited.push(Limited::Fold);
    }
    if identity {
        limited.push(Limited::Identity);
    }
    Guarded {
        grid,
        controls,
        lambda_eff,
        limited,
    }
}

/// `q = p + λ·d`; λ = 1 giữ nguyên từng bit.
fn scaled(c: &ControlSet, lambda: f64) -> ControlSet {
    if lambda >= 1.0 {
        return c.clone();
    }
    let pairs = c.p.iter().zip(&c.q);
    ControlSet {
        q: pairs.map(|(&p, &q)| p + (q - p) * lambda).collect(),
        p: c.p.clone(),
    }
}
