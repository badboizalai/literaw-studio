//! Số đo cho một (mặt, tổ hợp slider, cấu hình).
use crate::{
    P2, dist,
    face::{Face, SLIDERS},
    warp::{Field, Map, Method, det, field_at, radius},
};

/// `face_w` của SPEC-R05 §5 (24MP): đổi đơn vị W sang px.
pub const FACE_W_PX: f64 = 1500.0;
/// Lưới mẫu chung cho năng lượng và det J giữa nút.
const FINE: usize = 257;

#[derive(Clone, Copy)]
pub struct Config {
    pub method: Method,
    pub n: usize,
    /// √ε theo W (TPS: √ hệ số làm trơn).
    pub root_eps: f64,
}

/// Cấu hình khởi đầu của spec (Q9).
pub const LOCKED: Config = Config {
    method: Method::Similarity,
    n: 65,
    root_eps: 0.002,
};

/// 17 slider đơn ở trần rồi 3 tổ hợp.
pub fn cases() -> Vec<(String, [f64; 9])> {
    let mut out = Vec::new();
    for (k, name) in SLIDERS.iter().enumerate() {
        for s in [1.0, -1.0] {
            if k < 8 || s > 0.0 {
                let mut t = [0.0; 9];
                t[k] = s;
                out.push((format!("{name} {:+}", s * 100.0), t));
            }
        }
    }
    let ac05 = [0.0, 0.0, -1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0];
    let mut minus = [-1.0; 9];
    minus[8] = 0.0;
    out.push(("AC-05 (width −100, vline +100, chin −100)".into(), ac05));
    out.push(("mọi slider +100".into(), [1.0; 9]));
    out.push(("mọi slider −100".into(), minus));
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// ∬ (u_xx² + 2u_xy² + u_yy²), không thứ nguyên.
    pub energy: f64,
    /// max ‖u‖ giữa hai neo kề, px.
    pub ripple: f64,
    /// max ‖b(q_i) − p_i‖ trước falloff, px.
    pub residual: f64,
    pub det_nodes: P2,
    pub det_fine: P2,
    /// λ_fold khi kiểm det J cả giữa các nút (B-spline), nhị phân 10 bước.
    pub lambda: f64,
    /// max ‖B-spline − trường giải trực tiếp‖ tại tâm ô, px.
    pub interp: f64,
    /// max ‖f(b(v)) − v‖, f = MLS thuận: [nút r ≤ 0,75; mọi nút trong elip], px.
    pub round_trip: P2,
    /// max ‖f(b(v)) − v‖ tại mọi nút, f = nghịch đảo số Newton của trường, px.
    pub newton: f64,
    /// max trên 478 landmark: f(p) so với vị trí thật (nghịch đảo số của trường), px.
    pub landmark_gap: f64,
    /// Tỉ lệ đổi bộ phận: theo f thuận, theo trường thật, theo mô hình dịch.
    pub parts_forward: [f64; 9],
    pub parts_actual: [f64; 9],
    pub parts_ideal: [f64; 9],
}

pub fn measure(face: &Face, t: &[f64; 9], c: Config) -> Row {
    let ctl = face.controls(t);
    let eps = c.root_eps * c.root_eps;
    let b = Map::inverse(c.method, eps, &ctl);
    let f = Map::forward(c.method, eps, &ctl);
    let field = Field::solve(&b, face.h, c.n);
    let px = |a: P2, b: P2| dist(a, b) * FACE_W_PX;
    let max = |it: &mut dyn Iterator<Item = f64>| it.fold(0.0, f64::max);

    let (mut interp, mut round_trip, mut newton) = (0.0f64, [0.0f64; 2], 0.0f64);
    for j in 0..c.n {
        for i in 0..c.n {
            if i + 1 < c.n && j + 1 < c.n {
                let v = field.node(i as f64 + 0.5, j as f64 + 0.5);
                interp = interp.max(px(field.sample(v)[0], field_at(&b, field.half, v)));
            }
            let v = field.node(i as f64, j as f64);
            let r = radius(v, field.half);
            if r < 1.0 {
                let u = field.nodes[j * c.n + i];
                let source = [v[0] + u[0], v[1] + u[1]];
                newton = newton.max(px(field.invert(source), v));
                let e = px(f.at(source), v);
                round_trip[1] = round_trip[1].max(e);
                if r <= 0.75 {
                    round_trip[0] = round_trip[0].max(e);
                }
            }
        }
    }

    let forward: Vec<P2> = face.pts.iter().map(|&p| f.at(p)).collect();
    let actual: Vec<P2> = face.pts.iter().map(|&p| field.invert(p)).collect();
    let (energy, det_fine) = fine(&field);
    let lambda = if outside(det_fine) {
        lambda_fold(face, t, c)
    } else {
        1.0
    };
    Row {
        energy,
        ripple: max(&mut face
            .anchor_midpoints()
            .iter()
            .map(|&v| px(field.sample(v)[0], [0.0; 2]))),
        residual: max(&mut ctl.iter().map(|c| px(b.at(c.q), c.p))),
        det_nodes: field.det_nodes(),
        det_fine,
        lambda,
        interp,
        round_trip,
        newton,
        landmark_gap: max(&mut forward.iter().zip(&actual).map(|(a, b)| px(*a, *b))),
        parts_forward: face.parts(&forward),
        parts_actual: face.parts(&actual),
        parts_ideal: face.parts(&face.ideal(t)),
    }
}

/// Năng lượng uốn và min/max det J của trường B-spline trên lưới `FINE`².
fn fine(field: &Field) -> (f64, P2) {
    let step = field.half.map(|h| 2.0 * h / (FINE - 1) as f64);
    let s: Vec<[P2; 3]> = (0..FINE * FINE)
        .map(|k| {
            field.sample([
                (k % FINE) as f64 * step[0] - field.half[0],
                (k / FINE) as f64 * step[1] - field.half[1],
            ])
        })
        .collect();
    let (mut energy, mut range) = (0.0, [f64::MAX, f64::MIN]);
    for j in 1..FINE - 1 {
        for i in 1..FINE - 1 {
            let k = j * FINE + i;
            let diff = |a: P2, b: P2, h: f64| dist(a, b) / (2.0 * h);
            let xx = diff(s[k + 1][1], s[k - 1][1], step[0]);
            let xy = diff(s[k + 1][2], s[k - 1][2], step[0]);
            let yy = diff(s[k + FINE][2], s[k - FINE][2], step[1]);
            energy += (xx * xx + 2.0 * xy * xy + yy * yy) * step[0] * step[1];
            let d = det(s[k][1], s[k][2]);
            range = [range[0].min(d), range[1].max(d)];
        }
    }
    (energy, range)
}

/// Điều kiện `warp-math.md` §4: det J ngoài [0,25; 4].
pub fn outside(d: P2) -> bool {
    d[0] < 0.25 || d[1] > 4.0
}

fn lambda_fold(face: &Face, t: &[f64; 9], c: Config) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..10 {
        let mid = f64::midpoint(lo, hi);
        let ctl = face.controls(&t.map(|x| x * mid));
        let b = Map::inverse(c.method, c.root_eps * c.root_eps, &ctl);
        if outside(fine(&Field::solve(&b, face.h, c.n)).1) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    lo
}
