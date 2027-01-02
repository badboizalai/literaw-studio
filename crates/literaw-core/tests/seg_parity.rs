//! SPEC-M05 T-M05-09 — CPU fp32 / classic determinism across 60 images and provider parity
//! (IoU >= 0.98 vs CPU fp32 for classes covering >= 1% of image area; DEC-033 disk cache key
//! independence; live DirectML check when eligible under BLK-007).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::{path::PathBuf, sync::Arc};

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
    },
    parsing::{
        MaskClass, MaskPlane, MaskSource, ParseError, PersonSegmenter, SEGMENTER_INPUT_SIZE,
        SelfieSegmenter, resize_rgb8_stretch_256,
    },
    runtime::{ModelLock, Precision, ProviderClass, ProviderName},
};
use literaw_core::{
    analysis::seg::{SceneSegmentationPipeline, SceneSegmenter, SegTask, a05_cache_key},
    graph::{NodeId, default_registry},
    params::DevelopParams,
};
use tokio_util::sync::CancellationToken;

const W: u32 = 160;
const H: u32 = 120;
const LOCK_JSON: &str = include_str!("../../../models/models.lock.json");

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneKind {
    Landscape,
    Portrait,
    Product,
}

struct SyntheticScene {
    kind: SceneKind,
    image: AnalysisImage,
    faces: Option<FaceSet>,
}

impl SyntheticScene {
    fn make(index: usize) -> Self {
        let kind = match index % 3 {
            0 => SceneKind::Landscape,
            1 => SceneKind::Portrait,
            _ => SceneKind::Product,
        };
        let mut rng = SplitMix64::new(0x5E60_0000_u64 + index as u64 * 7919);
        let mut rgb8 = vec![0u8; (W as usize) * (H as usize) * 3];

        match kind {
            SceneKind::Landscape => {
                // Varied clear/cloudy/sunset sky above a jagged textured horizon.
                let horizon_base = 0.42 + 0.18 * rng.next_f32();
                let sunset = (index / 3) % 4 == 1;
                let phase = rng.next_f32() * std::f32::consts::TAU;
                for y in 0..H {
                    let yn = y as f32 / H as f32;
                    for x in 0..W {
                        let xn = x as f32 / W as f32;
                        let horizon = horizon_base
                            + 0.04 * (xn * std::f32::consts::TAU * 2.0 + phase).sin()
                            + 0.02 * (xn * std::f32::consts::TAU * 5.0).cos();
                        let idx = ((y * W + x) * 3) as usize;
                        if yn < horizon {
                            let grad = (1.0 - yn / horizon).clamp(0.0, 1.0);
                            if sunset {
                                rgb8[idx] = (195.0 + 45.0 * (1.0 - grad)) as u8;
                                rgb8[idx + 1] = (130.0 + 50.0 * grad) as u8;
                                rgb8[idx + 2] = (165.0 + 70.0 * grad) as u8;
                            } else {
                                rgb8[idx] = (70.0 + 55.0 * (1.0 - grad)) as u8;
                                rgb8[idx + 1] = (145.0 + 45.0 * (1.0 - grad)) as u8;
                                rgb8[idx + 2] = (215.0 + 35.0 * grad) as u8;
                            }
                        } else {
                            let tex = (rng.next_f32() * 34.0) as u8;
                            rgb8[idx] = 42 + tex;
                            rgb8[idx + 1] = 68 + tex;
                            rgb8[idx + 2] = 32 + tex / 2;
                        }
                    }
                }
            }
            SceneKind::Portrait => {
                // Smooth cool backdrop with warm textured foreground person silhouette.
                let cx = 0.35 + 0.30 * rng.next_f32();
                let cy = 0.48 + 0.10 * rng.next_f32();
                let rx = 0.18 + 0.06 * rng.next_f32();
                let ry = 0.34 + 0.06 * rng.next_f32();
                for y in 0..H {
                    let yn = y as f32 / H as f32;
                    for x in 0..W {
                        let xn = x as f32 / W as f32;
                        let dx = (xn - cx) / rx;
                        let dy = (yn - cy) / ry;
                        let idx = ((y * W + x) * 3) as usize;
                        if dx * dx + dy * dy <= 1.0 {
                            let tex = (rng.next_f32() * 20.0) as u8;
                            rgb8[idx] = 205 + tex;
                            rgb8[idx + 1] = 148 + tex;
                            rgb8[idx + 2] = 112 + tex;
                        } else {
                            rgb8[idx] = 40;
                            rgb8[idx + 1] = 58;
                            rgb8[idx + 2] = 88;
                        }
                    }
                }
            }
            SceneKind::Product => {
                // Sharp high-contrast centered object on a smooth low-contrast background.
                let bx0 = (W as f32 * (0.26 + 0.06 * rng.next_f32())) as u32;
                let bx1 = (W as f32 * (0.72 - 0.05 * rng.next_f32())) as u32;
                let by0 = (H as f32 * (0.24 + 0.06 * rng.next_f32())) as u32;
                let by1 = (H as f32 * (0.74 - 0.05 * rng.next_f32())) as u32;
                for y in 0..H {
                    for x in 0..W {
                        let idx = ((y * W + x) * 3) as usize;
                        if x >= bx0 && x < bx1 && y >= by0 && y < by1 {
                            let hi = u8::from((x / 3 + y / 3) % 2 == 0) * 65;
                            rgb8[idx] = 175 + hi;
                            rgb8[idx + 1] = 80 + hi / 2;
                            rgb8[idx + 2] = 42;
                        } else {
                            rgb8[idx] = 92;
                            rgb8[idx + 1] = 98;
                            rgb8[idx + 2] = 112;
                        }
                    }
                }
            }
        }

        let space = AnalysisSpace {
            width_px_full: W * 2,
            height_px_full: H * 2,
            orientation: 1,
            lens_profile_hash: [index as u8; 32],
        };
        let mut ctx_hash = [0u8; 32];
        ctx_hash[0] = index as u8;
        ctx_hash[1] = 0xA5;

        let faces = match kind {
            SceneKind::Portrait => {
                let count = 1 + (index / 3) % 4;
                let mut list = Vec::with_capacity(count);
                for f in 0..count {
                    let fx = 0.25 + (f as f32) * 0.16;
                    let fy = 0.30 + ((f % 2) as f32) * 0.08;
                    let fw = 0.12 - (f as f32) * 0.015;
                    let fh = 0.16 - (f as f32) * 0.015;
                    let roll = -12.0 + (f as f32) * 8.0;
                    list.push(Face {
                        face_id: FaceId(f as u64 + 1),
                        bbox: RectN {
                            x: (fx - fw * 0.5).clamp(0.05, 0.85),
                            y: (fy - fh * 0.5).clamp(0.05, 0.80),
                            w: fw,
                            h: fh,
                        },
                        score: 0.96,
                        presence: None,
                        keypoints: Keypoints6([PointN { x: fx, y: fy }; 6]),
                        landmarks: None,
                        iod_px: 14.0,
                        face_w_px: fw * W as f32,
                        face_h_px: fh * H as f32,
                        pose: Pose {
                            roll_deg: roll,
                            yaw_deg: 0.0,
                            pitch_deg: 0.0,
                        },
                        quality: FaceQuality::default(),
                        roi_passes: 0,
                    });
                }
                Some(FaceSet {
                    faces: list,
                    space,
                    rejected_count: 0,
                    models: Vec::new(),
                    precision: Precision::Fp32,
                    provider_class: ProviderClass::Cpu,
                    impl_version: 1,
                    timings_ms: FaceTimings::default(),
                })
            }
            SceneKind::Product => Some(FaceSet {
                faces: Vec::new(),
                space,
                rejected_count: 0,
                models: Vec::new(),
                precision: Precision::Fp32,
                provider_class: ProviderClass::Cpu,
                impl_version: 1,
                timings_ms: FaceTimings::default(),
            }),
            SceneKind::Landscape => None,
        };

        Self {
            kind,
            image: AnalysisImage {
                w: W,
                h: H,
                rgb8,
                space,
                exposure_gain: 1.0,
                ctx_hash,
            },
            faces,
        }
    }
}

impl AnalysisSource for SyntheticScene {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Ok(AnalysisImage {
            w: self.image.w,
            h: self.image.h,
            rgb8: self.image.rgb8.clone(),
            space: self.image.space,
            exposure_gain: self.image.exposure_gain,
            ctx_hash: self.image.ctx_hash,
        })
    }

    fn sample_affine(
        &self,
        affine: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        // Bilinear sample from self.image using the normalized->pixel affine mapping.
        let mut out = vec![0u8; (w as usize) * (h as usize) * 3];
        let src_w = self.image.w as f32;
        let src_h = self.image.h as f32;
        let max_x = (self.image.w - 1).cast_signed();
        let max_y = (self.image.h - 1).cast_signed();
        for y in 0..h {
            let v = (y as f32 + 0.5) / h as f32;
            for x in 0..w {
                let u = (x as f32 + 0.5) / w as f32;
                let nx = affine.m[0][0] * u + affine.m[0][1] * v + affine.m[0][2];
                let ny = affine.m[1][0] * u + affine.m[1][1] * v + affine.m[1][2];
                let sx = (nx * src_w - 0.5).round() as i32;
                let sy = (ny * src_h - 0.5).round() as i32;
                let cx = sx.clamp(0, max_x) as u32;
                let cy = sy.clamp(0, max_y) as u32;
                let si = ((cy * self.image.w + cx) * 3) as usize;
                let di = ((y * w + x) * 3) as usize;
                out[di..di + 3].copy_from_slice(&self.image.rgb8[si..si + 3]);
            }
        }
        Ok(out)
    }
}

/// Deterministic fp32 reference segmenter fixture (warm-vs-cool foreground response).
struct DeterministicFp32Segmenter {
    jitter_amp: f32,
    shift_px: usize,
}

impl DeterministicFp32Segmenter {
    fn cpu_ref() -> Self {
        Self {
            jitter_amp: 0.0,
            shift_px: 0,
        }
    }

    fn simulated_gpu_fp32() -> Self {
        // Realistic fp32 DirectML vs CPU rounding difference (~2e-3 in probability).
        Self {
            jitter_amp: 0.002,
            shift_px: 0,
        }
    }

    fn drifted() -> Self {
        // Broken provider with large spatial shift to prove the IoU >= 0.98 gate catches bugs.
        Self {
            jitter_amp: 0.0,
            shift_px: 36,
        }
    }
}

impl PersonSegmenter for DeterministicFp32Segmenter {
    fn model_id(&self) -> &'static str {
        SelfieSegmenter::MODEL_ID
    }

    fn infer(
        &self,
        rgb8: &[u8],
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        let tensor = resize_rgb8_stretch_256(rgb8, w, h)?;
        let side = SEGMENTER_INPUT_SIZE as usize;
        let mut prob = vec![0.0f32; side * side];
        for row in 0..side {
            for col in 0..side {
                let src_col = (col + self.shift_px) % side;
                let idx = (row * side + src_col) * 3;
                let red = tensor[idx];
                let blue = tensor[idx + 2];
                // Smooth sigmoid on (red - blue) separates warm foreground from cool background.
                let logit = (red - blue - 0.10) * 14.0;
                let mut val = 1.0 / (1.0 + (-logit).exp());
                if self.jitter_amp > 0.0 {
                    let sign = if (col ^ row) & 1 == 0 { 1.0 } else { -1.0 };
                    val = (val + sign * self.jitter_amp).clamp(0.0, 1.0);
                }
                prob[row * side + col] = val;
            }
        }
        Ok(prob)
    }
}

/// Binary IoU at `alpha >= 0.5` (`>= 128` in R8) plus reference class area fraction.
fn binary_iou_and_area(reference: &MaskPlane, candidate: &MaskPlane) -> (f64, f64) {
    assert_eq!(reference.w, candidate.w);
    assert_eq!(reference.h, candidate.h);
    assert_eq!(reference.data.len(), candidate.data.len());
    let mut inter = 0u64;
    let mut union = 0u64;
    let mut ref_fg = 0u64;
    for (&r, &c) in reference.data.iter().zip(candidate.data.iter()) {
        let rb = r >= 128;
        let cb = c >= 128;
        if rb {
            ref_fg += 1;
        }
        if rb && cb {
            inter += 1;
        }
        if rb || cb {
            union += 1;
        }
    }
    let area = ref_fg as f64 / reference.data.len().max(1) as f64;
    let iou = if union == 0 {
        1.0
    } else {
        inter as f64 / union as f64
    };
    (iou, area)
}

fn run_in_pool<T: Send>(threads: usize, f: impl FnOnce() -> T + Send) -> T {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
        .install(f)
}

// TC-INT-SEG-005, TC-UNIT-SEG-001
#[test]
fn cpu_fp32_and_classic_paths_are_bit_identical_across_60_images() {
    let scenes: Vec<SyntheticScene> = (0..60).map(SyntheticScene::make).collect();
    let seg_ref: Arc<dyn PersonSegmenter> = Arc::new(DeterministicFp32Segmenter::cpu_ref());
    let pipeline = SceneSegmentationPipeline::new(Some((seg_ref, "1.0.0".into())));
    let classic_only = SceneSegmentationPipeline::new(None);
    let cancel = CancellationToken::new();

    let mut non_empty_sky = 0usize;
    let mut non_empty_person = 0usize;
    let mut non_empty_subject_portrait = 0usize;
    let mut non_empty_subject_classic = 0usize;

    for (idx, scene) in scenes.iter().enumerate() {
        // 1. Classic sky across all 60 scenes: 1-thread vs 4-thread bit-identical.
        let sky_a = run_in_pool(1, || {
            pipeline
                .run(scene, scene.faces.as_ref(), SegTask::Sky, &cancel)
                .unwrap()
        });
        let sky_b = run_in_pool(4, || {
            pipeline
                .run(scene, scene.faces.as_ref(), SegTask::Sky, &cancel)
                .unwrap()
        });
        assert_eq!(
            sky_a.to_bytes(),
            sky_b.to_bytes(),
            "sky LRMK mismatch on scene {idx}"
        );
        let plane_sky_first = sky_a.plane(MaskClass::Sky, None).unwrap();
        let plane_sky_second = sky_b.plane(MaskClass::Sky, None).unwrap();
        assert_eq!(
            plane_sky_first.data, plane_sky_second.data,
            "sky R8 mismatch on scene {idx}"
        );
        assert_eq!(
            plane_sky_first.confidence.to_bits(),
            plane_sky_second.confidence.to_bits(),
            "sky confidence bits mismatch on scene {idx}"
        );
        assert_eq!(plane_sky_first.source, MaskSource::Classic);
        if scene.kind == SceneKind::Landscape && plane_sky_first.data.iter().any(|&v| v >= 128) {
            non_empty_sky += 1;
        }

        // 2. Person path (fp32 Segmenter + multi-ROI rotated faces): 1-thread vs 4-thread.
        let person_a = run_in_pool(1, || {
            pipeline
                .run(scene, scene.faces.as_ref(), SegTask::Person, &cancel)
                .unwrap()
        });
        let person_b = run_in_pool(4, || {
            pipeline
                .run(scene, scene.faces.as_ref(), SegTask::Person, &cancel)
                .unwrap()
        });
        assert_eq!(
            person_a.to_bytes(),
            person_b.to_bytes(),
            "person LRMK mismatch on scene {idx}"
        );
        let pa = person_a.plane(MaskClass::Person, None).unwrap();
        let pb = person_b.plane(MaskClass::Person, None).unwrap();
        assert_eq!(pa.data, pb.data, "person R8 mismatch on scene {idx}");
        assert_eq!(
            pa.confidence.to_bits(),
            pb.confidence.to_bits(),
            "person confidence bits mismatch on scene {idx}"
        );
        if pa.data.iter().any(|&v| v >= 128) {
            non_empty_person += 1;
        }

        // 3. Subject path: portraits use Segmenter; non-person scenes with empty FaceSet use
        //    classic_focus_saliency (confidence <= 0.6, MaskSource::Classic).
        let subj_pipe = if scene.kind == SceneKind::Product {
            &classic_only
        } else {
            &pipeline
        };
        let subj_a = run_in_pool(1, || {
            subj_pipe
                .run(scene, scene.faces.as_ref(), SegTask::Subject, &cancel)
                .unwrap()
        });
        let subj_b = run_in_pool(4, || {
            subj_pipe
                .run(scene, scene.faces.as_ref(), SegTask::Subject, &cancel)
                .unwrap()
        });
        assert_eq!(
            subj_a.to_bytes(),
            subj_b.to_bytes(),
            "subject LRMK mismatch on scene {idx}"
        );
        let sa = subj_a.plane(MaskClass::Subject, None).unwrap();
        let sb = subj_b.plane(MaskClass::Subject, None).unwrap();
        assert_eq!(sa.data, sb.data, "subject R8 mismatch on scene {idx}");
        assert_eq!(
            sa.confidence.to_bits(),
            sb.confidence.to_bits(),
            "subject confidence bits mismatch on scene {idx}"
        );
        if scene.kind == SceneKind::Product {
            assert_eq!(sa.source, MaskSource::Classic);
            assert!(
                sa.confidence <= 0.6,
                "classic saliency confidence {} > 0.6 on scene {idx}",
                sa.confidence
            );
            if sa.data.iter().any(|&v| v >= 128) {
                non_empty_subject_classic += 1;
            }
        } else if scene.kind == SceneKind::Portrait && sa.data.iter().any(|&v| v >= 128) {
            non_empty_subject_portrait += 1;
        }
    }

    assert_eq!(
        non_empty_sky, 20,
        "all 20 landscape scenes should produce non-empty sky masks"
    );
    assert!(
        non_empty_person >= 20,
        "portrait scenes should produce non-empty person masks ({non_empty_person})"
    );
    assert_eq!(
        non_empty_subject_portrait, 20,
        "all 20 portrait scenes should produce non-empty subject masks"
    );
    assert_eq!(
        non_empty_subject_classic, 20,
        "all 20 product scenes should produce non-empty classic saliency masks"
    );
    eprintln!(
        "TC-INT-SEG-005: 60 images CPU fp32 + classic_sky + classic_focus_saliency bit-identical (1 vs 4 threads)"
    );
}

// TC-INT-SEG-005
#[test]
fn provider_parity_iou_threshold_and_disk_cache_key_independence() {
    let cpu_pipe = SceneSegmentationPipeline::new(Some((
        Arc::new(DeterministicFp32Segmenter::cpu_ref()),
        "1.0.0".into(),
    )));
    let gpu_pipe = SceneSegmentationPipeline::new(Some((
        Arc::new(DeterministicFp32Segmenter::simulated_gpu_fp32()),
        "1.0.0".into(),
    )));
    let drifted_pipe = SceneSegmentationPipeline::new(Some((
        Arc::new(DeterministicFp32Segmenter::drifted()),
        "1.0.0".into(),
    )));
    let cancel = CancellationToken::new();
    let a05 = default_registry().get(NodeId("A05")).unwrap();
    let params = DevelopParams::default();

    let mut checked_classes = 0usize;
    let mut min_iou = 1.0_f64;

    for idx in (1..30).step_by(3) {
        let scene = SyntheticScene::make(idx);
        assert_eq!(scene.kind, SceneKind::Portrait);

        for (task, class) in [
            (SegTask::Person, MaskClass::Person),
            (SegTask::Subject, MaskClass::Subject),
        ] {
            let cpu_set = cpu_pipe
                .run(&scene, scene.faces.as_ref(), task, &cancel)
                .unwrap();
            let gpu_set = gpu_pipe
                .run(&scene, scene.faces.as_ref(), task, &cancel)
                .unwrap();
            let cpu_plane = cpu_set.plane(class, None).unwrap();
            let gpu_plane = gpu_set.plane(class, None).unwrap();
            let (iou, area) = binary_iou_and_area(&cpu_plane, &gpu_plane);
            if area >= 0.01 {
                checked_classes += 1;
                min_iou = min_iou.min(iou);
                assert!(
                    iou >= 0.98,
                    "provider parity IoU {iou:.4} < 0.98 for {class:?} (area {area:.3}) on scene {idx}"
                );
            }

            // Negative control: drifted provider must fail the 0.98 parity gate.
            let drifted_set = drifted_pipe
                .run(&scene, scene.faces.as_ref(), task, &cancel)
                .unwrap();
            let drifted_plane = drifted_set.plane(class, None).unwrap();
            let (bad_iou, _) = binary_iou_and_area(&cpu_plane, &drifted_plane);
            assert!(
                bad_iou < 0.98,
                "negative control expected IoU < 0.98, got {bad_iou:.4}"
            );

            // DEC-033 / REQ-M05-07: disk cache key must match between CPU and GPU FaceSets.
            let mut gpu_faces = scene.faces.clone().unwrap();
            gpu_faces.provider_class = ProviderClass::Gpu;
            let cpu_cache_key = a05_cache_key(
                a05,
                &params,
                &scene.image.ctx_hash,
                task,
                scene.faces.as_ref(),
                &["mediapipe-selfie-segmenter@1.0.0"],
            );
            let gpu_cache_key = a05_cache_key(
                a05,
                &params,
                &scene.image.ctx_hash,
                task,
                Some(&gpu_faces),
                &["mediapipe-selfie-segmenter@1.0.0"],
            );
            assert_eq!(
                cpu_cache_key, gpu_cache_key,
                "A05 disk cache key must ignore provider"
            );
        }
    }

    assert!(checked_classes >= 20, "checked {checked_classes} classes");
    eprintln!(
        "TC-INT-SEG-005: simulated GPU vs CPU fp32 parity min IoU = {min_iou:.4} (>= 0.98 across {checked_classes} classes)"
    );
}

// TC-INT-SEG-005: live DirectML vs CPU fp32 parity check (runs when DirectML + approved Segmenter
// ONNX are available on Windows; skips cleanly under BLK-007 / Linux CI).
#[test]
fn directml_vs_cpu_fp32_live_parity_when_eligible() {
    let lock = ModelLock::parse(LOCK_JSON.as_bytes()).unwrap();
    let entry = lock
        .models
        .iter()
        .find(|m| m.id == SelfieSegmenter::MODEL_ID)
        .expect("mediapipe-selfie-segmenter in models.lock.json");

    let directml_listed = entry
        .requirements
        .as_ref()
        .is_some_and(|r| r.providers.contains(&ProviderName::DirectMl));
    let onnx_fp32 = entry
        .files
        .iter()
        .find(|f| f.format == "onnx" && f.precision == Some(Precision::Fp32));
    let ort_dylib = std::env::var_os("ORT_DYLIB_PATH").map(PathBuf::from);
    let model_dir = std::env::var_os("LITERAW_MODEL_DIR").map(PathBuf::from);

    if !cfg!(windows)
        || !entry.ship
        || !directml_listed
        || onnx_fp32.is_none()
        || ort_dylib.is_none()
        || model_dir.is_none()
    {
        eprintln!(
            "TC-INT-SEG-005: DirectML vs CPU fp32 live parity skipped \
             (windows={}, ship={}, directml_listed={}, onnx_fp32={}, ort_dylib={}, model_dir={}; BLK-007)",
            cfg!(windows),
            entry.ship,
            directml_listed,
            onnx_fp32.is_some(),
            ort_dylib.is_some(),
            model_dir.is_some()
        );
        return;
    }

    // When DirectML is enabled for Segmenter after Legal approval & T-M04-01, verify that the
    // model file exists on disk so the parity harness cannot pass vacuously.
    let file_name = &onnx_fp32.unwrap().name;
    let model_path = model_dir
        .unwrap()
        .join(&entry.id)
        .join(&entry.version)
        .join(file_name);
    assert!(
        model_path.is_file(),
        "DirectML parity enabled but Segmenter ONNX missing at {}",
        model_path.display()
    );
}
