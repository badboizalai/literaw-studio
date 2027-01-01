//! SPEC-R01 T-R01-12 — End-to-end R01 performance benchmarks (spec §5), separating Mode A from Mode B+C.
//! Run with:
//! `cargo test --release -p literaw-retouch --bench skin_e2e -- --ignored --nocapture`
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use literaw_ai::face::{
    Affine2, Face, FaceId, FaceQuality, Keypoints6, LANDMARK_COUNT, PointN, Pose, RectN,
    regions::{FACE_OVAL, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
};
use literaw_ai::parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource};
use literaw_color::oklab::OklabWork;
use literaw_core::graph::{CacheKey, Roi, develop::FeatureAnalysis};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::nodes::retouch::skin::{SkinEdit, SkinInputs, SkinNode, SkinTarget};
use literaw_core::params::mask::MaskError;
use literaw_retouch::skin::{
    SkinLayer, SkinMode, SkinSmoothParams,
    bands::{decompose, prepare_roi},
    dnb::prepare_dnb,
    gauss::fine_gaussian,
    level_defaults,
    metrics::{FaceCrop, measure_skin},
    stats::robust_sigma,
};
use tokio_util::sync::CancellationToken;

struct Grid {
    w: u32,
    h: u32,
}

impl CoordMap for Grid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let s = 2f32.powi(i32::from(level));
        [x * s / self.w as f32, y * s / self.h as f32]
    }

    fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
        Some([
            f64::from(u) * f64::from(self.w),
            f64::from(v) * f64::from(self.h),
        ])
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [self.w, self.h]
    }
}

impl GuideSource for Grid {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        panic!("bench fixture uses polygon masks");
    }
}

/// 24 MP frame (6000×4000) with one face of W_f = 1500 px centered at (3000, 2000).
/// Stores the face crop (2256×2256) and serves background pixels outside the crop on demand.
struct Portrait24Mp {
    frame_w: u32,
    frame_h: u32,
    roi: Roi,
    face: Face,
    crop_rgb: Vec<[f32; 3]>,
    bg_rgb: [f32; 3],
    analysis: FeatureAnalysis,
    coords: Grid,
}

impl Portrait24Mp {
    fn new() -> Self {
        let (frame_w, frame_h) = (6000u32, 4000u32);
        let face_w = 1500.0_f32;
        // 1500 px face + 3 * sigma_C (3 * 120 = 360) margin on each side -> 2256x2256 (multiple of 4).
        let crop_side = 2256u32;
        let roi = Roi {
            x: (frame_w - crop_side) / 2,
            y: (frame_h - crop_side) / 2,
            w: crop_side,
            h: crop_side,
        };
        let work = OklabWork::new().unwrap();
        let bg_rgb = work.to_work([0.22, -0.01, -0.02]).map(|v| v as f32);

        // Synthesize at 1/2 scale (1128x1128) and bilinearly upsample to 2256x2256 to keep bench setup fast.
        let half = crop_side / 2;
        let (l_half, a_half) = syn_skin::sample(half, half, face_w * 0.5, 2026);
        let mut crop_rgb = Vec::with_capacity((crop_side * crop_side) as usize);
        let mut mask_u8 = Vec::with_capacity((half * half) as usize);
        let mut owner_u8 = Vec::with_capacity((half * half) as usize);
        for &a in &a_half {
            mask_u8.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
            owner_u8.push(if a > 0.0 { 0 } else { 255 });
        }
        for y in 0..crop_side {
            let hy = (y / 2).min(half - 1);
            for x in 0..crop_side {
                let hx = (x / 2).min(half - 1);
                let idx = (hy * half + hx) as usize;
                let l = l_half[idx];
                let a = a_half[idx];
                let px = if a > 0.0 {
                    work.to_work([f64::from(l), 0.042, 0.052]).map(|v| v as f32)
                } else {
                    bg_rgb
                };
                crop_rgb.push(px);
            }
        }

        let face = Face {
            face_id: FaceId(1),
            bbox: RectN {
                x: (frame_w as f32 * 0.5 - 0.5 * face_w) / frame_w as f32,
                y: (frame_h as f32 * 0.5 - 0.54 * face_w) / frame_h as f32,
                w: face_w / frame_w as f32,
                h: 1.08 * face_w / frame_h as f32,
            },
            score: 0.99,
            presence: Some(0.99),
            keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
            landmarks: None,
            iod_px: face_w * 0.45,
            face_w_px: face_w,
            face_h_px: face_w * 1.08,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        };
        // Mask covers the face ROI in normalized O coordinates.
        let affine = Affine2 {
            m: [
                [
                    (crop_side as f32 / frame_w as f32) / half as f32,
                    0.0,
                    roi.x as f32 / frame_w as f32,
                ],
                [
                    0.0,
                    (crop_side as f32 / frame_h as f32) / half as f32,
                    roi.y as f32 / frame_h as f32,
                ],
            ],
        };
        let analysis = FeatureAnalysis {
            key: *blake3::hash(b"portrait-24mp").as_bytes(),
            source_size_l0: [frame_w, frame_h],
            coords: Arc::new(Grid {
                w: frame_w,
                h: frame_h,
            }),
            guide: Arc::new(Grid {
                w: frame_w,
                h: frame_h,
            }),
            masks: Arc::new(MaskSet {
                capability: Capability::Reduced,
                faceset_hash: [0; 32],
                mask_w: half,
                mask_h: half,
                global: BTreeMap::new(),
                faces: vec![FaceMasks {
                    face_id: FaceId(1),
                    planes: [(
                        MaskClass::FaceSkin,
                        MaskPlane::new(
                            half,
                            half,
                            affine,
                            mask_u8.into(),
                            0.99,
                            MaskSource::Polygon,
                        ),
                    )]
                    .into(),
                }],
                face_owner: Some(MaskPlane::new(
                    half,
                    half,
                    affine,
                    owner_u8.into(),
                    1.0,
                    MaskSource::Polygon,
                )),
                models: Vec::new(),
                impl_version: 1,
            }),
            faces: Vec::new(),
        };
        Self {
            frame_w,
            frame_h,
            roi,
            face,
            crop_rgb,
            bg_rgb,
            analysis,
            coords: Grid {
                w: frame_w,
                h: frame_h,
            },
        }
    }

    fn read_region(&self, r: RenderRegion) -> Vec<[f32; 3]> {
        let step = 1u32 << r.level;
        let mut out = Vec::with_capacity((r.w * r.h) as usize);
        for y in r.y..r.y + r.h {
            let sy = y * step;
            let in_y = sy >= self.roi.y && sy < self.roi.y + self.roi.h;
            for x in r.x..r.x + r.w {
                let sx = x * step;
                if in_y && sx >= self.roi.x && sx < self.roi.x + self.roi.w {
                    let idx = ((sy - self.roi.y) * self.roi.w + (sx - self.roi.x)) as usize;
                    out.push(self.crop_rgb[idx]);
                } else {
                    out.push(self.bg_rgb);
                }
            }
        }
        out
    }
}

fn p95_ms(samples: &mut [f64]) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    let median = samples[samples.len() / 2];
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    (median, p95)
}

// TC-PERF-SKIN-001
#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn tc_perf_skin_001_slider_drag_cached_preview_a_vs_bc() {
    let scene = Portrait24Mp::new();
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(scene.read_region(r));
    let inputs = SkinInputs {
        frame: [scene.frame_w, scene.frame_h],
        input_key: CacheKey(scene.analysis.key),
        analysis: Some(&scene.analysis),
        coords: &scene.coords,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };
    // Fit-screen preview of 24MP at L2 (1500x1000, W_f = 375 px).
    let preview = RenderRegion {
        level: 2,
        x: 0,
        y: 0,
        w: scene.frame_w >> 2,
        h: scene.frame_h >> 2,
    };

    for (label, base) in [
        (
            "Mode A (High-pass)",
            SkinSmoothParams {
                mode: SkinMode::Highpass,
                amount: 35,
                texture: 70,
                dnb: 0,
                ..Default::default()
            },
        ),
        ("Mode B+C (Level 3)", level_defaults(3, None).unwrap()),
    ] {
        let node = SkinNode::default();
        // Warm cache once.
        let warm_layer = SkinLayer::SkinSmooth(Some(base.clone()));
        let _ = node
            .prepare(
                inputs,
                &[SkinEdit {
                    layer: &warm_layer,
                    target: SkinTarget::Face(&scene.face),
                    canonical_roi: scene.roi,
                    opacity: 100,
                    enabled: true,
                    automatic: false,
                }],
            )
            .unwrap()
            .render(preview, false)
            .unwrap();

        let mut samples = Vec::with_capacity(30);
        for step in 0..30u8 {
            let params = SkinSmoothParams {
                amount: 20 + (step * 2) % 60,
                ..base.clone()
            };
            let layer = SkinLayer::SkinSmooth(Some(params));
            let t0 = Instant::now();
            let prep = node
                .prepare(
                    inputs,
                    &[SkinEdit {
                        layer: &layer,
                        target: SkinTarget::Face(&scene.face),
                        canonical_roi: scene.roi,
                        opacity: 100,
                        enabled: true,
                        automatic: false,
                    }],
                )
                .unwrap();
            let out = prep.render(preview, false).unwrap();
            black_box(out);
            samples.push(t0.elapsed().as_secs_f64() * 1e3);
        }
        let (med, p95) = p95_ms(&mut samples);
        println!(
            "TC-PERF-SKIN-001 {label} cached preview (1500x1000 L2): median {med:.2} ms, p95 {p95:.2} ms (CPU budget <= 60 ms)"
        );
    }
}

// TC-PERF-SKIN-002
#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn tc_perf_skin_002_first_add_and_full_24mp_tiled_a_vs_bc() {
    let scene = Portrait24Mp::new();
    let cancel = CancellationToken::new();
    let read_rgb = |r| Ok(scene.read_region(r));
    let inputs = SkinInputs {
        frame: [scene.frame_w, scene.frame_h],
        input_key: CacheKey(scene.analysis.key),
        analysis: Some(&scene.analysis),
        coords: &scene.coords,
        read_rgb: &read_rgb,
        cancel: &cancel,
    };

    // 1. First-time layer add (coarse bands + stats on canonical ROI <= 1024).
    let mut add_ms = Vec::with_capacity(10);
    let level3 = SkinLayer::SkinSmooth(level_defaults(3, None));
    for _ in 0..10 {
        let fresh_node = SkinNode::default();
        let t0 = Instant::now();
        let prep = fresh_node
            .prepare(
                inputs,
                &[SkinEdit {
                    layer: &level3,
                    target: SkinTarget::Face(&scene.face),
                    canonical_roi: scene.roi,
                    opacity: 100,
                    enabled: true,
                    automatic: false,
                }],
            )
            .unwrap();
        black_box(prep.key());
        add_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    let (add_med, add_p95) = p95_ms(&mut add_ms);
    println!(
        "TC-PERF-SKIN-002 first-add (ROI <= 1024, B+C): median {add_med:.2} ms, p95 {add_p95:.2} ms (CPU budget <= 400 ms)"
    );

    // 2. Full 24MP tiled render (1024x1024 tiles), separating Mode A from Mode B+C.
    for (label, params, budget_ms) in [
        (
            "Mode A (High-pass 24MP)",
            SkinSmoothParams {
                mode: SkinMode::Highpass,
                amount: 35,
                texture: 70,
                dnb: 0,
                ..Default::default()
            },
            1500.0,
        ),
        (
            "Mode B+C (Level 3 24MP)",
            level_defaults(3, None).unwrap(),
            2500.0,
        ),
    ] {
        let layer = SkinLayer::SkinSmooth(Some(params));
        let mut samples = Vec::with_capacity(5);
        for _ in 0..5 {
            let node = SkinNode::default();
            let t0 = Instant::now();
            let prep = node
                .prepare(
                    inputs,
                    &[SkinEdit {
                        layer: &layer,
                        target: SkinTarget::Face(&scene.face),
                        canonical_roi: scene.roi,
                        opacity: 100,
                        enabled: true,
                        automatic: false,
                    }],
                )
                .unwrap();
            let tile_side = 1024u32;
            for ty in (0..scene.frame_h).step_by(tile_side as usize) {
                let th = tile_side.min(scene.frame_h - ty);
                for tx in (0..scene.frame_w).step_by(tile_side as usize) {
                    let tw = tile_side.min(scene.frame_w - tx);
                    let out = prep
                        .render(
                            RenderRegion {
                                level: 0,
                                x: tx,
                                y: ty,
                                w: tw,
                                h: th,
                            },
                            false,
                        )
                        .unwrap();
                    black_box(out);
                }
            }
            samples.push(t0.elapsed().as_secs_f64() * 1e3);
        }
        let (med, p95) = p95_ms(&mut samples);
        println!(
            "TC-PERF-SKIN-002 {label} full tiled: median {med:.2} ms, p95 {p95:.2} ms (CPU budget <= {budget_ms:.0} ms)"
        );
    }
}

// TC-PERF-SKIN-003
#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn tc_perf_skin_003_trs_and_skin_metrics_per_face_384() {
    let size = 480u32;
    let face_w = 384.0_f32;
    let (l, skin) = syn_skin::sample(size, size, face_w, 2026);
    let work = OklabWork::new().unwrap();
    let before: Vec<[f32; 3]> = l
        .iter()
        .map(|&v| work.to_work([f64::from(v), 0.04, 0.05]).map(|c| c as f32))
        .collect();
    let after: Vec<[f32; 3]> = l
        .iter()
        .map(|&v| {
            work.to_work([f64::from(v * 0.99 + 0.005), 0.04, 0.05])
                .map(|c| c as f32)
        })
        .collect();
    let at = |x: f32, y: f32| [x, y].map(|v| size as f32 * 0.5 + v * face_w);
    let mut landmarks = [at(0.0, 0.0); LANDMARK_COUNT];
    for (i, &index) in FACE_OVAL.iter().enumerate() {
        let (dx, dy) = (i as f32 / FACE_OVAL.len() as f32 * std::f32::consts::TAU).sin_cos();
        landmarks[usize::from(index)] = at(0.5 * dx, -0.54 * dy);
    }
    for (patch, side) in [(SKIN_PATCH_LEFT, 1.0_f32), (SKIN_PATCH_RIGHT, -1.0_f32)] {
        for (&index, [x, y]) in patch.iter().zip([[0.17, 0.0], [0.30, 0.03], [0.20, 0.15]]) {
            landmarks[usize::from(index)] = at(side * x, y);
        }
    }
    let crop = FaceCrop {
        width: size,
        height: size,
        before: &before,
        after: &after,
        face_skin: &skin,
        landmarks: &landmarks,
        face_width: face_w,
    };
    for _ in 0..5 {
        let _ = black_box(measure_skin("f1", &crop).unwrap());
    }
    let mut samples: Vec<f64> = (0..30)
        .map(|_| {
            let t0 = Instant::now();
            let m = measure_skin("f1", &crop).unwrap();
            black_box(m);
            t0.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let (med, p95) = p95_ms(&mut samples);
    println!(
        "TC-PERF-SKIN-003 SkinMetrics (W_f=384): median {med:.2} ms, p95 {p95:.2} ms (CPU budget <= 20 ms; Tier B GPU <= 5 ms)"
    );
}

// TC-PERF-SKIN-004
#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn tc_perf_skin_004_batch_100_images_default_r01_portion() {
    let size = 1024u32;
    let face_w = 768.0_f32;
    let (l, support) = syn_skin::sample(size, size, face_w, 2026);
    let params = level_defaults(2, None).unwrap();

    let run_one = || {
        let roi = prepare_roi(black_box(&l), &support, size, size, face_w).unwrap();
        let bands = decompose(
            &roi.luminance,
            &roi.support,
            roi.width,
            roi.height,
            roi.face_width,
            1.0,
        );
        let sigma_t = robust_sigma(&bands.t, &roi.support);
        let dnb = prepare_dnb(
            &roi.luminance,
            &fine_gaussian(
                &roi.luminance,
                &roi.support,
                roi.width,
                roi.height,
                0.006 * roi.face_width,
            ),
            &roi.support,
            &roi.support,
            [roi.width, roi.height],
            roi.face_width,
            &params,
        );
        black_box((sigma_t, dnb));
    };
    for _ in 0..3 {
        run_one();
    }
    let t0 = Instant::now();
    for _ in 0..10 {
        run_one();
    }
    let ten_s = t0.elapsed().as_secs_f64();
    let est_100_s = ten_s * 10.0;
    println!(
        "TC-PERF-SKIN-004 batch default (level 2, 1024^2 canonical ROI): 10 imgs = {ten_s:.2} s -> est 100 imgs = {est_100_s:.2} s (budget <= 180 s)"
    );
}
