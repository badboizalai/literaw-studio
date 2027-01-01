//! Guardrail performance benchmarks (SPEC-R06 §5, TC-PERF-GRD-001).
//! Run in release:
//! `cargo test --release -p literaw-retouch --bench guard -- --ignored --nocapture`

#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

use std::{hint::black_box, time::Instant};

use literaw_retouch::{
    features::FeatureMetrics,
    guard::{
        BatchEvent, DefaultGuardrailEngine, FaceInputs, GuardInputs, GuardState, GuardrailEngine,
        ResolvedContext, resolve, skin_line_dev_deg,
    },
    liquify::{Limited, LiquifyMetrics},
    skin::metrics::SkinMetrics,
};
use serde_json::Value;

const CATALOG: &str = include_str!("../../../resources/context/profiles.v1.json");

fn ctx(id: &str) -> ResolvedContext {
    let catalog: Value = serde_json::from_str(CATALOG).unwrap();
    let profiles = catalog["profiles"].as_array().unwrap();
    let retouch = profiles
        .iter()
        .find(|p| p["id"] == id)
        .map(|p| &p["retouch"]);
    resolve(id, retouch, None).context
}

fn sixteen_face_inputs() -> GuardInputs {
    let faces = (0u8..16)
        .map(|i| {
            let id = format!("{i:016x}");
            FaceInputs {
                face_id: id.clone(),
                skin: Some(SkinMetrics {
                    face_id: id.clone(),
                    trs: 0.12 + 0.04 * f32::from(i),
                    trs_reliable: true,
                    entropy_ratio: 0.65,
                    chroma_var_ratio: 0.70,
                    mean_dlab: [3.0 + 0.4 * f32::from(i), 0.0, 0.0],
                    face_neck_de: Some([3.2, 4.3]),
                    smoothing_pct: 30 + i * 2,
                    level_effective: (i % 3) + 1,
                    ..SkinMetrics::default()
                }),
                features: Some(FeatureMetrics {
                    face_id: id.clone(),
                    teeth_l_star: Some([83.0, 88.0 + 0.3 * f32::from(i)]),
                    sclera_l_star: Some([84.0, 89.0 + 0.2 * f32::from(i)]),
                    iris_contrast_ratio: Some(0.86 + 0.01 * f32::from(i)),
                    ..FeatureMetrics::default()
                }),
                liquify: Some(LiquifyMetrics {
                    face_id: id,
                    active: true,
                    eye_pct: [4.0 + 0.6 * f32::from(i), -3.0, 4.0 + 0.6 * f32::from(i)],
                    jaw_pct: -3.0 - 0.4 * f32::from(i),
                    nose_width_pct: 3.0 + 0.5 * f32::from(i),
                    mouth_pct: -4.0 - 0.4 * f32::from(i),
                    disp_max_pct: 2.5 + 0.3 * f32::from(i),
                    id_drift: 0.01 + 0.002 * f32::from(i),
                    asym_pct: 1.2 + 0.1 * f32::from(i),
                    line_bend_count: u32::from(i % 2),
                    limited: if i % 4 == 0 {
                        vec![Limited::Identity]
                    } else {
                        Vec::new()
                    },
                    ..LiquifyMetrics::default()
                }),
                skin_line_dev_deg: Some(10.0 + 0.5 * f32::from(i)),
            }
        })
        .collect();
    GuardInputs {
        faces,
        grain_amount: Some(14),
        image_line_bend_count: Some(2),
        batch: Some(BatchEvent {
            qualifying_images: 12,
        }),
    }
}

fn p95_ms(samples: &mut [f64]) -> f64 {
    samples.sort_unstable_by(f64::total_cmp);
    samples[(samples.len() * 95).div_ceil(100) - 1]
}

// TC-PERF-GRD-001 (functional sanity of the 16-face benchmark workload)
#[test]
fn sixteen_face_workload_evaluates_and_meters() {
    let engine = DefaultGuardrailEngine;
    let corporate = ctx("corporate");
    let inputs = sixteen_face_inputs();
    let (warnings, state) = engine.evaluate(&inputs, &corporate, &GuardState::default());
    assert!(!warnings.is_empty());
    assert!(!state.active.is_empty());
    for face in &inputs.faces {
        let (bars, plastic) = engine.meter(face, &corporate);
        assert!(bars.skin.is_some());
        assert!(plastic.is_some());
    }
}

// TC-PERF-GRD-001 — SPEC-R06 §5: evaluate (16 faces, all rules) <= 1 ms p95; skin_line_dev_deg <= 0.5 ms p95.
#[test]
#[ignore = "measure in a release build on the target CPU"]
fn evaluate_16_faces_and_skin_line_budget() {
    let engine = DefaultGuardrailEngine;
    let corporate = ctx("corporate");
    let inputs = sixteen_face_inputs();
    let (_, active_state) = engine.evaluate(&inputs, &corporate, &GuardState::default());

    for _ in 0..50 {
        black_box(engine.evaluate(black_box(&inputs), &corporate, &active_state));
    }

    let mut eval_ms: Vec<f64> = (0..500)
        .map(|_| {
            let start = Instant::now();
            let result = engine.evaluate(black_box(&inputs), &corporate, &active_state);
            black_box(result);
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let eval_p95 = p95_ms(&mut eval_ms);
    let eval_p50 = eval_ms[eval_ms.len() / 2];

    // 512x341 preview (~174k pixels) for one face mask.
    let pixels = 512 * 341;
    let rgb = vec![[0.72f32, 0.55, 0.45]; pixels];
    let mask: Vec<f32> = (0..pixels)
        .map(|i| if i % 4 == 0 { 1.0 } else { 0.0 })
        .collect();
    for _ in 0..10 {
        black_box(skin_line_dev_deg(black_box(&rgb), black_box(&mask)));
    }
    let mut vec_ms: Vec<f64> = (0..200)
        .map(|_| {
            let start = Instant::now();
            black_box(skin_line_dev_deg(black_box(&rgb), black_box(&mask)));
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let vec_p95 = p95_ms(&mut vec_ms);
    let vec_p50 = vec_ms[vec_ms.len() / 2];

    println!(
        "TC-PERF-GRD-001: evaluate(16 faces) p50={eval_p50:.4} ms p95={eval_p95:.4} ms (budget <= 1.0 ms); skin_line_dev_deg(512x341) p50={vec_p50:.4} ms p95={vec_p95:.4} ms (budget <= 0.5 ms)"
    );
    assert!(
        eval_p95 <= 1.0,
        "evaluate(16 faces) p95 {eval_p95:.4} ms exceeded 1.0 ms"
    );
    assert!(
        vec_p95 <= 0.5,
        "skin_line_dev_deg p95 {vec_p95:.4} ms exceeded 0.5 ms"
    );
}
