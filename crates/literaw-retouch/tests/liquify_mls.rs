//! SPEC-R05: hệ mặt, landmark phái sinh, mô hình slider và trường TPS (T-R05-03).
#![allow(
    clippy::expect_used,
    clippy::float_cmp, // trường 0 phải đúng từng bit
    clippy::many_single_char_names // ký hiệu theo contract
)]
use literaw_ai::face::{LANDMARK_COUNT, Point3N, regions as r};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Geometry;
use literaw_retouch::liquify::{
    Caps, ControlSet, Derived, FaceFrame, FieldSpline, GRID_N, LiquifyError, LiquifyFaceParams,
    LiquifyMetrics, Tps, V2, control_ids, controls, falloff, guard, landmarks_px, scale_to_caps,
    solve,
};

#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

type Edit = fn(&mut LiquifyFaceParams, i8);

const SLIDERS: [(&str, Edit); 9] = [
    ("eye_size", |p, v| p.eye_size = v),
    ("eye_distance", |p, v| p.eye_distance = v),
    ("face_width", |p, v| p.face_width = v),
    ("jaw_vline", |p, v| p.jaw_vline = v),
    ("chin", |p, v| p.chin = v),
    ("nose_width", |p, v| p.nose_width = v),
    ("nose_length", |p, v| p.nose_length = v),
    ("mouth_size", |p, v| p.mouth_size = v),
    ("smile", |p, v| p.smile = v),
];
/// Trần tuyệt đối REQ-R05-04, %.
const CAPS: [f64; 9] = [15.0, 6.0, 10.0, 10.0, 9.0, 12.0, 6.0, 10.0, 4.0];

fn one(k: usize, v: i8) -> LiquifyFaceParams {
    let mut p = LiquifyFaceParams::default();
    SLIDERS[k].1(&mut p, v);
    p
}

fn nme(name: &str) -> u16 {
    r::NME34
        .iter()
        .find(|(n, _)| *n == name)
        .expect("NME34 name")
        .1
}

#[allow(clippy::cast_possible_truncation)]
fn points(pts: impl Iterator<Item = [f64; 3]>) -> Box<[Point3N; LANDMARK_COUNT]> {
    let v: Vec<Point3N> = pts
        .map(|[x, y, z]| Point3N {
            x: x as f32,
            y: y as f32,
            z: z as f32,
        })
        .collect();
    match v.into_boxed_slice().try_into() {
        Ok(p) => p,
        Err(v) => panic!("{} landmarks", v.len()),
    }
}

struct Face {
    px: Vec<V2>,
    frame: FaceFrame,
    derived: Derived,
}

impl Face {
    fn new(face: &syn_face::SynFace) -> Self {
        let px: Vec<V2> = face.iter().map(|p| V2::new(p[0], p[1])).collect();
        let frame = FaceFrame::new(&px).expect("frame");
        let derived = Derived::new(&frame, &px, &points(face.iter().copied())).expect("derived");
        Self { px, frame, derived }
    }

    fn controls(&self, p: &LiquifyFaceParams) -> ControlSet {
        controls(&self.frame, &self.px, &self.derived, p)
    }

    /// 478 landmark trên ảnh sau warp.
    fn warp(&self, p: &LiquifyFaceParams) -> Vec<V2> {
        let field = FieldSpline::new(&solve(&self.frame, &self.controls(p)));
        self.px.iter().map(|&p| field.forward(p)).collect()
    }

    /// Số đo từng bộ phận của trường đã qua bộ giữ hình học.
    #[allow(clippy::cast_possible_truncation)]
    fn measure(&self, p: &LiquifyFaceParams) -> LiquifyMetrics {
        let field = |c: &ControlSet| solve(&self.frame, c);
        let g = guard(&self.frame, &self.px, &self.controls(p), field);
        let field = FieldSpline::new(&g.grid);
        let q: Vec<V2> = self.px.iter().map(|&p| field.forward(p)).collect();
        let v = self.parts(&q).map(|v| v as f32);
        LiquifyMetrics {
            eye_pct: [v[0], v[0], v[0].abs()],
            eye_distance_pct: v[1],
            face_width_pct: v[2],
            jaw_pct: v[3],
            chin_pct: v[4],
            nose_width_pct: v[5],
            nose_length_pct: v[6],
            mouth_pct: v[7],
            smile_pct: v[8],
            lambda_eff: g.lambda_eff as f32,
            ..LiquifyMetrics::default()
        }
    }

    /// Độ rộng viền mặt tại τ, theo hai điểm vật chất của mặt gốc.
    fn width(&self, q: &[V2], tau: f64) -> f64 {
        let xi = |v: V2| self.frame.to_face(v).x;
        let eta = |i: u16| self.frame.to_face(self.px[usize::from(i)]).y;
        let eye = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
        let y = eye + tau * (eta(self.derived.chin_tip) - eye);
        let mut ends = [0.0; 2];
        for (k, &a) in r::FACE_OVAL.iter().enumerate() {
            let b = r::FACE_OVAL[(k + 1) % r::FACE_OVAL.len()];
            if (eta(a) - y) * (eta(b) - y) <= 0.0 {
                let s = (y - eta(a)) / (eta(b) - eta(a));
                let (qa, qb) = (q[usize::from(a)], q[usize::from(b)]);
                let side = usize::from(xi(self.px[usize::from(a)]) > 0.0);
                ends[side] = xi(qa + (qb - qa) * s);
            }
        }
        ends[1] - ends[0]
    }

    /// % đổi của 9 bộ phận (`liquify-models.md` §3), đo trên landmark NME34.
    fn parts(&self, q: &[V2]) -> [f64; 9] {
        let ratio = |f: &dyn Fn(&[V2]) -> f64| 100.0 * (f(q) / f(&self.px) - 1.0);
        let gap = |a: &str, b: &str| {
            let (a, b) = (usize::from(nme(a)), usize::from(nme(b)));
            ratio(&|p| (p[a] - p[b]).norm())
        };
        let brow_to_tip = |p: &[V2]| {
            let ids = [r::BROW_LEFT, r::BROW_RIGHT].concat();
            let sum = ids
                .iter()
                .fold(V2::default(), |s, &i| s + p[usize::from(i)]);
            (sum * 0.05 - p[usize::from(self.derived.nose_tip)]).norm()
        };
        let corners = [nme("mouth_corner_left"), nme("mouth_corner_right")].map(usize::from);
        let mouth = (self.px[corners[0]] - self.px[corners[1]]).norm();
        let lift = |i: usize| -100.0 * (q[i] - self.px[i]).dot(self.frame.y_hat) / mouth;
        [
            f64::midpoint(
                gap("eye_left_outer", "eye_left_inner"),
                gap("eye_right_outer", "eye_right_inner"),
            ),
            gap("iris_left", "iris_right"),
            ratio(&|p| self.width(p, 0.5)),
            ratio(&|p| self.width(p, 0.8)),
            gap("subnasale", "chin"),
            gap("nose_ala_left", "nose_ala_right"),
            ratio(&brow_to_tip),
            gap("mouth_corner_left", "mouth_corner_right"),
            f64::midpoint(lift(corners[0]), lift(corners[1])),
        ]
    }
}

fn faces() -> Vec<Face> {
    (0..50)
        .map(|n| Face::new(&syn_face::variant(n, 15.0)))
        .collect()
}

fn geom_map(exif: u8, size: (u32, u32), k1: f64) -> GeomMap {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    let distortion = DistortionModel::Poly3 { k1 };
    let lens = LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca: TcaModel::None,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    };
    let source = SourceFrame {
        size,
        exif,
        focal_35mm: None,
    };
    GeomMap::of_image(&Geometry::default(), &source, Some(lens))
}

// TC-UNIT-LIQ-002 (AC-R05-02): landmark khung O → px N15 qua méo ống kính, xoay EXIF và mức pyramid.
#[test]
fn tc_unit_liq_002_landmarks_follow_geom_map_to_the_render_level() {
    let size = (6000, 4000);
    for exif in [1, 3, 5, 6, 8] {
        let map = geom_map(exif, size, 0.03);
        for roll in [0.0, 25.0, -40.0] {
            // tham chiếu ở khung S, lệch tâm để méo ống kính có tác dụng
            let truth: Vec<V2> = syn_face::canonical(roll)
                .iter()
                .map(|p| V2::new(p[0] + 1800.0, p[1] + 1600.0))
                .collect();
            let oriented = truth.iter().map(|p| {
                let [x, y] = map.source_to_oriented([p.x, p.y]).expect("inside");
                [x, y, 0.0]
            });
            let landmarks = points(oriented);
            for level in [1.0, 0.25] {
                let px = landmarks_px(&landmarks, [level; 2], |o| map.oriented_to_source(o))
                    .expect("inside");
                for (p, t) in px.iter().zip(&truth) {
                    assert!((*p - *t * level).norm() <= 0.5, "{p:?} {t:?}");
                }
                let frame = FaceFrame::new(&px).expect("frame");
                let (s, c) = roll.to_radians().sin_cos();
                let sin = frame.x_hat.x * s - frame.x_hat.y * c;
                assert!(sin.abs() <= 0.5_f64.to_radians().sin(), "roll {roll}");
                assert!(frame.x_hat.x * c + frame.x_hat.y * s > 0.0);
                assert!((frame.w - 1500.0 * level).abs() < 200.0 * level);
            }
        }
    }
}

// TC-UNIT-LIQ-002: lens thật sự làm lệch, và landmark ngoài ảnh bị từ chối.
#[test]
fn tc_unit_liq_002_frame_errors() {
    let map = geom_map(1, (6000, 4000), 0.03);
    let moved = map.oriented_to_source([0.3, 0.3]).expect("inside");
    assert!((moved[0] - 1800.0).abs() > 5.0, "{moved:?}");

    let outside = points((0..LANDMARK_COUNT).map(|_| [1.5, 0.5, 0.0]));
    assert_eq!(
        landmarks_px(&outside, [1.0; 2], |o| map.oriented_to_source(o)),
        Err(LiquifyError::FaceCutByFrame)
    );
    assert_eq!(FaceFrame::new(&[]), Err(LiquifyError::NoLandmarks));
    for bad in [0.0, f64::NAN] {
        let px = vec![V2::new(bad, bad); LANDMARK_COUNT];
        assert_eq!(FaceFrame::new(&px), Err(LiquifyError::FaceTooSmall));
    }
}

// TC-UNIT-LIQ-002: quy tắc phái sinh khớp NME34 trên mặt chuẩn.
#[test]
fn tc_unit_liq_002_derived_landmarks_match_nme34() {
    let want = Derived {
        chin_tip: nme("chin"),
        nose_tip: nme("nose_tip"),
        subnasale: nme("subnasale"),
        nose_alar_left: nme("nose_ala_left"),
        nose_alar_right: nme("nose_ala_right"),
        mouth_corner_left: nme("mouth_corner_left"),
        mouth_corner_right: nme("mouth_corner_right"),
    };
    for roll in [0.0, 25.0, -40.0] {
        assert_eq!(Face::new(&syn_face::canonical(roll)).derived, want);
        // khung S lật gương (EXIF 2/4/5/7)
        let mut flipped = syn_face::canonical(roll);
        for p in &mut flipped {
            p[0] = -p[0];
        }
        assert_eq!(Face::new(&flipped).derived, want);
    }
}

// TC-UNIT-LIQ-002: mỗi slider dịch đúng tập landmark của nó, tuyến tính theo t.
#[test]
fn tc_unit_liq_002_sliders_move_only_their_landmarks_linearly() {
    for roll in [0.0, 25.0, -40.0] {
        let face = Face::new(&syn_face::canonical(roll));
        let ids = control_ids(&face.derived);
        let eta = |i: u16| face.frame.to_face(face.px[usize::from(i)]).y;
        let eye = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
        let tau = |i: u16| (eta(i) - eye) / (eta(nme("chin")) - eye);
        let is_eye = |i: u16| {
            r::EYE_LEFT.contains(&i) || r::EYE_RIGHT.contains(&i) || (468..478).contains(&i)
        };
        let is_oval = |i: u16| r::FACE_OVAL.contains(&i);
        let is_lip = |i: u16| r::LIPS_OUTER.contains(&i) || r::LIPS_INNER.contains(&i);
        let mouth = (face.px[usize::from(nme("mouth_corner_left"))]
            - face.px[usize::from(nme("mouth_corner_right"))])
        .norm();
        let near_corner = |i: u16| {
            ["mouth_corner_left", "mouth_corner_right"].iter().any(|n| {
                (face.px[usize::from(i)] - face.px[usize::from(nme(n))]).norm() < 0.25 * mouth
            })
        };
        let allowed: [&dyn Fn(u16) -> bool; 9] = [
            &is_eye,
            &is_eye,
            &|i| is_oval(i) && tau(i) > 0.0,
            &|i| is_oval(i) && tau(i) > 0.4,
            &|i| is_oval(i) && tau(i) >= 0.85,
            &|i| r::NOSE.contains(&i),
            &|i| {
                (r::NOSE.contains(&i) || i == nme("nose_tip"))
                    && eta(i) > eta(nme("nose_tip")) - 0.02
            },
            &is_lip,
            &|i| is_lip(i) && near_corner(i),
        ];
        for (k, (name, _)) in SLIDERS.iter().enumerate() {
            let full = face.controls(&one(k, 100));
            let half = face.controls(&one(k, 50));
            assert_eq!(full.p.len(), ids.len() + 24);
            let mut moved = 0;
            for (n, (p, q)) in full.p.iter().zip(&full.q).enumerate() {
                let d = *q - *p;
                let ok = ids.get(n).is_some_and(|&i| allowed[k](i));
                if d.norm() > 1e-6 * face.frame.w {
                    moved += 1;
                    assert!(ok, "{name}: control {n} must not move");
                }
                let linear = (half.q[n] - half.p[n]) * 2.0 - d;
                assert!(linear.norm() <= 1e-6, "{name}: not linear");
            }
            assert!(moved >= 2, "{name} moved {moved}");
            if k != 8 {
                let minus = face.controls(&one(k, -100));
                for n in 0..full.p.len() {
                    let sum = (minus.q[n] - minus.p[n]) + (full.q[n] - full.p[n]);
                    assert!(sum.norm() <= 1e-6, "{name}: not odd");
                }
            }
        }

        // tổng dịch = Σ_k d_i^k
        let mut all = LiquifyFaceParams::default();
        let mut sum = vec![V2::default(); ids.len() + 24];
        for (k, (_, set)) in SLIDERS.iter().enumerate() {
            set(&mut all, 100);
            let c = face.controls(&one(k, 100));
            for (s, (p, q)) in sum.iter_mut().zip(c.p.iter().zip(&c.q)) {
                *s = *s + (*q - *p);
            }
        }
        let c = face.controls(&all);
        for (s, (p, q)) in sum.iter().zip(c.p.iter().zip(&c.q)) {
            assert!((*q - *p - *s).norm() <= 1e-6);
        }
    }
}

/// Trung vị và cực đại của |% đổi| trên 50 mặt, theo slider `k` tại `v`.
fn change(faces: &[Face], k: usize, v: i8) -> (f64, f64) {
    let mut pct: Vec<f64> = faces
        .iter()
        .map(|f| f.parts(&f.warp(&one(k, v)))[k])
        .collect();
    assert!(
        pct.iter()
            .all(|p| p.signum() == f64::from(v).signum() || k == 3)
    );
    for p in &mut pct {
        *p = p.abs();
    }
    pct.sort_by(f64::total_cmp);
    (f64::midpoint(pct[24], pct[25]), pct[49])
}

/// AC-R05-03 cho một slider: trung vị = trần ±5 %, không mặt nào vượt trần +10 %.
fn cap_errors(faces: &[Face], sliders: &[usize]) -> Vec<String> {
    let mut bad = Vec::new();
    for &k in sliders {
        for v in [100, -100] {
            if k == 8 && v < 0 {
                continue;
            }
            let (median, max) = change(faces, k, v);
            let line = format!(
                "{} {v}: median {median:.2} max {max:.2} cap {}",
                SLIDERS[k].0, CAPS[k]
            );
            eprintln!("{line}");
            if (median / CAPS[k] - 1.0).abs() > 0.05 || max > 1.1 * CAPS[k] {
                bad.push(line);
            }
        }
    }
    bad
}

// TC-UNIT-LIQ-003 (AC-R05-03): từng slider ở ±100 khớp trần.
#[test]
fn tc_unit_liq_003_absolute_caps() {
    let bad = cap_errors(&faces(), &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert!(bad.is_empty(), "{bad:#?}");
}

// TC-UNIT-LIQ-003 (AC-R05-03, REQ-R05-10): slider cộng dồn lên một bộ phận; `scale_to_caps` không
// kèm trần nào khác vẫn giữ mọi bộ phận trong trần tuyệt đối.
#[test]
fn tc_unit_liq_003_combinations_stay_inside_every_absolute_cap() {
    let faces = faces();
    let combos: [(&str, [i8; 9]); 5] = [
        ("mouth_size + smile", [0, 0, 0, 0, 0, 0, 0, 100, 100]),
        ("face_width - jaw_vline", [0, 0, -100, 100, 0, 0, 0, 0, 0]),
        ("chin - nose_length", [0, 0, 0, 0, 100, 0, -100, 0, 0]),
        ("all +100", [100; 9]),
        (
            "all -100",
            [-100, -100, -100, -100, -100, -100, -100, -100, 100],
        ),
    ];
    for (name, values) in combos {
        let mut p = LiquifyFaceParams::default();
        for ((_, set), v) in SLIDERS.iter().zip(values) {
            set(&mut p, v);
        }
        let mut raw = [0.0f64; 9];
        let mut kept = [0.0f64; 9];
        let mut lambda = 1.0f32;
        for face in &faces {
            let out = scale_to_caps(&p, &Caps::default(), |p| face.measure(p)).expect("no parts");
            assert_eq!(out.before, p);
            lambda = lambda.min(out.lambda);
            let (before, after) = (
                face.parts(&face.warp(&p)),
                face.parts(&face.warp(&out.after)),
            );
            for k in 0..9 {
                raw[k] = raw[k].max(before[k].abs());
                kept[k] = kept[k].max(after[k].abs());
                assert!(
                    after[k].abs() <= CAPS[k] + 1e-4,
                    "{name}: {} {}",
                    SLIDERS[k].0,
                    after[k]
                );
            }
            // λ lớn nhất: chỉ thu nhỏ khi có bộ phận vượt trần
            let over = (0..9).any(|k| before[k].abs() > CAPS[k]);
            assert!(over || out.lambda >= 1.0, "{name}: λ {}", out.lambda);
        }
        eprintln!("{name}: min λ {lambda:.3}, raw max {raw:.2?}, kept max {kept:.2?}");
        assert!(lambda < 1.0 && lambda > 0.3, "{name}: λ {lambda}");
    }
}

// TC-UNIT-LIQ-004 (AC-R05-04): d = 0 ⇒ u ≡ 0, đúng từng bit.
#[test]
fn tc_unit_liq_004_zero_sliders_give_exactly_zero_field() {
    for face in faces() {
        let c = face.controls(&LiquifyFaceParams::default());
        assert_eq!(c.p, c.q);
        let grid = solve(&face.frame, &c);
        assert_eq!(grid.u.len(), usize::from(GRID_N).pow(2));
        assert!(grid.u.iter().all(|u| *u == [0.0; 2]));
        assert_eq!(face.warp(&LiquifyFaceParams::default()), face.px);
    }
}

// TC-UNIT-LIQ-004: falloff C¹, và u, ∇u ≤ 1e-4 tại r = 1, bằng 0 ngoài elip.
#[test]
fn tc_unit_liq_004_field_vanishes_smoothly_at_the_ellipse() {
    let same = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
    same(falloff(0.0), 1.0);
    same(falloff(0.75), 1.0);
    same(falloff(0.875), 0.5);
    same(falloff(1.0), 0.0);
    same(falloff(3.0), 0.0);
    let h = 1e-6;
    for k in 0..=2000 {
        let r = f64::from(k) * 1e-3;
        let slope = |r: f64| (falloff(r + h) - falloff(r - h)) / (2.0 * h);
        assert!(slope(r) <= 1e-9);
        assert!((slope(r + 1e-3) - slope(r)).abs() < 0.1, "jump at {r}");
    }

    for face in faces() {
        let f = &face.frame;
        let field = Tps::new(f, &face.controls(&one(0, 50)));
        let u = |r: f64, a: f64| {
            let v = f.to_px(V2::new(1.1 * r * a.cos(), 0.9 * r * a.sin()));
            field.displacement(v)
        };
        for k in 0..360 {
            let a = f64::from(k).to_radians();
            assert!(u(1.0, a).norm() <= 1e-4);
            assert_eq!(u(1.0 + 1e-9, a), V2::default());
            // bước 1e-4 của bán kính ≥ 0,1 px
            let step = 1e-4 * f.h.min(f.w) * 0.9;
            let slope = (u(1.0, a) - u(1.0 - 1e-4, a)).norm() / step;
            assert!(slope <= 1e-4, "{slope}");
        }
    }
}

// REQ-R05-05 (CHG-0093): TPS làm trơn giữ nguyên trường affine (năng lượng uốn 0), và lệch điểm điều
// khiển của slider thật một lượng nhỏ nhưng khác 0.
#[test]
fn req_r05_05_smoothed_tps_reproduces_affine_fields_and_stays_close_to_controls() {
    for n in 0..10 {
        let face = Face::new(&syn_face::variant(n, 15.0));
        let f = &face.frame;
        let shift = |v: V2| {
            let d = v - f.c;
            V2::new(0.03 * d.x - 0.02 * d.y + 5.0, 0.01 * d.x + 0.04 * d.y - 3.0)
        };
        let c = face.controls(&LiquifyFaceParams::default());
        let affine = ControlSet {
            p: c.q.iter().map(|&q| q + shift(q)).collect(),
            q: c.q,
        };
        let field = Tps::new(f, &affine);
        for k in 0..100 {
            let (a, r) = (f64::from(k) * 2.4, 0.74 * (f64::from(k) / 100.0).sqrt());
            let v = f.to_px(V2::new(1.1 * r * a.cos(), 0.9 * r * a.sin()));
            assert!((field.displacement(v) - shift(v)).norm() < 1e-6);
        }

        let c = face.controls(&one(3, 100));
        let field = Tps::new(f, &c);
        let miss = c.p[..c.p.len() - 24]
            .iter()
            .zip(&c.q)
            .map(|(&p, &q)| (field.displacement(q) - (p - q)).norm() / f.w)
            .fold(0.0, f64::max);
        assert!(miss > 1e-6 && miss < 0.01, "{miss}");
    }
}

// TC-UNIT-LIQ-011 (REQ-R05-19, phần CPU): `f` là nghịch đảo của chính trường áp lên ảnh.
#[test]
fn tc_unit_liq_011_forward_inverts_the_applied_field() {
    let mut worst = 0.0f64;
    for face in faces().iter().take(20) {
        for k in 0..SLIDERS.len() {
            let grid = solve(&face.frame, &face.controls(&one(k, 100)));
            let field = FieldSpline::new(&grid);
            let at = |i: usize| 2.0 * f64::from(u16::try_from(i).expect("65")) / 64.0 - 1.0;
            for (i, u) in grid.u.iter().enumerate() {
                let v = face
                    .frame
                    .to_px(V2::new(1.1 * at(i % 65), 0.9 * at(i / 65)));
                let b = v + field.displacement(v);
                // CHG-0102: nội suy đúng nút trong lõi, giảm bậc năm trong dải biên.
                let radius = at(i % 65).hypot(at(i / 65));
                let t = (32.0 * radius - 31.0).clamp(0.0, 1.0);
                let weight = (1.0 - t).powi(3) * (1.0 + 3.0 * t + 6.0 * t * t);
                let expected = V2::new(u[0].into(), u[1].into()) * weight;
                assert!((b - v - expected).norm() < 1e-6);
                worst = worst.max((field.forward(b) - v).norm());
            }
            for &p in &face.px {
                let q = field.forward(p);
                worst = worst.max((q + field.displacement(q) - p).norm());
            }
        }
    }
    eprintln!("round trip {worst:.1e} px");
    assert!(worst <= 0.3, "{worst}");
}

// REQ-R05-05: hai lần giải cho kết quả giống hệt; trường theo px tỉ lệ với cỡ mặt.
#[test]
fn req_r05_05_field_is_deterministic_and_scales_with_the_face() {
    let small = syn_face::variant(5, 15.0);
    let mut large = small.clone();
    large.iter_mut().flatten().for_each(|v| *v *= 2.0);
    let (small, large) = (Face::new(&small), Face::new(&large));
    let p = one(3, 100);
    let grid = |f: &Face| solve(&f.frame, &f.controls(&p));
    let (a, b) = (grid(&small), grid(&large));
    assert_eq!(a, grid(&small));
    assert!(a.u.iter().any(|u| u[0].abs() > 1.0));
    for (a, b) in a.u.iter().zip(&b.u) {
        assert!((2.0 * a[0] - b[0]).abs() < 1e-3 && (2.0 * a[1] - b[1]).abs() < 1e-3);
    }
}

// Ngân sách §5: ≤ 3 ms/mặt trên CPU Tier B.
#[test]
#[ignore = "đo thời gian: chạy bản release trên máy rảnh"]
fn solve_grid_budget() {
    let face = Face::new(&syn_face::variant(1, 15.0));
    let mut ms: Vec<f64> = (0..200)
        .map(|_| {
            let t = std::time::Instant::now();
            let c = face.controls(&one(3, 100));
            std::hint::black_box(solve(&face.frame, &c));
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    eprintln!("p50 {:.2} ms, p95 {:.2} ms", ms[100], ms[190]);
    assert!(ms[100] <= 3.0);
}
