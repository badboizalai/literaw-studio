// TC-UNIT-OPT-002 — mô hình distortion/TCA/vignette, nội suy, R_n/R_n_vig, s_auto (T-P10-07).
// Bảng tham chiếu sinh bởi `python3 tools/ref/lens_models.py > crates/literaw-core/tests/optics_models_ref.in`.
#![allow(clippy::unreadable_literal, clippy::type_complexity)] // bảng số sinh tự động từ tham chiếu Python
#![allow(clippy::float_cmp)] // s = 0 / ca = false phải bit-identical

use literaw_core::optics::interp::{interp_distortion, interp_tca, interp_vignette, s_auto};
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{
    CalibDistortion, CalibTca, CalibVignette, DistortionModel, TcaModel, VignetteModel,
};

include!("optics_models_ref.in");

const TOL: f64 = 1e-6;

fn dist(m: u8, p: [f64; 3]) -> DistortionModel {
    match m {
        0 => DistortionModel::Ptlens {
            a: p[0],
            b: p[1],
            c: p[2],
        },
        1 => DistortionModel::Poly3 { k1: p[0] },
        _ => DistortionModel::Poly5 { k1: p[0], k2: p[1] },
    }
}

fn dist_db(i: u8) -> Vec<CalibDistortion> {
    let rows: [(f64, u8, [f64; 3]); 2] = if i == 0 {
        [(70.0, 1, [0.012, 0.0, 0.0]), (24.0, 1, [-0.02, 0.0, 0.0])]
    } else {
        [
            (24.0, 0, [0.01, -0.03, 0.02]),
            (70.0, 2, [0.05, -0.01, 0.0]),
        ]
    };
    rows.iter()
        .map(|&(focal, m, p)| CalibDistortion {
            focal,
            model: dist(m, p),
        })
        .collect()
}

fn tca_db(i: u8) -> Vec<CalibTca> {
    let mk = |focal, model| CalibTca { focal, model };
    if i == 0 {
        vec![
            mk(
                24.0,
                TcaModel::Linear {
                    k_r: 1.0004,
                    k_b: 0.9995,
                },
            ),
            mk(
                70.0,
                TcaModel::Linear {
                    k_r: 0.9998,
                    k_b: 1.0003,
                },
            ),
        ]
    } else {
        vec![
            mk(
                24.0,
                TcaModel::Poly3 {
                    r: [0.0002, -0.0001, 1.0003],
                    b: [-0.0001, 0.0002, 0.9996],
                },
            ),
            mk(
                70.0,
                TcaModel::Poly3 {
                    r: [0.0001, 0.0, 1.0001],
                    b: [0.0, 0.0001, 0.9999],
                },
            ),
        ]
    }
}

fn vig_db() -> Vec<CalibVignette> {
    [
        (24.0, 2.8, 1.0, [-0.62, 0.21, -0.05]),
        (24.0, 2.8, 1000.0, [-0.58, 0.18, -0.04]),
        (24.0, 8.0, 1.0, [-0.31, 0.08, -0.01]),
        (24.0, 8.0, 1000.0, [-0.27, 0.06, -0.012]),
        (70.0, 8.0, 1.0, [-0.12, 0.02, 0.003]),
        (70.0, 8.0, 1000.0, [-0.1, 0.015, 0.002]),
    ]
    .iter()
    .map(|&(focal, aperture, distance, k)| CalibVignette {
        focal,
        aperture,
        distance,
        model: VignetteModel { k },
    })
    .collect()
}

fn close(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= TOL * want.abs().max(1.0),
        "{what}: got {got}, want {want}"
    );
}

#[test]
fn distortion_eval_deriv_match_reference() {
    for &(m, p, r, s, rd, drd) in DIST {
        let model = dist(m, p);
        let what = format!("{model:?} r={r} s={s}");
        close(model.eval(r, s), rd, &what);
        close(model.deriv(r, s), drd, &what);
    }
}

#[test]
fn distortion_strength_zero_is_identity_and_two_extrapolates() {
    for m in 0..3 {
        let model = dist(m, [0.04, -0.02, 0.01]);
        for i in 0..=20 {
            let r = f64::from(i) * 0.08;
            assert_eq!(model.eval(r, 0.0), r);
            assert_eq!(model.deriv(r, 0.0), 1.0);
            let full = model.eval(r, 1.0) - r;
            close(model.eval(r, 2.0) - r, 2.0 * full, "s=2");
        }
    }
    assert_eq!(DistortionModel::None.eval(0.7, 2.0), 0.7);
}

#[test]
fn interp_distortion_matches_reference() {
    for &(db, f, r, s, want) in INTERP_DIST {
        let model = interp_distortion(&dist_db(db), f);
        close(model.eval(r, s), want, &format!("db{db} f={f}"));
    }
    assert_eq!(interp_distortion(&[], 50.0), DistortionModel::None);
}

#[test]
fn interp_tca_matches_reference() {
    for &(db, f, r, want_r, want_b) in INTERP_TCA {
        let [got_r, got_b] = interp_tca(&tca_db(db), f).eval(r);
        close(got_r, want_r, &format!("R db{db} f={f}"));
        close(got_b, want_b, &format!("B db{db} f={f}"));
    }
}

#[test]
fn tca_none_keeps_channels_aligned() {
    // lens.ca = false ⇒ TcaModel::None (v = k = 1, b = c = 0)
    for i in 0..=10 {
        let r = f64::from(i) * 0.15;
        assert_eq!(TcaModel::None.eval(r), [r, r]);
    }
    assert_eq!(interp_tca(&[], 35.0), TcaModel::None);
}

#[test]
fn interp_vignette_matches_reference() {
    let db = vig_db();
    for &(f, n, d, r, want) in INTERP_VIG {
        let d = (d > 0.0).then_some(d);
        let model = interp_vignette(&db, f, n, d).expect("non-empty db");
        close(model.eval(r), want, &format!("f={f} N={n} d={d:?}"));
    }
    assert_eq!(interp_vignette(&[], 24.0, 4.0, None), None);
}

#[test]
fn radius_norm_matches_reference() {
    for &(w, h, cf_cam, cf_cal, a_cal, rn, rn_vig) in RADII {
        let (got, got_vig) = radius_norm(w, h, cf_cam, cf_cal, a_cal);
        close(got, rn, "R_n");
        close(got_vig, rn_vig, "R_n_vig");
    }
    // cùng tỉ lệ khung 3:2 ⇒ R_n = nửa cạnh ngắn·(cf_cam/cf_cal)
    close(radius_norm(6000.0, 4000.0, 1.5, 1.0, 1.5).0, 3000.0, "3:2");
}

#[test]
fn s_auto_matches_reference() {
    for &(m, p, s, w, h, rn, want) in S_AUTO {
        let model = dist(m, p);
        close(
            s_auto(&model, s, w, h, rn),
            want,
            &format!("{model:?} s={s}"),
        );
    }
    assert_eq!(
        s_auto(&DistortionModel::None, 1.0, 6000.0, 4000.0, 2000.0),
        1.0
    );
}
