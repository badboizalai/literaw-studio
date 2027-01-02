//! `ret_analyze_faces` and `ret_face_landmarks_stream` IPC commands + LANDMARKS binary channel
//! (SPEC-M03 T-M03-10: REQ-M03-09, REQ-M03-10, REQ-M03-11; `contracts/ipc-face.md`).
//!
//! Privacy (REQ-M03-11, Constitution 1.3–1.4): face bboxes, landmarks, and poses are never logged
//! (only counts, timings, and opaque session/job IDs) and never leave the machine.

use super::ai::ipc_error as ai_ipc_error;
use super::error::{ErrorCode, IpcError};
use super::frames::{Bin, FLAG_LAST, FrameHeader, HEADER_LEN, KIND_LANDMARKS, frame};
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobKind, JobRegistry};
use literaw_ai::face::{
    AnalysisSource, Face, FaceAnalyzer, FaceError, FaceId, FaceOptions, FaceQuality, FaceSet,
    LANDMARK_COUNT, Landmarks478, Point3N,
};
use literaw_core::graph::FeatureAnalysis;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State};
use tokio_util::sync::CancellationToken;

use crate::session::skin::{RetouchReady, SessionRetouch};

/// Maximum serialized JSON byte size for `ret_analyze_faces` summary and `job://done` payload
/// (REQ-M03-10, `contracts/ipc-face.md` §1).
pub const MAX_FACE_SUMMARY_JSON_BYTES: usize = 16 * 1024;

/// Bytes per face entry in a `LANDMARKS` binary frame body:
/// `face_id: u64` (8) + `n: u16` (2) + `_pad: u16` (2) + `478 * 3 * f32` (5736) = 5748 B.
const LANDMARK_ENTRY_BYTES: usize = 8 + 2 + 2 + LANDMARK_COUNT * 12;

/// Normalized bounding box in analysis space (0..1).
/// Custom `Debug` omits coordinates so `TRACE` logs never leak face geometry (REQ-M03-11).
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct FaceBboxDto {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl fmt::Debug for FaceBboxDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FaceBboxDto(<redacted>)")
    }
}

/// Face size bucket derived from `iod_px` (SPEC-M03 §5, `contracts/ipc-face.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum FaceSizeClass {
    Large,
    Medium,
    Small,
    Tiny,
}

impl FaceSizeClass {
    #[must_use]
    pub fn from_iod_px(iod_px: f32) -> Self {
        if iod_px >= 80.0 {
            Self::Large
        } else if iod_px >= 40.0 {
            Self::Medium
        } else if iod_px >= 20.0 {
            Self::Small
        } else {
            Self::Tiny
        }
    }
}

/// Technical quality flags for a detected face (`contracts/ipc-face.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // Independent wire flags from contracts/ipc-face.md §1.
pub struct FaceQualityDto {
    pub too_small: bool,
    pub profile: bool,
    pub occluded_partial: bool,
    pub low_light: bool,
    pub cut_by_frame: bool,
}

impl From<FaceQuality> for FaceQualityDto {
    fn from(q: FaceQuality) -> Self {
        Self {
            too_small: q.too_small,
            profile: q.profile,
            occluded_partial: q.occluded_partial,
            low_light: q.low_light,
            cut_by_frame: q.cut_by_frame,
        }
    }
}

/// Compact per-face summary in `ret_analyze_faces` JSON (≤ 16 KB even for 64 faces).
/// Custom `Debug` omits `bbox` coordinates (REQ-M03-11).
#[derive(Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FaceSummaryDto {
    /// 16 lowercase hex chars of `FaceId` (no 64-bit integer on the IPC wire).
    pub face_id: String,
    pub bbox: FaceBboxDto,
    pub confidence: f64,
    /// `478` when landmarks were computed, `0` otherwise.
    pub landmarks_count: u16,
    pub size_class: FaceSizeClass,
    pub quality: FaceQualityDto,
}

impl fmt::Debug for FaceSummaryDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FaceSummaryDto")
            .field("face_id", &self.face_id)
            .field("landmarks_count", &self.landmarks_count)
            .field("size_class", &self.size_class)
            .finish_non_exhaustive()
    }
}

/// Summary payload returned directly on cache hit or inside `job://done.summary` on cache miss.
/// Custom `Debug` logs only counts and timings, never coordinates (REQ-M03-11).
#[derive(Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeFacesSummary {
    pub faces: Vec<FaceSummaryDto>,
    pub rejected_count: u32,
    pub from_cache: bool,
    pub ms: f64,
}

impl fmt::Debug for AnalyzeFacesSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnalyzeFacesSummary")
            .field("face_count", &self.faces.len())
            .field("rejected_count", &self.rejected_count)
            .field("from_cache", &self.from_cache)
            .field("ms", &self.ms)
            .finish()
    }
}

/// Wire response of `ret_analyze_faces` (`contracts/ipc-face.md` §1):
/// direct summary on cache hit, or `{ jobId }` (`JobKind::Ai`) on cache miss.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(untagged)]
pub enum AnalyzeFacesResponse {
    Cached(AnalyzeFacesSummary),
    Job {
        #[serde(rename = "jobId")]
        job_id: JobId,
    },
}

/// Formats `FaceId(u64)` as 16 lowercase hex chars (`contracts/ipc-face.md` §4).
#[must_use]
pub fn format_face_id(id: FaceId) -> String {
    format!("{:016x}", id.0)
}

/// Parses a 16-char lowercase/uppercase hex string into `FaceId(u64)`.
#[must_use]
pub fn parse_face_id(hex: &str) -> Option<FaceId> {
    if hex.len() != 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok().map(FaceId)
}

/// Rounds a finite value to 4 decimal places in `f64` so `serde_json::Value` and direct JSON
/// both serialize compactly (6 chars) and 64 faces stay strictly ≤ 16 KB.
fn round4(v: f32) -> f64 {
    if v.is_finite() {
        (f64::from(v) * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

fn round1(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 {
        (v * 10.0).round() / 10.0
    } else {
        0.0
    }
}

/// Builds the compact JSON summary from a [`FaceSet`].
#[must_use]
pub fn summarize_face_set(set: &FaceSet, from_cache: bool, ms: f64) -> AnalyzeFacesSummary {
    let faces = set
        .faces
        .iter()
        .map(|f| FaceSummaryDto {
            face_id: format_face_id(f.face_id),
            bbox: FaceBboxDto {
                x: round4(f.bbox.x),
                y: round4(f.bbox.y),
                w: round4(f.bbox.w),
                h: round4(f.bbox.h),
            },
            confidence: round4(f.score.clamp(0.0, 1.0)),
            landmarks_count: if f.landmarks.is_some() {
                u16::try_from(LANDMARK_COUNT).unwrap_or(478)
            } else {
                0
            },
            size_class: FaceSizeClass::from_iod_px(f.iod_px),
            quality: FaceQualityDto::from(f.quality),
        })
        .collect();
    AnalyzeFacesSummary {
        faces,
        rejected_count: set.rejected_count,
        from_cache,
        ms: round1(ms),
    }
}

/// Maps [`FaceError`] to [`IpcError`] without ever copying raw filesystem paths (REQ-M03-11).
#[must_use]
pub fn face_error_to_ipc(err: &FaceError) -> IpcError {
    match err {
        FaceError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        FaceError::Ai(ai) => ai_ipc_error(ai, ""),
        FaceError::Source(_) => IpcError::new(ErrorCode::AiFailed).with_param("reason", "source"),
    }
}

/// Encodes faces that carry 478 landmarks into one `KIND_LANDMARKS` (5) binary frame
/// (`contracts/ipc-face.md` §2). Returns `None` if the frame would exceed 32 MB or `u16::MAX` faces.
#[must_use]
pub fn encode_landmarks_frame(faces: &[Face], seq: u32, flags: u8) -> Option<Bin> {
    let with_lm: Vec<&Face> = faces.iter().filter(|f| f.landmarks.is_some()).collect();
    let count = u16::try_from(with_lm.len()).ok()?;
    let n = u16::try_from(LANDMARK_COUNT).ok()?;

    let mut body = Vec::with_capacity(4 + with_lm.len().checked_mul(LANDMARK_ENTRY_BYTES)?);
    body.extend_from_slice(&count.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    for face in with_lm {
        let Some(lm) = face.landmarks.as_deref() else {
            continue;
        };
        body.extend_from_slice(&face.face_id.0.to_le_bytes());
        body.extend_from_slice(&n.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        for pt in lm {
            body.extend_from_slice(&pt.x.to_le_bytes());
            body.extend_from_slice(&pt.y.to_le_bytes());
            body.extend_from_slice(&pt.z.to_le_bytes());
        }
    }
    frame(KIND_LANDMARKS, flags, seq, &body)
}

/// Decodes a `KIND_LANDMARKS` (5) binary frame back into `(FaceId, Landmarks478)` pairs.
/// Returns `None` on malformed header, wrong kind, truncated body, or unexpected landmark count.
#[must_use]
pub fn decode_landmarks_frame(raw: &[u8]) -> Option<Vec<(FaceId, Landmarks478)>> {
    let header = FrameHeader::decode(raw)?;
    if header.kind != KIND_LANDMARKS {
        return None;
    }
    let body = raw.get(HEADER_LEN..)?;
    if body.len() < 4 {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([body[0], body[1]]));
    let expected_len = 4_usize.checked_add(count.checked_mul(LANDMARK_ENTRY_BYTES)?)?;
    if body.len() != expected_len {
        return None;
    }

    let mut out = Vec::with_capacity(count);
    let mut offset = 4;
    for _ in 0..count {
        let id = u64::from_le_bytes(body[offset..offset + 8].try_into().ok()?);
        let n = usize::from(u16::from_le_bytes([body[offset + 8], body[offset + 9]]));
        if n != LANDMARK_COUNT {
            return None;
        }
        offset += 12;
        let mut pts = Vec::with_capacity(LANDMARK_COUNT);
        for _ in 0..LANDMARK_COUNT {
            let x = f32::from_le_bytes(body[offset..offset + 4].try_into().ok()?);
            let y = f32::from_le_bytes(body[offset + 4..offset + 8].try_into().ok()?);
            let z = f32::from_le_bytes(body[offset + 8..offset + 12].try_into().ok()?);
            offset += 12;
            pts.push(Point3N { x, y, z });
        }
        let boxed: Landmarks478 = pts.into_boxed_slice().try_into().ok()?;
        out.push((FaceId(id), boxed));
    }
    Some(out)
}

#[derive(Clone)]
enum RegisteredSource {
    Image(Arc<SessionRetouch>),
    Pixels(Arc<dyn AnalysisSource>),
}

#[derive(Clone)]
struct FaceResult {
    faces: Arc<FaceSet>,
    retouch: Option<Arc<RetouchReady>>,
}

struct SessionFaces {
    source: RegisteredSource,
    current: CancellationToken,
    pending: Option<CancellationToken>,
    cached: HashMap<bool, FaceResult>,
    latest: Option<Arc<FaceSet>>,
    missing_model: Option<IpcError>,
}

impl SessionFaces {
    fn cancel(&mut self) {
        self.current.cancel();
        if let Some(pending) = self.pending.take() {
            pending.cancel();
        }
    }

    fn publish(&mut self, result: &FaceResult) {
        self.latest = Some(Arc::clone(&result.faces));
        self.missing_model = None;
        if let RegisteredSource::Image(source) = &self.source {
            source.publish(result.retouch.clone());
        }
    }
}

impl RegisteredSource {
    fn changed(&self) {
        if let Self::Image(source) = self {
            source.changed();
        }
    }
}

/// Resolved A02 (`FaceSet`) and A04 (`FeatureAnalysis`) analysis for one image,
/// shared between preview and closed-sidecar export (CHG-0095, T-R01-14).
#[derive(Clone)]
pub struct ImageRetouchAnalysis {
    pub faces: Arc<FaceSet>,
    pub analysis: Arc<FeatureAnalysis>,
}

/// Per-image store of resolved retouch analysis keyed by `image_id` so preview and export
/// resolve the exact same `FaceSet` and `FeatureAnalysis`, including after a session closes.
///
/// shortcut: every image analysed in this run stays here (masks and guide), or a closed retouched
/// image could not be exported; bound it once export can rebuild the entry from the A02/A03 cache.
#[derive(Clone, Default)]
pub struct RetouchAnalysisStore {
    by_image: Arc<Mutex<HashMap<String, ImageRetouchAnalysis>>>,
}

impl RetouchAnalysisStore {
    /// Registers or replaces the resolved analysis for `image_id`.
    pub fn set(
        &self,
        image_id: impl Into<String>,
        faces: Arc<FaceSet>,
        analysis: Arc<FeatureAnalysis>,
    ) {
        self.by_image
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(image_id.into(), ImageRetouchAnalysis { faces, analysis });
    }

    /// Returns the resolved analysis for `image_id`, if present.
    #[must_use]
    pub fn get(&self, image_id: &str) -> Option<ImageRetouchAnalysis> {
        self.by_image
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(image_id)
            .cloned()
    }

    /// Removes the cached analysis for `image_id`.
    pub fn remove(&self, image_id: &str) {
        self.by_image
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(image_id);
    }
}

/// Returns the app's shared [`RetouchAnalysisStore`], managing a default one if not yet mounted.
pub fn retouch_analysis_store<R: Runtime>(app: &AppHandle<R>) -> RetouchAnalysisStore {
    app.manage(RetouchAnalysisStore::default());
    app.state::<RetouchAnalysisStore>().inner().clone()
}

/// Host state for M03 face analysis IPC commands.
#[derive(Default)]
pub struct FaceIpcState {
    analyzer: Option<Arc<dyn FaceAnalyzer>>,
    sessions: Mutex<HashMap<String, SessionFaces>>,
}

impl FaceIpcState {
    #[must_use]
    pub fn new(analyzer: Arc<dyn FaceAnalyzer>) -> Self {
        Self {
            analyzer: Some(analyzer),
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, SessionFaces>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers the analysis pixels for an open session.
    pub fn register_source(&self, session_id: impl Into<String>, source: Arc<dyn AnalysisSource>) {
        self.register(session_id.into(), RegisteredSource::Pixels(source));
    }

    pub(crate) fn register_session(&self, session_id: &str, source: Arc<SessionRetouch>) {
        self.register(session_id.to_owned(), RegisteredSource::Image(source));
    }

    fn register(&self, session_id: String, source: RegisteredSource) {
        let previous = self.lock().insert(
            session_id,
            SessionFaces {
                source,
                current: CancellationToken::new(),
                pending: None,
                cached: HashMap::new(),
                latest: None,
                missing_model: None,
            },
        );
        if let Some(mut previous) = previous {
            previous.cancel();
        }
    }

    /// Invalidates cached results and cancels work on the old orientation/lens context.
    pub fn invalidate(&self, session_id: &str) {
        if let Some(session) = self.lock().get_mut(session_id) {
            session.cancel();
            session.current = CancellationToken::new();
            session.cached.clear();
            session.latest = None;
            session.missing_model = None;
            if let RegisteredSource::Image(source) = &session.source {
                source.publish(None);
            }
        }
    }

    pub(crate) fn unregister(&self, session_id: &str) {
        if let Some(mut session) = self.lock().remove(session_id) {
            session.cancel();
            if let RegisteredSource::Image(source) = &session.source {
                source.release();
            }
        }
    }

    /// Returns the latest face set for downstream face-requiring commands.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for unknown session, `E_INVALID_STATE` before analysis, `E_MODEL_REQUIRED`
    /// after a mandatory model was found missing, or `E_NO_FACE` if the result is empty.
    pub fn require_faces(&self, session_id: &str) -> Result<Arc<FaceSet>, IpcError> {
        let guard = self.lock();
        let session = guard
            .get(session_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
        let Some(set) = &session.latest else {
            return Err(session
                .missing_model
                .clone()
                .unwrap_or_else(|| IpcError::new(ErrorCode::InvalidState)));
        };
        if set.faces.is_empty() {
            return Err(IpcError::new(ErrorCode::NoFace));
        }
        Ok(Arc::clone(set))
    }

    /// Returns a cached summary or starts a background AI job.
    ///
    /// # Errors
    /// `E_NOT_FOUND` if `session_id` is not registered, or `E_UNKNOWN` if the worker cannot start.
    pub fn analyze_faces(
        self: &Arc<Self>,
        jobs: &JobRegistry,
        session_id: &str,
        group_mode: bool,
    ) -> Result<AnalyzeFacesResponse, IpcError> {
        let started = Instant::now();
        let (source, current, hit) = {
            let mut guard = self.lock();
            let session = guard
                .get_mut(session_id)
                .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
            let hit = session.cached.get(&group_mode).cloned();
            if let Some(hit) = &hit {
                if let Some(pending) = session.pending.take() {
                    pending.cancel();
                }
                session.publish(hit);
            }
            (session.source.clone(), session.current.clone(), hit)
        };
        if let Some(hit) = hit {
            source.changed();
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            return Ok(AnalyzeFacesResponse::Cached(summarize_face_set(
                &hit.faces, true, ms,
            )));
        }

        let job = jobs.start(JobKind::Ai);
        let job_id = job.id().clone();
        let cancel = job.token().clone();
        {
            let mut guard = self.lock();
            if let Some(session) = guard
                .get_mut(session_id)
                .filter(|_| !current.is_cancelled())
            {
                if let Some(previous) = session.pending.replace(cancel.clone()) {
                    previous.cancel();
                }
            } else {
                cancel.cancel();
            }
        }
        let state = Arc::clone(self);
        let sid = session_id.to_owned();
        std::thread::Builder::new().name("retouch-analysis".into()).spawn(move || {
            let started = Instant::now();
            let result = state.analyze(&source, group_mode, &cancel);
            let accepted = state.finish_analysis(&sid, group_mode, &cancel, &result);
            match result {
                _ if !accepted => job.cancelled(),
                Ok(result) => {
                    source.changed();
                    let summary = summarize_face_set(&result.faces, false, started.elapsed().as_secs_f64() * 1000.0);
                    match serde_json::to_value(&summary) {
                        Ok(value) => job.done(value),
                        Err(_) => job.fail(IpcError::new(ErrorCode::Unknown)),
                    }
                }
                Err(err) if err.code == ErrorCode::Cancelled => job.cancelled(),
                Err(err) => {
                    tracing::warn!(session_id = %sid, code = err.code.as_str(), "ret_analyze_faces failed");
                    job.fail(err);
                }
            }
        }).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
        Ok(AnalyzeFacesResponse::Job { job_id })
    }

    fn analyze(
        &self,
        source: &RegisteredSource,
        group_mode: bool,
        cancel: &CancellationToken,
    ) -> Result<FaceResult, IpcError> {
        if cancel.is_cancelled() {
            return Err(IpcError::new(ErrorCode::Cancelled));
        }
        match source {
            RegisteredSource::Image(image) => {
                let (faces, retouch) = image.analyze(group_mode, cancel)?;
                Ok(FaceResult {
                    faces,
                    retouch: retouch.map(Arc::new),
                })
            }
            RegisteredSource::Pixels(source) => {
                let opts = FaceOptions {
                    group_mode,
                    ..FaceOptions::default()
                };
                let analyzer = self
                    .analyzer
                    .as_ref()
                    .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
                let faces = analyzer
                    .analyze(source.as_ref(), &opts, cancel)
                    .map_err(|err| face_error_to_ipc(&err))?;
                Ok(FaceResult {
                    faces: Arc::new(faces),
                    retouch: None,
                })
            }
        }
    }

    fn finish_analysis(
        &self,
        sid: &str,
        group_mode: bool,
        cancel: &CancellationToken,
        result: &Result<FaceResult, IpcError>,
    ) -> bool {
        let mut guard = self.lock();
        let Some(session) = guard.get_mut(sid).filter(|_| !cancel.is_cancelled()) else {
            return false;
        };
        session.pending = None;
        match result {
            Ok(result) => {
                // A02/A03 keep inactive modes on disk so parsing planes are resident once per image.
                if matches!(session.source, RegisteredSource::Image(_)) {
                    session.cached.clear();
                }
                session.cached.insert(group_mode, result.clone());
                session.publish(result);
            }
            Err(err) if err.code == ErrorCode::ModelRequired => {
                session.missing_model = Some(err.clone());
            }
            Err(_) => {}
        }
        true
    }

    /// Streams 478 landmarks for `face_ids` over `channel` using `KIND_LANDMARKS` (5) frames
    /// (`contracts/ipc-face.md` §2).
    ///
    /// # Errors
    /// `E_NOT_FOUND` for unknown session or faceId; `E_INVALID_STATE` when `FaceSet` is absent.
    #[allow(clippy::needless_pass_by_value)] // Channel<Bin> is passed by value from Tauri command.
    pub fn stream_landmarks(
        &self,
        session_id: &str,
        face_ids: &[String],
        channel: Channel<Bin>,
    ) -> Result<(), IpcError> {
        let set = {
            let guard = self.lock();
            guard
                .get(session_id)
                .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?
                .latest
                .clone()
                .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
        };

        let mut selected = Vec::with_capacity(face_ids.len());
        for raw_id in face_ids {
            let target = parse_face_id(raw_id).ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
            let face = set
                .faces
                .iter()
                .find(|f| f.face_id == target)
                .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
            if face.landmarks.is_some() {
                selected.push(face.clone());
            }
        }

        let bin = encode_landmarks_frame(&selected, 0, FLAG_LAST)
            .ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
        let frame_bytes = bin.0.len();
        let stream_faces = selected.len();

        channel
            .send(bin)
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?;

        tracing::debug!(
            session_id,
            stream_faces,
            frame_bytes,
            "ret_face_landmarks_stream sent"
        );
        Ok(())
    }
}

/// Analyzes faces for `session_id`; returns cached summary directly or `{ jobId }` (`JobKind::Ai`).
///
/// # Errors
/// `E_NOT_FOUND` if session is unknown; job failures report `E_MODEL_REQUIRED`,
/// `E_MODEL_INTEGRITY`, `E_AI_FAILED`, or `E_CANCELLED`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn ret_analyze_faces(
    state: State<'_, Arc<FaceIpcState>>,
    jobs: State<'_, JobRegistry>,
    session_id: String,
    group_mode: Option<bool>,
) -> Result<AnalyzeFacesResponse, IpcError> {
    let state = Arc::clone(state.inner());
    let jobs = jobs.inner().clone();
    let group_mode = group_mode.unwrap_or(false);
    ipc_guard_with_request("ret_analyze_faces", &(&session_id, group_mode), || async {
        state.analyze_faces(&jobs, &session_id, group_mode)
    })
    .await
}

/// Streams 478-point face landmarks over `Channel<Bin>` (`KIND_LANDMARKS = 5`, `contracts/ipc-face.md` §2).
///
/// # Errors
/// `E_NOT_FOUND` for unknown session/faceId; `E_INVALID_STATE` when `FaceSet` is not yet computed.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/Channel by value.
pub async fn ret_face_landmarks_stream(
    state: State<'_, Arc<FaceIpcState>>,
    session_id: String,
    face_ids: Vec<String>,
    channel: Channel<Bin>,
) -> Result<(), IpcError> {
    let state = Arc::clone(state.inner());
    let sid = &session_id;
    let fids = &face_ids;
    ipc_guard_with_request("ret_face_landmarks_stream", &(sid, fids), || async {
        state.stream_landmarks(sid, fids, channel)
    })
    .await
}
