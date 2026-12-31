//! SPEC-R05: đoạn thẳng nền, độ cong TLS, `protect_lines`, loại người và cache (T-R05-05).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::many_single_char_names
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use literaw_ai::face::{LANDMARK_COUNT, Point3N, regions as r};
use literaw_ai::parsing::{Capability, MaskClass, MaskSet};
use literaw_retouch::liquify::{
    Derived, FaceFrame, FieldGrid, LineCache, LineCacheKey, LineSet, LiquifyFaceParams, MlsMode,
    V2, apply_protect_lines, build_person_exclusion, controls, detect_lines, forward_protected,
    guard, influence_bbox, is_segment_bent, jacobian_ok, measure_line_bend, min_line_length,
    person_exclusion_from_faces, person_exclusion_from_mask, protect_weight, sample_exclusion,
    segment_bend_px, segments_in_bbox, solve,
};

#[allow(dead_code)]
#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;
#[allow(dead_code)]
#[path = "../../literaw-testkit/tests/fixtures/syn_lines/scene.rs"]
mod syn_lines;

const MODE: MlsMode = MlsMode::Similarity;

struct Face {
    px: Vec<V2>,
    frame: FaceFrame,
    derived: Derived,
}

impl Face {
    fn from_pts(pts: &[[f64; 3]]) -> Self {
        let px: Vec<V2> = pts.iter().map(|p| V2::new(p[0], p[1])).collect();
        let frame = FaceFrame::new(&px).expect("frame");
        let lms: Vec<Point3N> = pts
            .iter()
            .map(|p| Point3N {
                x: p[0] as f32,
                y: p[1] as f32,
                z: p[2] as f32,
            })
            .collect();
        let lms: &[Point3N; LANDMARK_COUNT] = lms.as_slice().try_into().expect("478");
        let derived = Derived::new(&frame, &px, lms).expect("derived");
        Self { px, frame, derived }
    }

    /// Độ rộng viền mặt tại τ = 0,5 theo hệ mặt.
    fn width_mid(&self, q: &[V2]) -> f64 {
        let xi = |v: V2| self.frame.to_face(v).x;
        let eta = |i: u16| self.frame.to_face(self.px[usize::from(i)]).y;
        let eye = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
        let y = eye + 0.5 * (eta(self.derived.chin_tip) - eye);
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
}

fn dist_pt_seg(p: V2, a: V2, b: V2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    if l2 <= 1e-12 {
        return (p - a).norm();
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).norm()
}

/// Kiểm tra một đoạn phát hiện khớp đường chuẩn `truth` (góc ≤ 2°, hai đầu cách đường ≤ 4 px).
fn matches_truth(seg: [V2; 2], truth: &syn_lines::TruthLine) -> bool {
    let ta = V2::new(truth.a[0], truth.a[1]);
    let tb = V2::new(truth.b[0], truth.b[1]);
    let tu = (tb - ta) * (1.0 / (tb - ta).norm());
    let su = (seg[1] - seg[0]) * (1.0 / (seg[1] - seg[0]).norm());
    if tu.dot(su).abs() < 2.0_f64.to_radians().cos() {
        return false;
    }
    dist_pt_seg(seg[0], ta, tb) <= 4.0 && dist_pt_seg(seg[1], ta, tb) <= 4.0
}

/// Nội suy song tuyến trường lưới `FieldGrid` tại một điểm pixel.
fn sample_grid(grid: &FieldGrid, v: V2) -> V2 {
    let f = grid.frame.to_face(v);
    let u = (f.x / 1.1 + 1.0) * 0.5 * f64::from(grid.n - 1);
    let w = (f.y / 0.9 + 1.0) * 0.5 * f64::from(grid.n - 1);
    let max_i = f64::from(grid.n - 1);
    if !(0.0..=max_i).contains(&u) || !(0.0..=max_i).contains(&w) {
        return V2::default();
    }
    let i0 = (u.floor() as usize).min(usize::from(grid.n - 2));
    let j0 = (w.floor() as usize).min(usize::from(grid.n - 2));
    let fx = u - i0 as f64;
    let fy = w - j0 as f64;
    let n = usize::from(grid.n);
    let at = |i: usize, j: usize| {
        let [x, y] = grid.u[j * n + i];
        V2::new(x.into(), y.into())
    };
    let top = at(i0, j0) * (1.0 - fx) + at(i0 + 1, j0) * fx;
    let bot = at(i0, j0 + 1) * (1.0 - fx) + at(i0 + 1, j0 + 1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Nghịch đảo số đơn giản của trường lưới ngược `b(v) = v + u(v)` để kiểm chứng độ cong trên lưới thật.
fn invert_grid_point(grid: &FieldGrid, p_src: V2) -> V2 {
    let mut v = p_src;
    for _ in 0..12 {
        let err = (v + sample_grid(grid, v)) - p_src;
        v = v - err * 0.8;
        if err.norm() < 1e-4 {
            break;
        }
    }
    v
}

// TC-UNIT-LIQ-009 (AC-R05-09, REQ-R05-12..14):
// SYN-LINES với MaskClass::Person — phát hiện cả 4 đường nền (0,05·W, 0,2·W, 0,5·W, chéo),
// loại đường trên người; bend > 2 px khi tắt protect_lines, ≤ 1 px khi bật, và giảm % rộng mặt ≤ 20 %.
#[test]
fn tc_unit_liq_009_syn_lines_with_person_mask() {
    let scene = syn_lines::build(&syn_face::canonical(0.0), 1024, 682, 6000, 4000);
    let face_a = Face::from_pts(&scene.landmarks_analysis);
    let min_len = min_line_length(face_a.frame.w);

    let mask_set = person_mask_set(&scene);
    let excl = build_person_exclusion(
        Some(&mask_set),
        &[(&face_a.frame, &face_a.px)],
        scene.w,
        scene.h,
    );
    let segs = detect_lines(&scene.luma, scene.w, scene.h, &excl, min_len);
    assert_syn_lines_detected(&segs, &scene);

    // Kiểm tra độ cong khi face_width = -100, protect_lines tắt vs bật.
    let params_off = LiquifyFaceParams {
        face_width: -100,
        protect_lines: false,
        ..LiquifyFaceParams::default()
    };
    let c = controls(&face_a.frame, &face_a.px, &face_a.derived, &params_off);
    let line_set = LineSet {
        segments: segs.clone(),
        analysis_to_export: scene.analysis_to_export,
    };

    // Khi protect_lines tắt: đoạn 0,05·W cong > 2 px và được đếm.
    let off_bend = measure_line_bend(&line_set, |v| {
        forward_protected(&face_a.frame, &c, MODE, v, None, 0.0)
    });
    assert!(
        off_bend.max_px > 2.0,
        "khi tắt protect_lines, bend phải > 2 px, thực tế {}",
        off_bend.max_px
    );
    assert!(off_bend.count >= 1, "phải đếm ít nhất đoạn 0,05·W");

    // Đo riêng đoạn 0,05·W.
    let door_005 = segs
        .iter()
        .copied()
        .find(|&s| matches_truth(s, &scene.bg_lines[0]))
        .expect("door_005w");
    let bend_005_off = segment_bend_px(door_005, scene.analysis_to_export, |v| {
        forward_protected(&face_a.frame, &c, MODE, v, None, 0.0)
    });
    assert!(bend_005_off > 2.0, "door_005w bend {bend_005_off}");

    // Khi protect_lines bật: nhân trường trước kiểm Jacobian, det J đạt và mọi đoạn cong ≤ 1 px.
    let g_off = guard(
        &face_a.frame,
        &face_a.px,
        &c,
        |cs| solve(&face_a.frame, cs, MODE),
        |cs| {
            face_a
                .px
                .iter()
                .map(|&v| forward_protected(&face_a.frame, cs, MODE, v, None, 0.0))
                .collect()
        },
    );
    let g_on = guard(
        &face_a.frame,
        &face_a.px,
        &c,
        |cs| {
            let mut grid = solve(&face_a.frame, cs, MODE);
            apply_protect_lines(&mut grid, &segs, |v| {
                sample_exclusion(&excl, scene.w, scene.h, v)
            });
            grid
        },
        |cs| {
            face_a
                .px
                .iter()
                .map(|&v| {
                    let ex = sample_exclusion(&excl, scene.w, scene.h, v);
                    forward_protected(&face_a.frame, cs, MODE, v, Some(&segs), ex)
                })
                .collect()
        },
    );
    assert!(
        jacobian_ok(&g_on.grid),
        "trường sau protect_lines + guard không được gập"
    );

    let on_bend = measure_line_bend(&line_set, |v| {
        let ex = sample_exclusion(&excl, scene.w, scene.h, v);
        forward_protected(&face_a.frame, &g_on.controls, MODE, v, Some(&segs), ex)
    });
    assert!(
        on_bend.max_px <= 1.0,
        "khi bật protect_lines, mọi đoạn phải cong ≤ 1 px, thực tế {}",
        on_bend.max_px
    );
    assert_eq!(on_bend.count, 0);
    assert_grid_bend_and_face_width(
        &face_a,
        &line_set,
        &g_off.grid,
        &g_on.grid,
        off_bend,
        bend_005_off,
        on_bend,
    );
}

fn person_mask_set(scene: &syn_lines::SynLinesScene) -> MaskSet {
    let mut global = BTreeMap::new();
    global.insert(MaskClass::Person, scene.person_mask.clone());
    MaskSet {
        capability: Capability::Reduced,
        faceset_hash: [0; 32],
        mask_w: scene.w,
        mask_h: scene.h,
        global,
        faces: Vec::new(),
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    }
}

fn assert_syn_lines_detected(segs: &[[V2; 2]], scene: &syn_lines::SynLinesScene) {
    assert!(!segs.is_empty(), "phải phát hiện các đoạn thẳng nền");
    for truth in &scene.bg_lines {
        assert!(
            segs.iter().any(|&s| matches_truth(s, truth)),
            "thiếu đường nền {} trong {:?}",
            truth.name,
            segs
        );
    }
    for truth in &scene.person_lines {
        assert!(
            !segs.iter().any(|&s| matches_truth(s, truth)),
            "đường trên người {} không được coi là đường nền",
            truth.name
        );
    }
}

fn assert_grid_bend_and_face_width(
    face_a: &Face,
    line_set: &LineSet,
    grid_off: &FieldGrid,
    grid_on: &FieldGrid,
    off_bend: literaw_retouch::liquify::LineBend,
    bend_005_off: f64,
    on_bend: literaw_retouch::liquify::LineBend,
) {
    // Kiểm tra độ cong ngay trên lưới 65² thật (sau apply_protect_lines + guard).
    let on_grid_bend = measure_line_bend(line_set, |v| invert_grid_point(grid_on, v));
    assert!(
        on_grid_bend.max_px <= 1.0,
        "độ cong trên lưới 65² phải ≤ 1 px, thực tế {}",
        on_grid_bend.max_px
    );

    // % đổi độ rộng mặt giảm ≤ 20 % tương đối khi bật protect_lines.
    let q_off: Vec<V2> = face_a
        .px
        .iter()
        .map(|&v| invert_grid_point(grid_off, v))
        .collect();
    let q_on: Vec<V2> = face_a
        .px
        .iter()
        .map(|&v| invert_grid_point(grid_on, v))
        .collect();
    let w0 = face_a.width_mid(&face_a.px);
    let dw_off = (face_a.width_mid(&q_off) / w0 - 1.0).abs();
    let dw_on = (face_a.width_mid(&q_on) / w0 - 1.0).abs();
    assert!(dw_off > 0.05, "dw_off {dw_off}");
    let rel_drop = (dw_off - dw_on) / dw_off;
    assert!(
        rel_drop <= 0.20,
        "giảm độ rộng mặt tương đối {rel_drop:.3} > 0.20 (off {dw_off:.4}, on {dw_on:.4})"
    );
    eprintln!(
        "SYN-LINES (1024x682 → 6000x4000): off_max={:.2} px (door_005w={:.2} px, count={}), on_fwd_max={:.2} px, on_grid_max={:.2} px, face_width_rel_drop={:.2}%",
        off_bend.max_px,
        bend_005_off,
        off_bend.count,
        on_bend.max_px,
        on_grid_bend.max_px,
        rel_drop * 100.0
    );
}

// TC-UNIT-LIQ-009 (REQ-R05-12):
// Gộp đoạn cộng tuyến qua khe nhỏ trên nền, nhưng không gộp qua vùng người đã loại.
#[test]
fn tc_unit_liq_009_collinear_merge_and_person_gap() {
    let (w, h) = (256u32, 256u32);
    let mut luma = vec![0.8f32; (w * h) as usize];
    for y in 20..120 {
        for x in 128..w {
            luma[(y * w + x) as usize] = 0.2;
        }
    }
    for y in 128..230 {
        for x in 128..w {
            luma[(y * w + x) as usize] = 0.2;
        }
    }
    let merged = detect_lines(&luma, w, h, &[], 40.0);
    let vertical_merged: Vec<_> = merged
        .iter()
        .filter(|&&[a, b]| (a.x - 128.0).abs() <= 3.0 && (b.x - 128.0).abs() <= 3.0)
        .collect();
    assert_eq!(
        vertical_merged.len(),
        1,
        "phải gộp thành 1 đoạn: {merged:?}"
    );
    let span = (vertical_merged[0][1] - vertical_merged[0][0]).norm();
    assert!(span >= 195.0, "đoạn gộp phải dài ~210 px, thực tế {span}");

    let mut excl = vec![0.0f32; (w * h) as usize];
    for y in 118..130 {
        for x in 120..136 {
            excl[(y * w + x) as usize] = 1.0;
        }
    }
    let split = detect_lines(&luma, w, h, &excl, 40.0);
    let vertical_split: Vec<_> = split
        .iter()
        .filter(|&&[a, b]| (a.x - 128.0).abs() <= 3.0 && (b.x - 128.0).abs() <= 3.0)
        .collect();
    assert_eq!(
        vertical_split.len(),
        2,
        "không được gộp băng qua vùng người: {split:?}"
    );
}

// TC-UNIT-LIQ-009 (REQ-R05-12):
// Mask khác độ phân giải, mặt xoay roll 25°, nhiễu cảm biến và đầu vào suy biến.
#[test]
fn tc_unit_liq_009_noise_scaled_mask_rotated_and_edges() {
    use literaw_ai::face::Affine2;
    use literaw_ai::parsing::{MaskPlane, MaskSource};
    use std::sync::Arc;

    let (w, h) = (256u32, 256u32);
    // 1) MaskPlane ở nửa độ phân giải (to_analysis khác lưới) ánh xạ đúng lên ảnh analysis.
    let (small_w, small_h) = (128u32, 128u32);
    let mut small_data = vec![0u8; (small_w * small_h) as usize];
    for y in 50..70 {
        for x in 55..75 {
            small_data[(y * small_w + x) as usize] = 255;
        }
    }
    let half_plane = MaskPlane::new(
        small_w,
        small_h,
        Affine2 {
            m: [
                [1.0 / small_w as f32, 0.0, 0.0],
                [0.0, 1.0 / small_h as f32, 0.0],
            ],
        },
        Arc::from(small_data),
        0.9,
        MaskSource::Segmenter,
    );
    let scaled_excl = person_exclusion_from_mask(&half_plane, w, h);
    assert!(sample_exclusion(&scaled_excl, w, h, V2::new(128.0, 120.0)) >= 0.5);
    assert!(sample_exclusion(&scaled_excl, w, h, V2::new(20.0, 20.0)) < 0.5);

    // 2) Mặt xoay roll = 25° với fallback không có mask person: dải cổ xoay theo hệ mặt.
    let scene_rot = syn_lines::build(&syn_face::canonical(25.0), 1024, 682, 6000, 4000);
    let face_rot = Face::from_pts(&scene_rot.landmarks_analysis);
    let excl_rot =
        person_exclusion_from_faces(&[(&face_rot.frame, &face_rot.px)], scene_rot.w, scene_rot.h);
    let chin = face_rot.px[usize::from(face_rot.derived.chin_tip)];
    let neck_mid = chin + face_rot.frame.y_hat * (0.3 * face_rot.frame.h);
    assert!(
        sample_exclusion(&excl_rot, scene_rot.w, scene_rot.h, neck_mid) >= 0.5,
        "dải cổ hình học phải xoay theo hệ mặt"
    );

    // 3) SYN-LINES thêm nhiễu cảm biến σ ≈ 0,015: vẫn tìm đủ 4 đường nền và 0 đường trên người.
    let mut noisy = syn_lines::build(&syn_face::canonical(0.0), 1024, 682, 6000, 4000);
    let mut state = 0x1234_5678_9ABC_DEF0u64;
    for px in &mut noisy.luma {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let u = ((z ^ (z >> 31)) >> 40) as f32 / ((1u32 << 24) as f32) - 0.5;
        *px = (*px + u * 0.04).clamp(0.0, 1.0);
    }
    let face_n = Face::from_pts(&noisy.landmarks_analysis);
    let excl_n = person_exclusion_from_mask(&noisy.person_mask, noisy.w, noisy.h);
    let segs_n = detect_lines(
        &noisy.luma,
        noisy.w,
        noisy.h,
        &excl_n,
        min_line_length(face_n.frame.w),
    );
    for truth in &noisy.bg_lines {
        assert!(
            segs_n.iter().any(|&s| matches_truth(s, truth)),
            "thiếu đường nền {} dưới nhiễu",
            truth.name
        );
    }
    for truth in &noisy.person_lines {
        assert!(
            !segs_n.iter().any(|&s| matches_truth(s, truth)),
            "đường người {} lọt qua dưới nhiễu",
            truth.name
        );
    }

    // 4) Đầu vào suy biến không panic.
    assert!(detect_lines(&[], 0, 0, &[], 40.0).is_empty());
    assert!(detect_lines(&[0.5; 4], 2, 2, &[], 40.0).is_empty());
    assert!(detect_lines(&[0.5; 10], 5, 5, &[], 40.0).is_empty());
    assert!(detect_lines(&[0.5; 25], 5, 5, &[], f32::NAN).is_empty());
    let zero_grid = solve(
        &face_n.frame,
        &controls(
            &face_n.frame,
            &face_n.px,
            &face_n.derived,
            &LiquifyFaceParams::default(),
        ),
        MODE,
    );
    assert!(influence_bbox(&zero_grid, noisy.analysis_to_export, 10.0).is_none());
}

// TC-UNIT-LIQ-009 (AC-R05-09, REQ-R05-12):
// Fallback khi thiếu mask `person` (Basic/None): loại `face_oval` giãn 0,1·W và dải cổ hình học.
#[test]
fn tc_unit_liq_009_fallback_excludes_face_and_neck_without_person_mask() {
    let scene = syn_lines::build(&syn_face::canonical(0.0), 1024, 682, 6000, 4000);
    let face_a = Face::from_pts(&scene.landmarks_analysis);
    let min_len = min_line_length(face_a.frame.w);

    // Không có MaskSet ⇒ dùng fallback mặt + cổ.
    let excl = build_person_exclusion(None, &[(&face_a.frame, &face_a.px)], scene.w, scene.h);
    let excl_direct = person_exclusion_from_faces(&[(&face_a.frame, &face_a.px)], scene.w, scene.h);
    assert_eq!(excl, excl_direct);

    let segs = detect_lines(&scene.luma, scene.w, scene.h, &excl, min_len);
    // Đường trong mặt và trong dải cổ bị loại hoàn toàn.
    for name in ["face_stripe", "neck_stripe"] {
        let truth = scene
            .person_lines
            .iter()
            .find(|t| t.name == name)
            .expect("truth");
        assert!(
            !segs.iter().any(|&s| matches_truth(s, truth)),
            "fallback phải loại {name}"
        );
    }
    // Các đường nền ngoài vùng mặt giãn 0,1·W (0,2·W, 0,5·W, chéo) vẫn được phát hiện.
    for name in ["door_020w", "door_050w", "diagonal"] {
        let truth = scene
            .bg_lines
            .iter()
            .find(|t| t.name == name)
            .expect("truth");
        assert!(
            segs.iter().any(|&s| matches_truth(s, truth)),
            "fallback vẫn phải phát hiện {name}"
        );
    }
}

// TC-UNIT-LIQ-009 (REQ-R05-12):
// MaskClass::Person giãn đĩa 3 px và loại pixel ≥ 0,5, giữ pixel < 0,5.
#[test]
fn tc_unit_liq_009_person_mask_threshold_and_dilation() {
    use literaw_ai::face::Affine2;
    use literaw_ai::parsing::{MaskPlane, MaskSource};
    use std::sync::Arc;

    let (w, h) = (64u32, 64u32);
    let mut data = vec![0u8; (w * h) as usize];
    // Pixel đạt ngưỡng ≥ 0,5 (128/255) tại (32, 32); pixel dưới ngưỡng (127/255) tại (10, 10).
    data[32 * w as usize + 32] = 128;
    data[10 * w as usize + 10] = 127;
    let plane = MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        Arc::from(data),
        0.95,
        MaskSource::Segmenter,
    );
    let excl = person_exclusion_from_mask(&plane, w, h);
    let at = |x: usize, y: usize| excl[y * w as usize + x];
    assert!(at(10, 10) < 0.5, "127/255 < 0,5 không được loại");
    assert!(at(32, 32) >= 0.5, "tâm phải bị loại");
    assert!(
        at(35, 32) >= 0.5,
        "khoảng cách 3 px phải nằm trong vùng giãn"
    );
    assert!(
        at(34, 34) >= 0.5,
        "(2,2) có r² = 8 ≤ 9 phải nằm trong vùng giãn"
    );
    assert!(at(35, 33) < 0.5, "(3,1) có r² = 10 > 9 phải ngoài đĩa 3 px");
    assert!(at(36, 32) < 0.5, "khoảng cách 4 px phải ngoài vùng giãn");
}

// TC-UNIT-LIQ-009 (REQ-R05-12):
// Cache theo (khóa A01, khóa mask loại người) không phụ thuộc tham số liquify và xác định bit-exact.
#[test]
fn tc_unit_liq_009_cache_is_independent_of_liquify_params_and_deterministic() {
    let scene = syn_lines::build(&syn_face::canonical(0.0), 512, 341, 6000, 4000);
    let excl = person_exclusion_from_mask(&scene.person_mask, scene.w, scene.h);
    let key = LineCacheKey::from_buffers(&scene.luma, &excl);
    let cache = LineCache::new(4);
    let calls = AtomicUsize::new(0);

    let first = cache.get_or_detect(key, scene.analysis_to_export, || {
        calls.fetch_add(1, Ordering::Relaxed);
        detect_lines(&scene.luma, scene.w, scene.h, &excl, 40.0)
    });
    let second = cache.get_or_detect(key, scene.analysis_to_export, || {
        calls.fetch_add(1, Ordering::Relaxed);
        detect_lines(&scene.luma, scene.w, scene.h, &excl, 40.0)
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1, "cache phải hit ở lần 2");
    assert_eq!(first, second);
    assert_eq!(cache.len(), 1);

    // Đổi mask loại người ⇒ khóa khác ⇒ miss cache.
    let mut excl2 = excl.clone();
    excl2[0] = 1.0;
    let key2 = LineCacheKey::from_buffers(&scene.luma, &excl2);
    assert_ne!(key, key2);
    let _ = cache.get_or_detect(key2, scene.analysis_to_export, || {
        calls.fetch_add(1, Ordering::Relaxed);
        detect_lines(&scene.luma, scene.w, scene.h, &excl2, 40.0)
    });
    assert_eq!(calls.load(Ordering::Relaxed), 2);

    // Chạy hai lần trực tiếp cho kết quả giống hệt từng bit.
    let a = detect_lines(&scene.luma, scene.w, scene.h, &excl, 40.0);
    let b = detect_lines(&scene.luma, scene.w, scene.h, &excl, 40.0);
    assert_eq!(a, b);
}

// TC-UNIT-LIQ-009 (REQ-R05-13, REQ-R05-14):
// Công thức TLS bend, ngưỡng cong max(2 px; 0,004·L), trọng số ω và bbox vùng ảnh hưởng.
#[test]
fn tc_unit_liq_009_bend_formula_protect_weight_and_influence_bbox() {
    // Đoạn thẳng không bị cong (tịnh tiến + xoay cứng): bend = 0.
    let seg = [V2::new(100.0, 50.0), V2::new(100.0, 350.0)];
    let rigid = segment_bend_px(seg, 3.0, |v| V2::new(v.y + 12.0, -v.x + 7.0));
    assert!(rigid < 1e-9, "phép cứng phải cho bend 0, thực tế {rigid}");

    // Đoạn bị đẩy parabol 4·4t(1−t) với 32 mẫu đều: trung bình = 80/31 px analysis,
    // nên lệch TLS cực đại ở hai đầu = 80/31 × 2 = 160/31 ≈ 5,16129 px export.
    let curved = segment_bend_px(seg, 2.0, |v| {
        let t = (v.y - 50.0) / 300.0;
        let bump = 4.0 * 4.0 * t * (1.0 - t); // đỉnh 4 px tại t = 0,5
        V2::new(v.x + bump, v.y)
    });
    assert!((curved - 160.0 / 31.0).abs() < 1e-9, "curved {curved}");
    assert!(is_segment_bent(2.01, 200.0));
    assert!(!is_segment_bent(2.0, 200.0));
    assert!(!is_segment_bent(3.5, 1000.0)); // 0,004 * 1000 = 4 px
    assert!(is_segment_bent(4.01, 1000.0));

    // Trọng số ω(v) của REQ-R05-14.
    let r = 40.0;
    assert!((protect_weight(V2::new(100.0, 200.0), &[seg], r, 0.0) - 1.0).abs() < 1e-12);
    assert!((protect_weight(V2::new(120.0, 200.0), &[seg], r, 0.0) - 1.0).abs() < 1e-12);
    assert!((protect_weight(V2::new(130.0, 200.0), &[seg], r, 0.0) - 0.5).abs() < 1e-12);
    assert!(protect_weight(V2::new(140.0, 200.0), &[seg], r, 0.0).abs() < 1e-12);
    // Trong vùng người (person_excl = 1) ⇒ ω = 0.
    assert!(protect_weight(V2::new(100.0, 200.0), &[seg], r, 1.0).abs() < 1e-12);

    // influence_bbox + segments_in_bbox.
    let scene = syn_lines::build(&syn_face::canonical(0.0), 512, 341, 6000, 4000);
    let face_a = Face::from_pts(&scene.landmarks_analysis);
    let p = LiquifyFaceParams {
        face_width: -100,
        ..LiquifyFaceParams::default()
    };
    let c = controls(&face_a.frame, &face_a.px, &face_a.derived, &p);
    let grid = solve(&face_a.frame, &c, MODE);
    let bbox = influence_bbox(&grid, scene.analysis_to_export, 0.1 * face_a.frame.w)
        .expect("phải có vùng ảnh hưởng");
    let near = [
        V2::new(face_a.frame.c.x, 10.0),
        V2::new(face_a.frame.c.x, 300.0),
    ];
    let far = [V2::new(5000.0, 10.0), V2::new(5000.0, 300.0)];
    let kept = segments_in_bbox(&[near, far], 40.0, bbox);
    assert_eq!(kept, vec![near]);
}

// TC-UNIT-LIQ-009 (ngân sách SPEC-R05 §5): phát hiện đoạn thẳng trên ảnh analysis 2048 ≤ 40 ms.
#[test]
#[ignore = "đo thời gian: chạy bản release trên máy rảnh"]
fn tc_unit_liq_009_detect_lines_budget_2048() {
    let scene = syn_lines::build(&syn_face::canonical(0.0), 2048, 1365, 6000, 4000);
    let excl = person_exclusion_from_mask(&scene.person_mask, scene.w, scene.h);
    let mut ms: Vec<f64> = (0..15)
        .map(|_| {
            let t = std::time::Instant::now();
            let segs =
                std::hint::black_box(detect_lines(&scene.luma, scene.w, scene.h, &excl, 40.0));
            assert!(!segs.is_empty());
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    eprintln!(
        "detect_lines 2048x1365: p50 {:.2} ms, p95 {:.2} ms, min {:.2} ms",
        ms[ms.len() / 2],
        ms[ms.len() * 19 / 20],
        ms[0]
    );
    assert!(ms[ms.len() / 2] <= 40.0);
}
