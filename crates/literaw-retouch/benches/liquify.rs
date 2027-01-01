//! Probe for the continuity and support requirements at the R05 ellipse.
#![allow(
    clippy::cast_possible_truncation,
    clippy::many_single_char_names, // shared fixture
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use literaw_retouch::liquify::{
    Derived, FaceFrame, FieldSpline, LiquifyFaceParams, V2, controls, solve,
};

#[allow(dead_code)] // Shared fixture also provides a canonical face for other tests.
#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

// TC-UNIT-LIQ-005 — apply the acceptance limits to the prefiltered field used by the renderer.
#[test]
fn interpolated_eye_field_respects_ellipse() {
    let mut max_edge = 0.0_f64;
    let mut max_outside = 0.0_f64;
    let mut max_slope = 0.0_f64;
    let mut max_cell_jump = 0.0_f64;
    let mut max_resolution_error = 0.0_f64;
    let mut max_crossing_node = (0.0_f64, 0, 0);
    for index in 0..50 {
        let synthetic = syn_face::variant(index, 15.0);
        let sample = |scale: f64| {
            let landmarks: Vec<_> = synthetic
                .iter()
                .map(|p| V2::new(p[0], p[1]) * scale)
                .collect();
            let normalized: Vec<_> = synthetic
                .iter()
                .map(|p| literaw_ai::face::Point3N {
                    x: p[0] as f32,
                    y: p[1] as f32,
                    z: p[2] as f32,
                })
                .collect();
            let face = FaceFrame::new(&landmarks).unwrap();
            let derived =
                Derived::new(&face, &landmarks, normalized.as_slice().try_into().unwrap()).unwrap();
            let grid = solve(
                &face,
                &controls(
                    &face,
                    &landmarks,
                    &derived,
                    &LiquifyFaceParams {
                        eye_size: 50,
                        ..LiquifyFaceParams::default()
                    },
                ),
            );
            let spline = FieldSpline::new(&grid);
            let eye = |name| {
                let &(_, id) = literaw_ai::face::regions::NME34
                    .iter()
                    .find(|(key, _)| *key == name)
                    .unwrap();
                landmarks[usize::from(id)]
            };
            (face, spline, [eye("eye_left_outer"), eye("eye_left_inner")])
        };
        let (face, spline, eye_24mp) = sample(1.0);
        let (large, large_spline, eye_61mp) = sample(9504.0 / 6000.0);
        let percent = |field: &FieldSpline, [a, b]: [V2; 2]| {
            100.0 * ((field.forward(b) - field.forward(a)).norm() / (b - a).norm() - 1.0)
        };
        max_resolution_error = max_resolution_error
            .max((percent(&spline, eye_24mp) - percent(&large_spline, eye_61mp)).abs());
        for (face, spline) in [(face, spline), (large, large_spline)] {
            for angle in 0..3600 {
                let (sin, cos) = (f64::from(angle) / 10.0).to_radians().sin_cos();
                let point = |r| face.to_px(V2::new(1.1 * r * cos, 0.9 * r * sin));
                let on = spline.displacement(point(1.0));
                let off = spline.displacement(point(1.0001));
                let near = spline.displacement(point(1.0 - 1e-4));
                max_edge = max_edge.max(on.norm());
                max_outside = max_outside.max(off.norm());
                max_slope =
                    max_slope.max((on - near).norm() / (point(1.0) - point(1.0 - 1e-4)).norm());
            }
            for row in 1..64 {
                for col in 1..64 {
                    let cell = |i| 2.0 * f64::from(i) / 64.0 - 1.0;
                    let radius = |i, j| cell(i).hypot(cell(j));
                    let v = face.to_px(V2::new(1.1 * cell(col), 0.9 * cell(row)));
                    if radius(col, row) < 1.0
                        && [-1, 1]
                            .into_iter()
                            .any(|i| [-1, 1].into_iter().any(|j| radius(col + i, row + j) > 1.0))
                    {
                        let displacement = spline.displacement(v).norm();
                        if displacement > max_crossing_node.0 {
                            max_crossing_node = (displacement, col, row);
                        }
                    }
                    for axis in [face.x_hat, face.y_hat] {
                        let offset = axis * 0.001;
                        let center = spline.displacement(v);
                        let jump = spline.displacement(v + offset)
                            + spline.displacement(v - offset)
                            - center * 2.0;
                        max_cell_jump = max_cell_jump.max(jump.norm() / 0.001);
                    }
                }
            }
        }
    }
    eprintln!(
        "boundary={max_edge:.8} px, outside={max_outside:.8} px, radial slope={max_slope:.8}, cell slope jump={max_cell_jump:.8}, resolution error={max_resolution_error:.8} pp"
    );
    eprintln!(
        "nonzero interior node of a crossing cell: {:.8} px at ({}, {})",
        max_crossing_node.0, max_crossing_node.1, max_crossing_node.2
    );
    assert!(max_resolution_error <= 0.2);
    assert!(max_cell_jump <= 0.02);
    assert!(max_edge <= 1e-4);
    assert!(max_slope <= 1e-4);
    assert_eq!(max_outside.to_bits(), 0.0_f64.to_bits());
}

// TC-PERF-LIQ-001 — run in release on a Tier B CPU for the 3 ms solve target.
#[test]
#[ignore = "measure on the target CPU"]
fn solve_and_measure_face_p95() {
    use std::hint::black_box;
    use std::time::Instant;

    use literaw_retouch::liquify::id_drift;

    let synthesized = syn_face::variant(1, 15.0);
    let (landmarks, points) = (
        synthesized
            .iter()
            .map(|p| V2::new(p[0], p[1]))
            .collect::<Vec<_>>(),
        synthesized
            .iter()
            .map(|p| literaw_ai::face::Point3N {
                x: p[0] as f32,
                y: p[1] as f32,
                z: p[2] as f32,
            })
            .collect::<Vec<_>>(),
    );
    let face = FaceFrame::new(&landmarks).unwrap();
    let derived = Derived::new(&face, &landmarks, points.as_slice().try_into().unwrap()).unwrap();
    let control = controls(
        &face,
        &landmarks,
        &derived,
        &LiquifyFaceParams {
            eye_size: 50,
            jaw_vline: 50,
            ..LiquifyFaceParams::default()
        },
    );

    let mut solves = Vec::new();
    let mut measurements = Vec::new();
    for i in 0..105 {
        let start = Instant::now();
        let grid = solve(&face, &control);
        let solve_ms = start.elapsed().as_secs_f64() * 1e3;
        let field = FieldSpline::new(&grid);
        let start = Instant::now();
        let warped: Vec<_> = landmarks.iter().map(|&v| field.forward(v)).collect();
        black_box(id_drift(&face, &landmarks, &warped));
        if i >= 5 {
            solves.push(solve_ms);
            measurements.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    solves.sort_by(f64::total_cmp);
    measurements.sort_by(f64::total_cmp);
    eprintln!(
        "TC-PERF-LIQ-001: {} controls, 65² TPS p95 {:.3} ms, inverse landmarks + id_drift p95 {:.3} ms",
        control.p.len(),
        solves[94],
        measurements[94]
    );
}
