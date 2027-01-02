//! SPEC-M05 T-M05-12 — A05 CPU background scheduling & interactive slider priority (REQ-M05-15, AC-M05-10).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use literaw_ai::face::{Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, FaceError};
use literaw_ai::parsing::ParseError;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use literaw_app::ipc::mask_ai::{
    MaskAiOptions, MaskAiResult, MaskAiTask, SceneSegInput, generate_scene_mask,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::thumbnail::PriorityGate;
use literaw_core::analysis::seg::{
    SegSchedule, classic_sky, interactive_thread_cap, physical_cores,
};
use literaw_core::graph::{AiCachePort, CacheKey, Roi, scheduler::SETTLE};
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use tokio_util::sync::CancellationToken;

/// Synthetic sky-top / textured-ground landscape image for `classic_sky`.
fn make_sky_rgb8(w: u32, h: u32) -> Vec<u8> {
    let mut rgb8 = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        let is_sky = y < h / 2;
        for x in 0..w {
            let idx = ((y * w + x) * 3) as usize;
            if is_sky {
                rgb8[idx] = 80;
                rgb8[idx + 1] = 150;
                rgb8[idx + 2] = 240;
            } else {
                let tex = ((x.wrapping_mul(17) ^ y.wrapping_mul(31)) % 35) as u8;
                rgb8[idx] = 45 + tex;
                rgb8[idx + 1] = 75 + tex;
                rgb8[idx + 2] = 35 + tex / 2;
            }
        }
    }
    rgb8
}

struct SkySource {
    w: u32,
    h: u32,
    rgb8: Vec<u8>,
}

impl SkySource {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            rgb8: make_sky_rgb8(w, h),
        }
    }
}

impl AnalysisSource for SkySource {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Ok(AnalysisImage {
            w: self.w,
            h: self.h,
            rgb8: self.rgb8.clone(),
            space: AnalysisSpace {
                width_px_full: self.w,
                height_px_full: self.h,
                orientation: 1,
                lens_profile_hash: [0; 32],
            },
            exposure_gain: 1.0,
            ctx_hash: [0xA5; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w * h * 3) as usize])
    }
}

#[derive(Default)]
struct MemCache(Mutex<HashMap<CacheKey, Vec<u8>>>);

impl AiCachePort for MemCache {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(key).cloned()
    }

    fn put(&self, key: CacheKey, bytes: &[u8]) {
        self.0.lock().unwrap().insert(key, bytes.to_vec());
    }
}

struct ChannelSink(mpsc::Sender<JobEvent>);

impl JobEventSink for ChannelSink {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

// TC-PERF-SEG-002: A05 thread cap is max(1, physical_cores - 2) and its Rayon pool honors it.
#[test]
fn thread_cap_leaves_two_physical_cores_free() {
    assert_eq!(interactive_thread_cap(0), 1);
    assert_eq!(interactive_thread_cap(1), 1);
    assert_eq!(interactive_thread_cap(2), 1);
    assert_eq!(interactive_thread_cap(3), 1);
    assert_eq!(interactive_thread_cap(4), 2);
    assert_eq!(interactive_thread_cap(8), 6);
    assert_eq!(interactive_thread_cap(16), 14);
    assert_eq!(interactive_thread_cap(32), 30);

    let cores = physical_cores();
    assert!(cores >= 1);
    let expected = interactive_thread_cap(cores);

    let gate = Arc::new(PriorityGate::default());
    let schedule = SegSchedule::for_gate(gate);
    assert_eq!(schedule.max_threads(), expected);

    let cancel = CancellationToken::new();
    let ran = schedule
        .run(&cancel, || Ok(true))
        .expect("scheduled pool run");
    assert!(ran);
}

// TC-PERF-SEG-002: A05 yields at stage boundaries while a session is interacting, then resumes
// after SETTLE and produces bit-identical output to unscheduled classic_sky.
#[test]
fn a05_yields_at_stage_boundary_while_interacting() {
    let (w, h) = (128, 96);
    let rgb8 = Arc::new(make_sky_rgb8(w, h));
    let cancel = CancellationToken::new();
    let reference = classic_sky(&rgb8, w, h, &cancel).expect("reference classic_sky");

    let gate = Arc::new(PriorityGate::default());
    let finished = Arc::new(AtomicBool::new(false));
    let drag = gate.interacting();

    let worker = {
        let gate = Arc::clone(&gate);
        let rgb8 = Arc::clone(&rgb8);
        let finished = Arc::clone(&finished);
        let cancel = cancel.clone();
        thread::spawn(move || {
            let schedule = SegSchedule::for_gate(gate);
            let plane = schedule.run(&cancel, || classic_sky(&rgb8, w, h, &cancel))?;
            finished.store(true, Ordering::SeqCst);
            Ok::<_, ParseError>(plane)
        })
    };

    thread::sleep(Duration::from_millis(80));
    assert!(
        !finished.load(Ordering::SeqCst),
        "A05 must yield at stage boundary while interacting"
    );

    let released = Instant::now();
    drop(drag);
    let plane = worker
        .join()
        .expect("worker panicked")
        .expect("scheduled classic_sky");
    assert!(
        released.elapsed() >= SETTLE,
        "A05 resumed before SETTLE elapsed: {:?}",
        released.elapsed()
    );
    assert_eq!(plane.data, reference.data);
    assert_eq!(plane.confidence.to_bits(), reference.confidence.to_bits());
}

// TC-PERF-SEG-002: cancelling A05 while yielded at a stage boundary returns Cancelled within 200 ms.
#[test]
fn a05_cancels_promptly_while_yielded() {
    let (w, h) = (128, 96);
    let rgb8 = Arc::new(make_sky_rgb8(w, h));
    let gate = Arc::new(PriorityGate::default());
    let cancel = CancellationToken::new();
    let _drag = gate.interacting();

    let worker = {
        let gate = Arc::clone(&gate);
        let rgb8 = Arc::clone(&rgb8);
        let cancel = cancel.clone();
        thread::spawn(move || {
            let schedule = SegSchedule::for_gate(gate);
            schedule.run(&cancel, || classic_sky(&rgb8, w, h, &cancel))
        })
    };

    thread::sleep(Duration::from_millis(60));
    assert!(!worker.is_finished());

    let cancelled_at = Instant::now();
    cancel.cancel();
    let res = worker.join().expect("worker panicked");
    let elapsed = cancelled_at.elapsed();
    assert!(matches!(res, Err(ParseError::Cancelled)));
    assert!(
        elapsed < Duration::from_millis(200),
        "cancel while yielded took {elapsed:?} (>= 200 ms)"
    );
}

// TC-PERF-SEG-002: production `generate_scene_mask` through `SessionRegistry` uses the shared
// `PriorityGate`, pausing while the session interacts and completing once interaction settles.
#[test]
fn scene_mask_job_respects_session_priority_gate() {
    let sessions = SessionRegistry::default();
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(ChannelSink(tx)));
    let view = Roi {
        x: 0,
        y: 0,
        w: 128,
        h: 96,
    };
    let store = ParamStore::new(DevelopParams::default(), SourceKind::Raw);
    let (history, _changes) = mpsc::channel();
    sessions.open(EditSession::new(
        "s-interactive",
        "img-interactive",
        store,
        (view, 1),
        history,
        |_| {},
    ));
    let session = sessions.get("s-interactive").expect("open session");

    let drag = sessions.gate().interacting();
    let input = SceneSegInput {
        source: Arc::new(SkySource::new(128, 96)),
        faces: None,
        segmenter: None,
        cache: Arc::new(MemCache::default()),
        ctx_hash: Some([0xA5; 32]),
    };
    let started = generate_scene_mask(
        session,
        &jobs,
        MaskAiTask::Sky,
        &MaskAiOptions::default(),
        input,
    )
    .expect("start scene job");
    let job_id = match started {
        MaskAiResult::Job(j) => j.job_id,
        MaskAiResult::Cached(_) => panic!("expected background job on cache miss"),
    };

    // While `drag` is held, the job must not complete.
    let deadline = Instant::now() + Duration::from_millis(120);
    while Instant::now() < deadline {
        if let Ok(event) = rx.recv_timeout(Duration::from_millis(15)) {
            assert!(
                !matches!(event, JobEvent::Done { .. }),
                "scene job completed while session was interacting"
            );
        }
    }

    drop(drag);

    let done_deadline = Instant::now() + Duration::from_secs(5);
    let mut done_summary = None;
    while Instant::now() < done_deadline {
        if let Ok(JobEvent::Done(done)) = rx.recv_timeout(Duration::from_millis(50))
            && done.job_id == job_id
        {
            done_summary = Some(done.summary);
            break;
        }
    }
    let summary = done_summary.expect("scene job did not complete after drag ended");
    assert_eq!(summary["kind"], "ai.mask");
    assert_eq!(summary["task"], "sky");
}

/// Simulates one interactive CPU preview frame (~few ms of per-pixel exposure/tone work).
fn simulate_interactive_frame(buf: &mut [[f32; 4]], gain: f32) -> f32 {
    let mut acc = 0.0f32;
    for px in buf.iter_mut() {
        let r = (px[0] * gain).clamp(0.0, 1.0);
        let g = (px[1] * gain).clamp(0.0, 1.0);
        let b = (px[2] * gain).clamp(0.0, 1.0);
        px[0] = r;
        px[1] = g;
        px[2] = b;
        acc += r + g + b;
    }
    acc
}

fn p95_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    let idx = (samples.len() * 95).div_ceil(100).saturating_sub(1);
    samples[idx.min(samples.len() - 1)]
}

// TC-PERF-SEG-002: slider drag frame p95 with background A05 CPU <= 1.1 * baseline.
#[test]
#[ignore = "timing; run on an idle machine with --release -- --ignored --nocapture"]
fn slider_p95_with_background_a05_cpu() {
    const WARMUP: u16 = 5;
    const FRAMES: u16 = 40;
    const FRAME_W: usize = 1024;
    const FRAME_H: usize = 683;

    let gate = Arc::new(PriorityGate::default());
    let mut frame_buf = vec![[0.25f32, 0.35, 0.45, 1.0]; FRAME_W * FRAME_H];

    // Warmup interactive render.
    for i in 0..WARMUP {
        let _busy = gate.interacting();
        let gain = 0.95 + 0.01 * f32::from(i);
        std::hint::black_box(simulate_interactive_frame(&mut frame_buf, gain));
    }
    thread::sleep(SETTLE + Duration::from_millis(20));

    // Baseline p95 without background A05.
    let mut baseline = Vec::with_capacity(usize::from(FRAMES));
    for i in 0..FRAMES {
        let t0 = Instant::now();
        {
            let _busy = gate.interacting();
            let gain = 0.95 + 0.002 * f32::from(i);
            std::hint::black_box(simulate_interactive_frame(&mut frame_buf, gain));
        }
        baseline.push(t0.elapsed().as_secs_f64() * 1e3);
        thread::sleep(Duration::from_millis(10));
    }
    let baseline_p95 = p95_ms(baseline);

    thread::sleep(SETTLE + Duration::from_millis(20));

    // Start background A05 (`classic_sky` at 2048x1365) through SegSchedule.
    let sky_rgb8 = Arc::new(make_sky_rgb8(2048, 1365));
    let cancel = CancellationToken::new();
    let started = Arc::new(AtomicBool::new(false));
    let bg = {
        let gate = Arc::clone(&gate);
        let sky_rgb8 = Arc::clone(&sky_rgb8);
        let cancel = cancel.clone();
        let started = Arc::clone(&started);
        thread::spawn(move || {
            let schedule = SegSchedule::for_gate(gate);
            started.store(true, Ordering::SeqCst);
            while !cancel.is_cancelled() {
                let _ = schedule.run(&cancel, || classic_sky(&sky_rgb8, 2048, 1365, &cancel));
            }
        })
    };
    while !started.load(Ordering::SeqCst) {
        thread::yield_now();
    }
    // Let A05 enter its first stage before the drag starts.
    thread::sleep(Duration::from_millis(15));

    let mut concurrent = Vec::with_capacity(usize::from(FRAMES));
    for i in 0..FRAMES {
        let t0 = Instant::now();
        {
            let _busy = gate.interacting();
            let gain = 0.95 + 0.002 * f32::from(i);
            std::hint::black_box(simulate_interactive_frame(&mut frame_buf, gain));
        }
        concurrent.push(t0.elapsed().as_secs_f64() * 1e3);
        thread::sleep(Duration::from_millis(10));
    }
    let concurrent_p95 = p95_ms(concurrent);

    cancel.cancel();
    bg.join().expect("bg worker panicked");

    let ratio = concurrent_p95 / baseline_p95.max(1e-6);
    println!(
        "TC-PERF-SEG-002 (2048x1365 A05 bg, cap={} threads of {} physical cores): \
         baseline p95 = {baseline_p95:.3} ms, concurrent p95 = {concurrent_p95:.3} ms, ratio = {ratio:.3}x",
        interactive_thread_cap(physical_cores()),
        physical_cores()
    );
    assert!(
        ratio <= 1.10,
        "concurrent p95 ({concurrent_p95:.3} ms) exceeded 1.10x baseline ({baseline_p95:.3} ms), ratio = {ratio:.3}x"
    );
}
