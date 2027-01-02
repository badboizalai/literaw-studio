//! Per-face and image-level liquify measurements (`REQ-R05-09`, `REQ-R05-23`,
//! `liquify-models.md` §4) and warped overlay geometry (`REQ-R05-22`).
#![forbid(unsafe_code)]

use std::f64::consts::TAU;

use literaw_ai::face::{LANDMARK_COUNT, regions as r};

use super::field::{ELLIPSE, GRID_N};
use super::lines::{LineSet, apply_protect_lines, measure_line_bend, sample_exclusion};
use super::{
    Caps, ControlSet, Derived, FaceFrame, FieldGrid, FieldSpline, ImageLiquifyMetrics, Limited,
    LiquifyFaceParams, LiquifyMetrics, ManualGrid, V2, asym_pct, control_ids, controls, guard,
    id_drift, scale_to_caps, solve,
};

/// Eye corner indices from `literaw_ai::face::regions::NME34` (verified in T-R05-03).
const EYE_LEFT_OUTER: usize = 263;
const EYE_LEFT_INNER: usize = 362;
const EYE_RIGHT_OUTER: usize = 33;
const EYE_RIGHT_INNER: usize = 133;

/// Number of vertices around the influence ellipse returned by [`overlay_geometry`].
const OVERLAY_ELLIPSE_SAMPLES: usize = 36;

/// Absolute part caps in percent (`REQ-R05-04`, `liquify-models.md` §3).
const ABS_PART_CAPS: [f32; 9] = [15.0, 6.0, 10.0, 10.0, 9.0, 12.0, 6.0, 10.0, 4.0];

/// Future face-embedding provider (`REQ-R05-23`, deferred after v1 per Q2).
///
/// Implementations must keep embeddings strictly in memory and never persist or log them.
pub trait FaceEmbedder: Send + Sync {
    /// Cosine similarity in `[-1, 1]` between aligned before/after face crops.
    fn cosine_similarity(&self, face_id: &str, before_px: &[V2], after_px: &[V2]) -> Option<f32>;
}

/// Embedding configuration for [`measure_face`]. Always disabled in v1 (`enabled = false`).
#[derive(Clone, Copy, Default)]
pub struct EmbedConfig<'a> {
    pub enabled: bool,
    pub embedder: Option<&'a dyn FaceEmbedder>,
}

/// Background line segments and person-exclusion mask for `protect_lines` and bend metrics.
#[derive(Clone, Copy)]
pub struct ProtectContext<'a> {
    pub lines: &'a LineSet,
    pub person_excl: &'a [f32],
    pub excl_w: u32,
    pub excl_h: u32,
}

/// Manual liquify grid paired with the long edge (px) of the coordinate space being measured.
#[derive(Clone, Copy)]
pub struct ManualContext<'a> {
    pub grid: &'a ManualGrid,
    pub long_edge_px: f64,
}

/// Result of solving and measuring one face's liquify field.
#[derive(Debug, Clone)]
pub struct SolvedFace {
    pub grid: FieldGrid,
    pub spline: FieldSpline,
    pub metrics: LiquifyMetrics,
}

/// Normalized `[0, 1]²` overlay geometry after warp (`REQ-R05-22`).
#[derive(Debug, Clone, PartialEq)]
pub struct LiquifyOverlayGeometry {
    pub control_points: Vec<[f32; 2]>,
    pub ellipse_points: Vec<[f32; 2]>,
}

/// Returns `true` if any of the 9 face liquify sliders is non-zero.
#[must_use]
pub fn params_active(p: &LiquifyFaceParams) -> bool {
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
    .iter()
    .any(|&v| v != 0)
}

/// Solves one face's TPS warp field with `protect_lines`, geometric guard (`det J` + `id_drift`),
/// absolute combination caps (`scale_to_caps`), and measures its [`LiquifyMetrics`].
///
/// Stored slider values in `params` are never mutated; combinations that exceed absolute caps are
/// solved from `scale_to_caps(...).after` (`liquify-models.md` §5).
#[must_use]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn solve_and_measure_face(
    face_id: String,
    frame: &FaceFrame,
    px: &[V2],
    derived: &Derived,
    params: &LiquifyFaceParams,
    protect: Option<ProtectContext<'_>>,
    manual: Option<ManualContext<'_>>,
    embed: EmbedConfig<'_>,
) -> SolvedFace {
    let lines = protect.map(|p| p.lines);
    if !params_active(params) {
        let grid = FieldGrid {
            frame: *frame,
            n: GRID_N,
            u: vec![[0.0; 2]; usize::from(GRID_N) * usize::from(GRID_N)],
        };
        let spline = FieldSpline::new(&grid);
        let metrics = measure_face(
            face_id,
            frame,
            px,
            derived,
            params,
            &spline,
            1.0,
            Vec::new(),
            manual,
            lines,
            embed,
        );
        return SolvedFace {
            grid,
            spline,
            metrics,
        };
    }

    let build_controls = |p: &LiquifyFaceParams| -> ControlSet {
        let mut c = controls(frame, px, derived, p);
        if p.protect_lines
            && let Some(ctx) = protect
        {
            apply_protect_lines(frame, &mut c, &ctx.lines.segments, |v| {
                sample_exclusion(ctx.person_excl, ctx.excl_w, ctx.excl_h, v)
            });
        }
        c
    };

    let solve_guarded = |p: &LiquifyFaceParams| {
        let c = build_controls(p);
        guard(frame, px, &c, |scaled| solve(frame, scaled))
    };

    let initial = solve_guarded(params);
    let initial_spline = FieldSpline::new(&initial.grid);
    #[allow(clippy::cast_possible_truncation)]
    let mut initial_metrics = measure_face(
        face_id.clone(),
        frame,
        px,
        derived,
        params,
        &initial_spline,
        initial.lambda_eff as f32,
        initial.limited.clone(),
        manual,
        lines,
        EmbedConfig::default(),
    );

    if !exceeds_abs_caps(&initial_metrics) {
        if embed.enabled {
            let q: Vec<V2> = px
                .iter()
                .map(|&p| forward_point(p, Some(&initial_spline), manual))
                .collect();
            initial_metrics.embed_sim = embed
                .embedder
                .and_then(|provider| provider.cosine_similarity(&face_id, px, &q))
                .filter(|v| v.is_finite());
        }
        return SolvedFace {
            grid: initial.grid,
            spline: initial_spline,
            metrics: initial_metrics,
        };
    }

    // Combination exceeded an absolute cap: solve from `scale_to_caps(...).after` (liquify-models.md §5).
    let scaled = scale_to_caps(params, &Caps::default(), |candidate| {
        let g = solve_guarded(candidate);
        let sp = FieldSpline::new(&g.grid);
        #[allow(clippy::cast_possible_truncation)]
        measure_face(
            face_id.clone(),
            frame,
            px,
            derived,
            candidate,
            &sp,
            g.lambda_eff as f32,
            g.limited,
            None,
            None,
            EmbedConfig::default(),
        )
    });

    match scaled {
        Ok(res) if res.after != *params => {
            let final_guard = solve_guarded(&res.after);
            let final_spline = FieldSpline::new(&final_guard.grid);
            #[allow(clippy::cast_possible_truncation)]
            let lambda_eff = (initial.lambda_eff as f32)
                .min(res.lambda)
                .min(final_guard.lambda_eff as f32);
            let mut limited = initial.limited;
            for flag in final_guard.limited {
                if !limited.contains(&flag) {
                    limited.push(flag);
                }
            }
            let metrics = measure_face(
                face_id,
                frame,
                px,
                derived,
                params,
                &final_spline,
                lambda_eff,
                limited,
                manual,
                lines,
                embed,
            );
            SolvedFace {
                grid: final_guard.grid,
                spline: final_spline,
                metrics,
            }
        }
        _ => {
            if embed.enabled {
                let q: Vec<V2> = px
                    .iter()
                    .map(|&p| forward_point(p, Some(&initial_spline), manual))
                    .collect();
                initial_metrics.embed_sim = embed
                    .embedder
                    .and_then(|provider| provider.cosine_similarity(&face_id, px, &q))
                    .filter(|v| v.is_finite());
            }
            SolvedFace {
                grid: initial.grid,
                spline: initial_spline,
                metrics: initial_metrics,
            }
        }
    }
}

/// Measures [`LiquifyMetrics`] for one face from the applied field (`REQ-R05-09`).
#[must_use]
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
pub fn measure_face(
    face_id: String,
    frame: &FaceFrame,
    px: &[V2],
    derived: &Derived,
    params: &LiquifyFaceParams,
    spline: &FieldSpline,
    lambda_eff: f32,
    limited: Vec<Limited>,
    manual: Option<ManualContext<'_>>,
    lines: Option<&LineSet>,
    embed: EmbedConfig<'_>,
) -> LiquifyMetrics {
    if px.len() != LANDMARK_COUNT {
        return LiquifyMetrics {
            face_id,
            lambda_eff,
            limited,
            ..LiquifyMetrics::default()
        };
    }

    let forward = |p: V2| forward_point(p, Some(spline), manual);
    let q: Vec<V2> = px.iter().map(|&p| forward(p)).collect();

    let pct_dist = |a: usize, b: usize| -> f32 {
        let base = (px[a] - px[b]).norm();
        if base <= 1e-9 {
            return 0.0;
        }
        (100.0 * ((q[a] - q[b]).norm() / base - 1.0)) as f32
    };

    let eye_left = pct_dist(EYE_LEFT_OUTER, EYE_LEFT_INNER);
    let eye_right = pct_dist(EYE_RIGHT_OUTER, EYE_RIGHT_INNER);
    let eye_pct = [eye_left, eye_right, eye_left.abs().max(eye_right.abs())];

    let eye_distance_pct = pct_dist(
        usize::from(r::IRIS_LEFT_CENTER),
        usize::from(r::IRIS_RIGHT_CENTER),
    );

    let width_pct = |tau: f64| -> f32 {
        let base = face_width_at_tau(frame, px, px, derived, tau);
        if base <= 1e-9 {
            return 0.0;
        }
        let after = face_width_at_tau(frame, px, &q, derived, tau);
        (100.0 * (after / base - 1.0)) as f32
    };
    let face_width_pct = width_pct(0.5);
    let jaw_pct = width_pct(0.8);

    let chin_pct = pct_dist(
        usize::from(derived.subnasale),
        usize::from(derived.chin_tip),
    );
    let nose_width_pct = pct_dist(
        usize::from(derived.nose_alar_left),
        usize::from(derived.nose_alar_right),
    );

    let brow_to_tip = |pts: &[V2]| -> f64 {
        let count = (r::BROW_LEFT.len() + r::BROW_RIGHT.len()) as f64;
        let sum = r::BROW_LEFT
            .iter()
            .chain(r::BROW_RIGHT)
            .fold(V2::default(), |acc, &i| acc + pts[usize::from(i)]);
        (sum * (1.0 / count) - pts[usize::from(derived.nose_tip)]).norm()
    };
    let base_nose_len = brow_to_tip(px);
    let nose_length_pct = if base_nose_len > 1e-9 {
        (100.0 * (brow_to_tip(&q) / base_nose_len - 1.0)) as f32
    } else {
        0.0
    };

    let mc_l = usize::from(derived.mouth_corner_left);
    let mc_r = usize::from(derived.mouth_corner_right);
    let mouth_pct = pct_dist(mc_l, mc_r);
    let mouth_w = (px[mc_l] - px[mc_r]).norm();
    let smile_pct = if mouth_w > 1e-9 {
        let lift = |i: usize| -100.0 * (q[i] - px[i]).dot(frame.y_hat) / mouth_w;
        f64::midpoint(lift(mc_l), lift(mc_r)) as f32
    } else {
        0.0
    };

    // disp_max_pct = 100 · max ||q_i - p_i|| / IOD on jaw_contour ∪ nose ∪ lips_outer (DEC-080).
    let eta = |i: u16| frame.to_face(px[usize::from(i)]).y;
    let eye_eta = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
    let max_disp = r::FACE_OVAL
        .iter()
        .filter(|&&i| eta(i) > eye_eta)
        .chain(r::NOSE)
        .chain(r::LIPS_OUTER)
        .map(|&i| (q[usize::from(i)] - px[usize::from(i)]).norm())
        .fold(0.0_f64, f64::max);
    let disp_max_pct = if frame.iod > 1e-9 {
        (100.0 * max_disp / frame.iod) as f32
    } else {
        0.0
    };

    let drift = id_drift(frame, px, &q) as f32;
    let asym = asym_pct(frame, px, &q) as f32;

    let embed_sim = if embed.enabled {
        embed
            .embedder
            .and_then(|provider| provider.cosine_similarity(&face_id, px, &q))
            .filter(|v| v.is_finite())
    } else {
        None
    };

    let (line_bend_max_px, line_bend_count) = match lines {
        Some(set) => {
            let in_ellipse: Vec<[V2; 2]> = set
                .segments
                .iter()
                .copied()
                .filter(|seg| segment_touches_ellipse(frame, *seg))
                .collect();
            if in_ellipse.is_empty() {
                (0.0, 0)
            } else {
                let subset = LineSet {
                    segments: in_ellipse,
                    analysis_to_export: set.analysis_to_export,
                };
                let bend = measure_line_bend(&subset, forward);
                (bend.max_px, bend.count)
            }
        }
        None => (0.0, 0),
    };

    let manual_active = manual.is_some_and(|m| manual_active_in_ellipse(frame, m));
    let active = params_active(params) || manual_active;

    LiquifyMetrics {
        face_id,
        active,
        eye_pct,
        eye_distance_pct,
        face_width_pct,
        jaw_pct,
        chin_pct,
        nose_width_pct,
        nose_length_pct,
        mouth_pct,
        smile_pct,
        disp_max_pct,
        id_drift: drift,
        asym_pct: asym,
        embed_sim,
        line_bend_max_px,
        line_bend_count,
        lambda_eff,
        limited,
    }
}

/// Measures background line bending across the whole image for composed face + manual fields.
#[must_use]
pub fn measure_image_lines(
    lines: &LineSet,
    faces: &[&FieldSpline],
    manual: Option<ManualContext<'_>>,
) -> ImageLiquifyMetrics {
    if lines.segments.is_empty() {
        return ImageLiquifyMetrics::default();
    }
    let bend = measure_line_bend(lines, |p| forward_composed(p, faces, manual));
    ImageLiquifyMetrics {
        image_line_bend_max_px: bend.max_px,
        image_line_bend_count: bend.count,
    }
}

/// Computes normalized `[0, 1]²` control landmark points and influence ellipse points after warp
/// (`REQ-R05-22`). Does not mutate any parameters.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn overlay_geometry(
    frame: &FaceFrame,
    px: &[V2],
    derived: &Derived,
    spline: Option<&FieldSpline>,
    manual: Option<ManualContext<'_>>,
    img_w: f64,
    img_h: f64,
) -> LiquifyOverlayGeometry {
    let inv_w = if img_w > 0.0 { 1.0 / img_w } else { 0.0 };
    let inv_h = if img_h > 0.0 { 1.0 / img_h } else { 0.0 };
    let norm = |p: V2| [(p.x * inv_w) as f32, (p.y * inv_h) as f32];

    let control_points = if px.len() == LANDMARK_COUNT {
        control_ids(derived)
            .into_iter()
            .map(|id| {
                let warped = forward_point(px[usize::from(id)], spline, manual);
                norm(warped)
            })
            .collect()
    } else {
        Vec::new()
    };

    let ellipse_points = (0..OVERLAY_ELLIPSE_SAMPLES)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let angle = (k as f64) * TAU / (OVERLAY_ELLIPSE_SAMPLES as f64);
            let (s, c) = angle.sin_cos();
            let p = frame.to_px(V2::new(ELLIPSE.x * c, ELLIPSE.y * s));
            let warped = forward_point(p, spline, manual);
            norm(warped)
        })
        .collect();

    LiquifyOverlayGeometry {
        control_points,
        ellipse_points,
    }
}

fn exceeds_abs_caps(m: &LiquifyMetrics) -> bool {
    let values = [
        m.eye_pct[2],
        m.eye_distance_pct,
        m.face_width_pct,
        m.jaw_pct,
        m.chin_pct,
        m.nose_width_pct,
        m.nose_length_pct,
        m.mouth_pct,
        m.smile_pct,
    ];
    values
        .iter()
        .zip(ABS_PART_CAPS)
        .any(|(&v, cap)| v.abs() > cap)
}

fn forward_point(p: V2, spline: Option<&FieldSpline>, manual: Option<ManualContext<'_>>) -> V2 {
    let after_face = spline.map_or(p, |s| s.forward(p));
    match manual {
        Some(m) if m.long_edge_px > 0.0 && !m.grid.is_zero() => {
            let inv = 1.0 / m.long_edge_px;
            m.grid.map_forward(after_face * inv) * m.long_edge_px
        }
        _ => after_face,
    }
}

/// Forward map for `b(v) = b_faces(b_manual(v))`: first invert `b_faces`, then apply `f_manual`.
fn forward_composed(p: V2, faces: &[&FieldSpline], manual: Option<ManualContext<'_>>) -> V2 {
    let after_faces = match faces {
        [] => p,
        [single] => single.forward(p),
        many => {
            // Fixed-point / damped iteration for overlapping face ellipses.
            let mut v = p;
            for _ in 0..24 {
                let u = many
                    .iter()
                    .fold(V2::default(), |acc, s| acc + s.displacement(v));
                let err = v + u - p;
                if err.norm() < 1e-6 {
                    break;
                }
                v = v - err * 0.75;
            }
            v
        }
    };
    match manual {
        Some(m) if m.long_edge_px > 0.0 && !m.grid.is_zero() => {
            let inv = 1.0 / m.long_edge_px;
            m.grid.map_forward(after_faces * inv) * m.long_edge_px
        }
        _ => after_faces,
    }
}

fn face_width_at_tau(
    frame: &FaceFrame,
    orig: &[V2],
    warped: &[V2],
    derived: &Derived,
    tau: f64,
) -> f64 {
    let xi = |v: V2| frame.to_face(v).x;
    let eta = |i: u16| frame.to_face(orig[usize::from(i)]).y;
    let eye = f64::midpoint(eta(r::IRIS_LEFT_CENTER), eta(r::IRIS_RIGHT_CENTER));
    let y = eye + tau * (eta(derived.chin_tip) - eye);
    let mut ends = [0.0; 2];
    for (k, &a) in r::FACE_OVAL.iter().enumerate() {
        let b = r::FACE_OVAL[(k + 1) % r::FACE_OVAL.len()];
        let (ea, eb) = (eta(a), eta(b));
        if (ea - y) * (eb - y) <= 0.0 && (eb - ea).abs() > 1e-12 {
            let s = (y - ea) / (eb - ea);
            let (qa, qb) = (warped[usize::from(a)], warped[usize::from(b)]);
            let side = usize::from(xi(orig[usize::from(a)]) > 0.0);
            ends[side] = xi(qa + (qb - qa) * s);
        }
    }
    (ends[1] - ends[0]).max(0.0)
}

fn segment_touches_ellipse(frame: &FaceFrame, [start, end]: [V2; 2]) -> bool {
    const SAMPLES: usize = 16;
    for k in 0..=SAMPLES {
        #[allow(clippy::cast_precision_loss)]
        let frac = k as f64 / SAMPLES as f64;
        let pt = start + (end - start) * frac;
        let face_pt = frame.to_face(pt);
        if (face_pt.x / ELLIPSE.x).hypot(face_pt.y / ELLIPSE.y) < 1.0 {
            return true;
        }
    }
    false
}

fn manual_active_in_ellipse(frame: &FaceFrame, manual: ManualContext<'_>) -> bool {
    if manual.grid.is_zero() || manual.long_edge_px <= 0.0 {
        return false;
    }
    for j in -4..=4 {
        for i in -4..=4 {
            let fx = f64::from(i) * 0.25 * ELLIPSE.x;
            let fy = f64::from(j) * 0.25 * ELLIPSE.y;
            if (fx / ELLIPSE.x).hypot(fy / ELLIPSE.y) <= 1.0 {
                let p = frame.to_px(V2::new(fx, fy));
                let disp = manual.grid.sample_px(p, manual.long_edge_px);
                if disp.norm() > 1e-6 {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(dead_code, clippy::many_single_char_names)]
#[path = "../../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;
    use literaw_ai::face::Point3N;

    fn test_face() -> (FaceFrame, Vec<V2>, Derived) {
        let face = syn_face::variant(0, 0.0);
        let px: Vec<V2> = face.iter().map(|p| V2::new(p[0], p[1])).collect();
        let frame = FaceFrame::new(&px).expect("frame");
        #[allow(clippy::cast_possible_truncation)]
        let pts: Vec<Point3N> = face
            .iter()
            .map(|p| Point3N {
                x: p[0] as f32,
                y: p[1] as f32,
                z: p[2] as f32,
            })
            .collect();
        let pts: &[Point3N; LANDMARK_COUNT] = pts.as_slice().try_into().expect("478");
        let derived = Derived::new(&frame, &px, pts).expect("derived");
        (frame, px, derived)
    }

    struct MockEmbedder(f32);
    impl FaceEmbedder for MockEmbedder {
        fn cosine_similarity(&self, _: &str, _: &[V2], _: &[V2]) -> Option<f32> {
            Some(self.0)
        }
    }

    #[test]
    fn zero_params_report_inactive_and_zero_metrics() {
        let (frame, px, derived) = test_face();
        let solved = solve_and_measure_face(
            "0000000000000001".to_owned(),
            &frame,
            &px,
            &derived,
            &LiquifyFaceParams::default(),
            None,
            None,
            EmbedConfig::default(),
        );
        assert!(!solved.metrics.active);
        assert_eq!(solved.metrics.disp_max_pct, 0.0);
        assert_eq!(solved.metrics.eye_pct, [0.0, 0.0, 0.0]);
        assert_eq!(solved.metrics.embed_sim, None);
        assert_eq!(solved.metrics.lambda_eff, 1.0);
    }

    #[test]
    fn eye_size_does_not_inflate_disp_max_pct_and_embed_stays_none_in_v1() {
        let (frame, px, derived) = test_face();
        let params = LiquifyFaceParams {
            eye_size: 80,
            ..LiquifyFaceParams::default()
        };
        let embedder = MockEmbedder(0.97);
        let v1 = solve_and_measure_face(
            "0000000000000001".to_owned(),
            &frame,
            &px,
            &derived,
            &params,
            None,
            None,
            EmbedConfig {
                enabled: false,
                embedder: Some(&embedder),
            },
        );
        assert!(v1.metrics.active);
        assert!(v1.metrics.eye_pct[2] > 10.0);
        // DEC-080: disp_max_pct excludes eyes.
        assert!(v1.metrics.disp_max_pct < 1.0);
        assert_eq!(v1.metrics.embed_sim, None);

        let future = solve_and_measure_face(
            "0000000000000001".to_owned(),
            &frame,
            &px,
            &derived,
            &params,
            None,
            None,
            EmbedConfig {
                enabled: true,
                embedder: Some(&embedder),
            },
        );
        assert_eq!(future.metrics.embed_sim, Some(0.97));
    }

    #[test]
    fn combination_exceeding_abs_cap_is_clamped_via_scale_to_caps() {
        let (frame, px, derived) = test_face();
        let params = LiquifyFaceParams {
            face_width: -100,
            jaw_vline: 100,
            ..LiquifyFaceParams::default()
        };
        let solved = solve_and_measure_face(
            "0000000000000001".to_owned(),
            &frame,
            &px,
            &derived,
            &params,
            None,
            None,
            EmbedConfig::default(),
        );
        assert!(
            solved.metrics.jaw_pct.abs() <= 10.05,
            "jaw_pct = {}",
            solved.metrics.jaw_pct
        );
        assert!(solved.metrics.lambda_eff < 1.0);
    }
}
