//! Điều phối pipeline phát hiện khuôn mặt + 478 landmark, cache kết quả (`AiResultCache`) và
//! mã hóa nhị phân có phiên bản cho `FaceSet` (SPEC-M03 REQ-M03-08, REQ-M03-12, REQ-M03-16,
//! contract `face_types.rs`).
#![forbid(unsafe_code)]

use std::{fmt, sync::Arc, time::Instant};

use tokio_util::sync::CancellationToken;

use super::{
    AnalysisSource, AnalysisSpace, BlazeFaceShort, Face, FaceDetector, FaceError, FaceId,
    FaceLandmarks478, FaceQuality, Keypoints6, LANDMARK_COUNT, LandmarkModel, Landmarks478,
    Point3N, PointN, Pose, RectN, detect_multiscale, landmark_faces,
};
use crate::{
    cache::AiResultCache,
    registry::ModelRegistry,
    runtime::{Precision, ProviderClass, ProviderName},
    service::{InferenceService, Priority},
};

/// Phiên bản thuật toán tiền/hậu xử lý A02 (khớp `NodeDesc("A02").impl_version`); tăng khi đổi
/// hành vi để vô hiệu cache cũ.
pub const FACE_IMPL_VERSION: u32 = 1;

const CODEC_MAGIC: &[u8; 4] = b"LRFS";
const CODEC_VERSION: u16 = 1;
const MAX_MODELS: usize = 16;
const MAX_MODEL_NAME_BYTES: usize = 256;
const MAX_FACES: usize = 1024;

/// Thời gian từng bước phân tích, ms.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FaceTimings {
    pub analysis: f32,
    pub detect: f32,
    pub landmarks: f32,
    pub total: f32,
}

/// Tập khuôn mặt của một ảnh, sắp theo diện tích giảm dần.
/// Cố ý tự viết `Debug` chỉ in số lượng và metadata, không in tọa độ/hộp/landmark (REQ-M03-11).
#[derive(Clone, PartialEq)]
pub struct FaceSet {
    pub faces: Vec<Face>,
    pub space: AnalysisSpace,
    pub rejected_count: u32,
    /// Danh sách `"id@version"` từ `models.lock.json`.
    pub models: Vec<String>,
    /// Chỉ là metadata; không đưa vào khóa cache (DEC-069).
    pub precision: Precision,
    pub provider_class: ProviderClass,
    pub impl_version: u32,
    pub timings_ms: FaceTimings,
}

impl fmt::Debug for FaceSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FaceSet")
            .field("faces", &self.faces.len())
            .field("rejected_count", &self.rejected_count)
            .field("models", &self.models)
            .field("precision", &self.precision)
            .field("provider_class", &self.provider_class)
            .field("impl_version", &self.impl_version)
            .field("timings_ms", &self.timings_ms)
            .finish_non_exhaustive()
    }
}

/// Tùy chọn phân tích khuôn mặt (contract `face_types.rs`, REQ-P02-31, REQ-M03-14).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceOptions {
    pub det_threshold: f32,
    pub nms_iou: f32,
    pub presence_threshold: f32,
    pub analysis_long_edge: u32,
    /// Bật P3 và nâng giới hạn landmark hiệu lực lên 32 (REQ-M03-14).
    pub group_mode: bool,
    /// `ai.face.max_landmark_faces`: mặc định 16, khoảng 1..=32 (REQ-P02-31, Q5).
    pub max_landmark_faces: u8,
    pub min_face_iod_px: f32,
    pub second_roi_pass: bool,
}

impl Default for FaceOptions {
    fn default() -> Self {
        Self {
            det_threshold: 0.5,
            nms_iou: 0.3,
            presence_threshold: 0.5,
            analysis_long_edge: 2048,
            group_mode: false,
            max_landmark_faces: 16,
            min_face_iod_px: 12.0,
            second_roi_pass: true,
        }
    }
}

impl FaceOptions {
    /// Số mặt tối đa được tính landmark (REQ-M03-06, REQ-M03-14).
    #[must_use]
    pub fn effective_max_landmark_faces(&self) -> usize {
        if self.group_mode {
            32
        } else {
            usize::from(self.max_landmark_faces.clamp(1, 32))
        }
    }
}

/// Điều phối: A01 → đa tỉ lệ → NMS → ROI → landmark (×2) → `FaceSet`; dùng `AiResultCache`.
pub trait FaceAnalyzer: Send + Sync {
    /// # Errors
    /// [`FaceError::Cancelled`], [`FaceError::Source`], hoặc [`FaceError::Ai`]
    /// (`E_MODEL_REQUIRED` / `E_MODEL_INTEGRITY` / `E_AI_FAILED`).
    fn analyze(
        &self,
        src: &dyn AnalysisSource,
        opts: &FaceOptions,
        cancel: &CancellationToken,
    ) -> Result<FaceSet, FaceError>;
}

/// Băm mục `ai.face` khớp tuyệt đối với `literaw_core::params::params_hash(p, &["ai.face"])`.
#[must_use]
pub fn face_params_hash(opts: &FaceOptions) -> [u8; 32] {
    let json = format!(
        r#"{{"ai.face":{{"group_mode":{},"max_landmark_faces":{}}}}}"#,
        opts.group_mode,
        opts.max_landmark_faces.clamp(1, 32),
    );
    *blake3::hash(json.as_bytes()).as_bytes()
}

/// Khóa cache A02 khớp tuyệt đối với `literaw_core::graph::analysis_key` (REQ-P02-26, REQ-M03-08).
/// Cố ý không chứa provider hay precision (DEC-033, DEC-069).
#[must_use]
pub fn face_cache_key(
    params_hash: &[u8; 32],
    ctx_hash: &[u8; 32],
    models: &[&str],
    impl_version: u32,
) -> [u8; 32] {
    let update_str = |h: &mut blake3::Hasher, s: &str| {
        h.update(&(s.len() as u64).to_le_bytes());
        h.update(s.as_bytes());
    };
    let mut h = blake3::Hasher::new();
    update_str(&mut h, "A02");
    h.update(&impl_version.to_le_bytes());
    h.update(params_hash);
    h.update(ctx_hash);
    for model in models {
        update_str(&mut h, model);
    }
    *h.finalize().as_bytes()
}

/// Metadata của bộ model truyền vào [`FacePipeline::new`].
#[derive(Debug, Clone)]
pub struct PipelineMeta {
    pub models: Vec<String>,
    pub precision: Precision,
    pub provider_class: ProviderClass,
    pub impl_version: u32,
}

enum Backend {
    Direct {
        detector: Arc<dyn FaceDetector>,
        landmarks: Arc<dyn LandmarkModel>,
        meta: PipelineMeta,
    },
    Registry {
        service: Arc<InferenceService>,
        registry: Arc<ModelRegistry>,
        priority: Priority,
        impl_version: u32,
    },
}

struct Resolved {
    detector: Arc<dyn FaceDetector>,
    landmarks: Arc<dyn LandmarkModel>,
    meta: PipelineMeta,
}

/// Hiện thực mặc định của [`FaceAnalyzer`]: ghép A01 → P1/P2/P3 → landmark 478 và cache đĩa.
pub struct FacePipeline {
    backend: Backend,
    cache: Option<Arc<AiResultCache>>,
}

impl FacePipeline {
    /// Dùng detector và landmark model có sẵn (thuận tiện cho kiểm thử hoặc ghép thủ công).
    #[must_use]
    pub fn new(
        detector: Arc<dyn FaceDetector>,
        landmarks: Arc<dyn LandmarkModel>,
        meta: PipelineMeta,
        cache: Option<Arc<AiResultCache>>,
    ) -> Self {
        Self {
            backend: Backend::Direct {
                detector,
                landmarks,
                meta,
            },
            cache,
        }
    }

    /// Dùng `InferenceService` + `ModelRegistry` của M02; tự chọn provider/precision theo lock
    /// (CPU fp32 mặc định khi entry chưa bật `directml` — REQ-M03-12) và báo
    /// `E_MODEL_REQUIRED` / `E_AI_FAILED` khi thiếu hoặc bị chặn model (REQ-M03-16).
    #[must_use]
    pub fn from_registry(
        service: Arc<InferenceService>,
        registry: Arc<ModelRegistry>,
        priority: Priority,
        cache: Option<Arc<AiResultCache>>,
    ) -> Self {
        Self {
            backend: Backend::Registry {
                service,
                registry,
                priority,
                impl_version: FACE_IMPL_VERSION,
            },
            cache,
        }
    }

    fn resolve(&self, det_threshold: f32) -> Result<Resolved, FaceError> {
        match &self.backend {
            Backend::Direct {
                detector,
                landmarks,
                meta,
            } => Ok(Resolved {
                detector: Arc::clone(detector),
                landmarks: Arc::clone(landmarks),
                meta: meta.clone(),
            }),
            Backend::Registry {
                service,
                registry,
                priority,
                impl_version,
            } => {
                let det_model = registry.resolve(BlazeFaceShort::MODEL_ID, Precision::Fp32)?;
                let lm_model = registry.resolve(FaceLandmarks478::MODEL_ID, Precision::Fp32)?;
                let detector = BlazeFaceShort::new(
                    Arc::clone(service),
                    &det_model.entry,
                    *priority,
                    det_threshold,
                )?;
                let landmarks =
                    FaceLandmarks478::new(Arc::clone(service), &lm_model.entry, *priority)?;
                let has_dml = [&det_model.entry, &lm_model.entry].iter().any(|e| {
                    e.requirements
                        .as_ref()
                        .is_some_and(|r| r.providers.contains(&ProviderName::DirectMl))
                });
                let models = vec![
                    format!("{}@{}", det_model.entry.id, det_model.entry.version),
                    format!("{}@{}", lm_model.entry.id, lm_model.entry.version),
                ];
                Ok(Resolved {
                    detector: Arc::new(detector),
                    landmarks: Arc::new(landmarks),
                    meta: PipelineMeta {
                        models,
                        precision: Precision::Fp32,
                        provider_class: if has_dml {
                            ProviderClass::Gpu
                        } else {
                            ProviderClass::Cpu
                        },
                        impl_version: *impl_version,
                    },
                })
            }
        }
    }

    fn cache_key(ctx_hash: &[u8; 32], opts: &FaceOptions, meta: &PipelineMeta) -> [u8; 32] {
        let model_refs: Vec<&str> = meta.models.iter().map(String::as_str).collect();
        face_cache_key(
            &face_params_hash(opts),
            ctx_hash,
            &model_refs,
            meta.impl_version,
        )
    }

    fn load_cached(&self, key: &[u8; 32], meta: &PipelineMeta) -> Option<FaceSet> {
        let bytes = self.cache.as_ref()?.load(key)?;
        let set = decode_face_set(&bytes)?;
        (set.impl_version == meta.impl_version && set.models == meta.models).then_some(set)
    }

    /// Tra cứu kết quả đã cache theo `ctx_hash` mà không cần dựng lại ảnh phân tích A01.
    ///
    /// # Errors
    /// Lỗi model khi tra cứu từ `ModelRegistry` (`E_MODEL_REQUIRED` / `E_AI_FAILED`).
    pub fn cached(
        &self,
        ctx_hash: &[u8; 32],
        opts: &FaceOptions,
    ) -> Result<Option<FaceSet>, FaceError> {
        let resolved = self.resolve(opts.det_threshold)?;
        let key = Self::cache_key(ctx_hash, opts, &resolved.meta);
        Ok(self.load_cached(&key, &resolved.meta))
    }

    /// Như [`FaceAnalyzer::analyze`] nhưng kiểm tra cache trước bằng `ctx_hash` (bỏ qua dựng A01
    /// khi cache hit để đạt ≤ 5 ms); trả kèm cờ `from_cache`.
    ///
    /// # Errors
    /// Như [`FaceAnalyzer::analyze`].
    pub fn analyze_with_ctx(
        &self,
        src: &dyn AnalysisSource,
        ctx_hash: &[u8; 32],
        opts: &FaceOptions,
        cancel: &CancellationToken,
    ) -> Result<(FaceSet, bool), FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        let started = Instant::now();
        let resolved = self.resolve(opts.det_threshold)?;
        let key = Self::cache_key(ctx_hash, opts, &resolved.meta);
        if let Some(mut cached) = self.load_cached(&key, &resolved.meta) {
            cached.timings_ms = FaceTimings {
                analysis: 0.0,
                detect: 0.0,
                landmarks: 0.0,
                total: elapsed_ms(started),
            };
            tracing::debug!(
                faces = cached.faces.len(),
                from_cache = true,
                total_ms = cached.timings_ms.total,
                "face analysis cache hit"
            );
            return Ok((cached, true));
        }
        let set = self.run_pipeline(src, opts, &resolved, started, cancel)?;
        Ok((set, false))
    }

    fn run_pipeline(
        &self,
        src: &dyn AnalysisSource,
        opts: &FaceOptions,
        resolved: &Resolved,
        total_started: Instant,
        cancel: &CancellationToken,
    ) -> Result<FaceSet, FaceError> {
        let a_started = Instant::now();
        let image = src.analysis_image(opts.analysis_long_edge, cancel)?;
        let analysis_ms = elapsed_ms(a_started);

        let key = Self::cache_key(&image.ctx_hash, opts, &resolved.meta);
        if let Some(mut cached) = self.load_cached(&key, &resolved.meta) {
            cached.timings_ms = FaceTimings {
                analysis: analysis_ms,
                detect: 0.0,
                landmarks: 0.0,
                total: elapsed_ms(total_started),
            };
            tracing::debug!(
                faces = cached.faces.len(),
                from_cache = true,
                total_ms = cached.timings_ms.total,
                "face analysis cache hit"
            );
            return Ok(cached);
        }

        let d_started = Instant::now();
        let dets = detect_multiscale(
            src,
            &image.space,
            resolved.detector.as_ref(),
            opts.group_mode,
            cancel,
        )?;
        let detect_ms = elapsed_ms(d_started);

        let l_started = Instant::now();
        let (faces, rejected_count) = landmark_faces(
            src,
            &image,
            resolved.landmarks.as_ref(),
            dets,
            opts.effective_max_landmark_faces(),
            cancel,
        )?;
        let landmarks_ms = elapsed_ms(l_started);

        let set = FaceSet {
            faces,
            space: image.space,
            rejected_count,
            models: resolved.meta.models.clone(),
            precision: resolved.meta.precision,
            provider_class: resolved.meta.provider_class,
            impl_version: resolved.meta.impl_version,
            timings_ms: FaceTimings {
                analysis: analysis_ms,
                detect: detect_ms,
                landmarks: landmarks_ms,
                total: elapsed_ms(total_started),
            },
        };

        if let Some(cache) = &self.cache {
            cache.store(&key, &encode_face_set(&set));
        }

        tracing::debug!(
            faces = set.faces.len(),
            rejected = set.rejected_count,
            from_cache = false,
            total_ms = set.timings_ms.total,
            "face analysis complete"
        );
        Ok(set)
    }
}

impl FaceAnalyzer for FacePipeline {
    fn analyze(
        &self,
        src: &dyn AnalysisSource,
        opts: &FaceOptions,
        cancel: &CancellationToken,
    ) -> Result<FaceSet, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        let started = Instant::now();
        let resolved = self.resolve(opts.det_threshold)?;
        self.run_pipeline(src, opts, &resolved, started, cancel)
    }
}

fn elapsed_ms(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1000.0
}

// ───────────── Mã hóa nhị phân có phiên bản cho FaceSet ─────────────

/// Mã hóa `FaceSet` sang nhị phân little-endian có phiên bản (header `"LRFS"` + version `u16`).
#[must_use]
#[allow(clippy::cast_possible_truncation)] // số model/mặt nhỏ hơn u32::MAX
pub fn encode_face_set(set: &FaceSet) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + set.faces.len() * 6000);
    out.extend_from_slice(CODEC_MAGIC);
    out.extend_from_slice(&CODEC_VERSION.to_le_bytes());
    out.extend_from_slice(&set.impl_version.to_le_bytes());

    out.extend_from_slice(&set.space.width_px_full.to_le_bytes());
    out.extend_from_slice(&set.space.height_px_full.to_le_bytes());
    out.push(set.space.orientation);
    out.extend_from_slice(&set.space.lens_profile_hash);

    out.extend_from_slice(&set.rejected_count.to_le_bytes());
    out.push(match set.precision {
        Precision::Fp32 => 0,
        Precision::Fp16 => 1,
        Precision::Int8 => 2,
        Precision::Mixed => 3,
    });
    out.push(match set.provider_class {
        ProviderClass::Cpu => 0,
        ProviderClass::Gpu => 1,
    });
    for t in [
        set.timings_ms.analysis,
        set.timings_ms.detect,
        set.timings_ms.landmarks,
        set.timings_ms.total,
    ] {
        out.extend_from_slice(&t.to_le_bytes());
    }

    out.extend_from_slice(&(set.models.len() as u32).to_le_bytes());
    for m in &set.models {
        out.extend_from_slice(&(m.len() as u32).to_le_bytes());
        out.extend_from_slice(m.as_bytes());
    }

    out.extend_from_slice(&(set.faces.len() as u32).to_le_bytes());
    for face in &set.faces {
        encode_face(&mut out, face);
    }
    out
}

fn encode_face(out: &mut Vec<u8>, f: &Face) {
    out.extend_from_slice(&f.face_id.0.to_le_bytes());
    for v in [f.bbox.x, f.bbox.y, f.bbox.w, f.bbox.h, f.score] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    match f.presence {
        Some(p) => {
            out.push(1);
            out.extend_from_slice(&p.to_le_bytes());
        }
        None => out.push(0),
    }
    for kp in &f.keypoints.0 {
        out.extend_from_slice(&kp.x.to_le_bytes());
        out.extend_from_slice(&kp.y.to_le_bytes());
    }
    match &f.landmarks {
        Some(lm) => {
            out.push(1);
            for p in lm.iter() {
                out.extend_from_slice(&p.x.to_le_bytes());
                out.extend_from_slice(&p.y.to_le_bytes());
                out.extend_from_slice(&p.z.to_le_bytes());
            }
        }
        None => out.push(0),
    }
    for v in [
        f.iod_px,
        f.face_w_px,
        f.face_h_px,
        f.pose.roll_deg,
        f.pose.yaw_deg,
        f.pose.pitch_deg,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let q = u8::from(f.quality.too_small)
        | (u8::from(f.quality.profile) << 1)
        | (u8::from(f.quality.occluded_partial) << 2)
        | (u8::from(f.quality.low_light) << 3)
        | (u8::from(f.quality.cut_by_frame) << 4);
    out.push(q);
    out.push(f.roi_passes);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
}

/// Giải mã nhị phân do [`encode_face_set`] sinh; trả `None` nếu sai header, sai phiên bản hoặc dữ
/// liệu hỏng/thiếu/dư.
#[must_use]
pub fn decode_face_set(bytes: &[u8]) -> Option<FaceSet> {
    let mut r = Reader(bytes);
    if r.take(4)? != CODEC_MAGIC || r.u16()? != CODEC_VERSION {
        return None;
    }
    let impl_version = r.u32()?;
    let space = AnalysisSpace {
        width_px_full: r.u32()?,
        height_px_full: r.u32()?,
        orientation: r.u8()?,
        lens_profile_hash: r.array::<32>()?,
    };
    let rejected_count = r.u32()?;
    let precision = match r.u8()? {
        0 => Precision::Fp32,
        1 => Precision::Fp16,
        2 => Precision::Int8,
        3 => Precision::Mixed,
        _ => return None,
    };
    let provider_class = match r.u8()? {
        0 => ProviderClass::Cpu,
        1 => ProviderClass::Gpu,
        _ => return None,
    };
    let timings_ms = FaceTimings {
        analysis: r.f32()?,
        detect: r.f32()?,
        landmarks: r.f32()?,
        total: r.f32()?,
    };

    let model_count = usize::try_from(r.u32()?).ok()?;
    if model_count > MAX_MODELS {
        return None;
    }
    let mut models = Vec::with_capacity(model_count);
    for _ in 0..model_count {
        let len = usize::try_from(r.u32()?).ok()?;
        if len > MAX_MODEL_NAME_BYTES {
            return None;
        }
        let s = std::str::from_utf8(r.take(len)?).ok()?.to_owned();
        models.push(s);
    }

    let face_count = usize::try_from(r.u32()?).ok()?;
    if face_count > MAX_FACES {
        return None;
    }
    let mut faces = Vec::with_capacity(face_count);
    for _ in 0..face_count {
        faces.push(decode_face(&mut r)?);
    }

    if !r.0.is_empty() {
        return None;
    }
    Some(FaceSet {
        faces,
        space,
        rejected_count,
        models,
        precision,
        provider_class,
        impl_version,
        timings_ms,
    })
}

fn decode_face(r: &mut Reader<'_>) -> Option<Face> {
    let face_id = FaceId(r.u64()?);
    let bbox = RectN {
        x: r.f32()?,
        y: r.f32()?,
        w: r.f32()?,
        h: r.f32()?,
    };
    let score = r.f32()?;
    let presence = match r.u8()? {
        0 => None,
        1 => Some(r.f32()?),
        _ => return None,
    };
    let mut kps = [PointN { x: 0.0, y: 0.0 }; 6];
    for kp in &mut kps {
        *kp = PointN {
            x: r.f32()?,
            y: r.f32()?,
        };
    }
    let landmarks: Option<Landmarks478> = match r.u8()? {
        0 => None,
        1 => {
            let mut pts = Vec::with_capacity(LANDMARK_COUNT);
            for _ in 0..LANDMARK_COUNT {
                pts.push(Point3N {
                    x: r.f32()?,
                    y: r.f32()?,
                    z: r.f32()?,
                });
            }
            Some(pts.try_into().ok()?)
        }
        _ => return None,
    };
    let iod_px = r.f32()?;
    let width_px = r.f32()?;
    let height_px = r.f32()?;
    let pose = Pose {
        roll_deg: r.f32()?,
        yaw_deg: r.f32()?,
        pitch_deg: r.f32()?,
    };
    let q = r.u8()?;
    if q & !0b1_1111 != 0 {
        return None;
    }
    let quality = FaceQuality {
        too_small: (q & 1) != 0,
        profile: (q & 2) != 0,
        occluded_partial: (q & 4) != 0,
        low_light: (q & 8) != 0,
        cut_by_frame: (q & 16) != 0,
    };
    let roi_passes = r.u8()?;
    Some(Face {
        face_id,
        bbox,
        score,
        presence,
        keypoints: Keypoints6(kps),
        landmarks,
        iod_px,
        face_w_px: width_px,
        face_h_px: height_px,
        pose,
        quality,
        roi_passes,
    })
}
