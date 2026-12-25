//! SPEC-M04 T-M04-06 — Ghép `face_skin`/`body_skin`/`neck`/hair + teeth + confidence + capability
//! → `MaskSet` (TC-UNIT-PARSE-007, TC-UNIT-PARSE-002, TC-INT-PARSE-001 phần cấp, TC-INT-PARSE-004).
//!
//! Dùng hoàn toàn dữ liệu tổng hợp + mock session (không tải/commit model thật).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT, Landmarks478, Point3N,
        PointN, Pose, RectN, regions as r,
    },
    parsing::{
        CLASS_BACKGROUND, CLASS_BODY_SKIN, CLASS_CLOTHES, CLASS_FACE_SKIN, CLASS_HAIR,
        CLASS_OTHERS, Capability, FaceParser, LOW_CONFIDENCE_THRESHOLD, MULTICLASS_CLASSES,
        MULTICLASS_INPUT_SIZE, MULTICLASS_NUM_CLASSES, MaskClass, MaskSet, MaskSource, ParseError,
        ParseOptions, PersonSegmenter, SEGMENTER_INPUT_SIZE, SelfieMulticlass, SelfieSegmenter,
        invert_affine2,
    },
    provider::{AdapterInfo, HealthFile, ProviderPrefs, ProviderSelector, UserProviderPref},
    registry::{ModelRegistry, Policy},
    runtime::{
        AiError, BlocklistRule, BuildProfile, Date, InferenceBackend, Precision, Provider,
        ProviderClass, ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{Host, InferenceService, Priority, fallback::RuntimeChanged},
};
use literaw_core::{
    analysis::parsing::{
        FACE_OWNER_NONE, PARSING_IMPL_VERSION, PersonParsingPipeline, PersonParsingService,
        QUALITY_PENALTY_DEGRADED, QUALITY_PENALTY_PROFILE, assign_face_owners, body_skin_compose,
        face_quality_factor, face_skin_compose, face_skin_to_u8_protected, faceset_hash,
        global_protect_map, max_capability_from_param, neck_mask_for_face,
        parse_options_from_params, plane_confidence, polygon_confidence, srgb8_image_to_oklab,
        srgb8_to_oklab, teeth_mask_local, teeth_prob,
    },
    params::{AiParsing, Capability as ParamCapability},
};
use proptest::prelude::*;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");
const REPO_LOCK: &str = include_str!("../../../models/models.lock.json");
/// SHA-256 của 4 byte `b"mock"`.
const MOCK_BYTES: &[u8] = b"mock";
const MOCK_SHA256: &str = "ec864fe99b539704b8872ac591067ef22d836a8d942087f2dba274b301ebe6e5";

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("literaw_t_m04_06_{tag}_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Dựng 478 landmark chuẩn hóa từ canonical face model, đặt tâm mặt tại `center`,
/// chiều cao `height_norm`, xoay theo `roll_deg` (dương = ngược chiều kim đồng hồ trên ảnh).
fn canonical_landmarks_at(center: [f32; 2], height_norm: f32, roll_deg: f32) -> Landmarks478 {
    let [center_x, center_y] = center;
    let verts: Vec<[f32; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l.split_whitespace().map(|s| s.parse::<f32>().unwrap());
            let x = n.next().unwrap();
            let y = -n.next().unwrap();
            let z = n.next().unwrap();
            [x, y, z]
        })
        .collect();
    assert_eq!(verts.len(), 468);

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in &verts {
        min_x = min_x.min(v[0]);
        max_x = max_x.max(v[0]);
        min_y = min_y.min(v[1]);
        max_y = max_y.max(v[1]);
    }
    let h_span = (max_y - min_y).max(1e-6);
    let vcx = 0.5 * (min_x + max_x);
    let vcy = 0.5 * (min_y + max_y);
    let scale = height_norm / h_span;
    let angle = -roll_deg.to_radians();
    let (sin, cos) = angle.sin_cos();

    let mut pts = vec![
        Point3N {
            x: center_x,
            y: center_y,
            z: 0.0,
        };
        LANDMARK_COUNT
    ];
    for (i, v) in verts.iter().enumerate() {
        let dx = (v[0] - vcx) * scale;
        let dy = (v[1] - vcy) * scale;
        pts[i] = Point3N {
            x: center_x + dx * cos - dy * sin,
            y: center_y + dx * sin + dy * cos,
            z: v[2] * scale,
        };
    }

    // Đặt 10 điểm mống mắt (468..478) tại trung tâm mắt phải/trái vì canonical OBJ có 468 đỉnh.
    let avg_pts = |ids: &[u16], pts: &[Point3N]| -> Point3N {
        let n = ids.len() as f32;
        let (sx, sy, sz) = ids.iter().fold((0.0, 0.0, 0.0), |(ax, ay, az), &i| {
            let p = pts[usize::from(i)];
            (ax + p.x, ay + p.y, az + p.z)
        });
        Point3N {
            x: sx / n,
            y: sy / n,
            z: sz / n,
        }
    };
    let right_eye_c = avg_pts(r::EYE_RIGHT, &pts);
    let left_eye_c = avg_pts(r::EYE_LEFT, &pts);
    let iris_r = height_norm * 0.03;

    pts[usize::from(r::IRIS_RIGHT_CENTER)] = right_eye_c;
    pts[usize::from(r::IRIS_LEFT_CENTER)] = left_eye_c;
    let ring_offsets = [[iris_r, 0.0], [0.0, -iris_r], [-iris_r, 0.0], [0.0, iris_r]];
    for (&idx, [ox, oy]) in r::IRIS_RIGHT_RING.iter().zip(ring_offsets) {
        pts[usize::from(idx)] = Point3N {
            x: right_eye_c.x + ox,
            y: right_eye_c.y + oy,
            z: right_eye_c.z,
        };
    }
    for (&idx, [ox, oy]) in r::IRIS_LEFT_RING.iter().zip(ring_offsets) {
        pts[usize::from(idx)] = Point3N {
            x: left_eye_c.x + ox,
            y: left_eye_c.y + oy,
            z: left_eye_c.z,
        };
    }

    pts.into_boxed_slice().try_into().ok().unwrap()
}

fn make_face(
    id: u64,
    center: [f32; 2],
    height_norm: f32,
    roll_deg: f32,
    space: &AnalysisSpace,
    quality: FaceQuality,
    presence: f32,
) -> Face {
    let lm = canonical_landmarks_at(center, height_norm, roll_deg);
    let wf = space.width_px_full as f32;
    let hf = space.height_px_full as f32;

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &idx in r::FACE_OVAL {
        let p = lm[usize::from(idx)];
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let il = lm[usize::from(r::IRIS_LEFT_CENTER)];
    let ir = lm[usize::from(r::IRIS_RIGHT_CENTER)];
    let iod_px = ((il.x - ir.x) * wf).hypot((il.y - ir.y) * hf);
    let width_px = (max_x - min_x) * wf;
    let height_px = (max_y - min_y) * hf;

    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        },
        score: 0.96,
        presence: Some(presence),
        keypoints: Keypoints6([
            ir.xy(),
            il.xy(),
            lm[4].xy(),
            lm[13].xy(),
            lm[usize::from(r::CHEEK_RIGHT)].xy(),
            lm[usize::from(r::CHEEK_LEFT)].xy(),
        ]),
        landmarks: Some(lm),
        iod_px,
        face_w_px: width_px,
        face_h_px: height_px,
        pose: Pose {
            roll_deg,
            yaw_deg: if quality.profile { 60.0 } else { 0.0 },
            pitch_deg: 0.0,
        },
        quality,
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

/// Ảnh chân dung tổng hợp (sRGB8): nền xanh dương, mặt+cổ màu da Monk 4, áo xanh đậm,
/// tùy chọn vẽ răng trắng sáng trong `mouth_inner`.
fn make_portrait_image(
    w: u32,
    h: u32,
    space: AnalysisSpace,
    faces: &[Face],
    with_teeth: bool,
) -> AnalysisImage {
    let skin = [0xEAu8, 0xDA, 0xBA]; // Monk 4
    let hair = [35u8, 28, 24];
    let bg = [25u8, 60, 145];
    let white_teeth = [238u8, 236, 228];

    let mut rgb8 = vec![0u8; (w as usize) * (h as usize) * 3];
    for y in 0..h {
        let ny = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w as f32;
            let mut px = bg;
            for face in faces {
                let cx = face.bbox.x + 0.5 * face.bbox.w;
                let cy = face.bbox.y + 0.5 * face.bbox.h;
                let dx = (nx - cx) / (0.65 * face.bbox.w).max(1e-4);
                let dy = (ny - cy) / (0.65 * face.bbox.h).max(1e-4);
                // Tóc phía trên trán
                if (nx - cx).abs() <= 0.65 * face.bbox.w
                    && ny >= face.bbox.y - 0.30 * face.bbox.h
                    && ny < face.bbox.y + 0.08 * face.bbox.h
                {
                    px = hair;
                }
                // Mặt + cổ
                let in_face = dx * dx + dy * dy <= 1.0;
                let in_neck = (nx - cx).abs() <= 0.45 * face.bbox.w
                    && ny >= face.bbox.y + 0.80 * face.bbox.h
                    && ny <= face.bbox.y + 1.55 * face.bbox.h;
                if in_face || in_neck {
                    px = skin;
                }
                if with_teeth && let Some(lm) = face.landmarks.as_deref() {
                    let (mut mx0, mut mx1) = (f32::INFINITY, f32::NEG_INFINITY);
                    let (mut my0, mut my1) = (f32::INFINITY, f32::NEG_INFINITY);
                    for &idx in r::LIPS_INNER {
                        let p = lm[usize::from(idx)];
                        mx0 = mx0.min(p.x);
                        mx1 = mx1.max(p.x);
                        my0 = my0.min(p.y);
                        my1 = my1.max(p.y);
                    }
                    if nx >= mx0 && nx <= mx1 && ny >= my0 && ny <= my1 {
                        px = white_teeth;
                    }
                }
            }
            let i = ((y * w + x) as usize) * 3;
            rgb8[i..i + 3].copy_from_slice(&px);
        }
    }

    AnalysisImage {
        w,
        h,
        rgb8,
        space,
        exposure_gain: 1.0,
        ctx_hash: [0x42; 32],
    }
}

/// Nguồn ảnh phân tích tổng hợp dùng lại `AnalysisImage` để đáp ứng `sample_affine`.
struct ImageAnalysisSource {
    img: AnalysisImage,
}

impl ImageAnalysisSource {
    fn new(img: AnalysisImage) -> Self {
        Self { img }
    }
}

impl AnalysisSource for ImageAnalysisSource {
    fn analysis_image(
        &self,
        _long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        Ok(AnalysisImage {
            w: self.img.w,
            h: self.img.h,
            rgb8: self.img.rgb8.clone(),
            space: self.img.space,
            exposure_gain: self.img.exposure_gain,
            ctx_hash: self.img.ctx_hash,
        })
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
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 3];
        let sw = self.img.w as f32;
        let sh = self.img.h as f32;
        let max_x = self.img.w.saturating_sub(1);
        let max_y = self.img.h.saturating_sub(1);
        for y in 0..out_h {
            for x in 0..out_w {
                let p = m.apply(PointN {
                    x: x as f32 + 0.5,
                    y: y as f32 + 0.5,
                });
                let sx = (p.x * sw - 0.5).clamp(0.0, max_x as f32);
                let sy = (p.y * sh - 0.5).clamp(0.0, max_y as f32);
                let x0 = sx.floor() as u32;
                let y0 = sy.floor() as u32;
                let x1 = (x0 + 1).min(max_x);
                let y1 = (y0 + 1).min(max_y);
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;
                let i00 = ((y0 * self.img.w + x0) as usize) * 3;
                let i10 = ((y0 * self.img.w + x1) as usize) * 3;
                let i01 = ((y1 * self.img.w + x0) as usize) * 3;
                let i11 = ((y1 * self.img.w + x1) as usize) * 3;
                let dst = ((y * out_w + x) as usize) * 3;
                for c in 0..3 {
                    let top = f32::from(self.img.rgb8[i00 + c]) * (1.0 - fx)
                        + f32::from(self.img.rgb8[i10 + c]) * fx;
                    let bot = f32::from(self.img.rgb8[i01 + c]) * (1.0 - fx)
                        + f32::from(self.img.rgb8[i11 + c]) * fx;
                    out[dst + c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Ok(out)
    }
}

/// Mock `FaceParser` trả phân bố softmax hợp lệ (tổng = 1):
/// phần trên cùng = hair, vùng giữa = face_skin, vùng dưới giữa = body_skin, dưới đáy = clothes.
struct SyntheticFaceParser {
    /// Độ tự tin của lớp thắng (ví dụ 0.95 cho ảnh rõ, 0.55 cho ảnh khó).
    peak_prob: f32,
    fail_runtime: bool,
}

impl SyntheticFaceParser {
    fn confident() -> Self {
        Self {
            peak_prob: 0.95,
            fail_runtime: false,
        }
    }
}

impl FaceParser for SyntheticFaceParser {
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
        if self.fail_runtime {
            return Err(ParseError::Ai(AiError::Runtime(
                "simulated multiclass failure".into(),
            )));
        }
        let s = MULTICLASS_INPUT_SIZE as usize;
        assert_eq!(rgb8_256.len(), s * s * 3);
        let mut out = vec![0.0f32; s * s * MULTICLASS_NUM_CLASSES];
        let peak = self.peak_prob.clamp(0.2, 0.99);
        let rest = (1.0 - peak) / (MULTICLASS_NUM_CLASSES - 1) as f32;
        for y in 0..s {
            let ny = (y as f32 + 0.5) / s as f32;
            for x in 0..s {
                let nx = (x as f32 + 0.5) / s as f32;
                let cls = if (0.15..=0.85).contains(&nx) && ny < 0.25 {
                    CLASS_HAIR
                } else if (0.18..=0.82).contains(&nx) && (0.25..0.68).contains(&ny) {
                    CLASS_FACE_SKIN
                } else if (0.20..=0.80).contains(&nx) && (0.68..0.88).contains(&ny) {
                    CLASS_BODY_SKIN
                } else if (0.15..=0.85).contains(&nx) && ny >= 0.88 {
                    CLASS_CLOTHES
                } else if nx > 0.90 && ny > 0.85 {
                    CLASS_OTHERS
                } else {
                    CLASS_BACKGROUND
                };
                let base = (y * s + x) * MULTICLASS_NUM_CLASSES;
                for c in 0..MULTICLASS_NUM_CLASSES {
                    out[base + c] = if c == cls { peak } else { rest };
                }
            }
        }
        Ok(out)
    }
}

struct SyntheticSegmenter {
    fail_runtime: bool,
}

impl PersonSegmenter for SyntheticSegmenter {
    fn model_id(&self) -> &'static str {
        SelfieSegmenter::MODEL_ID
    }

    fn infer(
        &self,
        _rgb8: &[u8],
        _w: u32,
        _h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        if self.fail_runtime {
            return Err(ParseError::Ai(AiError::Runtime(
                "simulated segmenter failure".into(),
            )));
        }
        let s = SEGMENTER_INPUT_SIZE as usize;
        let mut out = vec![0.02f32; s * s];
        for y in 0..s {
            let ny = (y as f32 + 0.5) / s as f32;
            for x in 0..s {
                let nx = (x as f32 + 0.5) / s as f32;
                if (0.15..=0.85).contains(&nx) && (0.10..=0.95).contains(&ny) {
                    out[y * s + x] = 0.96;
                }
            }
        }
        Ok(out)
    }
}

// ───────────────────── Mock InferenceBackend cho ModelRegistry gate test ─────────────────────

struct MockParsingSession {
    model_id: String,
    output_name: String,
    stats: SessionStats,
}

impl Session for MockParsingSession {
    fn run(
        &mut self,
        _inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        if self.model_id == SelfieMulticlass::MODEL_ID {
            let s = MULTICLASS_INPUT_SIZE as usize;
            let mut data = vec![0.0f32; s * s * MULTICLASS_NUM_CLASSES];
            let peak = 0.94f32;
            let rest = (1.0 - peak) / (MULTICLASS_NUM_CLASSES - 1) as f32;
            for y in 0..s {
                let ny = (y as f32 + 0.5) / s as f32;
                for x in 0..s {
                    let nx = (x as f32 + 0.5) / s as f32;
                    let cls = if (0.2..=0.8).contains(&nx) && ny < 0.25 {
                        CLASS_HAIR
                    } else if (0.2..=0.8).contains(&nx) && (0.25..0.68).contains(&ny) {
                        CLASS_FACE_SKIN
                    } else if (0.2..=0.8).contains(&nx) && (0.68..0.88).contains(&ny) {
                        CLASS_BODY_SKIN
                    } else if (0.2..=0.8).contains(&nx) && ny >= 0.88 {
                        CLASS_CLOTHES
                    } else {
                        CLASS_BACKGROUND
                    };
                    let base = (y * s + x) * MULTICLASS_NUM_CLASSES;
                    for c in 0..MULTICLASS_NUM_CLASSES {
                        data[base + c] = if c == cls { peak } else { rest };
                    }
                }
            }
            Ok(vec![TensorOwned {
                name: self.output_name.clone(),
                shape: vec![
                    1,
                    i64::from(MULTICLASS_INPUT_SIZE),
                    i64::from(MULTICLASS_INPUT_SIZE),
                    i64::try_from(MULTICLASS_NUM_CLASSES).unwrap(),
                ],
                data,
            }])
        } else {
            let s = SEGMENTER_INPUT_SIZE as usize;
            let mut data = vec![0.02f32; s * s];
            for y in 0..s {
                let ny = (y as f32 + 0.5) / s as f32;
                for x in 0..s {
                    let nx = (x as f32 + 0.5) / s as f32;
                    if (0.2..=0.8).contains(&nx) && (0.1..=0.95).contains(&ny) {
                        data[y * s + x] = 0.96;
                    }
                }
            }
            Ok(vec![TensorOwned {
                name: self.output_name.clone(),
                shape: vec![
                    1,
                    i64::from(SEGMENTER_INPUT_SIZE),
                    i64::from(SEGMENTER_INPUT_SIZE),
                    1,
                ],
                data,
            }])
        }
    }

    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }

    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }

    fn stats(&self) -> &SessionStats {
        &self.stats
    }
}

struct MockParsingBackend;

impl InferenceBackend for MockParsingBackend {
    fn name(&self) -> &'static str {
        "mock-parsing"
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
        let output_name = model
            .entry
            .io
            .as_ref()
            .and_then(|io| io.outputs.first())
            .map(|o| o.name.clone())
            .ok_or_else(|| AiError::Lock("missing output io".into()))?;
        Ok(Box::new(MockParsingSession {
            model_id: model.entry.id.clone(),
            output_name,
            stats: SessionStats {
                provider: Some(provider.clone()),
                precision: Some(precision),
                create_ms: 0.0,
                nodes_per_provider: Vec::new(),
                vram_delta_mb: None,
            },
        }))
    }
}

struct TestHost {
    health_path: PathBuf,
    registry: Arc<ModelRegistry>,
}

impl Host for TestHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(MockParsingBackend))
    }

    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(
            Vec::<AdapterInfo>::new(),
            HealthFile::open(self.health_path.clone()),
        )
    }

    fn resolve(&self, model_id: &str, precision: Precision) -> Result<ResolvedModel, AiError> {
        self.registry.resolve(model_id, precision)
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

fn build_registry_and_service(
    dir: &TempDirGuard,
    multiclass_ship_approved: bool,
    segmenter_ship_approved: bool,
) -> (Arc<ModelRegistry>, Arc<InferenceService>) {
    let bundled_dir = dir.0.join("bundled");
    let store_dir = dir.0.join("store");
    fs::create_dir_all(&bundled_dir).unwrap();
    fs::create_dir_all(&store_dir).unwrap();

    let mut lock: Value = serde_json::from_str(REPO_LOCK).unwrap();
    let models = lock["models"].as_array_mut().unwrap();
    for entry in models.iter_mut() {
        let id = entry["id"].as_str().unwrap().to_owned();
        if id == SelfieMulticlass::MODEL_ID || id == SelfieSegmenter::MODEL_ID {
            let allow = if id == SelfieMulticlass::MODEL_ID {
                multiclass_ship_approved
            } else {
                segmenter_ship_approved
            };
            let version = entry["version"].as_str().unwrap().to_owned();
            entry["ship"] = json!(allow);
            entry["dev_only"] = json!(false);
            if allow {
                entry["approval"] = json!({
                    "by": "Legal",
                    "on": "2026-12-24",
                    "ref": "test-approval"
                });
            } else {
                entry.as_object_mut().unwrap().remove("approval");
            }
            let file_name = format!("{id}.fp32.onnx");
            let model_dir = store_dir.join(&id).join(&version);
            fs::create_dir_all(&model_dir).unwrap();
            fs::write(model_dir.join(&file_name), MOCK_BYTES).unwrap();
            entry["files"] = json!([{
                "name": file_name,
                "sha256": MOCK_SHA256,
                "size": MOCK_BYTES.len(),
                "format": "onnx",
                "precision": "fp32",
                "bundled": true
            }]);
        }
    }

    let policy = Policy {
        profile: BuildProfile::Release,
        dev_models: false,
        app_version: "0.1.0".into(),
        bundled_lock: serde_json::to_vec(&lock).unwrap(),
        pubkeys: Vec::new(),
        today: || Ok("2026-12-25".parse::<Date>().unwrap()),
    };
    let registry = Arc::new(ModelRegistry::open(bundled_dir, store_dir, policy).unwrap());
    let service = Arc::new(
        InferenceService::new(TestHost {
            health_path: dir.0.join("health.json"),
            registry: Arc::clone(&registry),
        })
        .unwrap(),
    );
    (registry, service)
}

fn assert_maskset_bit_identical(a: &MaskSet, b: &MaskSet) {
    assert_eq!(a.capability, b.capability);
    assert_eq!(a.faceset_hash, b.faceset_hash);
    assert_eq!((a.mask_w, a.mask_h), (b.mask_w, b.mask_h));
    assert_eq!(a.models, b.models);
    assert_eq!(a.impl_version, b.impl_version);
    assert_eq!(a.global.len(), b.global.len());
    for ((ka, pa), (kb, pb)) in a.global.iter().zip(b.global.iter()) {
        assert_eq!(ka, kb);
        assert_eq!((pa.w, pa.h), (pb.w, pb.h));
        assert_eq!(pa.to_analysis, pb.to_analysis);
        assert_eq!(pa.data, pb.data);
        assert_eq!(pa.confidence.to_bits(), pb.confidence.to_bits());
        assert_eq!(pa.low_confidence, pb.low_confidence);
        assert_eq!(pa.source, pb.source);
    }
    assert_eq!(a.faces.len(), b.faces.len());
    for (fa, fb) in a.faces.iter().zip(b.faces.iter()) {
        assert_eq!(fa.face_id, fb.face_id);
        assert_eq!(fa.planes.len(), fb.planes.len());
        for ((ka, pa), (kb, pb)) in fa.planes.iter().zip(fb.planes.iter()) {
            assert_eq!(ka, kb);
            assert_eq!((pa.w, pa.h), (pb.w, pb.h));
            assert_eq!(pa.to_analysis, pb.to_analysis);
            assert_eq!(pa.data, pb.data);
            assert_eq!(pa.confidence.to_bits(), pb.confidence.to_bits());
            assert_eq!(pa.low_confidence, pb.low_confidence);
            assert_eq!(pa.source, pb.source);
        }
    }
    match (&a.face_owner, &b.face_owner) {
        (Some(oa), Some(ob)) => {
            assert_eq!((oa.w, oa.h), (ob.w, ob.h));
            assert_eq!(oa.data, ob.data);
        }
        (None, None) => {}
        _ => panic!("face_owner presence mismatch"),
    }
}

// ───────────────────── TC-UNIT-PARSE-007 ─────────────────────

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // TC-UNIT-PARSE-007: face_skin ≤ 1 − protect từng pixel (cả f32 lẫn R8 u8)
    #[test]
    fn prop_face_skin_never_exceeds_one_minus_protect(
        pairs in prop::collection::vec((0.0f32..=1.0, 0.0f32..=1.0, 0.0f32..=1.0), 1..256)
    ) {
        let p_fs: Vec<f32> = pairs.iter().map(|v| v.0).collect();
        let protect: Vec<f32> = pairs.iter().map(|v| v.1).collect();
        let p_hair: Vec<f32> = pairs.iter().map(|v| v.2).collect();

        let composed = face_skin_compose(&p_fs, &protect, &p_hair);
        prop_assert_eq!(composed.len(), pairs.len());
        let protect_u8: Vec<u8> = protect
            .iter()
            .map(|&v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        let composed_u8 = face_skin_to_u8_protected(&composed, &protect_u8);

        for i in 0..pairs.len() {
            prop_assert!(composed[i] >= 0.0 && composed[i] <= 1.0);
            prop_assert!(
                composed[i] <= 1.0 - protect[i] + 1e-6,
                "f32 violation at {i}: fs={} > 1 - protect={}",
                composed[i],
                1.0 - protect[i]
            );
            prop_assert!(
                composed_u8[i] <= 255u8.saturating_sub(protect_u8[i]),
                "u8 violation at {i}: fs={} > 255 - protect={}",
                composed_u8[i],
                255 - protect_u8[i]
            );
        }

        let body = body_skin_compose(&p_fs, &p_hair);
        for i in 0..pairs.len() {
            prop_assert!(body[i] >= 0.0 && body[i] <= 1.0);
            prop_assert!(body[i] <= 1.0 - p_hair[i] + 1e-6);
        }
    }
}

// TC-UNIT-PARSE-007: face_skin ≤ 1 − protect trong MaskSet hoàn chỉnh (không lọt mắt/mày/môi)
#[test]
fn composed_maskset_enforces_face_skin_le_one_minus_protect_every_pixel() {
    let space = AnalysisSpace {
        width_px_full: 256,
        height_px_full: 256,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let face = make_face(
        1,
        [0.5, 0.45],
        0.48,
        0.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let img = make_portrait_image(256, 256, space, std::slice::from_ref(&face), true);
    let src = ImageAnalysisSource::new(AnalysisImage {
        w: img.w,
        h: img.h,
        rgb8: img.rgb8.clone(),
        space: img.space,
        exposure_gain: img.exposure_gain,
        ctx_hash: img.ctx_hash,
    });
    let faces = make_face_set(space, vec![face]);
    let svc = PersonParsingPipeline::new(
        Some((
            Arc::new(SyntheticFaceParser::confident()),
            "mediapipe-selfie-multiclass-256@1.0.0".into(),
        )),
        None,
    );

    let set = svc
        .parse(
            &src,
            &img,
            &faces,
            &ParseOptions::default(),
            &CancellationToken::new(),
        )
        .unwrap();
    let fs = set.global.get(&MaskClass::FaceSkin).unwrap();
    let (_, protect_u8) = global_protect_map(&set.faces, set.mask_w, set.mask_h);

    let mut protected_pixels = 0usize;
    for (i, (&f, &p)) in fs.data.iter().zip(protect_u8.iter()).enumerate() {
        if p >= 250 {
            protected_pixels += 1;
        }
        assert!(
            f <= 255u8.saturating_sub(p),
            "pixel {i}: face_skin={f} > 255 - protect={}",
            255 - p
        );
    }
    assert!(
        protected_pixels > 50,
        "phải có vùng bảo vệ mắt/mày/môi đủ lớn để kiểm chứng"
    );
}

// TC-UNIT-PARSE-007: teeth < 5% → rỗng; răng sáng chroma thấp ≥ 5% → khác rỗng, loại lưỡi/lợi đỏ
#[test]
fn teeth_heuristic_empty_below_5_percent_and_rejects_red_tongue_and_dark_cavity() {
    let (w, h) = (40u32, 20u32);
    let len = (w * h) as usize;
    let mouth_inner = vec![255u8; len]; // 800 px

    let dark_cavity = srgb8_to_oklab([25, 18, 18]);
    let red_tongue = srgb8_to_oklab([195, 75, 85]);
    let bright_tooth = srgb8_to_oklab([242, 238, 228]);

    // 1. Miệng tối + lưỡi đỏ, chỉ 3% pixel trắng (< 5%) → teeth PHẢI rỗng
    let mut oklab_lt5 = vec![dark_cavity; len];
    for px in oklab_lt5.iter_mut().take(300) {
        *px = red_tongue;
    }
    // 4×4 = 16 px = 2% < 5%
    for y in 8..12u32 {
        for x in 18..22u32 {
            oklab_lt5[(y * w + x) as usize] = bright_tooth;
        }
    }
    let mask_lt5 = teeth_mask_local(&oklab_lt5, &mouth_inner, w, h);
    assert!(
        mask_lt5.iter().all(|&v| v == 0),
        "teeth < 5% mouth_inner phải trả rỗng"
    );

    // 2. Miệng ngậm toàn tối hoặc toàn lưỡi đỏ → teeth rỗng
    let mask_dark = teeth_mask_local(&vec![dark_cavity; len], &mouth_inner, w, h);
    assert!(mask_dark.iter().all(|&v| v == 0));
    let mask_tongue = teeth_mask_local(&vec![red_tongue; len], &mouth_inner, w, h);
    assert!(mask_tongue.iter().all(|&v| v == 0));

    // 3. Miệng cười lộ răng chiếm ~30% (12×20 = 240 px trong 800 px), phần còn lại là lưỡi/tối
    let mut oklab_smile = vec![dark_cavity; len];
    for y in 12..20u32 {
        for x in 0..w {
            oklab_smile[(y * w + x) as usize] = red_tongue;
        }
    }
    for y in 2..11u32 {
        for x in 6..34u32 {
            oklab_smile[(y * w + x) as usize] = bright_tooth;
        }
    }
    let raw_p = teeth_prob(&oklab_smile, &mouth_inner);
    assert!(
        raw_p[(6 * w + 20) as usize] > 0.8,
        "vùng răng phải có xác suất cao"
    );
    assert!(
        raw_p[(16 * w + 20) as usize] < 0.05,
        "lưỡi/lợi đỏ phải bị loại"
    );

    let mask_smile = teeth_mask_local(&oklab_smile, &mouth_inner, w, h);
    let teeth_px = mask_smile.iter().filter(|&&v| v >= 128).count();
    assert!(teeth_px > 100, "miệng cười phải tách được răng: {teeth_px}");
    // Không bao giờ lan ra ngoài mouth_inner
    let mut partial_mouth = vec![0u8; len];
    for y in 2..18u32 {
        for x in 4..36u32 {
            partial_mouth[(y * w + x) as usize] = 255;
        }
    }
    let clamped = teeth_mask_local(&oklab_smile, &partial_mouth, w, h);
    for (i, (&t, &m)) in clamped.iter().zip(partial_mouth.iter()).enumerate() {
        assert!(t <= m, "teeth tại {i} vượt mouth_inner: {t} > {m}");
    }
}

// TC-UNIT-PARSE-007: confidence giảm theo cờ M03 và biên bất định u
#[test]
fn confidence_decreases_with_m03_quality_flags_and_uncertain_border() {
    let clean = FaceQuality::default();
    let occ = FaceQuality {
        occluded_partial: true,
        ..Default::default()
    };
    let cut = FaceQuality {
        cut_by_frame: true,
        ..Default::default()
    };
    let low_l = FaceQuality {
        low_light: true,
        ..Default::default()
    };
    let prof = FaceQuality {
        profile: true,
        ..Default::default()
    };
    let multi = FaceQuality {
        occluded_partial: true,
        low_light: true,
        ..Default::default()
    };

    assert!((face_quality_factor(&clean) - 1.0).abs() < 1e-6);
    assert!((face_quality_factor(&occ) - QUALITY_PENALTY_DEGRADED).abs() < 1e-6);
    assert!((face_quality_factor(&cut) - QUALITY_PENALTY_DEGRADED).abs() < 1e-6);
    assert!((face_quality_factor(&low_l) - QUALITY_PENALTY_DEGRADED).abs() < 1e-6);
    assert!((face_quality_factor(&prof) - QUALITY_PENALTY_PROFILE).abs() < 1e-6);
    assert!(face_quality_factor(&multi) < face_quality_factor(&occ));

    let sharp_alpha = vec![255u8; 100];
    let maxprob = vec![0.92f32; 100];
    let c_clean = plane_confidence(&sharp_alpha, Some(&maxprob), face_quality_factor(&clean));
    let c_occ = plane_confidence(&sharp_alpha, Some(&maxprob), face_quality_factor(&occ));
    let c_prof = plane_confidence(&sharp_alpha, Some(&maxprob), face_quality_factor(&prof));
    assert!(c_clean > c_occ && c_occ > c_prof);
    assert!(c_clean >= LOW_CONFIDENCE_THRESHOLD);
    assert!(c_prof < LOW_CONFIDENCE_THRESHOLD);

    // Tăng tỉ lệ biên bất định (0.3 < α < 0.7) phải làm giảm confidence
    let mut fuzzy_alpha = vec![255u8; 100];
    for v in fuzzy_alpha.iter_mut().take(50) {
        *v = 128; // α ≈ 0.502 ∈ (0.3, 0.7)
    }
    let c_fuzzy = plane_confidence(&fuzzy_alpha, Some(&maxprob), 1.0);
    assert!(c_fuzzy < c_clean * 0.6);
    assert!(c_fuzzy < LOW_CONFIDENCE_THRESHOLD);

    // Polygon confidence = presence * q_face
    let space = AnalysisSpace {
        width_px_full: 256,
        height_px_full: 256,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let f_clean = make_face(1, [0.5, 0.5], 0.4, 0.0, &space, clean, 0.95);
    let f_prof = make_face(2, [0.5, 0.5], 0.4, 0.0, &space, prof, 0.95);
    assert!((polygon_confidence(&f_clean) - 0.95).abs() < 1e-5);
    assert!((polygon_confidence(&f_prof) - 0.475).abs() < 1e-5);
}

// TC-UNIT-PARSE-007: gán mặt sở hữu (Voronoi có trọng số)
#[test]
fn weighted_voronoi_face_owner_partitions_faces() {
    let space = AnalysisSpace {
        width_px_full: 256,
        height_px_full: 256,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let f0 = make_face(
        10,
        [0.32, 0.45],
        0.42,
        0.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let f1 = make_face(
        20,
        [0.70, 0.45],
        0.28,
        0.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let all_skin = vec![255u8; 256 * 256];
    let owners = assign_face_owners(&[f0, f1], &space, 256, 256, Some(&all_skin));

    let p0 = ((0.45 * 256.0) as usize) * 256 + (0.32 * 256.0) as usize;
    let p1 = ((0.45 * 256.0) as usize) * 256 + (0.70 * 256.0) as usize;
    let corner = 5 * 256 + 5;
    assert_eq!(owners[p0], 0, "tâm mặt 0 phải thuộc mặt 0");
    assert_eq!(owners[p1], 1, "tâm mặt 1 phải thuộc mặt 1");
    assert_eq!(
        owners[corner], FACE_OWNER_NONE,
        "góc xa không thuộc mặt nào"
    );
}

// TC-UNIT-PARSE-007: neck Q10 (cằm → cằm + 0.6·face_h, rộng 1.1·face_w, giao body_skin, hỗ trợ roll)
#[test]
fn neck_q10_band_upright_and_rotated() {
    let space = AnalysisSpace {
        width_px_full: 256,
        height_px_full: 256,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let f0 = make_face(
        10,
        [0.32, 0.45],
        0.42,
        0.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let body_skin = vec![1.0f32; 256 * 256];
    let neck = neck_mask_for_face(
        &f0,
        &space,
        &body_skin,
        None,
        256,
        256,
        MaskSource::Multiclass,
    )
    .expect("neck plane");
    let inv = invert_affine2(&neck.to_analysis).unwrap();
    let chin = f0.landmarks.as_deref().unwrap()[152];
    let fh = f0.face_h_px / 256.0;
    let fw = f0.face_w_px / 256.0;

    let sample_neck = |nx: f32, ny: f32| -> u8 {
        let uv = inv.apply(PointN { x: nx, y: ny });
        if uv.x < 0.0 || uv.y < 0.0 || uv.x >= neck.w as f32 || uv.y >= neck.h as f32 {
            return 0;
        }
        neck.data[(uv.y as u32 * neck.w + uv.x as u32) as usize]
    };
    assert!(sample_neck(chin.x, chin.y + 0.30 * fh) >= 240);
    assert!(sample_neck(chin.x, chin.y - 0.15 * fh) <= 10);
    assert!(sample_neck(chin.x, chin.y + 0.80 * fh) <= 10);
    assert!(sample_neck(chin.x + 0.75 * fw, chin.y + 0.30 * fh) <= 10);

    let f_rot = make_face(
        30,
        [0.50, 0.42],
        0.38,
        25.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let neck_rot = neck_mask_for_face(
        &f_rot,
        &space,
        &body_skin,
        None,
        256,
        256,
        MaskSource::Multiclass,
    )
    .expect("rotated neck plane");
    let inv_rot = invert_affine2(&neck_rot.to_analysis).unwrap();
    let chin_r = f_rot.landmarks.as_deref().unwrap()[152];
    let fh_r = f_rot.face_h_px / 256.0;
    let (sin, cos) = (-25.0_f32.to_radians()).sin_cos();
    let sample_rot = |du: f32, dv: f32| -> u8 {
        let nx = chin_r.x + du * cos - dv * sin;
        let ny = chin_r.y + du * sin + dv * cos;
        let uv = inv_rot.apply(PointN { x: nx, y: ny });
        if uv.x < 0.0 || uv.y < 0.0 || uv.x >= neck_rot.w as f32 || uv.y >= neck_rot.h as f32 {
            return 0;
        }
        neck_rot.data[(uv.y as u32 * neck_rot.w + uv.x as u32) as usize]
    };
    assert!(
        sample_rot(0.0, 0.30 * fh_r) >= 240,
        "giữa cổ xoay phải = 255"
    );
    assert!(
        sample_rot(0.0, -0.15 * fh_r) <= 10,
        "phía trên cằm xoay phải = 0"
    );
}

// ───────────────────── TC-UNIT-PARSE-002 ─────────────────────

// TC-UNIT-PARSE-002: CPU chạy 2 lần bit-identical trên mọi cấp Full / Reduced / Basic
#[test]
fn cpu_parse_twice_is_bit_identical_across_capabilities() {
    let space = AnalysisSpace {
        width_px_full: 192,
        height_px_full: 192,
        orientation: 1,
        lens_profile_hash: [0x11; 32],
    };
    let face = make_face(
        7,
        [0.5, 0.44],
        0.45,
        5.0,
        &space,
        FaceQuality::default(),
        0.97,
    );
    let img = make_portrait_image(192, 192, space, std::slice::from_ref(&face), true);
    let src = ImageAnalysisSource::new(AnalysisImage {
        w: img.w,
        h: img.h,
        rgb8: img.rgb8.clone(),
        space: img.space,
        exposure_gain: img.exposure_gain,
        ctx_hash: img.ctx_hash,
    });
    let faces = make_face_set(space, vec![face]);
    let opts = ParseOptions::default();
    let cancel = CancellationToken::new();

    let services: [(Capability, PersonParsingPipeline); 3] = [
        (
            Capability::Full,
            PersonParsingPipeline::new(
                Some((
                    Arc::new(SyntheticFaceParser::confident()),
                    "mediapipe-selfie-multiclass-256@1.0.0".into(),
                )),
                Some((
                    Arc::new(SyntheticSegmenter {
                        fail_runtime: false,
                    }),
                    "mediapipe-selfie-segmenter@1.0.0".into(),
                )),
            ),
        ),
        (
            Capability::Reduced,
            PersonParsingPipeline::new(
                None,
                Some((
                    Arc::new(SyntheticSegmenter {
                        fail_runtime: false,
                    }),
                    "mediapipe-selfie-segmenter@1.0.0".into(),
                )),
            ),
        ),
        (Capability::Basic, PersonParsingPipeline::new(None, None)),
    ];

    for (expected_cap, svc) in services {
        let a = svc.parse(&src, &img, &faces, &opts, &cancel).unwrap();
        let b = svc.parse(&src, &img, &faces, &opts, &cancel).unwrap();
        assert_eq!(a.capability, expected_cap);
        assert_maskset_bit_identical(&a, &b);
    }

    // faceset_hash không phụ thuộc timings_ms nhưng đổi khi FaceSet đổi (vd. bật Ảnh nhóm)
    let mut faces_other_timing = faces.clone();
    faces_other_timing.timings_ms.total = 999.5;
    assert_eq!(faceset_hash(&faces), faceset_hash(&faces_other_timing));

    let mut faces_group = faces.clone();
    faces_group.faces.push(make_face(
        8,
        [0.2, 0.4],
        0.25,
        0.0,
        &space,
        FaceQuality::default(),
        0.95,
    ));
    assert_ne!(faceset_hash(&faces), faceset_hash(&faces_group));
}

// ───────────────────── TC-INT-PARSE-001 (phần cấp) ─────────────────────

fn portrait_fixture(
    with_teeth: bool,
) -> (AnalysisSpace, AnalysisImage, ImageAnalysisSource, FaceSet) {
    let space = AnalysisSpace {
        width_px_full: 192,
        height_px_full: 192,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let face = make_face(
        1,
        [0.5, 0.44],
        0.46,
        0.0,
        &space,
        FaceQuality::default(),
        0.98,
    );
    let img = make_portrait_image(192, 192, space, std::slice::from_ref(&face), with_teeth);
    let src = ImageAnalysisSource::new(AnalysisImage {
        w: img.w,
        h: img.h,
        rgb8: img.rgb8.clone(),
        space: img.space,
        exposure_gain: img.exposure_gain,
        ctx_hash: img.ctx_hash,
    });
    let faces = make_face_set(space, vec![face]);
    (space, img, src, faces)
}

// TC-INT-PARSE-001: cấp Reduced / Basic / None theo LicenseGate
#[test]
fn capability_tiers_reduced_basic_and_none_follow_license_gate() {
    let (space, img, src, faces) = portrait_fixture(true);
    let empty_faces = make_face_set(space, Vec::new());
    let cancel = CancellationToken::new();

    // 1. Release lock: Multiclass ship:false + Segmenter ship:true (approved) → Reduced
    let dir_reduced = TempDirGuard::new("reduced");
    let (reg_r, svc_r) = build_registry_and_service(&dir_reduced, false, true);
    let pipe_r = PersonParsingPipeline::from_registry(svc_r, reg_r, Priority::Background);
    assert_eq!(pipe_r.capability(), Capability::Reduced);
    let set_r = pipe_r
        .parse(&src, &img, &faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_r.capability, Capability::Reduced);
    assert!(set_r.plane(MaskClass::FaceSkin, None).is_some());
    assert!(set_r.plane(MaskClass::BodySkin, None).is_some());
    assert!(set_r.plane(MaskClass::Person, None).is_some());
    assert!(set_r.plane(MaskClass::Neck, Some(&FaceId(1))).is_some());
    assert!(set_r.plane(MaskClass::EyeL, Some(&FaceId(1))).is_some());
    assert!(set_r.plane(MaskClass::Hair, None).is_none());
    assert!(set_r.plane(MaskClass::Clothes, None).is_none());
    assert!(set_r.plane(MaskClass::Others, None).is_none());

    // Ảnh không mặt ở Reduced: cấp vẫn Reduced, faces rỗng, chỉ có person
    let set_r_empty = pipe_r
        .parse(&src, &img, &empty_faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_r_empty.capability, Capability::Reduced);
    assert!(set_r_empty.faces.is_empty());
    assert!(set_r_empty.plane(MaskClass::Person, None).is_some());
    assert!(set_r_empty.plane(MaskClass::FaceSkin, None).is_none());

    // 2. Release lock: cả hai ship:false → Basic (có landmark) và None (không mặt)
    let dir_basic = TempDirGuard::new("basic");
    let (reg_b, svc_b) = build_registry_and_service(&dir_basic, false, false);
    let pipe_b = PersonParsingPipeline::from_registry(svc_b, reg_b, Priority::Background);
    assert_eq!(pipe_b.capability(), Capability::Basic);
    let set_b = pipe_b
        .parse(&src, &img, &faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_b.capability, Capability::Basic);
    assert_eq!(
        set_b.models,
        vec![format!("classic@{PARSING_IMPL_VERSION}")]
    );
    assert!(set_b.plane(MaskClass::FaceSkin, None).is_some());
    assert!(set_b.plane(MaskClass::SkinAll, None).is_some());
    assert!(set_b.plane(MaskClass::EyeL, Some(&FaceId(1))).is_some());
    assert!(set_b.plane(MaskClass::Teeth, Some(&FaceId(1))).is_some());
    assert!(set_b.plane(MaskClass::BodySkin, None).is_none());
    assert!(set_b.plane(MaskClass::Neck, Some(&FaceId(1))).is_none());
    assert!(set_b.plane(MaskClass::Person, None).is_none());
    assert!(set_b.plane(MaskClass::Hair, None).is_none());

    let set_none = pipe_b
        .parse(&src, &img, &empty_faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_none.capability, Capability::None);
    assert!(set_none.global.is_empty());
    assert!(set_none.faces.is_empty());
    assert!(set_none.face_owner.is_none());
}

// TC-INT-PARSE-001: cấp Full, param `ai.parsing.capability`, lọc lớp và hạ cấp khi runtime lỗi
#[test]
fn capability_tier_full_param_lite_and_runtime_degradation() {
    let (_, img, src, faces) = portrait_fixture(true);
    let cancel = CancellationToken::new();

    assert_eq!(
        max_capability_from_param(ParamCapability::Auto),
        Capability::Full
    );
    assert_eq!(
        max_capability_from_param(ParamCapability::Full),
        Capability::Full
    );
    assert_eq!(
        max_capability_from_param(ParamCapability::Lite),
        Capability::Reduced
    );
    let lite_opts = parse_options_from_params(&AiParsing {
        max_parse_faces: 4,
        capability: ParamCapability::Lite,
    });
    assert_eq!(lite_opts.max_parse_faces, 4);
    assert_eq!(lite_opts.max_capability, Capability::Reduced);

    let dir_full = TempDirGuard::new("full");
    let (reg_f, svc_f) = build_registry_and_service(&dir_full, true, true);
    let pipe_f = PersonParsingPipeline::from_registry(svc_f, reg_f, Priority::Background);
    assert_eq!(pipe_f.capability(), Capability::Full);
    let set_f = pipe_f
        .parse(&src, &img, &faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_f.capability, Capability::Full);
    for cls in [
        MaskClass::FaceSkin,
        MaskClass::BodySkin,
        MaskClass::SkinAll,
        MaskClass::Hair,
        MaskClass::Clothes,
        MaskClass::Others,
        MaskClass::Person,
    ] {
        assert!(set_f.plane(cls, None).is_some(), "Full thiếu lớp {cls:?}");
    }
    for cls in [
        MaskClass::FaceSkin,
        MaskClass::Neck,
        MaskClass::EyeL,
        MaskClass::EyeR,
        MaskClass::IrisL,
        MaskClass::IrisR,
        MaskClass::ScleraL,
        MaskClass::ScleraR,
        MaskClass::BrowL,
        MaskClass::BrowR,
        MaskClass::LipUpper,
        MaskClass::LipLower,
        MaskClass::MouthInner,
        MaskClass::Teeth,
        MaskClass::UnderEyeL,
        MaskClass::UnderEyeR,
        MaskClass::Nostrils,
        MaskClass::Protect,
    ] {
        assert!(
            set_f.plane(cls, Some(&FaceId(1))).is_some(),
            "Full thiếu lớp theo mặt {cls:?}"
        );
    }

    let set_lite = pipe_f
        .parse(&src, &img, &faces, &lite_opts, &cancel)
        .unwrap();
    assert_eq!(set_lite.capability, Capability::Reduced);
    assert!(set_lite.plane(MaskClass::Hair, None).is_none());

    let filtered = pipe_f
        .parse(
            &src,
            &img,
            &faces,
            &ParseOptions {
                classes: Some(vec![MaskClass::SkinAll, MaskClass::ScleraL]),
                ..ParseOptions::default()
            },
            &cancel,
        )
        .unwrap();
    assert!(filtered.plane(MaskClass::SkinAll, None).is_some());
    assert!(
        filtered
            .plane(MaskClass::ScleraL, Some(&FaceId(1)))
            .is_some()
    );
    assert!(filtered.plane(MaskClass::Hair, None).is_none());
}

// TC-INT-PARSE-001: lỗi runtime Multiclass → tự hạ cấp Reduced; hủy → Cancelled
#[test]
fn runtime_failure_degrades_and_cancel_propagates() {
    let (_, img, src, faces) = portrait_fixture(true);
    let cancel = CancellationToken::new();

    let degraded_svc = PersonParsingPipeline::new(
        Some((
            Arc::new(SyntheticFaceParser {
                peak_prob: 0.95,
                fail_runtime: true,
            }),
            "mediapipe-selfie-multiclass-256@1.0.0".into(),
        )),
        Some((
            Arc::new(SyntheticSegmenter {
                fail_runtime: false,
            }),
            "mediapipe-selfie-segmenter@1.0.0".into(),
        )),
    );
    let set_deg = degraded_svc
        .parse(&src, &img, &faces, &ParseOptions::default(), &cancel)
        .unwrap();
    assert_eq!(set_deg.capability, Capability::Reduced);

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        degraded_svc.parse(&src, &img, &faces, &ParseOptions::default(), &cancelled),
        Err(ParseError::Cancelled)
    ));
}

// ───────────────────── TC-INT-PARSE-004 ─────────────────────

// TC-INT-PARSE-004: mặt bị che / ánh sáng yếu → low_confidence = true; mặt rõ → false
#[test]
fn occluded_or_low_light_face_sets_low_confidence_flag() {
    let (space, img, src, clean_faces) = portrait_fixture(false);
    let occluded_face = make_face(
        2,
        [0.5, 0.44],
        0.46,
        0.0,
        &space,
        FaceQuality {
            occluded_partial: true,
            ..Default::default()
        },
        0.80,
    );
    let low_light_face = make_face(
        3,
        [0.5, 0.44],
        0.46,
        0.0,
        &space,
        FaceQuality {
            low_light: true,
            ..Default::default()
        },
        0.78,
    );
    let cancel = CancellationToken::new();

    let svc_clean = PersonParsingPipeline::new(
        Some((
            Arc::new(SyntheticFaceParser::confident()),
            "mediapipe-selfie-multiclass-256@1.0.0".into(),
        )),
        None,
    );
    let clean_set = svc_clean
        .parse(&src, &img, &clean_faces, &ParseOptions::default(), &cancel)
        .unwrap();
    let clean_fs = clean_set.plane(MaskClass::FaceSkin, None).unwrap();
    assert!(!clean_fs.low_confidence && clean_fs.confidence >= LOW_CONFIDENCE_THRESHOLD);

    let svc_uncertain = PersonParsingPipeline::new(
        Some((
            Arc::new(SyntheticFaceParser {
                peak_prob: 0.78,
                fail_runtime: false,
            }),
            "mediapipe-selfie-multiclass-256@1.0.0".into(),
        )),
        None,
    );
    let occ_set = svc_uncertain
        .parse(
            &src,
            &img,
            &make_face_set(space, vec![occluded_face]),
            &ParseOptions::default(),
            &cancel,
        )
        .unwrap();
    let occ_fs = occ_set.plane(MaskClass::FaceSkin, None).unwrap();
    assert!(occ_fs.low_confidence && occ_fs.confidence < LOW_CONFIDENCE_THRESHOLD);
    let occ_eye = occ_set.plane(MaskClass::EyeL, Some(&FaceId(2))).unwrap();
    assert!(occ_eye.low_confidence && occ_eye.confidence < LOW_CONFIDENCE_THRESHOLD);

    let svc_basic = PersonParsingPipeline::new(None, None);
    let low_set = svc_basic
        .parse(
            &src,
            &img,
            &make_face_set(space, vec![low_light_face]),
            &ParseOptions::default(),
            &cancel,
        )
        .unwrap();
    let low_fs = low_set.plane(MaskClass::FaceSkin, None).unwrap();
    assert!(low_fs.low_confidence && low_fs.confidence < LOW_CONFIDENCE_THRESHOLD);
    let low_lips = low_set
        .plane(MaskClass::LipUpper, Some(&FaceId(3)))
        .unwrap();
    assert!(low_lips.low_confidence && low_lips.confidence < LOW_CONFIDENCE_THRESHOLD);
    assert_eq!(
        srgb8_image_to_oklab(&img.rgb8).len(),
        (img.w * img.h) as usize
    );
}
