//! Integration tests for the IPC job framework (SPEC-F04, T-F04-06).
//! Covers TC-INT-IPC-005, TC-INT-IPC-007, and TC-INT-IPC-013.

use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_app::ipc::events::{MAX_EVENT_PAYLOAD, check_event_size};
use literaw_app::ipc::jobs::{
    JOB_EVENT_NAMES, JobCancelled, JobDone, JobEvent, JobEventSink, JobFailed, JobId, JobKind,
    JobPauseReason, JobPaused, JobProgress, JobQueueChanged, JobQueueState, JobRegistry, JobState,
    QueuedJob,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri_specta::Event;

#[derive(Debug, Default)]
struct RecordingSink {
    events: Mutex<Vec<(Instant, JobEvent)>>,
}

impl RecordingSink {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn snapshot(&self) -> Vec<(Instant, JobEvent)> {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn terminal_counts(&self) -> HashMap<JobId, Vec<&'static str>> {
        let mut counts: HashMap<JobId, Vec<&'static str>> = HashMap::new();
        for (_, ev) in self.snapshot() {
            match ev {
                JobEvent::Done(e) => counts.entry(e.job_id).or_default().push("done"),
                JobEvent::Failed(e) => counts.entry(e.job_id).or_default().push("failed"),
                JobEvent::Cancelled(e) => counts.entry(e.job_id).or_default().push("cancelled"),
                JobEvent::Progress(_) | JobEvent::Paused(_) | JobEvent::QueueChanged(_) => {}
            }
        }
        counts
    }
}

impl JobEventSink for RecordingSink {
    fn emit(&self, event: JobEvent) {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((Instant::now(), event));
    }
}

/// Deterministic LCG so tests stay reproducible without adding a `rand` dependency.
fn next_u32(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 32) as u32
}

// TC-INT-IPC-005: 100 jobs with mixed done/fail/cancel/panic outcomes each emit exactly one
// terminal event, start returns within 20 ms (p95), and every JobId is unique.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hundred_random_jobs_each_emit_exactly_one_terminal_event() {
    let sink = RecordingSink::new();
    let registry = JobRegistry::with_sink(Arc::<RecordingSink>::clone(&sink));
    let mut seed = 0x5EED_F046_u64;
    let mut ids = Vec::with_capacity(100);
    let mut start_latencies = Vec::with_capacity(100);
    let mut join_handles = Vec::with_capacity(100);
    let mut panicked_ids = BTreeSet::new();

    for i in 0..100_u32 {
        let kind = JobKind::ALL[(i as usize) % JobKind::ALL.len()];
        let outcome = next_u32(&mut seed) % 4;

        let t0 = Instant::now();
        let mut handle = registry.start(kind);
        start_latencies.push(t0.elapsed());

        let id = handle.id().clone();
        ids.push(id.clone());
        if outcome == 3 {
            panicked_ids.insert(id.clone());
        }

        let reg = registry.clone();
        join_handles.push(tokio::spawn(async move {
            handle.progress(1, 50);
            match outcome {
                0 => handle.done(serde_json::json!({ "index": i })),
                1 => handle.fail(IpcError::new(ErrorCode::ExportDisk)),
                2 => {
                    let _ = reg.cancel(&id);
                    if handle.token().is_cancelled() {
                        handle.cancelled();
                    }
                }
                _ => {
                    // Simulated async panic (CHG-010): Drop must emit job://failed (E_UNKNOWN).
                    panic!("simulated worker panic #{i}");
                }
            }
        }));
    }

    for jh in join_handles {
        let _ = jh.await;
    }

    // Every JobId must be unique and follow the `j_<base32>` shape.
    let unique: BTreeSet<&JobId> = ids.iter().collect();
    assert_eq!(unique.len(), 100);
    for id in &ids {
        let tail = id.0.strip_prefix("j_").expect("j_ prefix");
        assert!(
            !tail.is_empty()
                && tail
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
            "invalid JobId: {}",
            id.0
        );
    }

    // p95 start latency <= 20 ms (AC-F04-08).
    start_latencies.sort_unstable();
    let p95 = start_latencies[94];
    assert!(
        p95 <= Duration::from_millis(if cfg!(debug_assertions) { 200 } else { 20 }),
        "start() p95 {p95:?} over budget"
    );

    // Exactly one terminal event per job.
    let counts = sink.terminal_counts();
    for id in &ids {
        let terminals = counts.get(id).map_or(&[][..], Vec::as_slice);
        assert_eq!(
            terminals.len(),
            1,
            "job {} expected 1 terminal event, got {terminals:?}",
            id.0
        );
    }

    // Every panicked job emitted JobFailed with ErrorCode::Unknown.
    for (_, ev) in sink.snapshot() {
        if let JobEvent::Failed(f) = ev
            && panicked_ids.contains(&f.job_id)
        {
            assert_eq!(f.error.code, ErrorCode::Unknown);
        }
    }

    // Registry holds no leftover active jobs.
    assert!(registry.list().is_empty());
    assert!(registry.queue_state().jobs.is_empty());
}

// TC-INT-IPC-005 (CHG-010): an uncaught panic inside a spawned async task holding JobHandle
// still emits exactly one `job://failed` with `E_UNKNOWN` and removes the job.
#[tokio::test]
async fn async_task_panic_emits_single_failed_event_and_cleans_up() {
    let sink = RecordingSink::new();
    let registry = JobRegistry::with_sink(Arc::<RecordingSink>::clone(&sink));
    let mut handle = registry.start(JobKind::Ai);
    let id = handle.id().clone();

    let err = tokio::spawn(async move {
        handle.progress(1, 5);
        panic!("boom inside async job");
    })
    .await
    .expect_err("task should panic");
    assert!(err.is_panic());

    let counts = sink.terminal_counts();
    assert_eq!(
        counts.get(&id).map(Vec::as_slice),
        Some(["failed"].as_slice())
    );
    let failed = sink.snapshot().into_iter().find_map(|(_, ev)| match ev {
        JobEvent::Failed(f) if f.job_id == id => Some(f),
        _ => None,
    });
    let failed = failed.expect("JobFailed emitted");
    assert_eq!(failed.error.code, ErrorCode::Unknown);
    assert!(registry.list().is_empty());
}

// TC-INT-IPC-007: cancelling a simulated 50 ms tile export job stops it in <= 200 ms,
// emits exactly one `job://cancelled`, and removes its `.tmp` file.
#[tokio::test]
async fn cancel_tile_job_stops_within_200ms_and_removes_tmp_file() {
    let sink = RecordingSink::new();
    let registry = JobRegistry::with_sink(Arc::<RecordingSink>::clone(&sink));
    let mut handle = registry.start(JobKind::ExportSingle);
    let id = handle.id().clone();

    let tmp_path = std::env::temp_dir().join(format!(
        "literaw-job-cancel-{}-{}.tmp",
        std::process::id(),
        id.0
    ));
    std::fs::write(&tmp_path, b"partial-tile-data").expect("write tmp file");
    let worker_tmp = tmp_path.clone();

    let worker = tokio::spawn(async move {
        let token = handle.token().clone();
        for tile in 0..100_u32 {
            tokio::select! {
                () = token.cancelled() => {
                    let _ = std::fs::remove_file(&worker_tmp);
                    handle.cancelled();
                    return;
                }
                () = tokio::time::sleep(Duration::from_millis(50)) => {
                    handle.progress(tile + 1, 100);
                }
            }
        }
        handle.done(serde_json::json!({}));
    });

    // Let the worker enter its first tile.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let cancelled_at = Instant::now();
    registry.cancel(&id).expect("cancel active job");
    worker.await.expect("worker join");

    let cancel_ts = sink
        .snapshot()
        .into_iter()
        .find_map(|(ts, ev)| match ev {
            JobEvent::Cancelled(c) if c.job_id == id => Some(ts),
            _ => None,
        })
        .expect("job://cancelled emitted");
    let elapsed = cancel_ts.saturating_duration_since(cancelled_at);
    assert!(
        elapsed <= Duration::from_millis(if cfg!(debug_assertions) { 2_000 } else { 200 }),
        "cancel took {elapsed:?}, over budget"
    );
    assert!(!tmp_path.exists(), ".tmp file must be removed on cancel");
    assert_eq!(
        sink.terminal_counts().get(&id).map(Vec::as_slice),
        Some(["cancelled"].as_slice())
    );

    // Cancelling an already-finished or unknown job returns E_NOT_FOUND.
    let err = registry.cancel(&id).expect_err("finished job");
    assert_eq!(err.code, ErrorCode::NotFound);
    let err = registry
        .cancel(&JobId("j_missing".to_owned()))
        .expect_err("unknown job");
    assert_eq!(err.code, ErrorCode::NotFound);
}

fn tag_for_job(ev: &JobEvent, id: &JobId) -> Option<&'static str> {
    match ev {
        JobEvent::QueueChanged(q) => {
            q.0.jobs
                .iter()
                .find(|j| j.job_id == *id)
                .and_then(|j| match j.state {
                    JobState::Queued => Some("queue:queued"),
                    JobState::Running => Some("queue:running"),
                    JobState::Paused => Some("queue:paused"),
                    _ => None,
                })
        }
        JobEvent::Progress(p) if p.job_id == *id => Some("progress"),
        JobEvent::Paused(p) if p.job_id == *id => Some("paused"),
        JobEvent::Done(d) if d.job_id == *id => Some("done"),
        _ => None,
    }
}

// TC-INT-IPC-013: queued -> running -> progress -> paused -> resumed -> progress -> done
// preserves event ordering, keeps exactly one terminal event per job, and enforces invalid state
// transitions.
#[tokio::test]
async fn queued_paused_resumed_sequence_and_single_terminal() {
    assert!(!JobState::Queued.is_terminal());
    assert!(!JobState::Running.is_terminal());
    assert!(!JobState::Paused.is_terminal());
    assert!(JobState::Done.is_terminal());
    assert!(JobState::Failed.is_terminal());
    assert!(JobState::Cancelled.is_terminal());

    let sink = RecordingSink::new();
    let registry = JobRegistry::with_sink(Arc::<RecordingSink>::clone(&sink));

    let running = registry.start(JobKind::ExportSingle);
    let running_id = running.id().clone();

    let mut queued = registry.enqueue(JobKind::ExportBatch);
    let queued_id = queued.id().clone();

    // Invalid transitions while Queued.
    assert_eq!(
        queued
            .pause(JobPauseReason::User)
            .expect_err("cannot pause queued")
            .code,
        ErrorCode::InvalidState
    );
    assert_eq!(
        queued.resume().expect_err("cannot resume queued").code,
        ErrorCode::InvalidState
    );

    // Queue state lists both jobs with position Some(0) for the queued batch job.
    let qs = registry.queue_state();
    assert_eq!(qs.max_concurrent_exports, 1);
    let q_entry = qs
        .jobs
        .iter()
        .find(|j| j.job_id == queued_id)
        .expect("queued job present");
    assert_eq!(q_entry.state, JobState::Queued);
    assert_eq!(q_entry.position, Some(0));

    // Begin -> progress -> pause -> resume -> progress -> done.
    queued.begin().expect("begin queued job");
    assert_eq!(
        queued.begin().expect_err("already running").code,
        ErrorCode::InvalidState
    );
    assert_eq!(
        queued.resume().expect_err("cannot resume running").code,
        ErrorCode::InvalidState
    );

    queued.progress(1, 10);
    queued.pause(JobPauseReason::User).expect("pause running");
    assert_eq!(
        queued
            .pause(JobPauseReason::Disk)
            .expect_err("already paused")
            .code,
        ErrorCode::InvalidState
    );

    queued.resume().expect("resume paused");
    // Wait past the 100 ms progress throttle window so the post-resume progress is emitted.
    tokio::time::sleep(Duration::from_millis(110)).await;
    queued.progress(2, 10);
    queued.done(serde_json::json!({ "ok": 10 }));
    running.done(serde_json::json!({ "ok": 1 }));

    let snap = sink.snapshot();
    assert!(snap.iter().any(|(_, ev)| matches!(
        ev,
        JobEvent::Paused(p) if p.job_id == queued_id && p.reason == JobPauseReason::User
    )));
    let tags: Vec<&'static str> = snap
        .iter()
        .filter_map(|(_, ev)| tag_for_job(ev, &queued_id))
        .collect();

    assert_eq!(
        tags,
        vec![
            "queue:queued",
            "queue:running",
            "progress",
            "paused",
            "queue:paused",
            "queue:running",
            "progress",
            "done",
        ]
    );

    let counts = sink.terminal_counts();
    assert_eq!(counts.get(&running_id).map(Vec::len), Some(1));
    assert_eq!(counts.get(&queued_id).map(Vec::len), Some(1));
}

// TC-INT-IPC-013: JobKind wire values match the exact 14 entries in REQ-F04-21.
#[test]
fn job_kinds_match_req_f04_21() {
    let actual_kinds: BTreeSet<String> = JobKind::ALL
        .iter()
        .map(|k| {
            serde_json::to_value(k)
                .expect("ser kind")
                .as_str()
                .expect("kind str")
                .to_owned()
        })
        .collect();
    let expected_kinds: BTreeSet<String> = [
        "export.single",
        "export.batch",
        "batch.sync",
        "batch.match",
        "batch.autosync",
        "batch.face_group",
        "scan",
        "ai",
        "download",
        "thumbnail",
        "gpu.switch",
        "cache.scan",
        "cache.clear",
        "paths.move",
        "preset.import_xmp",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(actual_kinds, expected_kinds);
}

// TC-INT-IPC-013 (REQ-F04-10/21): progress events are throttled to <= 10/s per job
// while registry.list() still reflects the latest counters.
#[tokio::test]
async fn progress_is_throttled_to_at_most_10_per_second() {
    let sink = RecordingSink::new();
    let registry = JobRegistry::with_sink(Arc::<RecordingSink>::clone(&sink));
    let mut handle = registry.start(JobKind::Scan);
    let id = handle.id().clone();

    for i in 1..=200_u32 {
        handle.progress(i, 400);
    }
    tokio::time::sleep(Duration::from_millis(115)).await;
    for i in 201..=400_u32 {
        handle.progress(i, 400);
    }

    let brief = registry
        .list()
        .into_iter()
        .find(|b| b.job_id == id)
        .expect("active job in list");
    assert_eq!((brief.done, brief.total), (400, 400));

    handle.done(serde_json::json!({}));

    let progress_times: Vec<Instant> = sink
        .snapshot()
        .into_iter()
        .filter_map(|(ts, ev)| match ev {
            JobEvent::Progress(p) if p.job_id == id => Some(ts),
            _ => None,
        })
        .collect();
    assert_eq!(
        progress_times.len(),
        2,
        "expected 2 throttled progress events"
    );
    assert!(
        progress_times[1].saturating_duration_since(progress_times[0])
            >= Duration::from_millis(100)
    );
}

// Contract check: all 6 job events use `job://<name>` wire names, camelCase fields, and <= 16 KB.
#[test]
fn job_events_wire_format_and_size_limit() {
    let id = JobId("j_0123456789abcdef".to_owned());
    let progress = JobProgress {
        job_id: id.clone(),
        kind: JobKind::ExportBatch,
        done: 5,
        total: 100,
        eta_s: Some(12.5),
        current: Some("img_0001".to_owned()),
    };
    let done = JobDone {
        job_id: id.clone(),
        summary: serde_json::json!({ "exported": 100 }),
    };
    let failed = JobFailed {
        job_id: id.clone(),
        error: IpcError::new(ErrorCode::ExportDisk),
        image_id: Some("img_0042".to_owned()),
    };
    let cancelled = JobCancelled { job_id: id.clone() };
    let paused = JobPaused {
        job_id: id.clone(),
        reason: JobPauseReason::Conflict,
    };
    let queue_changed = JobQueueChanged(JobQueueState {
        jobs: vec![QueuedJob {
            job_id: id,
            kind: JobKind::ExportBatch,
            state: JobState::Queued,
            position: Some(0),
            done: 0,
            total: 100,
            eta_s: Some(60),
            errors: vec![("img_1".to_owned(), "E_EXPORT_DISK".to_owned())],
        }],
        max_concurrent_exports: 1,
    });

    let sizes = [
        (
            JobProgress::NAME,
            check_event_size(&progress).expect("size"),
        ),
        (JobDone::NAME, check_event_size(&done).expect("size")),
        (JobFailed::NAME, check_event_size(&failed).expect("size")),
        (
            JobCancelled::NAME,
            check_event_size(&cancelled).expect("size"),
        ),
        (JobPaused::NAME, check_event_size(&paused).expect("size")),
        (
            JobQueueChanged::NAME,
            check_event_size(&queue_changed).expect("size"),
        ),
    ];
    assert_eq!(sizes.len(), JOB_EVENT_NAMES.len());
    for (name, size) in sizes {
        assert!(name.starts_with("job://"), "bad event name: {name}");
        assert!(JOB_EVENT_NAMES.contains(&name), "missing {name}");
        assert!(size <= MAX_EVENT_PAYLOAD, "{name} exceeded 16 KB: {size}");
    }

    let pv = serde_json::to_value(&progress).expect("ser");
    assert_eq!(pv["jobId"], "j_0123456789abcdef");
    assert_eq!(pv["kind"], "export.batch");
    assert_eq!(pv["etaS"], 12.5);

    let fv = serde_json::to_value(&failed).expect("ser");
    assert_eq!(fv["imageId"], "img_0042");
    assert_eq!(fv["error"]["code"], "E_EXPORT_DISK");

    let qv = serde_json::to_value(&queue_changed).expect("ser");
    assert_eq!(qv["maxConcurrentExports"], 1);
    assert_eq!(qv["jobs"][0]["jobId"], "j_0123456789abcdef");
}
