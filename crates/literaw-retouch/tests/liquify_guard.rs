//! SPEC-R05: chống gập, giữ nhận diện và `scale_to_caps` (T-R05-04).
#![allow(
    clippy::cast_possible_truncation, // f64 → f32 của contract
    clippy::cast_precision_loss, // chỉ số lưới 65²
    clippy::expect_used,
    clippy::float_cmp, // trường không bị giới hạn phải giữ từng bit
    clippy::many_single_char_names // ký hiệu theo contract
)]
use std::sync::LazyLock;

use literaw_ai::face::{LANDMARK_COUNT, Point3N, regions as r};
use literaw_retouch::liquify::{
    Caps, ControlSet, Derived, FaceFrame, FieldGrid, FieldSpline, GRID_N, Guarded, LEVEL_CAPS,
    Limited, LiquifyFaceParams, LiquifyMetrics, ScaleError, Tps, V2, asym_pct, controls, guard,
    id_drift, jacobian_ok, jacobians, procrustes_rms, scale_to_caps, solve,
};
use proptest::prelude::*;

#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

struct Face {
    px: Vec<V2>,
    frame: FaceFrame,
    derived: Derived,
}

static FACES: LazyLock<Vec<Face>> = LazyLock::new(|| {
    (0..50)
        .map(|n| Face::new(&syn_face::variant(n, 15.0)))
        .collect()
});

impl Face {
    fn new(face: &syn_face::SynFace) -> Self {
        let px: Vec<V2> = face.iter().map(|p| V2::new(p[0], p[1])).collect();
        let frame = FaceFrame::new(&px).expect("frame");
        let points: Vec<Point3N> = face
            .iter()
            .map(|p| Point3N {
                x: p[0] as f32,
                y: p[1] as f32,
                z: p[2] as f32,
            })
            .collect();
        let points: &[Point3N; LANDMARK_COUNT] = points.as_slice().try_into().expect("478");
        let derived = Derived::new(&frame, &px, points).expect("derived");
        Self { px, frame, derived }
    }

    fn controls(&self, p: &LiquifyFaceParams) -> ControlSet {
        controls(&self.frame, &self.px, &self.derived, p)
    }

    fn forward(&self, c: &ControlSet) -> Vec<V2> {
        let field = FieldSpline::new(&solve(&self.frame, c));
        self.px.iter().map(|&p| field.forward(p)).collect()
    }

    fn guard(&self, c: &ControlSet) -> Guarded {
        guard(&self.frame, &self.px, c, |c| solve(&self.frame, c))
    }

    fn drift(&self, c: &ControlSet) -> f64 {
        id_drift(&self.frame, &self.px, &self.forward(c))
    }

    /// Phần số đo mà `scale_to_caps` đọc (`liquify-models.md` §4), theo 478 landmark sau warp.
    fn metrics(&self, q: &[V2]) -> LiquifyMetrics {
        let eta = |i: u16| self.frame.to_face(self.px[usize::from(i)]).y;
        let eye = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
        let disp = r::FACE_OVAL
            .iter()
            .filter(|&&i| eta(i) > eye)
            .chain(r::NOSE)
            .chain(r::LIPS_OUTER)
            .map(|&i| (q[usize::from(i)] - self.px[usize::from(i)]).norm())
            .fold(0.0, f64::max);
        let pct = |a: usize, b: usize| {
            (100.0 * ((q[a] - q[b]).norm() / (self.px[a] - self.px[b]).norm() - 1.0)) as f32
        };
        let (left, right) = (pct(263, 362), pct(33, 133));
        LiquifyMetrics {
            eye_pct: [left, right, left.abs().max(right.abs())],
            mouth_pct: pct(61, 291),
            disp_max_pct: (100.0 * disp / self.frame.iod) as f32,
            id_drift: id_drift(&self.frame, &self.px, q) as f32,
            lambda_eff: 1.0,
            ..LiquifyMetrics::default()
        }
    }

    fn measure(&self, p: &LiquifyFaceParams) -> LiquifyMetrics {
        let g = self.guard(&self.controls(p));
        LiquifyMetrics {
            lambda_eff: g.lambda_eff as f32,
            limited: g.limited,
            ..self.metrics(&self.forward(&g.controls))
        }
    }
}

fn det_range(grid: &FieldGrid) -> [f64; 2] {
    jacobians(grid).fold([f64::MAX, f64::MIN], |[lo, hi], d| [lo.min(d), hi.max(d)])
}

/// Dịch của `c` nhân `k`.
fn times(c: &ControlSet, k: f64) -> ControlSet {
    let pairs = c.p.iter().zip(&c.q);
    ControlSet {
        q: pairs.map(|(&p, &q)| p + (q - p) * k).collect(),
        p: c.p.clone(),
    }
}

/// px của các nút lưới, theo thứ tự `FieldGrid::u`.
fn nodes(frame: &FaceFrame) -> impl Iterator<Item = V2> + '_ {
    let n = usize::from(GRID_N);
    let at = move |k: usize| 2.0 * k as f64 / (n - 1) as f64 - 1.0;
    (0..n * n).map(move |k| frame.to_px(V2::new(at(k % n) * 1.1, at(k / n) * 0.9)))
}

fn grid_of(frame: &FaceFrame, u: impl Fn(V2) -> V2) -> FieldGrid {
    FieldGrid {
        frame: *frame,
        n: GRID_N,
        u: nodes(frame)
            .map(|v| {
                let u = u(v);
                [u.x as f32, u.y as f32]
            })
            .collect(),
    }
}

/// Thứ tự: `eye_size`, `eye_distance`, `face_width`, `jaw_vline`, `chin`, `nose_width`,
/// `nose_length`, `mouth_size`, `smile`.
fn params(v: [i8; 9]) -> LiquifyFaceParams {
    LiquifyFaceParams {
        eye_size: v[0],
        eye_distance: v[1],
        face_width: v[2],
        jaw_vline: v[3],
        chin: v[4],
        nose_width: v[5],
        nose_length: v[6],
        mouth_size: v[7],
        smile: v[8].max(0),
        protect_lines: true,
    }
}

fn sliders(p: &LiquifyFaceParams) -> [i8; 9] {
    [
        p.eye_size,
        p.eye_distance,
        p.face_width,
        p.jaw_vline,
        p.chin,
        p.nose_width,
        p.nose_length,
        p.mouth_size,
        p.smile,
    ]
}

/// Một nửa số lần rút là ±100 để dồn vào các góc của không gian slider.
fn any_params() -> impl Strategy<Value = LiquifyFaceParams> {
    let slider = prop_oneof![
        1 => Just(100i8),
        1 => Just(-100i8),
        2 => -100i8..=100,
    ];
    proptest::array::uniform9(slider).prop_map(params)
}

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

/// AC-R05-05: `face_width` −100, `jaw_vline` 100, `chin` −100.
const AC05: [i8; 9] = [0, 0, -100, 100, -100, 0, 0, 0, 0];

// TC-UNIT-LIQ-006: Jacobian của trường affine nhân trọng số CHG-0102, kể cả hệ mặt lật gương.
#[test]
fn tc_unit_liq_006_jacobian_matches_an_affine_field() {
    let mut frame = FACES[0].frame;
    for flip in [1.0, -1.0] {
        frame.y_hat = frame.y_hat * flip;
        // u = M·(v − c) ⇒ det J = det(I + M)
        for (m, det, passes) in [
            ([0.0, 0.0, 0.0, 0.0], 1.0, true),
            ([0.005, 0.002, -0.001, -0.004], 1.000_982, true),
            ([0.5, 0.2, -0.1, -0.4], 0.92, false),
            ([-1.5, 0.0, 0.0, 0.0], -0.5, false),
            ([1.1, 0.0, 0.0, 1.0], 4.2, false),
        ] {
            let grid = grid_of(&frame, |v| {
                let v = v - frame.c;
                V2::new(m[0] * v.x + m[1] * v.y, m[2] * v.x + m[3] * v.y)
            });
            let spline = FieldSpline::new(&grid);
            for (i, actual) in jacobians(&grid).enumerate() {
                let coord = |k: usize| k as f64 / 128.0 - 1.0;
                let (x, y) = (coord(i % 257), coord(i / 257));
                let radius = x.hypot(y);
                let expected = if radius <= 31.0 / 32.0 {
                    det
                } else if radius >= 1.0 {
                    1.0
                } else {
                    let p = frame.to_px(V2::new(x * 1.1, y * 0.9));
                    let b = |p| p + spline.displacement(p);
                    let step = 0.001;
                    let derivative =
                        |axis: V2| (b(p + axis * step) - b(p - axis * step)) * (0.5 / step);
                    let dx = derivative(V2::new(1.0, 0.0));
                    let dy = derivative(V2::new(0.0, 1.0));
                    dx.x * dy.y - dx.y * dy.x
                };
                assert!(
                    (actual - expected).abs() < 1e-3,
                    "r={radius}: {actual} vs {expected}"
                );
            }
            assert_eq!(jacobian_ok(&grid), passes, "{det}");
        }
    }
    let nan = grid_of(&frame, |_| V2::new(f64::NAN, 0.0));
    assert!(!jacobian_ok(&nan));
}

/// Liquify tay Pucker lặp `dabs` lần, áp lực 100 (`warp-math.md` §6).
fn pucker(centre: V2, radius: f64, dabs: f64, v: V2) -> V2 {
    let d = v - centre;
    let r = d.norm() / radius;
    if r >= 1.0 {
        return V2::default();
    }
    d * (0.05 * dabs * (-r * r / (2.0 * 0.45 * 0.45)).exp())
}

// TC-UNIT-LIQ-006 (AC-R05-05): tổ hợp cực đoan + Pucker mạnh ⇒ λ_fold ∈ (0, 1), trường tổng hết gập.
#[test]
fn tc_unit_liq_006_extreme_combination_with_manual_pucker_is_limited() {
    let mut folded = 0;
    for face in &*FACES {
        let c = face.controls(&params(AC05));
        let chin = face.px[usize::from(face.derived.chin_tip)];
        // b(v) = b_faces(b_manual(v))
        let field = |c: &ControlSet| {
            let tps = Tps::new(&face.frame, c);
            grid_of(&face.frame, |v| {
                // 12 dab là mức mạnh nhất mà riêng Pucker chưa gập trên lưới 257²
                let m = pucker(chin, 0.25 * face.frame.w, 12.0, v);
                m + tps.displacement(v + m)
            })
        };
        assert!(
            jacobian_ok(&field(&times(&c, 0.0))),
            "Pucker một mình không gập"
        );
        let g = guard(&face.frame, &face.px, &c, field);
        assert!(jacobian_ok(&g.grid), "{:?}", det_range(&g.grid));
        if !jacobian_ok(&field(&c)) {
            folded += 1;
            assert_eq!(g.limited, [Limited::Fold]);
            assert!(g.lambda_eff > 0.0 && g.lambda_eff < 1.0);
            assert!(!jacobian_ok(&field(&times(&c, g.lambda_eff + 0.01))));
        }
    }
    eprintln!("fold: {folded}/50");
    assert!(folded > 0);
}

// Four parts of 250 cases, so that the cores of a CI machine share them.
macro_rules! guard_parts {
    ($($part:ident)*) => { $(
        mod $part {
            use super::*;

            proptest! {
                #![proptest_config(cases(250))]

                // TC-UNIT-LIQ-006, TC-UNIT-LIQ-007 (AC-R05-05, AC-R05-06): mọi tổ hợp slider, và dịch lớn tới
                // 4 lần trần để chắc chắn cả hai bộ giữ đều chạy.
                #[test]
                fn tc_unit_liq_006_007_guard_holds_for_any_combination(
                    p in any_params(),
                    n in 0usize..50,
                    k in prop_oneof![Just(1.0), 1.0..4.0f64],
                ) {
                    let face = &FACES[n];
                    let c = times(&face.controls(&p), k);
                    let g = face.guard(&c);
                    let [lo, hi] = det_range(&g.grid);
                    prop_assert!(lo >= 0.25 && hi <= 4.0, "det {lo} {hi}");
                    prop_assert!(face.drift(&g.controls) <= 0.05 + 1e-3);
                    prop_assert_eq!(g.lambda_eff < 1.0, !g.limited.is_empty());

                    let raw = solve(&face.frame, &c);
                    // chiều ngược lại không đúng: trường gốc không gập vẫn có thể gập sau khi nhân λ_id
                    prop_assert!(jacobian_ok(&raw) || g.limited.contains(&Limited::Fold));
                    // `id_drift` chỉ có nghĩa khi trường không gập
                    if jacobian_ok(&raw) {
                        let drifts = face.drift(&c) > f64::from(0.05f32);
                        prop_assert_eq!(g.limited.contains(&Limited::Identity), drifts);
                        prop_assert_eq!(!g.limited.is_empty(), drifts);
                    }
                    if g.limited.is_empty() {
                        prop_assert_eq!(g.grid, raw);
                    } else if g.lambda_eff < 0.99 {
                        // λ lớn nhất: thêm 0,01 thì vi phạm lại
                        let more = times(&c, g.lambda_eff + 0.01);
                        let bad = !jacobian_ok(&solve(&face.frame, &more)) || face.drift(&more) > 0.05;
                        prop_assert!(bad, "λ {}", g.lambda_eff);
                    }
                }
            }
        }
    )* };
}
guard_parts!(guard_parts_a guard_parts_b guard_parts_c guard_parts_d);

// TC-UNIT-LIQ-006, TC-UNIT-LIQ-007: đầu vào thu nhỏ từ lỗi CI với MLS (λ = 0,653924942).
#[test]
fn tc_unit_liq_006_007_ci_variant_46() {
    let face = &FACES[46];
    let p = params([85, -100, -100, 100, 100, -23, 0, -24, 100]);
    let c = times(&face.controls(&p), 1.878_883_155_836_944_8);
    let g = face.guard(&c);
    assert!(jacobian_ok(&g.grid));
    assert!(face.drift(&g.controls) <= f64::from(0.05_f32));
    if g.lambda_eff < 0.99 {
        let more = times(&c, g.lambda_eff + 0.01);
        let grid = solve(&face.frame, &more);
        assert!(
            !jacobian_ok(&grid) || face.drift(&more) > f64::from(0.05_f32),
            "λ {}",
            g.lambda_eff
        );
    }
    eprintln!(
        "CI variant 46: λ {:.9}, det J {:?}, drift {:.6}",
        g.lambda_eff,
        det_range(&g.grid),
        face.drift(&g.controls)
    );
}

// TC-UNIT-LIQ-007 (AC-R05-06): Procrustes loại bỏ tịnh tiến, xoay và scale đều.
#[test]
fn tc_unit_liq_007_drift_ignores_similarity() {
    for face in &*FACES {
        for (deg, s, t) in [(0.0, 1.0, 300.0), (35.0, 1.0, 0.0), (-160.0, 1.7, -40.0)] {
            let (sin, cos) = f64::to_radians(deg).sin_cos();
            let moved: Vec<V2> = face
                .px
                .iter()
                .map(|p| V2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * s + V2::new(t, t))
                .collect();
            assert!(id_drift(&face.frame, &face.px, &moved) <= 1e-4);
        }
        // lật gương không phải similarity
        let mirrored: Vec<V2> = face.px.iter().map(|p| V2::new(-p.x, p.y)).collect();
        assert!(id_drift(&face.frame, &face.px, &mirrored) > 0.1);
    }
    // tính tay: Σp·q = 12, Σq² = 20, Σp² = 8 ⇒ phần dư 8 − 144/20 = 0,8 ⇒ RMS √0,2
    let p = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| V2::new(x, y));
    let q = p.map(|v| V2::new(v.x, 2.0 * v.y));
    assert!((procrustes_rms(&p, &q) - 0.2f64.sqrt()).abs() < 1e-12);
    assert_eq!(procrustes_rms(&[], &[]), 0.0);
}

// REQ-R05-09: `asym_pct` ≈ 0 khi dịch đối xứng, đúng độ lớn khi chỉ một bên dịch.
#[test]
fn req_r05_09_asymmetry_compares_the_two_sides() {
    let face = Face::new(&syn_face::canonical(0.0));
    let all = face.forward(&face.controls(&params([100; 9])));
    assert!(asym_pct(&face.frame, &face.px, &all) < 0.02);
    for side in [1.0, -1.0] {
        let q: Vec<V2> = (0..)
            .zip(&face.px)
            .map(|(i, &p)| {
                let x = match i {
                    468..=472 => -1.0,
                    473..=477 => 1.0,
                    // trục giữa của mô hình chuẩn chính diện là x = 0
                    _ => p.x,
                };
                let moves = x * side > 1e-6;
                p + V2::new(0.0, if moves { 0.03 * face.frame.w } else { 0.0 })
            })
            .collect();
        assert!((asym_pct(&face.frame, &face.px, &q) - 3.0).abs() < 1e-9);
    }
}

fn violates(m: &LiquifyMetrics, caps: &Caps) -> bool {
    let over = |v: f32, cap: Option<f32>| cap.is_some_and(|c| v > c);
    // trần tuyệt đối luôn áp
    m.eye_pct[2] > 15.0
        || m.mouth_pct.abs() > 10.0
        || over(m.disp_max_pct, caps.disp_max_pct)
        || over(m.eye_pct[2], caps.eye_pct)
        || over(m.id_drift, caps.id_drift)
}

macro_rules! caps_parts {
    ($($part:ident)*) => { $(
        mod $part {
            use super::*;

            proptest! {
                #![proptest_config(cases(250))]

                // TC-UNIT-LIQ-008 (AC-R05-07): sau λ mọi số đo ≤ trần, λ + 0,01 vi phạm, slider cắt về 0.
                #[test]
                fn tc_unit_liq_008_scale_to_caps_is_maximal(
                    p in any_params(),
                    n in 0usize..50,
                    level in 0usize..5,
                ) {
                    let face = &FACES[n];
                    // 4 = trần của AC: mặt 4 %, mắt 5 %, không trần id_drift
                    let caps = LEVEL_CAPS.get(level).map_or(
                        Caps { disp_max_pct: Some(4.0), eye_pct: Some(5.0), ..Caps::default() },
                        |&[disp, eye, drift]| Caps {
                            disp_max_pct: Some(disp),
                            eye_pct: Some(eye),
                            id_drift: Some(drift),
                            part_pct: vec![],
                        },
                    );
                    let out = scale_to_caps(&p, &caps, |p| face.measure(p)).expect("known parts");
                    prop_assert_eq!(out.before, p);
                    prop_assert!(!violates(&face.measure(&out.after), &caps));

                    let lambda = f64::from(out.lambda);
                    for (before, after) in sliders(&p).into_iter().zip(sliders(&out.after)) {
                        let (exact, after) = (lambda * f64::from(before), f64::from(after));
                        prop_assert!((exact - after).abs() < 1.0 + 1e-4);
                        prop_assert!(after.abs() <= exact.abs() + 1e-4);
                    }
                    if lambda < 0.99 {
                        let more = times(&face.controls(&p), lambda + 0.01);
                        let bad = violates(&face.metrics(&face.forward(&more)), &caps)
                            || !jacobian_ok(&solve(&face.frame, &more));
                        prop_assert!(bad, "λ {lambda}");
                    }
                }
            }
        }
    )* };
}
caps_parts!(caps_parts_a caps_parts_b caps_parts_c caps_parts_d);

// TC-UNIT-LIQ-008: với TPS, công thức tuyến tính có thể cho λ quá nhỏ.
#[test]
fn tc_unit_liq_008_tps_caps_can_fit_above_the_linear_estimate() {
    let face = &FACES[37];
    let p = params([100, 90, -100, -100, 100, 0, 10, -100, 100]);
    let [disp, eye, drift] = LEVEL_CAPS[3];
    let caps = Caps {
        disp_max_pct: Some(disp),
        eye_pct: Some(eye),
        id_drift: Some(drift),
        ..Caps::default()
    };
    let out = scale_to_caps(&p, &caps, |p| face.measure(p)).expect("known parts");
    assert!(!violates(&face.measure(&out.after), &caps));
    let more = times(&face.controls(&p), f64::from(out.lambda) + 0.01);
    let grid = solve(&face.frame, &more);
    eprintln!("λ {}", out.lambda);
    assert!(
        !jacobian_ok(&grid) || violates(&face.metrics(&face.forward(&more)), &caps),
        "λ {}",
        out.lambda
    );
}

// TC-UNIT-LIQ-008: trần từng bộ phận, trần 0, không trần, và tên bộ phận lạ.
#[test]
fn tc_unit_liq_008_part_caps_and_edges() {
    let face = &FACES[2];
    let measure = |p: &LiquifyFaceParams| face.measure(p);
    let p = params([40, 0, -60, 30, 0, 0, 0, -100, 0]);
    let part = |name: &str, cap| Caps {
        part_pct: vec![(name.into(), cap)],
        ..Caps::default()
    };

    let out = scale_to_caps(&p, &part("mouth_size", 5.0), measure).expect("mouth_size");
    let mouth = face.measure(&out.after).mouth_pct;
    assert!((-5.0..-4.8).contains(&mouth), "{mouth}");
    assert!((out.lambda - 0.5).abs() < 0.02, "{}", out.lambda);

    // dưới mọi trần tuyệt đối thì giữ nguyên
    let p = params([40, 0, -60, 30, 0, 0, 0, -90, 0]);
    let same = scale_to_caps(&p, &Caps::default(), measure).expect("no caps");
    assert_eq!((same.lambda, same.after), (1.0, p));
    let zero = scale_to_caps(&p, &part("mouth_size", 0.0), measure).expect("zero cap");
    assert_eq!(zero.after, LiquifyFaceParams::default());
    let unused = scale_to_caps(&p, &part("smile", 0.0), measure).expect("inactive part");
    assert_eq!(unused.after, p);
    assert_eq!(
        scale_to_caps(&p, &part("forehead", 1.0), measure),
        Err(ScaleError::UnknownPart("forehead".into()))
    );
}

/// Số liệu cho `verification.md` §3.3: `-- --ignored --nocapture id_drift_report`.
#[test]
#[ignore = "báo cáo số liệu, không kiểm gì"]
fn id_drift_report() {
    let one = |k: usize| {
        let mut v = [0; 9];
        v[k] = 100;
        v
    };
    let mut rows = vec![
        ("eye_size", one(0)),
        ("eye_distance", one(1)),
        ("face_width", one(2)),
        ("jaw_vline", one(3)),
        ("chin", one(4)),
        ("nose_width", one(5)),
        ("nose_length", one(6)),
        ("mouth_size", one(7)),
        ("smile", one(8)),
        ("AC-R05-05", AC05),
        ("all +100", [100; 9]),
        ("all -100", [-100; 9]),
    ];
    // góc của không gian slider có id_drift trung vị lớn nhất
    let median = |v: [i8; 9]| {
        let mut d: Vec<f64> = FACES
            .iter()
            .map(|f| f.drift(&f.controls(&params(v))))
            .collect();
        d.sort_by(f64::total_cmp);
        (d[25], d[49])
    };
    let corner = |bits: u16| std::array::from_fn(|k| if bits >> k & 1 == 1 { 100 } else { -100 });
    let worst = (0..512u16)
        .map(corner)
        .max_by(|&a, &b| median(a).0.total_cmp(&median(b).0))
        .expect("512 corners");
    rows.push(("worst corner", worst));
    for (name, v) in rows {
        let (mid, max) = median(v);
        let m: Vec<LiquifyMetrics> = FACES.iter().map(|f| f.measure(&params(v))).collect();
        let mut disp: Vec<f32> = m.iter().map(|m| m.disp_max_pct).collect();
        disp.sort_by(f32::total_cmp);
        let count = |why| m.iter().filter(|m| m.limited.contains(&why)).count();
        eprintln!(
            "{name} {v:?}: drift {mid:.4} / {max:.4}, disp {:.2} / {:.2} %, fold {}, identity {}",
            disp[25],
            disp[49],
            count(Limited::Fold),
            count(Limited::Identity)
        );
    }
}

/// Chi phí bộ giữ so với ngân sách 3 ms/mặt: `--release … -- --ignored --nocapture guard_cost`.
#[test]
#[ignore = "đo thời gian: chạy bản release trên máy rảnh"]
fn guard_cost_report() {
    // ×1: không bị giới hạn; ×4: phải tìm λ_fold
    for k in [1.0, 4.0] {
        let mut ms = [const { Vec::new() }; 4];
        let mut fold = 0;
        for face in &*FACES {
            let c = times(&face.controls(&params(AC05)), k);
            let mut time = |slot: usize, f: &mut dyn FnMut()| {
                let t = std::time::Instant::now();
                f();
                ms[slot].push(t.elapsed().as_secs_f64() * 1e3);
            };
            let grid = solve(&face.frame, &c);
            time(0, &mut || {
                std::hint::black_box(solve(&face.frame, &c));
            });
            time(1, &mut || {
                std::hint::black_box(jacobians(&grid).fold(0.0, f64::max));
            });
            time(2, &mut || {
                let field = FieldSpline::new(&grid);
                for &p in &face.px {
                    std::hint::black_box(field.forward(p));
                }
            });
            time(3, &mut || {
                fold += i32::from(face.guard(&c).limited.contains(&Limited::Fold));
            });
        }
        for (name, v) in ["solve", "det J 257²", "478 forward", "guard"]
            .iter()
            .zip(&mut ms)
        {
            v.sort_by(f64::total_cmp);
            eprintln!("x{k} {name}: p50 {:.2} ms, p95 {:.2} ms", v[25], v[47]);
        }
        eprintln!("x{k}: fold {fold}/50");
    }
}
