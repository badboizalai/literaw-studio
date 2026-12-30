//! T-R05-02 "Test trước": kiểm thử tái lập trên 30 mặt canonical + lưới.
use r05_mls::{
    P2, dist,
    eval::{LOCKED, cases, measure},
    face::{Control, faces},
    warp::{Field, Map, Method},
};

/// Công thức ma trận 2×2 chép nguyên văn từ `warp-math.md` §2.
fn contract(rigid: bool, eps: f64, ctl: &[Control], v: P2) -> P2 {
    let dot = |a: P2, b: P2| a[0] * b[0] + a[1] * b[1];
    let minus_perp = |x: P2| [x[1], -x[0]];
    let w: Vec<f64> = ctl
        .iter()
        .map(|c| 1.0 / (dist(c.q, v).powi(2) + eps))
        .collect();
    let sw: f64 = w.iter().sum();
    let mean = |f: &dyn Fn(&Control) -> P2| {
        [0, 1].map(|k| ctl.iter().zip(&w).map(|(c, w)| w * f(c)[k]).sum::<f64>() / sw)
    };
    let (qs, ps) = (mean(&|c| c.q), mean(&|c| c.p));
    let d = [v[0] - qs[0], v[1] - qs[1]];
    let cols = [d, minus_perp(d)];
    let (mut f, mut mu) = ([0.0; 2], 0.0);
    for (c, w) in ctl.iter().zip(&w) {
        let qh = [c.q[0] - qs[0], c.q[1] - qs[1]];
        let ph = [c.p[0] - ps[0], c.p[1] - ps[1]];
        mu += w * dot(qh, qh);
        for k in 0..2 {
            f[k] += w * (ph[0] * dot(qh, cols[k]) + ph[1] * dot(minus_perp(qh), cols[k]));
        }
    }
    let s = if rigid {
        d[0].hypot(d[1]) / f[0].hypot(f[1])
    } else {
        1.0 / mu
    };
    [f[0] * s + ps[0], f[1] * s + ps[1]]
}

#[test]
fn closed_form_matches_the_contract_formula() {
    let face = &faces()[3];
    for (_, t) in cases() {
        let c = face.controls(&t);
        for (m, rigid) in [(Method::Similarity, false), (Method::Rigid, true)] {
            let b = Map::inverse(m, 4e-6, &c);
            for k in 0..200 {
                let v = [
                    f64::from(k % 20) / 10.0 - 0.95,
                    f64::from(k / 20) / 6.0 - 0.8,
                ];
                assert!(dist(b.at(v), contract(rigid, 4e-6, &c, v)) < 1e-9);
            }
        }
    }
}

#[test]
fn zero_displacement_gives_a_zero_field() {
    for face in &faces() {
        for m in [Method::Similarity, Method::Rigid, Method::Tps] {
            let b = Map::inverse(m, 4e-6, &face.controls(&[0.0; 9]));
            let f = Field::solve(&b, face.h, 33);
            assert!(f.nodes.iter().all(|u| u[0].hypot(u[1]) < 1e-10));
        }
    }
}

#[test]
fn a_similarity_of_all_controls_is_reproduced() {
    let map = |p: P2| {
        [
            1.1 * p[0] - 0.2 * p[1] + 0.05,
            0.2 * p[0] + 1.1 * p[1] - 0.03,
        ]
    };
    let controls = faces()[0].controls(&[0.0; 9]);
    let pairs: Vec<_> = controls.iter().map(|c| (c.p, map(c.p))).collect();
    let v = [0.21, -0.34];
    for m in [Method::Similarity, Method::Tps] {
        assert!(dist(Map::new(m, 4e-6, &pairs).at(v), map(v)) < 1e-9);
    }
}

#[test]
fn spline_hits_the_nodes_and_newton_inverts_the_field() {
    let face = &faces()[1];
    let b = Map::inverse(Method::Similarity, 4e-6, &face.controls(&[0.3; 9]));
    let f = Field::solve(&b, face.h, 65);
    for j in 0..65 {
        for i in 0..65 {
            let v = f.node(i as f64, j as f64);
            assert!(dist(f.sample(v)[0], f.nodes[j * 65 + i]) < 1e-12);
        }
    }
    for &p in &face.pts {
        let v = f.invert(p);
        let u = f.sample(v)[0];
        assert!(dist([v[0] + u[0], v[1] + u[1]], p) < 1e-9);
    }
}

#[test]
fn thirty_faces_and_all_numbers_are_reproducible() {
    let (a, b) = (faces(), faces());
    assert_eq!(a.len(), 30);
    let t = cases()[4].1;
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(measure(x, &t, LOCKED), measure(y, &t, LOCKED));
    }
    for w in a.windows(2) {
        assert_ne!(w[0].pts, w[1].pts);
    }
}
