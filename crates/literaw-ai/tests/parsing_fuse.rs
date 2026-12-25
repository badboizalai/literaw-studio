//! SPEC-M04 T-M04-03 — Suy luận Multiclass toàn ảnh + ROI mặt xoay + hợp nhất xác suất
//! (TC-UNIT-PARSE-003, REQ-M04-01/02/09).
//!
//! Dùng hoàn toàn tensor softmax tổng hợp và mock session; KHÔNG tải hay chạy model thật
//! (Multiclass chưa được duyệt licence, giữ `ship:false`).
#![allow(clippy::unwrap_used)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT, Landmarks478, Point3N,
        PointN, Pose, RectN, regions as r,
    },
    parsing::{
        CLASS_FACE_SKIN, CLASS_HAIR, Capability, DEFAULT_PARSE_FACES, FaceParseRoi, FaceParser,
        MAX_PARSE_FACES, MIN_PARSE_FACES, MULTICLASS_CLASSES, MULTICLASS_INPUT_SIZE,
        MULTICLASS_NUM_CLASSES, ParseError, ParseOptions, SOFTMAX_SUM_TOL, SelfieMulticlass,
        SelfieSegmenter, fuse_probs, fuse_probs_streaming_planar, infer_multiclass, invert_affine2,
        mask_dimensions, resolve_parsing_capability, roi_weight, stretch_rgb8_256,
        upsample_probs_bilinear, validate_softmax_probs, warp_roi_probs_to_grid,
    },
    provider::{AdapterInfo, HealthFile, ProviderPrefs, ProviderSelector, UserProviderPref},
    registry::{ModelRegistry, Policy},
    runtime::{
        AiError, BlocklistRule, BuildProfile, Date, InferenceBackend, LockEntry, ModelLock,
        Precision, Provider, ProviderClass, ResolvedModel, Session, SessionStats, TensorOwned,
        TensorSpec, TensorView,
    },
    service::{Host, InferenceService, Priority, fallback::RuntimeChanged},
};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const LOCK_BYTES: &[u8] = include_bytes!("../../../models/models.lock.json");

fn lock_entry(id: &str) -> LockEntry {
    ModelLock::parse(LOCK_BYTES)
        .unwrap()
        .models
        .into_iter()
        .find(|m| m.id == id)
        .unwrap()
}

const fn make_space(w: u32, h: u32) -> AnalysisSpace {
    AnalysisSpace {
        width_px_full: w,
        height_px_full: h,
        orientation: 1,
        lens_profile_hash: [0; 32],
    }
}

/// Tạo 478 landmark tổng hợp có mắt phải/trái, cằm và chiều cao mặt biết chính xác theo góc `roll_deg`.
/// `roll_deg` dương = đầu nghiêng ngược chiều kim đồng hồ trên ảnh (khớp `Pose::roll_deg`).
fn synth_face(
    id: u64,
    center_px: [f32; 2],
    face_h_px: f32,
    roll_deg: f32,
    space: &AnalysisSpace,
    with_landmarks: bool,
) -> Face {
    let angle = -roll_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let w = space.width_px_full as f32;
    let h = space.height_px_full as f32;

    // Hệ trục mặt: +u = từ mắt phải sang mắt trái, +v = từ trán xuống cằm.
    let to_norm = |du: f32, dv: f32| Point3N {
        x: (center_px[0] + du * cos - dv * sin) / w,
        y: (center_px[1] + du * sin + dv * cos) / h,
        z: 0.0,
    };

    let iod = 0.35 * face_h_px;
    let eye_r = to_norm(-0.5 * iod, -0.15 * face_h_px);
    let eye_l = to_norm(0.5 * iod, -0.15 * face_h_px);
    let chin = to_norm(0.0, 0.50 * face_h_px);
    let forehead = to_norm(0.0, -0.50 * face_h_px);

    let landmarks = if with_landmarks {
        let mut pts = vec![to_norm(0.0, 0.0); LANDMARK_COUNT];
        pts[usize::from(r::IRIS_RIGHT_CENTER)] = eye_r;
        pts[usize::from(r::IRIS_LEFT_CENTER)] = eye_l;
        pts[usize::from(r::EYE_CORNER_OUTER_RIGHT)] = to_norm(-0.65 * iod, -0.15 * face_h_px);
        pts[usize::from(r::EYE_CORNER_OUTER_LEFT)] = to_norm(0.65 * iod, -0.15 * face_h_px);
        pts[152] = chin;
        pts[usize::from(r::FACE_OVAL[0])] = forehead;
        let boxed: Landmarks478 = pts.try_into().ok().unwrap();
        Some(boxed)
    } else {
        None
    };

    let bw = (0.8 * face_h_px) / w;
    let bh = face_h_px / h;
    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: (center_px[0] / w) - 0.5 * bw,
            y: (center_px[1] / h) - 0.5 * bh,
            w: bw,
            h: bh,
        },
        score: 0.95,
        presence: Some(0.99),
        keypoints: Keypoints6([
            eye_r.xy(),
            eye_l.xy(),
            to_norm(0.0, 0.05 * face_h_px).xy(),
            to_norm(0.0, 0.25 * face_h_px).xy(),
            to_norm(-0.4 * face_h_px, -0.05 * face_h_px).xy(),
            to_norm(0.4 * face_h_px, -0.05 * face_h_px).xy(),
        ]),
        landmarks,
        iod_px: iod,
        face_w_px: 0.75 * face_h_px,
        face_h_px,
        pose: Pose {
            roll_deg,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 2,
    }
}

fn make_face_set(space: AnalysisSpace, faces: Vec<Face>) -> FaceSet {
    FaceSet {
        faces,
        space,
        rejected_count: 0,
        models: vec!["mock-face@1.0.0".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    }
}

fn make_analysis_image(w: u32, h: u32, space: AnalysisSpace) -> AnalysisImage {
    let mut rgb8 = vec![0u8; (w as usize) * (h as usize) * 3];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) as usize) * 3;
            rgb8[i] = ((x * 255) / w.max(1)) as u8;
            rgb8[i + 1] = ((y * 255) / h.max(1)) as u8;
            rgb8[i + 2] = 128;
        }
    }
    AnalysisImage {
        w,
        h,
        rgb8,
        space,
        exposure_gain: 1.0,
        ctx_hash: [7u8; 32],
    }
}

struct MockSource {
    space: AnalysisSpace,
    affines: Mutex<Vec<Affine2>>,
}

impl MockSource {
    fn new(space: AnalysisSpace) -> Self {
        Self {
            space,
            affines: Mutex::new(Vec::new()),
        }
    }
}

impl AnalysisSource for MockSource {
    fn analysis_image(
        &self,
        long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        let (w, h) = mask_dimensions(&self.space, long_edge);
        Ok(make_analysis_image(w, h, self.space))
    }

    fn sample_affine(
        &self,
        m: &Affine2,
        out_w: u32,
        out_h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        self.affines.lock().unwrap().push(*m);
        Ok(vec![128u8; (out_w as usize) * (out_h as usize) * 3])
    }
}

// ───────────────────── Mock InferenceService / Session ─────────────────────

type LoadFn = Arc<
    dyn Fn(&ResolvedModel, &Provider, Precision) -> Result<Box<dyn Session>, AiError> + Send + Sync,
>;

struct TestBackend(LoadFn);

impl InferenceBackend for TestBackend {
    fn name(&self) -> &'static str {
        "mock-multiclass"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![])
    }
    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        (self.0)(model, provider, precision)
    }
}

struct TestHost {
    dir: TempDir,
    files: HashMap<String, (LockEntry, PathBuf)>,
    load: LoadFn,
}

impl Host for TestHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(TestBackend(Arc::clone(&self.load))))
    }
    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(
            Vec::<AdapterInfo>::new(),
            HealthFile::open(self.dir.path().join("health.json")),
        )
    }
    fn resolve(&self, model_id: &str, _: Precision) -> Result<ResolvedModel, AiError> {
        let (entry, path) = self
            .files
            .get(model_id)
            .ok_or_else(|| AiError::Runtime(format!("missing mock model {model_id}")))?;
        let file = entry
            .files
            .iter()
            .find(|f| f.format == "onnx" && f.precision == Some(Precision::Fp32))
            .unwrap()
            .clone();
        Ok(ResolvedModel {
            entry: Arc::new(entry.clone()),
            file,
            path: path.clone(),
        })
    }
    fn prefs(&self) -> ProviderPrefs {
        ProviderPrefs {
            pref: UserProviderPref::Cpu,
            ..ProviderPrefs::default()
        }
    }
    fn blocklist(&self) -> Vec<BlocklistRule> {
        Vec::new()
    }
    fn runtime_changed(&self, _: RuntimeChanged) {}
}

type RecordedInputs = Arc<Mutex<Vec<(String, Vec<i64>, [f32; 3], [f32; 3])>>>;

struct SyntheticMulticlassSession {
    stats: SessionStats,
    /// Chế độ sinh đầu ra: `true` trả softmax hợp lệ, `false` trả logit sai tổng.
    valid_softmax: bool,
    seen_inputs: RecordedInputs,
}

impl Session for SyntheticMulticlassSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        let [input] = inputs else {
            return Err(AiError::Runtime("expected single input".into()));
        };
        let n_px = (MULTICLASS_INPUT_SIZE as usize) * (MULTICLASS_INPUT_SIZE as usize);
        assert_eq!(input.data.len(), n_px * 3);
        let first = [input.data[0], input.data[1], input.data[2]];
        let last_off = (n_px - 1) * 3;
        let last = [
            input.data[last_off],
            input.data[last_off + 1],
            input.data[last_off + 2],
        ];
        self.seen_inputs.lock().unwrap().push((
            input.name.to_owned(),
            input.shape.to_vec(),
            first,
            last,
        ));

        let mut out = vec![0.0f32; n_px * MULTICLASS_NUM_CLASSES];
        if self.valid_softmax {
            // Đầu ra đã qua softmax: không áp softmax lần hai (nếu áp lại sẽ sai hoàn toàn).
            for p in 0..n_px {
                let r = input.data[p * 3].clamp(0.0, 1.0);
                let g = input.data[p * 3 + 1].clamp(0.0, 1.0);
                let fs = 0.55 + 0.35 * r;
                let hair = 0.05 + 0.05 * g;
                let bg = (1.0 - fs - hair).max(0.0);
                let base = p * MULTICLASS_NUM_CLASSES;
                out[base] = bg;
                out[base + CLASS_HAIR] = hair;
                out[base + CLASS_FACE_SKIN] = fs;
            }
        } else {
            // Logit chưa softmax: tổng mỗi pixel = 6.0 ≠ 1.0.
            out.fill(1.0);
        }

        Ok(vec![TensorOwned {
            name: "Identity".to_owned(),
            shape: vec![
                1,
                i64::from(MULTICLASS_INPUT_SIZE),
                i64::from(MULTICLASS_INPUT_SIZE),
                i64::try_from(MULTICLASS_NUM_CLASSES).unwrap(),
            ],
            data: out,
        }])
    }

    fn stats(&self) -> &SessionStats {
        &self.stats
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

fn mock_multiclass_service(
    valid_softmax: bool,
) -> (Arc<InferenceService>, LockEntry, RecordedInputs) {
    let entry = lock_entry(SelfieMulticlass::MODEL_ID);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = Arc::clone(&seen);
    let host = TestHost {
        dir: TempDir::new().unwrap(),
        files: HashMap::from([(
            SelfieMulticlass::MODEL_ID.to_owned(),
            (entry.clone(), PathBuf::new()),
        )]),
        load: Arc::new(move |_, provider, precision| {
            Ok(Box::new(SyntheticMulticlassSession {
                stats: SessionStats {
                    provider: Some(provider.clone()),
                    precision: Some(precision),
                    ..SessionStats::default()
                },
                valid_softmax,
                seen_inputs: Arc::clone(&seen_clone),
            }))
        }),
    };
    let svc = Arc::new(InferenceService::new(host).unwrap());
    (svc, entry, seen)
}

// ───────────────────── TC-UNIT-PARSE-003: proptest & unit tests ─────────────────────

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // TC-UNIT-PARSE-003: proptest Σ_c P[c] = 1 ± 1e-5 và P[c] ∈ [0, 1] với mọi đầu vào.
    #[test]
    fn fuse_probs_invariants(
        c in 2usize..=8,
        n_px in 1usize..=24,
        n_rois in 0usize..=4,
        w_g in prop_oneof![Just(0.0f32), 0.0f32..=2.0f32],
        seed in any::<u64>(),
    ) {
        let mut state = seed.wrapping_add(1);
        let next_f32 = |st: &mut u64| {
            *st = st
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((*st >> 40) as f32) / ((1u32 << 24) as f32)
        };
        let gen_probs = |st: &mut u64, len: usize| -> Vec<f32> {
            let mut v = vec![0.0f32; len * c];
            for p in 0..len {
                let mut s = 0.0f32;
                for ch in 0..c {
                    let x = next_f32(st);
                    v[p * c + ch] = x;
                    s += x;
                }
                if s > 0.0 && (p % 7 != 0) {
                    for ch in 0..c {
                        v[p * c + ch] /= s;
                    }
                } else if p % 7 == 0 {
                    // Trường hợp suy biến: toàn bộ 0
                    for ch in 0..c {
                        v[p * c + ch] = 0.0;
                    }
                }
            }
            v
        };

        let global = gen_probs(&mut state, n_px);
        let roi_data: Vec<(Vec<f32>, Vec<f32>)> = (0..n_rois)
            .map(|_| {
                let p = gen_probs(&mut state, n_px);
                let w = (0..n_px)
                    .map(|i| if i % 5 == 0 { 0.0 } else { next_f32(&mut state) })
                    .collect();
                (p, w)
            })
            .collect();
        let roi_refs: Vec<(&[f32], &[f32])> = roi_data
            .iter()
            .map(|(p, w)| (p.as_slice(), w.as_slice()))
            .collect();

        let fused = fuse_probs(&global, &roi_refs, w_g, c);
        prop_assert_eq!(fused.len(), n_px * c);

        for p in 0..n_px {
            let slice = &fused[p * c..(p + 1) * c];
            let mut sum = 0.0f64;
            for &val in slice {
                prop_assert!(val.is_finite());
                prop_assert!((0.0..=1.0).contains(&val), "out of [0,1]: {val}");
                sum += f64::from(val);
            }
            prop_assert!(
                (sum - 1.0).abs() <= 1e-5,
                "pixel {p} channel sum {sum} != 1"
            );
        }
    }

    // TC-UNIT-PARSE-003: ROI trọng số đúng 1 trong 80% bên trong (r_inf <= 0.8), 0 ngoài biên.
    #[test]
    fn roi_weight_inner_80_and_monotone(r in 0.0f32..=1.5f32) {
        let w = roi_weight(r);
        prop_assert!(w.is_finite());
        prop_assert!((0.0..=1.0).contains(&w));
        if r <= 0.8 {
            prop_assert!((w - 1.0).abs() <= 1e-6, "r={r} gave w={w}");
        } else if r >= 1.0 {
            prop_assert!(w.abs() <= 1e-6, "r={r} gave w={w}");
        }
    }
}

// TC-UNIT-PARSE-003: kiểm tra chi tiết `roi_weight` trên dải feather [0.8, 1.0] và ưu thế ROI.
#[test]
fn roi_weight_feather_and_dominance() {
    assert!((roi_weight(0.0) - 1.0).abs() <= f32::EPSILON);
    assert!((roi_weight(0.8) - 1.0).abs() <= f32::EPSILON);
    assert!((roi_weight(0.9) - 0.5).abs() < 1e-5);
    assert!(roi_weight(1.0).abs() <= f32::EPSILON);
    assert!(roi_weight(1.2).abs() <= f32::EPSILON);
    assert!(roi_weight(f32::NAN).abs() <= f32::EPSILON);
    assert!(roi_weight(f32::INFINITY).abs() <= f32::EPSILON);

    // Giảm đơn điệu nghiêm ngặt trên [0.8, 1.0]
    let mut prev = roi_weight(0.8);
    for step in 1..=20 {
        let r = 0.8 + 0.2 * (step as f32 / 20.0);
        let cur = roi_weight(r);
        assert!(cur <= prev, "not monotone at r={r}: {cur} > {prev}");
        prev = cur;
    }

    // Trong 80% ROI (w_i = 1.0), với w_G = 0.25 thì ROI chiếm 1 / 1.25 = 0.8
    let global = [1.0f32, 0.0, 0.0, 0.0, 0.0, 0.0];
    let roi = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let weight = [roi_weight(0.5)];
    let fused = fuse_probs(&global, &[(&roi, &weight)], 0.25, 6);
    assert!((fused[0] - 0.2).abs() < 1e-5);
    assert!((fused[CLASS_FACE_SKIN] - 0.8).abs() < 1e-5);
}

// TC-UNIT-PARSE-003: hình học ROI mặt xoay (tâm dịch lên 0.1·face_h, cạnh 3·face_h, xoay -roll)
// và sai số warp nghịch ≤ 0.5 px trên nhiều góc xoay & tỉ lệ ảnh.
#[test]
fn roi_geometry_and_inverse_warp_subpixel() {
    let cases = [
        (6000u32, 4000u32, [3100.0f32, 1900.0], 420.0f32, 0.0f32),
        (6000, 4000, [2400.0, 2100.0], 360.0, 27.5),
        (4000, 6000, [1950.0, 2700.0], 500.0, -42.0),
        (2048, 1365, [1024.0, 680.0], 260.0, 90.0),
        (1600, 1200, [800.0, 600.0], 200.0, 180.0),
    ];

    for (fw, fh, face_center, face_h, roll_deg) in cases {
        let space = make_space(fw, fh);
        let face = synth_face(1, face_center, face_h, roll_deg, &space, true);
        let roi = FaceParseRoi::from_face(&face, &space, 3.0).unwrap();

        // Cạnh S = 3.0 * face_h
        assert!((roi.side_px - 3.0 * face_h).abs() < 1e-3);

        // Kiểm tâm = midpoint(eye_center, chin) dịch lên 0.1·face_h theo trục mặt:
        // Với synth_face: eye ở dv = -0.15·face_h, chin ở dv = +0.50·face_h
        // ⇒ midpoint ở dv = +0.175·face_h, dịch lên 0.1·face_h ⇒ dv = +0.075·face_h.
        let angle = -roll_deg.to_radians();
        let (sin, cos) = angle.sin_cos();
        let expected_center = [
            face_center[0] - 0.075 * face_h * sin,
            face_center[1] + 0.075 * face_h * cos,
        ];
        assert!(
            (roi.center_px[0] - expected_center[0]).abs() < 0.05
                && (roi.center_px[1] - expected_center[1]).abs() < 0.05,
            "roll={roll_deg}: got {:?}, expected {expected_center:?}",
            roi.center_px
        );

        let crop_to_analysis = roi.crop_to_analysis(MULTICLASS_INPUT_SIZE, &space);
        let analysis_to_crop = invert_affine2(&crop_to_analysis).unwrap();

        // Round-trip giải tích crop ↔ analysis < 1e-3 px
        for &(u, v) in &[
            (0.5f32, 0.5),
            (128.0, 128.0),
            (200.25, 73.75),
            (255.5, 255.5),
        ] {
            let norm = crop_to_analysis.apply(PointN { x: u, y: v });
            let back = analysis_to_crop.apply(norm);
            let err = (back.x - u).hypot(back.y - v);
            assert!(err < 1e-3, "roll={roll_deg} analytic round-trip err={err}");
        }

        // Kiểm warp ngược bilinear bản đồ xác suất có đốm Gaussian ở (u0, v0) trên lưới mask:
        // Trọng tâm sau warp phải khớp vị trí lý thuyết trong ≤ 0.5 px.
        let (mw, mh) = mask_dimensions(&space, 512);
        let (u0, v0) = (152.5f32, 96.5f32);
        let sigma_crop = 6.0f32;
        let s = MULTICLASS_INPUT_SIZE as usize;
        let mut roi_probs = vec![0.0f32; s * s * MULTICLASS_NUM_CLASSES];
        for cy in 0..s {
            for cx in 0..s {
                let dx = (cx as f32 + 0.5) - u0;
                let dy = (cy as f32 + 0.5) - v0;
                let p_fs = (-0.5 * (dx * dx + dy * dy) / (sigma_crop * sigma_crop)).exp();
                let base = (cy * s + cx) * MULTICLASS_NUM_CLASSES;
                roi_probs[base + CLASS_FACE_SKIN] = p_fs;
                roi_probs[base] = 1.0 - p_fs;
            }
        }

        let (warped, weights) = warp_roi_probs_to_grid(
            &roi_probs,
            MULTICLASS_INPUT_SIZE,
            MULTICLASS_INPUT_SIZE,
            &crop_to_analysis,
            mw,
            mh,
            MULTICLASS_NUM_CLASSES,
        );

        let mut sum_w = 0.0f64;
        let mut sum_x = 0.0f64;
        let mut sum_y = 0.0f64;
        for my in 0..mh {
            for mx in 0..mw {
                let idx = (my * mw + mx) as usize;
                let p = warped[idx * MULTICLASS_NUM_CLASSES + CLASS_FACE_SKIN];
                if weights[idx] > 0.99 && p > 0.2 {
                    let w = f64::from(p);
                    sum_w += w;
                    sum_x += w * (f64::from(mx) + 0.5);
                    sum_y += w * (f64::from(my) + 0.5);
                }
            }
        }
        assert!(sum_w > 0.0, "empty warped blob for roll={roll_deg}");
        let measured_x = (sum_x / sum_w) as f32;
        let measured_y = (sum_y / sum_w) as f32;
        let expected_norm = crop_to_analysis.apply(PointN { x: u0, y: v0 });
        let target_x = expected_norm.x * mw as f32;
        let target_y = expected_norm.y * mh as f32;
        let warp_err_px = (measured_x - target_x).hypot(measured_y - target_y);
        assert!(
            warp_err_px <= 0.5,
            "roll={roll_deg}: inverse warp error {warp_err_px:.3} px > 0.5 px"
        );
    }
}

// TC-UNIT-PARSE-003: stretch 256² (không letterbox), dùng trực tiếp output đã softmax,
// kiểm tổng kênh = 1 ± 1e-3 và từ chối output không phải softmax.
#[test]
fn multiclass_mock_session_stretch_and_softmax_validation() {
    // 1. Stretch 400×200 (không letterbox): 4 góc ảnh gốc phải khớp 4 góc 256×256.
    let (w, h) = (400u32, 200u32);
    let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) as usize) * 3;
            rgb[i] = if x < w / 2 { 10 } else { 250 };
            rgb[i + 1] = if y < h / 2 { 20 } else { 240 };
            rgb[i + 2] = 100;
        }
    }
    let stretched = stretch_rgb8_256(&rgb, w, h).unwrap();
    assert_eq!(stretched.len(), 256 * 256 * 3);
    assert_eq!(&stretched[0..3], &[10, 20, 100]); // trên-trái
    assert_eq!(&stretched[(255 * 3)..(256 * 3)], &[250, 20, 100]); // trên-phải
    assert_eq!(
        &stretched[(255 * 256 * 3)..(255 * 256 * 3 + 3)],
        &[10, 240, 100]
    ); // dưới-trái
    let br = (255 * 256 + 255) * 3;
    assert_eq!(&stretched[br..br + 3], &[250, 240, 100]); // dưới-phải

    // 2. Mock session trả tensor softmax hợp lệ: tổng kênh = 1 ± 1e-3 và không áp softmax lại.
    let (svc, entry, seen) = mock_multiclass_service(true);
    let parser = SelfieMulticlass::new(svc, &entry, Priority::Interactive).unwrap();
    assert_eq!(parser.model_id(), SelfieMulticlass::MODEL_ID);
    assert_eq!(parser.classes(), &MULTICLASS_CLASSES);

    let probs = parser.infer(&stretched, &CancellationToken::new()).unwrap();
    assert_eq!(probs.len(), 256 * 256 * MULTICLASS_NUM_CLASSES);
    validate_softmax_probs(&probs, MULTICLASS_NUM_CLASSES, SOFTMAX_SUM_TOL).unwrap();

    // Kiểm tra input thực gửi cho session đúng tên "input_29", shape [1,256,256,3], chuẩn hóa [0,1]
    let recorded = seen.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, "input_29");
    assert_eq!(recorded[0].1, vec![1, 256, 256, 3]);
    assert!((recorded[0].2[0] - 10.0 / 255.0).abs() < 1e-5);
    assert!((recorded[0].3[0] - 250.0 / 255.0).abs() < 1e-5);

    // Kiểm tra giá trị pixel đầu không bị softmax lần hai (trả đúng 0.55 + 0.35 * 10/255)
    let expected_fs0 = 0.55 + 0.35 * (10.0 / 255.0);
    assert!((probs[CLASS_FACE_SKIN] - expected_fs0).abs() < 1e-5);

    // Kiểm tổng từng pixel = 1 ± 1e-3
    for px in probs.chunks_exact(MULTICLASS_NUM_CLASSES) {
        let sum: f32 = px.iter().sum();
        assert!((sum - 1.0).abs() <= SOFTMAX_SUM_TOL);
    }

    // 3. Mock session trả output không phải softmax → báo lỗi ParseError::Ai.
    let (bad_svc, bad_entry, _) = mock_multiclass_service(false);
    let bad_parser = SelfieMulticlass::new(bad_svc, &bad_entry, Priority::Interactive).unwrap();
    let err = bad_parser
        .infer(&stretched, &CancellationToken::new())
        .unwrap_err();
    assert!(matches!(err, ParseError::Ai(_)));
}

/// Mock `FaceParser` đếm lượt chạy và tùy chọn hủy sau lượt thứ `cancel_after_call`.
struct CountingParser {
    calls: AtomicUsize,
    delay: Duration,
    cancel_on_call: Option<(usize, CancellationToken)>,
}

impl FaceParser for CountingParser {
    fn model_id(&self) -> &'static str {
        SelfieMulticlass::MODEL_ID
    }
    fn classes(&self) -> &'static [&'static str] {
        &MULTICLASS_CLASSES
    }
    fn infer(&self, rgb8_256: &[u8], cancel: &CancellationToken) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        assert_eq!(rgb8_256.len(), 256 * 256 * 3);
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if !self.delay.is_zero() {
            thread::sleep(self.delay);
        }
        if let Some((target, ref tok)) = self.cancel_on_call
            && n == target
        {
            tok.cancel();
        }
        let n_px = 256 * 256;
        let mut out = vec![0.0f32; n_px * MULTICLASS_NUM_CLASSES];
        // Lượt 1 (toàn ảnh): background = 0.8, face_skin = 0.2; lượt ROI: face_skin = 0.9, hair = 0.1.
        for p in 0..n_px {
            let base = p * MULTICLASS_NUM_CLASSES;
            if n == 1 {
                out[base] = 0.8;
                out[base + CLASS_FACE_SKIN] = 0.2;
            } else {
                out[base + CLASS_FACE_SKIN] = 0.9;
                out[base + CLASS_HAIR] = 0.1;
            }
        }
        Ok(out)
    }
}

// TC-UNIT-PARSE-003: `max_parse_faces` (mặc định 8, kẹp 1..=16, ưu tiên diện tích lớn nhất),
// bỏ qua mặt thiếu landmark, và streaming fusion khớp `fuse_probs` tham chiếu.
#[test]
fn max_parse_faces_and_streaming_fusion_parity() {
    let opts_default = ParseOptions::default();
    assert_eq!(opts_default.max_parse_faces, DEFAULT_PARSE_FACES);
    assert_eq!(DEFAULT_PARSE_FACES, 8);
    assert_eq!(MIN_PARSE_FACES, 1);
    assert_eq!(MAX_PARSE_FACES, 16);

    let space = make_space(1200, 800);
    let img = make_analysis_image(600, 400, space);

    // 12 mặt có landmark (kích thước khác nhau, cố tình xáo thứ tự) + 1 mặt không có landmark.
    let mut faces = Vec::new();
    for i in 0..12u64 {
        let face_h = 40.0 + (i as f32) * 10.0; // id lớn hơn ⇒ mặt lớn hơn
        let cx = 100.0 + ((i % 4) as f32) * 250.0;
        let cy = 150.0 + ((i / 4) as f32) * 200.0;
        faces.push(synth_face(
            i + 1,
            [cx, cy],
            face_h,
            (i as f32) * 5.0 - 20.0,
            &space,
            true,
        ));
    }
    // Mặt lớn nhất nhưng KHÔNG có landmark → phải bị bỏ qua
    faces.push(synth_face(99, [600.0, 400.0], 300.0, 0.0, &space, false));
    let face_set = make_face_set(space, faces);

    // Mặc định 8 mặt: 1 toàn ảnh + 8 ROI lớn nhất (id 12..=5)
    let src = MockSource::new(space);
    let parser = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::ZERO,
        cancel_on_call: None,
    };
    let res = infer_multiclass(
        &parser,
        &src,
        &img,
        &face_set,
        &opts_default,
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(parser.calls.load(Ordering::SeqCst), 1 + 8);
    assert_eq!(res.rois.len(), 8);
    assert_eq!(src.affines.lock().unwrap().len(), 8);
    let picked_ids: Vec<u64> = res.rois.iter().map(|roi| roi.face_id.0).collect();
    assert_eq!(picked_ids, vec![12, 11, 10, 9, 8, 7, 6, 5]);

    // Kẹp dưới: max_parse_faces = 0 → chạy đúng 1 ROI (mặt lớn nhất có landmark = id 12)
    let parser_min = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::ZERO,
        cancel_on_call: None,
    };
    let res_min = infer_multiclass(
        &parser_min,
        &MockSource::new(space),
        &img,
        &face_set,
        &ParseOptions {
            max_parse_faces: 0,
            ..opts_default.clone()
        },
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(res_min.rois.len(), 1);
    assert_eq!(res_min.rois[0].face_id, FaceId(12));

    // Kẹp trên: max_parse_faces = 25 → kẹp 16 (ảnh có 12 mặt có landmark → chạy 12)
    let parser_max = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::ZERO,
        cancel_on_call: None,
    };
    let res_max = infer_multiclass(
        &parser_max,
        &MockSource::new(space),
        &img,
        &face_set,
        &ParseOptions {
            max_parse_faces: 25,
            ..opts_default.clone()
        },
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(res_max.rois.len(), 12);

    // Ảnh không có mặt: vẫn chạy lượt toàn ảnh, 0 ROI
    let empty_faces = make_face_set(space, Vec::new());
    let parser_empty = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::ZERO,
        cancel_on_call: None,
    };
    let res_empty = infer_multiclass(
        &parser_empty,
        &MockSource::new(space),
        &img,
        &empty_faces,
        &opts_default,
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(parser_empty.calls.load(Ordering::SeqCst), 1);
    assert!(res_empty.rois.is_empty());
}

// TC-UNIT-PARSE-003: hợp nhất streaming khớp tham chiếu (`upsample` + `warp` + `fuse_probs`).
#[test]
fn streaming_fusion_matches_reference_fuse_probs() {
    let opts_default = ParseOptions::default();
    let space = make_space(1200, 800);
    let img = make_analysis_image(600, 400, space);
    let faces = vec![
        synth_face(1, [450.0, 380.0], 180.0, 18.0, &space, true),
        synth_face(2, [820.0, 420.0], 140.0, -25.0, &space, true),
    ];
    let face_set = make_face_set(space, faces);
    let parser = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::ZERO,
        cancel_on_call: None,
    };
    let res = infer_multiclass(
        &parser,
        &MockSource::new(space),
        &img,
        &face_set,
        &opts_default,
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(res.rois.len(), 2);

    let (dst_w, dst_h) = (96u32, 64u32);
    let streamed = res
        .fuse_planar(
            dst_w,
            dst_h,
            opts_default.global_weight,
            &CancellationToken::new(),
        )
        .unwrap();

    let up_global = upsample_probs_bilinear(
        &res.global_probs,
        res.global_size,
        res.global_size,
        dst_w,
        dst_h,
        MULTICLASS_NUM_CLASSES,
    );
    let warped_list: Vec<(Vec<f32>, Vec<f32>)> = res
        .rois
        .iter()
        .map(|roi| {
            warp_roi_probs_to_grid(
                &roi.probs,
                roi.crop_size,
                roi.crop_size,
                &roi.crop_to_analysis,
                dst_w,
                dst_h,
                MULTICLASS_NUM_CLASSES,
            )
        })
        .collect();
    let roi_refs: Vec<(&[f32], &[f32])> = warped_list
        .iter()
        .map(|(p, w)| (p.as_slice(), w.as_slice()))
        .collect();
    let reference = fuse_probs(
        &up_global,
        &roi_refs,
        opts_default.global_weight,
        MULTICLASS_NUM_CLASSES,
    );

    assert_eq!(streamed.len(), MULTICLASS_NUM_CLASSES);
    let n_px = (dst_w as usize) * (dst_h as usize);
    for p in 0..n_px {
        let mut sum = 0.0f32;
        for ch in 0..MULTICLASS_NUM_CLASSES {
            let s_val = streamed[ch][p];
            let r_val = reference[p * MULTICLASS_NUM_CLASSES + ch];
            assert!(
                (s_val - r_val).abs() <= 1e-5,
                "pixel {p} ch {ch}: streamed={s_val} ref={r_val}"
            );
            sum += s_val;
        }
        assert!((sum - 1.0).abs() <= 1e-5);
    }
}

// DoD T-M04-03: hủy giữa lượt ROI ≤ 200 ms.
#[test]
fn cancel_between_roi_passes_within_200ms() {
    let space = make_space(2000, 1500);
    let img = make_analysis_image(500, 375, space);
    let faces: Vec<Face> = (0..8u64)
        .map(|i| {
            synth_face(
                i + 1,
                [300.0 + (i as f32) * 180.0, 700.0],
                180.0,
                0.0,
                &space,
                true,
            )
        })
        .collect();
    let face_set = make_face_set(space, faces);
    let cancel = CancellationToken::new();

    // Hủy sau khi xong ROI thứ 2 (tức lượt gọi thứ 3 tính cả toàn ảnh).
    let parser = CountingParser {
        calls: AtomicUsize::new(0),
        delay: Duration::from_millis(5),
        cancel_on_call: Some((3, cancel.clone())),
    };
    let started = Instant::now();
    let Err(err) = infer_multiclass(
        &parser,
        &MockSource::new(space),
        &img,
        &face_set,
        &ParseOptions::default(),
        &cancel,
    ) else {
        panic!("expected Cancelled");
    };
    let elapsed = started.elapsed();

    assert!(matches!(err, ParseError::Cancelled));
    // Chỉ chạy 1 toàn ảnh + 2 ROI rồi dừng ngay, không chạy 6 ROI còn lại.
    assert_eq!(parser.calls.load(Ordering::SeqCst), 3);
    assert!(
        elapsed <= Duration::from_millis(200),
        "cancellation took {elapsed:?} > 200ms"
    );

    // Hủy ngay khi hợp nhất streaming cũng trả Cancelled.
    let fuse_err = fuse_probs_streaming_planar(
        &vec![0.0; 16 * 16 * 6],
        16,
        16,
        &[],
        64,
        64,
        0.25,
        6,
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(fuse_err, ParseError::Cancelled));
}

// REQ-M04-01 & REQ-M04-09: Multiclass giữ ship:false trong models.lock.json,
// build release bị LicenseGate chặn và hạ cấp về Reduced/Basic.
#[test]
fn release_license_gate_blocks_multiclass_and_falls_back_to_reduced_or_basic() {
    let real_entry = lock_entry(SelfieMulticlass::MODEL_ID);
    assert!(!real_entry.ship, "Multiclass MUST remain ship:false");
    assert!(real_entry.approval.is_none(), "Multiclass is NOT approved");

    let bundled = TempDir::new().unwrap();
    let store = TempDir::new().unwrap();
    let release_policy = Policy {
        profile: BuildProfile::Release,
        dev_models: false,
        app_version: "1.0.0".to_owned(),
        bundled_lock: LOCK_BYTES.to_vec(),
        pubkeys: vec![],
        today: || Ok("2026-12-25".parse::<Date>().unwrap()),
    };
    let registry = ModelRegistry::open(
        bundled.path().to_path_buf(),
        store.path().to_path_buf(),
        release_policy,
    )
    .unwrap();

    // 1. SelfieMulticlass::from_registry bị LicenseGate từ chối ở release.
    let (svc, _, _) = mock_multiclass_service(true);
    let Err(err) = SelfieMulticlass::from_registry(svc, &registry, Priority::Interactive) else {
        panic!("expected Gate denial");
    };
    assert!(
        matches!(err, ParseError::Ai(AiError::Gate(_))),
        "expected Gate denial, got {err:?}"
    );

    // 2. Khi cả Multiclass lẫn Segmenter chưa sẵn sàng → hạ về Basic (có mặt) hoặc None (không mặt).
    assert_eq!(
        resolve_parsing_capability(&registry, true, Capability::Full),
        Capability::Basic
    );
    assert_eq!(
        resolve_parsing_capability(&registry, false, Capability::Full),
        Capability::None
    );

    // 3. Khi Segmenter được duyệt & có file hợp lệ nhưng Multiclass vẫn ship:false → hạ về Reduced.
    let mut lock_json: serde_json::Value = serde_json::from_slice(LOCK_BYTES).unwrap();
    let dummy_onnx = b"synthetic-segmenter-onnx-placeholder-bytes";
    let dummy_sha =
        Sha256::digest(dummy_onnx)
            .iter()
            .fold(String::with_capacity(64), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            });
    for m in lock_json["models"].as_array_mut().unwrap() {
        if m["id"] == SelfieSegmenter::MODEL_ID {
            m["ship"] = serde_json::json!(true);
            m["approval"] = serde_json::json!({
                "by": "Legal",
                "on": "2026-12-24",
                "ref": "TEST-ONLY"
            });
            m["files"].as_array_mut().unwrap().push(serde_json::json!({
                "name": "selfie_segmenter.fp32.onnx",
                "sha256": dummy_sha,
                "size": dummy_onnx.len(),
                "format": "onnx",
                "precision": "fp32",
                "derived_from": "selfie_segmenter.tflite",
                "bundled": true
            }));
        }
    }
    let seg_dir = store.path().join(SelfieSegmenter::MODEL_ID).join("1.0.0");
    fs::create_dir_all(&seg_dir).unwrap();
    fs::write(seg_dir.join("selfie_segmenter.fp32.onnx"), dummy_onnx).unwrap();

    let reduced_policy = Policy {
        profile: BuildProfile::Release,
        dev_models: false,
        app_version: "1.0.0".to_owned(),
        bundled_lock: serde_json::to_vec(&lock_json).unwrap(),
        pubkeys: vec![],
        today: || Ok("2026-12-25".parse::<Date>().unwrap()),
    };
    let reduced_reg = ModelRegistry::open(
        bundled.path().to_path_buf(),
        store.path().to_path_buf(),
        reduced_policy,
    )
    .unwrap();
    assert_eq!(
        resolve_parsing_capability(&reduced_reg, true, Capability::Full),
        Capability::Reduced
    );
    assert_eq!(
        resolve_parsing_capability(&reduced_reg, true, Capability::Basic),
        Capability::Basic
    );
}
