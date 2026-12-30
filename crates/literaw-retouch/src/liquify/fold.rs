//! Chống gập theo det J và hệ số λ của mặt (`warp-math.md` §4–5).
use super::abs_caps::{ID_DRIFT_MAX, JACOBIAN_MAX, JACOBIAN_MIN};
use super::field::ELLIPSE;
use super::{ControlSet, FaceFrame, FieldGrid, Limited, V2, id_drift};

/// det J của `b(v) = v + u(v)` tại mọi nút: sai phân trung tâm, một phía ở mép lưới.
///
/// Chỉ kiểm tại nút như contract; gập nằm giữa hai nút không bị phát hiện (CHG-0093).
pub fn node_jacobians(grid: &FieldGrid) -> impl Iterator<Item = f64> + '_ {
    let n = usize::from(grid.n);
    let f = &grid.frame;
    let cells = f64::from(grid.n) - 1.0;
    let (dx, dy) = (2.0 * ELLIPSE.x * f.w / cells, 2.0 * ELLIPSE.y * f.h / cells);
    let at = move |i: usize, j: usize| {
        let [x, y] = grid.u[j * n + i];
        V2::new(x.into(), y.into())
    };
    let cross = |a: V2, b: V2| a.x * b.y - a.y * b.x;
    let step = |lo: usize, hi: usize| if hi - lo == 2 { 0.5 } else { 1.0 };
    (0..n * n).map(move |k| {
        let (i, j) = (k % n, k / n);
        let (i0, i1) = (i.saturating_sub(1), (i + 1).min(n - 1));
        let (j0, j1) = (j.saturating_sub(1), (j + 1).min(n - 1));
        let ux = (at(i1, j) - at(i0, j)) * (step(i0, i1) / dx);
        let uy = (at(i, j1) - at(i, j0)) * (step(j0, j1) / dy);
        cross(f.x_hat + ux, f.y_hat + uy) / cross(f.x_hat, f.y_hat)
    })
}

/// det J ∈ [0,25; 4] tại mọi nút.
#[must_use]
pub fn jacobian_ok(grid: &FieldGrid) -> bool {
    let range = f64::from(JACOBIAN_MIN)..=f64::from(JACOBIAN_MAX);
    node_jacobians(grid).all(|det| range.contains(&det))
}

/// λ ∈ [0, 1] lớn nhất thỏa `ok`, nhị phân 10 bước; 0 khi không bước nào thỏa.
pub(super) fn largest_lambda(ok: impl Fn(f64) -> bool) -> f64 {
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

/// Nhân mọi dịch của mặt với `λ_eff = min(λ_fold, λ_id)` (REQ-R05-07, REQ-R05-08).
///
/// `field` trả trường tổng cần kiểm và `forward` trả 478 landmark sau warp, cho một tập điều khiển;
/// người gọi tự ghép đường thẳng nền, liquify tay và mặt khác vào hai hàm này.
pub fn guard(
    frame: &FaceFrame,
    px: &[V2],
    c: &ControlSet,
    field: impl Fn(&ControlSet) -> FieldGrid,
    forward: impl Fn(&ControlSet) -> Vec<V2>,
) -> Guarded {
    let grid = field(c);
    let folds = !jacobian_ok(&grid);
    let lambda_id =
        largest_lambda(|k| id_drift(frame, px, &forward(&scaled(c, k))) <= f64::from(ID_DRIFT_MAX));
    // det J không đơn điệu theo λ: trường không gập ở λ lớn vẫn có thể gập ở λ_id, nên tìm từ λ_id.
    let lambda_fold = if folds || lambda_id < 1.0 {
        largest_lambda(|k| jacobian_ok(&field(&scaled(c, k * lambda_id))))
    } else {
        1.0
    };
    let mut limited = Vec::new();
    if folds || lambda_fold < 1.0 {
        limited.push(Limited::Fold);
    }
    if lambda_id < 1.0 {
        limited.push(Limited::Identity);
    }
    let lambda_eff = lambda_id * lambda_fold;
    let controls = scaled(c, lambda_eff);
    Guarded {
        grid: if lambda_eff < 1.0 {
            field(&controls)
        } else {
            grid
        },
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
