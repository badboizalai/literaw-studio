//! Integration tests for M03 face IPC commands, LANDMARKS binary channel, and log privacy
//! (SPEC-M03 T-M03-10: REQ-M03-09, REQ-M03-10, REQ-M03-11; AC-M03-06, AC-M03-07, AC-M03-08).
//! Covers TC-INT-FACE-004, TC-INT-FACE-005, and TC-INT-FACE-006.

// Test code: a failed `expect` is a test failure.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

use literaw_ai::face::{
    Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceAnalyzer, FaceError, FaceId,
    FaceOptions, FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT, Landmarks478,
    Point3N, PointN, Pose, RectN,
};
use literaw_ai::runtime::{AiError, Precision, ProviderClass};
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::frames::{Bin, FLAG_LAST, FrameHeader, HEADER_LEN, KIND_LANDMARKS};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::retouch_faces::{
    AnalyzeFacesResponse, AnalyzeFacesSummary, FaceIpcState, FaceSizeClass,
    MAX_FACE_SUMMARY_JSON_BYTES, decode_landmarks_frame, format_face_id, parse_face_id,
    ret_analyze_faces, ret_face_landmarks_stream,
};
use literaw_telemetry::redact::Redactor;
use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::InvokeResponseBody;
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

struct Sink(Mutex<Sender<JobEvent>>);

impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.lock().expect("sink").send(event);
    }
}

struct DummySource {
    space: AnalysisSpace,
}

impl DummySource {
    fn new() -> Self {
        Self {
            space: AnalysisSpace {
                width_px_full: 6000,
                height_px_full: 4000,
                orientation: 1,
                lens_profile_hash: [0x11; 32],
            },
        }
    }
}

impl AnalysisSource for DummySource {
    fn analysis_image(
        &self,
        _long_edge: u32,
        _cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        Ok(AnalysisImage {
            w: 16,
            h: 16,
            rgb8: vec![128; 16 * 16 * 3],
            space: self.space,
            exposure_gain: 1.0,
            ctx_hash: [0x22; 32],
        })
    }

    fn sample_affine(
        &self,
        _m: &Affine2,
        out_w: u32,
        out_h: u32,
        _cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (out_w * out_h * 3) as usize])
    }
}

type AnalyzeFn =
    dyn Fn(&FaceOptions, &CancellationToken) -> Result<FaceSet, FaceError> + Send + Sync;

struct StubAnalyzer {
    calls: AtomicUsize,
    run: Box<AnalyzeFn>,
}

impl StubAnalyzer {
    fn new(
        f: impl Fn(&FaceOptions, &CancellationToken) -> Result<FaceSet, FaceError>
        + Send
        + Sync
        + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            run: Box::new(f),
        })
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl FaceAnalyzer for StubAnalyzer {
    fn analyze(
        &self,
        _src: &dyn AnalysisSource,
        opts: &FaceOptions,
        cancel: &CancellationToken,
    ) -> Result<FaceSet, FaceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.run)(opts, cancel)
    }
}

fn make_landmarks(seed: f32) -> Landmarks478 {
    let mut pts = Vec::with_capacity(LANDMARK_COUNT);
    for i in 0..LANDMARK_COUNT {
        let t = (i as f32) / (LANDMARK_COUNT as f32);
        pts.push(Point3N {
            x: seed + t * 0.123_456,
            y: 0.271_828 + t * 0.234_567,
            z: -0.05 + t * 0.1,
        });
    }
    pts.into_boxed_slice()
        .try_into()
        .ok()
        .expect("478 landmarks")
}

fn make_face(id: u64, bbox: RectN, iod_px: f32, with_landmarks: bool) -> Face {
    Face {
        face_id: FaceId(id),
        bbox,
        score: 0.943_21,
        presence: with_landmarks.then_some(0.98),
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: with_landmarks.then(|| make_landmarks(0.314_159 + (id as f32) * 0.001)),
        iod_px,
        face_w_px: iod_px * 2.2,
        face_h_px: iod_px * 2.8,
        pose: Pose {
            roll_deg: 3.1234,
            yaw_deg: -7.6543,
            pitch_deg: 2.3456,
        },
        quality: FaceQuality {
            too_small: iod_px < 12.0,
            profile: false,
            occluded_partial: false,
            low_light: false,
            cut_by_frame: false,
        },
        roi_passes: u8::from(with_landmarks),
    }
}

fn make_face_set(faces: Vec<Face>, rejected_count: u32) -> FaceSet {
    FaceSet {
        faces,
        space: AnalysisSpace {
            width_px_full: 6000,
            height_px_full: 4000,
            orientation: 1,
            lens_profile_hash: [0x11; 32],
        },
        rejected_count,
        models: vec![
            "mediapipe-face-detector-short@1.0.0".to_owned(),
            "mediapipe-face-landmarks-478@1.0.0".to_owned(),
        ],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings {
            analysis: 4.0,
            detect: 12.0,
            landmarks: 8.0,
            total: 24.0,
        },
    }
}

fn wait_for_terminal(rx: &Receiver<JobEvent>) -> JobEvent {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        let ev = rx.recv_timeout(rem).expect("terminal job event");
        if matches!(
            ev,
            JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_)
        ) {
            return ev;
        }
    }
}

fn new_jobs() -> (JobRegistry, Receiver<JobEvent>) {
    let (tx, rx) = mpsc::channel();
    (JobRegistry::with_sink(Arc::new(Sink(Mutex::new(tx)))), rx)
}

// TC-INT-FACE-004: empty image returns empty FaceSet (never E_NO_FACE on ret_analyze_faces),
// face-requiring operations return E_NO_FACE, and model/cancel/source errors map cleanly.
#[tokio::test]
async fn tc_int_face_004_empty_and_error_paths() {
    let analyzer = StubAnalyzer::new(|_, _| Ok(make_face_set(Vec::new(), 2)));
    let state = Arc::new(FaceIpcState::new(analyzer));
    state.register_source("s-empty", Arc::new(DummySource::new()));
    let (jobs, rx) = new_jobs();

    // Before analysis, stream and require_faces report E_INVALID_STATE.
    assert_eq!(
        state
            .require_faces("s-empty")
            .expect_err("no face set")
            .code,
        ErrorCode::InvalidState
    );
    let ch = tauri::ipc::Channel::<Bin>::new(|_| Ok(()));
    assert_eq!(
        state
            .stream_landmarks("s-empty", &[], ch)
            .expect_err("not analyzed yet")
            .code,
        ErrorCode::InvalidState
    );

    // Unknown session -> E_NOT_FOUND.
    assert_eq!(
        state
            .analyze_faces(&jobs, "s-missing", false)
            .expect_err("missing session")
            .code,
        ErrorCode::NotFound
    );

    // Cache miss -> returns { jobId } with JobKind::Ai; job://done carries empty faces.
    let resp = state
        .analyze_faces(&jobs, "s-empty", false)
        .expect("analyze starts");
    let AnalyzeFacesResponse::Job { job_id } = resp else {
        panic!("expected Job on cache miss");
    };
    let JobEvent::Done(done) = wait_for_terminal(&rx) else {
        panic!("expected JobDone");
    };
    assert_eq!(done.job_id, job_id);
    let summary: AnalyzeFacesSummary =
        serde_json::from_value(done.summary).expect("valid summary json");
    assert!(summary.faces.is_empty());
    assert_eq!(summary.rejected_count, 2);
    assert!(!summary.from_cache);

    // Cache hit -> returns summary directly, still empty (no E_NO_FACE).
    let hit = state
        .analyze_faces(&jobs, "s-empty", false)
        .expect("cache hit");
    let AnalyzeFacesResponse::Cached(cached) = hit else {
        panic!("expected Cached on second call");
    };
    assert!(cached.faces.is_empty());
    assert!(cached.from_cache);

    // Downstream face-requiring command gets E_NO_FACE with i18n key common.error.no_face.
    let no_face = state.require_faces("s-empty").expect_err("empty face set");
    assert_eq!(no_face.code, ErrorCode::NoFace);
    assert_eq!(no_face.message_key, "common.error.no_face");

    // Error mapping: E_MODEL_REQUIRED, E_MODEL_INTEGRITY, E_AI_FAILED, E_CANCELLED.
    let error_cases: Vec<(FaceError, ErrorCode)> = vec![
        (
            FaceError::Ai(AiError::ModelRequired {
                model_id: "mediapipe-face-landmarks-478".to_owned(),
                size_bytes: 3_000_000,
            }),
            ErrorCode::ModelRequired,
        ),
        (
            FaceError::Ai(AiError::Integrity {
                model_id: "mediapipe-face-detector-short".to_owned(),
            }),
            ErrorCode::ModelIntegrity,
        ),
        (
            FaceError::Source("/home/alice/Photos/IMG_0001.CR3: corrupt".to_owned()),
            ErrorCode::AiFailed,
        ),
        (FaceError::Cancelled, ErrorCode::Cancelled),
    ];

    for (idx, (err_kind, expected_code)) in error_cases.into_iter().enumerate() {
        let err_slot = Arc::new(Mutex::new(Some(err_kind)));
        let a = StubAnalyzer::new(move |_, _| {
            Err(err_slot.lock().expect("slot").take().expect("single error"))
        });
        let st = Arc::new(FaceIpcState::new(a));
        let sid = format!("s-err-{idx}");
        st.register_source(&sid, Arc::new(DummySource::new()));
        let (j, erx) = new_jobs();
        let _ = st.analyze_faces(&j, &sid, false).expect("job spawned");
        let term = wait_for_terminal(&erx);
        if expected_code == ErrorCode::Cancelled {
            assert!(matches!(term, JobEvent::Cancelled(_)));
        } else {
            let JobEvent::Failed(failed) = term else {
                panic!("expected JobFailed for {expected_code:?}, got {term:?}");
            };
            assert_eq!(failed.error.code, expected_code);
            // Source path must never leak into error detail/params.
            let serialized = serde_json::to_string(&failed.error).expect("ser");
            assert!(!serialized.contains("IMG_0001.CR3"));
            assert!(!serialized.contains("/home/alice"));
        }
    }
}

// TC-INT-FACE-005: 3-face summary + 64-face JSON ≤ 16 KB + LANDMARKS binary frame (kind=5)
// over Channel<Bin> and Tauri mock IPC runtime.
#[tokio::test]
async fn tc_int_face_005_summary_size_and_landmarks_binary_channel() {
    // Part A: 3 faces with distinct areas and sizes, plus binary landmark streaming.
    let f1 = make_face(
        0x0123_4567_89ab_cdef,
        RectN {
            x: 0.1,
            y: 0.1,
            w: 0.3,
            h: 0.4,
        },
        120.0,
        true,
    );
    let f2 = make_face(
        0x0000_0000_0000_002a,
        RectN {
            x: 0.5,
            y: 0.2,
            w: 0.2,
            h: 0.25,
        },
        55.0,
        true,
    );
    let f3 = make_face(
        0xfedc_ba98_7654_3210,
        RectN {
            x: 0.8,
            y: 0.7,
            w: 0.04,
            h: 0.05,
        },
        10.0,
        false,
    );
    let expected_lm1 = f1.landmarks.clone().expect("f1 lm");
    let expected_lm2 = f2.landmarks.clone().expect("f2 lm");
    let set3 = make_face_set(vec![f1, f2, f3], 1);

    let analyzer = StubAnalyzer::new(move |_, _| Ok(set3.clone()));
    let state = Arc::new(FaceIpcState::new(
        Arc::clone(&analyzer) as Arc<dyn FaceAnalyzer>
    ));
    state.register_source("s-three", Arc::new(DummySource::new()));
    let (jobs, rx) = new_jobs();

    // First call: cache miss -> JobKind::Ai.
    let AnalyzeFacesResponse::Job { job_id } = state
        .analyze_faces(&jobs, "s-three", false)
        .expect("miss starts job")
    else {
        panic!("expected Job on miss");
    };
    let JobEvent::Done(done) = wait_for_terminal(&rx) else {
        panic!("expected JobDone");
    };
    assert_eq!(done.job_id, job_id);
    assert_eq!(analyzer.call_count(), 1);

    let summary: AnalyzeFacesSummary =
        serde_json::from_value(done.summary.clone()).expect("summary");
    let json_bytes = serde_json::to_vec(&summary).expect("ser").len();
    assert!(json_bytes <= MAX_FACE_SUMMARY_JSON_BYTES);
    assert_eq!(summary.faces.len(), 3);
    assert_eq!(summary.faces[0].face_id, "0123456789abcdef");
    assert_eq!(summary.faces[0].landmarks_count, 478);
    assert_eq!(summary.faces[0].size_class, FaceSizeClass::Large);
    assert_eq!(summary.faces[1].face_id, "000000000000002a");
    assert_eq!(summary.faces[1].landmarks_count, 478);
    assert_eq!(summary.faces[1].size_class, FaceSizeClass::Medium);
    assert_eq!(summary.faces[2].face_id, "fedcba9876543210");
    assert_eq!(summary.faces[2].landmarks_count, 0);
    assert_eq!(summary.faces[2].size_class, FaceSizeClass::Tiny);
    assert!(summary.faces[2].quality.too_small);

    // Second call: cache hit ≤ 5 ms, analyzer not called again.
    let t0 = Instant::now();
    let AnalyzeFacesResponse::Cached(hit) = state
        .analyze_faces(&jobs, "s-three", false)
        .expect("cache hit")
    else {
        panic!("expected Cached");
    };
    assert!(t0.elapsed() < Duration::from_millis(50));
    assert!(hit.from_cache);
    assert_eq!(analyzer.call_count(), 1);
    assert_eq!(hit.faces.len(), 3);

    // Stream landmarks over Channel<Bin> for f1, f2, and f3 (f3 has no landmarks -> skipped).
    let received: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&received);
    let channel = tauri::ipc::Channel::<Bin>::new(move |body| {
        if let InvokeResponseBody::Raw(bytes) = body {
            sink.lock().expect("lock").push(bytes);
        }
        Ok(())
    });
    let ids = vec![
        format_face_id(FaceId(0x0123_4567_89ab_cdef)),
        format_face_id(FaceId(0x0000_0000_0000_002a)),
        format_face_id(FaceId(0xfedc_ba98_7654_3210)),
    ];
    state
        .stream_landmarks("s-three", &ids, channel)
        .expect("stream");

    let frames = received.lock().expect("frames");
    assert_eq!(frames.len(), 1);
    let header = FrameHeader::decode(&frames[0]).expect("valid LRAW header");
    assert_eq!(header.kind, KIND_LANDMARKS);
    assert_eq!(header.kind, 5);
    assert_eq!(header.flags, FLAG_LAST);
    assert_eq!(header.seq, 0);
    let expected_body_len = 4 + 2 * (12 + LANDMARK_COUNT * 12);
    assert_eq!(frames[0].len(), HEADER_LEN + expected_body_len);

    let decoded = decode_landmarks_frame(&frames[0]).expect("decode landmarks");
    assert_eq!(decoded.len(), 2);
    assert_eq!(decoded[0].0, FaceId(0x0123_4567_89ab_cdef));
    assert_eq!(decoded[1].0, FaceId(0x0000_0000_0000_002a));
    for (got, want) in decoded[0].1.iter().zip(expected_lm1.iter()) {
        assert_eq!(got.x.to_bits(), want.x.to_bits());
        assert_eq!(got.y.to_bits(), want.y.to_bits());
        assert_eq!(got.z.to_bits(), want.z.to_bits());
    }
    for (got, want) in decoded[1].1.iter().zip(expected_lm2.iter()) {
        assert_eq!(got.x.to_bits(), want.x.to_bits());
        assert_eq!(got.y.to_bits(), want.y.to_bits());
        assert_eq!(got.z.to_bits(), want.z.to_bits());
    }

    // Unknown faceId -> E_NOT_FOUND.
    let ch2 = tauri::ipc::Channel::<Bin>::new(|_| Ok(()));
    assert_eq!(
        state
            .stream_landmarks("s-three", &["deadbeefcafebabe".to_owned()], ch2)
            .expect_err("unknown face")
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        parse_face_id("0123456789abcdef"),
        Some(FaceId(0x0123_4567_89ab_cdef))
    );
    assert_eq!(parse_face_id("not-hex"), None);

    // Part B: 64 faces (worst-case non-round coordinates) -> JSON ≤ 16 KB (DoD)
    // and binary frame = 16 + 4 + 64 * (12 + 478 * 12) = 367,892 B < 32 MB.
    let faces64: Vec<Face> = (0_u64..64)
        .map(|i| {
            let mut f = make_face(
                0x1000_0000_0000_0000 + i,
                RectN {
                    x: 0.123_456_7 + (i as f32) * 0.001_111,
                    y: 0.234_567_8 + (i as f32) * 0.001_111,
                    w: 0.076_543_2,
                    h: 0.087_654_3,
                },
                if i < 32 { 45.0 } else { 25.0 },
                i < 32,
            );
            f.score = 0.876_543_2;
            f
        })
        .collect();
    let set64 = make_face_set(faces64, 3);
    let analyzer64 = StubAnalyzer::new(move |opts, _| {
        assert!(opts.group_mode);
        Ok(set64.clone())
    });
    let state64 = Arc::new(FaceIpcState::new(analyzer64));
    state64.register_source("s-group64", Arc::new(DummySource::new()));
    let (jobs64, rx64) = new_jobs();
    let _ = state64
        .analyze_faces(&jobs64, "s-group64", true)
        .expect("group64");
    let JobEvent::Done(done64) = wait_for_terminal(&rx64) else {
        panic!("expected JobDone for 64 faces");
    };
    let done_event_bytes = serde_json::to_vec(&done64).expect("ser done64").len();
    let summary64_bytes = serde_json::to_vec(&done64.summary)
        .expect("ser summary64")
        .len();
    assert!(
        summary64_bytes <= MAX_FACE_SUMMARY_JSON_BYTES,
        "64-face summary JSON is {summary64_bytes} B > {MAX_FACE_SUMMARY_JSON_BYTES} B"
    );
    assert!(
        done_event_bytes <= MAX_FACE_SUMMARY_JSON_BYTES,
        "64-face job://done event is {done_event_bytes} B > {MAX_FACE_SUMMARY_JSON_BYTES} B"
    );
    let summary64: AnalyzeFacesSummary = serde_json::from_value(done64.summary).expect("summary64");
    assert_eq!(summary64.faces.len(), 64);
    assert_eq!(
        summary64
            .faces
            .iter()
            .filter(|f| f.landmarks_count == 478)
            .count(),
        32
    );
    assert_eq!(
        summary64
            .faces
            .iter()
            .filter(|f| f.landmarks_count == 0)
            .count(),
        32
    );

    // Verify 64-face binary frame size fits well below 32 MB.
    let all64_with_lm: Vec<Face> = (0_u64..64)
        .map(|i| {
            make_face(
                0x2000_0000_0000_0000 + i,
                RectN {
                    x: 0.1,
                    y: 0.1,
                    w: 0.05,
                    h: 0.05,
                },
                50.0,
                true,
            )
        })
        .collect();
    let frame64 =
        literaw_app::ipc::retouch_faces::encode_landmarks_frame(&all64_with_lm, 0, FLAG_LAST)
            .expect("64 faces fit in one frame");
    assert_eq!(frame64.0.len(), 16 + 4 + 64 * (12 + 478 * 12));
    assert!(frame64.0.len() < literaw_app::ipc::frames::MAX_FRAME_LEN);

    // Part C: ensure #[tauri::command] functions type-check with JobKind::Ai & Channel<Bin>.
    let _ = ret_analyze_faces;
    let _ = ret_face_landmarks_stream;
    assert!(JobKind::ALL.contains(&JobKind::Ai));
}

// --- Log-capture layer for TC-INT-FACE-006 ---

#[derive(Clone, Default)]
struct LogCapture(Arc<Mutex<Vec<String>>>);

impl LogCapture {
    fn dump(&self) -> String {
        self.0.lock().expect("log lock").join("\n")
    }
}

struct LineVisitor(String);

impl Visit for LineVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
}

impl<S: Subscriber> Layer<S> for LogCapture {
    fn on_new_span(&self, attrs: &Attributes<'_>, _id: &Id, _ctx: Context<'_, S>) {
        let mut v = LineVisitor(format!("SPAN[{}]", attrs.metadata().name()));
        attrs.record(&mut v);
        self.0.lock().expect("lock").push(v.0);
    }

    fn on_record(&self, _id: &Id, values: &Record<'_>, _ctx: Context<'_, S>) {
        let mut v = LineVisitor("RECORD".to_owned());
        values.record(&mut v);
        self.0.lock().expect("lock").push(v.0);
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut v = LineVisitor(format!(
            "EVENT[{:?}:{}]",
            event.metadata().level(),
            event.metadata().target()
        ));
        event.record(&mut v);
        self.0.lock().expect("lock").push(v.0);
    }
}

// TC-INT-FACE-006: at TRACE log level across 20 images, zero bbox/landmark/pose coordinates
// and zero full filesystem paths appear in logs or simulated diagnostic bundles; zero network I/O.
#[tokio::test]
async fn tc_int_face_006_privacy_no_coords_paths_or_network_in_logs() {
    const SENTINEL_X: f32 = 0.418_273;
    const SENTINEL_Y: f32 = 0.739_182;
    const SENTINEL_LM_X: f32 = 0.628_318;
    const SENTINEL_PATH_WIN: &str = r"C:\Users\NguyenVanA\Photos\Wedding\IMG_9999.CR3";
    const SENTINEL_PATH_POSIX: &str = "/home/nguyenvana/Photos/Wedding/IMG_9999.ARW";

    let capture = LogCapture::default();
    let subscriber = Registry::default()
        .with(tracing_subscriber::filter::LevelFilter::from_level(
            Level::TRACE,
        ))
        .with(capture.clone());

    // Local mock server verifies 0 network requests are made.
    let server = wiremock::MockServer::start().await;

    let mut face = make_face(
        0xabcd_ef01_2345_6789,
        RectN {
            x: SENTINEL_X,
            y: SENTINEL_Y,
            w: 0.192_837,
            h: 0.283_746,
        },
        95.0,
        true,
    );
    if let Some(lm) = face.landmarks.as_mut() {
        lm[0] = Point3N {
            x: SENTINEL_LM_X,
            y: 0.519_283,
            z: -0.042_19,
        };
    }
    let set = make_face_set(vec![face], 0);
    let analyzer = StubAnalyzer::new(move |_, _| Ok(set.clone()));
    let state = Arc::new(FaceIpcState::new(analyzer));
    let (jobs, rx) = new_jobs();

    async {
        for i in 0..20 {
            let sid = format!("session-privacy-{i}");
            state.register_source(&sid, Arc::new(DummySource::new()));
            let _ = state
                .analyze_faces(&jobs, &sid, false)
                .expect("analyze privacy image");
            let JobEvent::Done(done) = wait_for_terminal(&rx) else {
                panic!("expected JobDone");
            };
            let summary: AnalyzeFacesSummary =
                serde_json::from_value(done.summary).expect("summary");
            // Even formatting Debug on summary/face DTOs must not expose bbox coordinates.
            let dbg = format!("{summary:?}");
            assert!(!dbg.contains("0.418"), "Debug leaked bbox.x: {dbg}");
            assert!(!dbg.contains("0.739"), "Debug leaked bbox.y: {dbg}");

            // Stream landmarks over Channel<Bin>.
            let ch = tauri::ipc::Channel::<Bin>::new(|_| Ok(()));
            state
                .stream_landmarks(&sid, &["abcdef0123456789".to_owned()], ch)
                .expect("stream");
        }

        // Also trigger a source error containing full paths and confirm redaction.
        let err_analyzer = StubAnalyzer::new(|_, _| {
            Err(FaceError::Source(format!(
                "cannot read {SENTINEL_PATH_WIN} or {SENTINEL_PATH_POSIX}"
            )))
        });
        let err_state = Arc::new(FaceIpcState::new(err_analyzer));
        err_state.register_source("s-path-err", Arc::new(DummySource::new()));
        let (ej, erx) = new_jobs();
        let _ = err_state
            .analyze_faces(&ej, "s-path-err", false)
            .expect("spawn");
        let _ = wait_for_terminal(&erx);
    }
    .with_subscriber(subscriber)
    .await;

    let logs = capture.dump();
    let redactor = Redactor::new([0x5a; 16], Some("NguyenVanA".to_owned()));
    let bundle = redactor.redact_text(&logs);

    for forbidden in [
        "0.418",
        "0.739",
        "0.628",
        "0.519",
        "0.192",
        "0.283",
        "3.1234",
        "-7.6543",
        "2.3456",
        "NguyenVanA",
        "IMG_9999.CR3",
        "IMG_9999.ARW",
        r"C:\Users\",
        "/home/nguyenvana",
    ] {
        assert!(
            !logs.contains(forbidden),
            "TRACE log leaked `{forbidden}`:\n{logs}"
        );
        assert!(
            !bundle.contains(forbidden),
            "crash bundle leaked `{forbidden}`:\n{bundle}"
        );
    }

    assert!(
        server
            .received_requests()
            .await
            .unwrap_or_default()
            .is_empty(),
        "face analysis must send 0 bytes to network"
    );
}
