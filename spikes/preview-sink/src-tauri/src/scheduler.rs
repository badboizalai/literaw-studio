//! Dedicated render thread and coalescing scheduler (always renders latest `gen`).
//!
//! Enforces SPEC-F02 REQ-F02-03 (coalescing), REQ-F02-10 (device-lost resilience & 1% validity rule),
//! and Constitution 3.4 (heavy GPU render/readback stays off the UI thread).

use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing_subscriber::layer::SubscriberExt;

use crate::renderer::{
    AdapterSummary, GpuLoadCalibration, RendererConfig, RendererError, SyntheticRenderer,
};
use crate::sink::{FrameHandle, FramePixels, PreviewSink, SessionId, SinkError};
use crate::telemetry::{SpanRecorder, SpanRecorderLayer};

/// Input event sent to the render scheduler.
#[derive(Debug, Clone, Copy)]
pub struct FrameRequest {
    /// Monotonically increasing generation number.
    pub frame_gen: u32,
    /// Mutation version matching `dev_set_params`.
    pub params_version: u64,
    /// `false` while dragging, `true` when settled.
    pub is_final: bool,
    /// Host timestamp when submitted.
    pub submitted_at: Instant,
}

impl FrameRequest {
    /// Creates a new request stamped with `Instant::now()`.
    #[must_use]
    pub fn new(frame_gen: u32, params_version: u64, is_final: bool) -> Self {
        Self {
            frame_gen,
            params_version,
            is_final,
            submitted_at: Instant::now(),
        }
    }
}

/// Configuration for [`RenderScheduler`].
#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    /// Renderer configuration (dimensions, backend, GPU load, device-lost hook).
    pub renderer: RendererConfig,
    /// Logical session identifier attached to presented frames.
    pub session_id: SessionId,
}

/// Summary statistics returned when [`RenderScheduler::shutdown`] completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerStats {
    /// Active GPU adapter metadata.
    pub adapter: AdapterSummary,
    /// Calibrated synthetic GPU load summary.
    pub calibration: GpuLoadCalibration,
    /// Total inputs submitted to the scheduler.
    pub inputs: u64,
    /// Total frames successfully rendered and presented to the sink.
    pub frames_presented: u64,
    /// Intermediate inputs superseded before render started (coalesced).
    pub frames_coalesced: u64,
    /// Frames dropped due to GPU device-lost, readback, or sink errors.
    pub frames_dropped_error: u64,
    /// Number of GPU device-lost / recovery events observed.
    pub device_lost_events: u64,
    /// Validity flag per REQ-F02-10: `false` if `> 1%` of attempted frames were dropped due to errors.
    pub valid: bool,
}

impl SchedulerStats {
    /// Evaluates REQ-F02-10 validity: `false` if error-dropped frames exceed 1% of attempted renders.
    #[must_use]
    pub const fn compute_valid(frames_presented: u64, frames_dropped_error: u64) -> bool {
        let attempted = frames_presented.saturating_add(frames_dropped_error);
        if attempted == 0 {
            return true;
        }
        // `frames_dropped_error / attempted <= 0.01` <=> `frames_dropped_error * 100 <= attempted`.
        frames_dropped_error.saturating_mul(100) <= attempted
    }
}

/// Errors produced by [`RenderScheduler`].
#[derive(Debug, Error)]
pub enum SchedulerError {
    /// Render thread failed to initialize wgpu renderer.
    #[error("renderer init failed: {0}")]
    Init(#[from] RendererError),
    /// Failed to spawn OS render thread.
    #[error("failed to spawn render thread: {0}")]
    Spawn(#[from] std::io::Error),
    /// Timed out waiting for the render thread to become idle.
    #[error("timed out waiting for render thread to become idle")]
    Timeout,
    /// Render thread terminated unexpectedly.
    #[error("render thread exited unexpectedly")]
    ThreadPanicked,
}

#[derive(Debug)]
struct SharedMailbox {
    pending: Option<FrameRequest>,
    pending_resize: Option<(u32, u32)>,
    pending_releases: Vec<u8>,
    busy: bool,
    shutdown: bool,
    inputs: u64,
    frames_coalesced: u64,
}

impl SharedMailbox {
    const fn new() -> Self {
        Self {
            pending: None,
            pending_resize: None,
            pending_releases: Vec::new(),
            busy: false,
            shutdown: false,
            inputs: 0,
            frames_coalesced: 0,
        }
    }
}

/// Owns the dedicated render thread and coalescing input mailbox.
pub struct RenderScheduler {
    mailbox: Arc<(Mutex<SharedMailbox>, Condvar)>,
    adapter: AdapterSummary,
    calibration: GpuLoadCalibration,
    handle: Option<JoinHandle<SchedulerStats>>,
}

impl RenderScheduler {
    /// Spawns a dedicated render thread without an isolated span recorder.
    ///
    /// # Errors
    /// Returns [`SchedulerError`] if thread spawn or wgpu initialization fails.
    pub fn spawn(cfg: SchedulerConfig, sink: Box<dyn PreviewSink>) -> Result<Self, SchedulerError> {
        Self::spawn_with_recorder(cfg, sink, None)
    }

    /// Spawns a dedicated render thread, optionally installing a thread-local [`SpanRecorderLayer`]
    /// so all `render`, `gpu_load`, `readback`, and `send` spans on the render thread are captured
    /// into `recorder`.
    ///
    /// # Errors
    /// Returns [`SchedulerError`] if thread spawn or wgpu initialization fails.
    pub fn spawn_with_recorder(
        cfg: SchedulerConfig,
        sink: Box<dyn PreviewSink>,
        recorder: Option<SpanRecorder>,
    ) -> Result<Self, SchedulerError> {
        let mailbox = Arc::new((Mutex::new(SharedMailbox::new()), Condvar::new()));
        let mailbox_worker = Arc::clone(&mailbox);

        let (init_tx, init_rx) = std::sync::mpsc::channel::<
            Result<(AdapterSummary, GpuLoadCalibration), RendererError>,
        >();

        let handle = thread::Builder::new()
            .name("spike-wgpu-render".to_owned())
            .spawn(move || {
                let _dispatch_guard = recorder.map(|rec| {
                    let subscriber =
                        tracing_subscriber::registry().with(SpanRecorderLayer::new(rec));
                    let guard = tracing::subscriber::set_default(subscriber);
                    tracing::callsite::rebuild_interest_cache();
                    guard
                });
                render_thread_main(cfg, sink, &mailbox_worker, &init_tx)
            })?;

        let (adapter, calibration) = match init_rx.recv() {
            Ok(Ok(info)) => info,
            Ok(Err(err)) => {
                let _ = handle.join();
                return Err(SchedulerError::Init(err));
            }
            Err(_) => {
                let _ = handle.join();
                return Err(SchedulerError::ThreadPanicked);
            }
        };

        Ok(Self {
            mailbox,
            adapter,
            calibration,
            handle: Some(handle),
        })
    }

    /// Active GPU adapter metadata.
    #[must_use]
    pub fn adapter_summary(&self) -> &AdapterSummary {
        &self.adapter
    }

    /// Calibrated GPU load parameters.
    #[must_use]
    pub const fn calibration(&self) -> GpuLoadCalibration {
        self.calibration
    }

    /// Submits a frame request. If a previous un-started request is still pending, it is replaced
    /// (coalesced) so the render thread always renders the latest generation.
    pub fn submit(&self, req: FrameRequest) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut guard) = lock.lock() {
            guard.inputs += 1;
            if guard.pending.replace(req).is_some() {
                guard.frames_coalesced += 1;
            }
            cv.notify_all();
        }
    }

    /// Queues a preview resize on the render thread.
    pub fn resize(&self, width: u32, height: u32) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut guard) = lock.lock() {
            guard.pending_resize = Some((width, height));
            cv.notify_all();
        }
    }

    /// Releases a Mode B ring slot on the render thread.
    pub fn release_slot(&self, slot: u8) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut guard) = lock.lock() {
            guard.pending_releases.push(slot);
            cv.notify_all();
        }
    }

    /// Blocks until no request is pending and the render thread is idle, or `timeout` elapses.
    ///
    /// # Errors
    /// Returns [`SchedulerError::Timeout`] if the render thread does not become idle in time.
    pub fn wait_idle(&self, timeout: Duration) -> Result<(), SchedulerError> {
        let (lock, cv) = &*self.mailbox;
        let deadline = Instant::now() + timeout;
        let Ok(mut guard) = lock.lock() else {
            return Err(SchedulerError::ThreadPanicked);
        };
        while guard.pending.is_some() || guard.pending_resize.is_some() || guard.busy {
            let now = Instant::now();
            if now >= deadline {
                return Err(SchedulerError::Timeout);
            }
            let remaining = deadline - now;
            let Ok((next_guard, wait_res)) = cv.wait_timeout(guard, remaining) else {
                return Err(SchedulerError::ThreadPanicked);
            };
            guard = next_guard;
            if wait_res.timed_out()
                && (guard.pending.is_some() || guard.pending_resize.is_some() || guard.busy)
            {
                return Err(SchedulerError::Timeout);
            }
        }
        Ok(())
    }

    /// Signals the render thread to exit and returns aggregated [`SchedulerStats`].
    ///
    /// # Errors
    /// Returns [`SchedulerError::ThreadPanicked`] if the render thread could not be joined.
    pub fn shutdown(mut self) -> Result<SchedulerStats, SchedulerError> {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cv.notify_all();
        }
        let Some(handle) = self.handle.take() else {
            return Err(SchedulerError::ThreadPanicked);
        };
        handle.join().map_err(|_| SchedulerError::ThreadPanicked)
    }
}

impl Drop for RenderScheduler {
    fn drop(&mut self) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cv.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
struct RenderCounters {
    frames_presented: u64,
    frames_dropped_error: u64,
    device_lost_events: u64,
    busy_coalesced: u64,
}

fn process_frame_request(
    renderer: &mut SyntheticRenderer,
    sink: &mut dyn PreviewSink,
    session_id: &SessionId,
    req: FrameRequest,
    counters: &mut RenderCounters,
) {
    let mut needs_recover = false;
    match renderer.render_and_readback(req.frame_gen) {
        Ok(mapped) => {
            let handle = FrameHandle {
                session_id,
                frame_gen: req.frame_gen,
                params_version: req.params_version,
                level: 0,
                is_final: req.is_final,
                width: mapped.width,
                height: mapped.height,
                stride: mapped.stride,
                dirty: None,
                pixels: FramePixels::CpuRgba8(mapped.as_bytes()),
            };
            match sink.present(handle) {
                Ok(()) => {
                    counters.frames_presented += 1;
                }
                Err(SinkError::Busy) => {
                    counters.busy_coalesced += 1;
                    tracing::debug!(
                        event = "sink_busy",
                        gen = req.frame_gen,
                        "Sink busy; dropping frame to keep latest gen"
                    );
                }
                Err(err) => {
                    counters.frames_dropped_error += 1;
                    tracing::error!(
                        event = "sink_present_error",
                        gen = req.frame_gen,
                        error = %err,
                        "Sink present failed"
                    );
                }
            }
        }
        Err(err @ RendererError::DeviceLost { .. }) => {
            counters.device_lost_events += 1;
            counters.frames_dropped_error += 1;
            needs_recover = true;
            tracing::error!(
                event = "gpu_frame_error",
                gen = req.frame_gen,
                error = %err,
                "GPU device lost; dropping frame and recovering"
            );
        }
        Err(err) => {
            counters.frames_dropped_error += 1;
            tracing::error!(
                event = "gpu_frame_error",
                gen = req.frame_gen,
                error = %err,
                "Readback or render error; dropping frame"
            );
        }
    }
    if needs_recover && let Err(rec_err) = renderer.recover() {
        tracing::error!(
            event = "gpu_recover_failed",
            error = %rec_err,
            "GPU recovery failed"
        );
    }
}

fn empty_failed_stats() -> SchedulerStats {
    SchedulerStats {
        adapter: AdapterSummary {
            name: String::new(),
            wgpu_backend: String::new(),
            device_type: String::new(),
            driver: String::new(),
            driver_info: String::new(),
            vendor: 0,
            device: 0,
        },
        calibration: GpuLoadCalibration {
            target_ms: 0.0,
            iterations: 0,
            pixel_count: 0,
            measured_ms: 0.0,
        },
        inputs: 0,
        frames_presented: 0,
        frames_coalesced: 0,
        frames_dropped_error: 0,
        device_lost_events: 0,
        valid: false,
    }
}

fn render_thread_main(
    cfg: SchedulerConfig,
    mut sink: Box<dyn PreviewSink>,
    mailbox: &Arc<(Mutex<SharedMailbox>, Condvar)>,
    init_tx: &std::sync::mpsc::Sender<Result<(AdapterSummary, GpuLoadCalibration), RendererError>>,
) -> SchedulerStats {
    let mut renderer = match SyntheticRenderer::new(cfg.renderer) {
        Ok(r) => {
            let _ = init_tx.send(Ok((r.adapter_summary().clone(), r.calibration())));
            r
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return empty_failed_stats();
        }
    };

    let mut counters = RenderCounters::default();
    let (lock, cv) = &**mailbox;

    loop {
        let (req, resize, releases) = {
            let Ok(mut guard) = lock.lock() else {
                break;
            };
            while guard.pending.is_none()
                && guard.pending_resize.is_none()
                && guard.pending_releases.is_empty()
                && !guard.shutdown
            {
                guard.busy = false;
                cv.notify_all();
                let Ok(next) = cv.wait(guard) else {
                    return build_stats(&renderer, 0, 0, &counters);
                };
                guard = next;
            }
            if guard.shutdown && guard.pending.is_none() {
                guard.busy = false;
                cv.notify_all();
                break;
            }
            guard.busy = true;
            let req = guard.pending.take();
            let resize = guard.pending_resize.take();
            let releases = std::mem::take(&mut guard.pending_releases);
            (req, resize, releases)
        };

        for slot in releases {
            sink.release(slot);
        }

        if let Some((w, h)) = resize {
            if let Err(err) = renderer.resize(w, h) {
                tracing::error!(event = "renderer_resize_error", error = %err);
            }
            if let Err(err) = sink.resize(w, h) {
                tracing::error!(event = "sink_resize_error", error = %err);
            }
        }

        if let Some(req) = req {
            process_frame_request(
                &mut renderer,
                &mut *sink,
                &cfg.session_id,
                req,
                &mut counters,
            );
        }

        if let Ok(mut guard) = lock.lock()
            && guard.pending.is_none()
            && guard.pending_resize.is_none()
        {
            guard.busy = false;
            cv.notify_all();
        }
    }

    let (inputs, mailbox_coalesced) = lock
        .lock()
        .map_or((0, 0), |g| (g.inputs, g.frames_coalesced));
    build_stats(&renderer, inputs, mailbox_coalesced, &counters)
}

fn build_stats(
    renderer: &SyntheticRenderer,
    inputs: u64,
    mailbox_coalesced: u64,
    counters: &RenderCounters,
) -> SchedulerStats {
    SchedulerStats {
        adapter: renderer.adapter_summary().clone(),
        calibration: renderer.calibration(),
        inputs,
        frames_presented: counters.frames_presented,
        frames_coalesced: mailbox_coalesced + counters.busy_coalesced,
        frames_dropped_error: counters.frames_dropped_error,
        device_lost_events: counters.device_lost_events,
        valid: SchedulerStats::compute_valid(
            counters.frames_presented,
            counters.frames_dropped_error,
        ),
    }
}
