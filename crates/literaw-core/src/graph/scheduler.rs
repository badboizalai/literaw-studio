//! [`RenderScheduler`]: one per session, generation counter, latest-wins with cooperative
//! cancellation (REQ-P02-14, -15). Nodes check the token at tile/pass boundaries
//! ([`crate::graph::NodeInput::cancel`]); the scheduler only decides which generation runs.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use crate::graph::cache::{AdapterClass, NodeCache, Quality, Roi};
use crate::graph::exec_cpu::ExecError;
use crate::graph::registry::NodeId;

/// Quiet time after the last patch before the settled render (REQ-P02-16).
pub const SETTLE: Duration = Duration::from_millis(120);

/// Coarsest preview pyramid level (L4).
const MAX_LEVEL: u8 = 4;

/// `reason` of `dev://degraded` when a frame needed a fallback for lack of memory.
pub const LOW_MEMORY: &str = "low_memory";

/// `req` one pyramid level coarser (up to L4), `roi` rescaled to it.
fn coarser(mut req: RenderRequest) -> RenderRequest {
    if req.level < MAX_LEVEL {
        let Roi { x, y, w, h } = req.roi;
        req.level += 1;
        req.roi = Roi {
            x: x / 2,
            y: y / 2,
            w: (x + w).div_ceil(2) - x / 2,
            h: (y + h).div_ceil(2) - y / 2,
        };
    }
    req
}

/// The drag-time variant of `req`.
fn interactive(mut req: RenderRequest) -> RenderRequest {
    req.quality = Quality::Interactive;
    coarser(req)
}

/// Renders one generation, degrading on [`ExecError::Oom`] (REQ-P02-17): evict and retry, then
/// one level coarser, then [`AdapterClass::Cpu`]. Returns the frame and, if it took more than the
/// retry, the `dev://degraded` reason. The fallback lasts for this call only.
///
/// # Errors
/// [`ExecError::Oom`] if every step fails (keep the previous frame and report [`LOW_MEMORY`]);
/// any other error of `attempt` at once.
pub fn render_degrading<T>(
    cache: &dyn NodeCache,
    req: &RenderRequest,
    adapter: AdapterClass,
    mut attempt: impl FnMut(&RenderRequest, AdapterClass) -> Result<T, ExecError>,
) -> Result<(T, Option<&'static str>), ExecError> {
    match attempt(req, adapter) {
        Err(ExecError::Oom) => cache.relieve(),
        out => return out.map(|frame| (frame, None)),
    }
    match attempt(req, adapter) {
        Err(ExecError::Oom) => {}
        out => return out.map(|frame| (frame, None)),
    }
    tracing::warn!(session = %req.session_id, level = req.level, "out of memory, degrading");
    let low = coarser(req.clone());
    if low.level != req.level {
        match attempt(&low, adapter) {
            Err(ExecError::Oom) => {}
            out => return out.map(|frame| (frame, Some(LOW_MEMORY))),
        }
    }
    attempt(&low, AdapterClass::Cpu).map(|frame| (frame, Some(LOW_MEMORY)))
}

/// One render the session asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRequest {
    pub session_id: String,
    /// `paramsVersion` the frame must reflect.
    pub rev: u32,
    pub roi: Roi,
    pub level: u8,
    pub quality: Quality,
    pub first_dirty: Option<NodeId>,
}

/// A generation handed to the render worker.
#[derive(Debug)]
pub struct Job {
    pub generation: u64,
    pub req: RenderRequest,
    pub cancel: CancellationToken,
}

#[derive(Default)]
struct State {
    generation: u64,
    running: Option<CancellationToken>,
    pending: Option<Job>,
    /// Armed by a patch: when to submit which settled request.
    settle: Option<(Instant, RenderRequest)>,
    /// N17 `out_of_bounds` flag from the latest completed `Settled` render (CHG-0060).
    out_of_bounds: bool,
}

impl State {
    fn start(&mut self, req: RenderRequest) -> u64 {
        self.generation += 1;
        if let Some(token) = self.running.take() {
            token.cancel();
        }
        self.pending = Some(Job {
            generation: self.generation,
            req,
            cancel: CancellationToken::new(),
        });
        self.generation
    }
}

#[derive(Default)]
pub struct RenderScheduler {
    state: Mutex<State>,
    ready: Condvar,
}

impl RenderScheduler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a new generation: cancels the running one and replaces any request still waiting,
    /// so the worker only ever starts the latest. Disarms the settle timer. Returns the new
    /// generation.
    pub fn submit(&self, req: RenderRequest) -> u64 {
        let mut s = self.state();
        s.settle = None;
        let generation = s.start(req);
        drop(s);
        self.ready.notify_one();
        generation
    }

    /// A parameter patch arrived at `now`: submits an interactive render and (re)arms the settle
    /// timer. `req` describes the settled view (level for the zoom, `roi` at that level).
    pub fn on_patch(&self, req: RenderRequest, now: Instant) -> u64 {
        let mut settled = req.clone();
        settled.quality = Quality::Settled;
        // The settled pass covers every coalesced patch, so one patch's hint does not apply.
        settled.first_dirty = None;
        let mut s = self.state();
        s.settle = Some((now + SETTLE, settled));
        let generation = s.start(interactive(req));
        drop(s);
        self.ready.notify_one();
        generation
    }

    /// When [`Self::poll_settle`] is next due; `None` if no timer is armed.
    #[must_use]
    pub fn settle_deadline(&self) -> Option<Instant> {
        self.state().settle.as_ref().map(|(at, _)| *at)
    }

    /// Submits the settled render if no patch arrived for [`SETTLE`] as of `now`.
    pub fn poll_settle(&self, now: Instant) -> Option<u64> {
        let mut s = self.state();
        let (_, req) = s.settle.take_if(|(at, _)| now >= *at)?;
        let generation = s.start(req);
        drop(s);
        self.ready.notify_one();
        Some(generation)
    }

    /// Takes the latest waiting request, waiting up to `timeout` for one. Its token becomes the
    /// one the next [`Self::submit`] or [`Self::cancel_all`] cancels.
    pub fn next(&self, timeout: Duration) -> Option<Job> {
        let (mut s, _) = self
            .ready
            .wait_timeout_while(self.state(), timeout, |s| s.pending.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        let job = s.pending.take()?;
        s.running = Some(job.cancel.clone());
        Some(job)
    }

    /// Whether a finished generation may be presented: older results are dropped (REQ-P02-14).
    #[must_use]
    pub fn is_latest(&self, generation: u64) -> bool {
        self.state().generation == generation
    }

    /// N17 `out_of_bounds` flag of the latest completed `Settled` render (CHG-0060).
    #[must_use]
    pub fn out_of_bounds(&self) -> bool {
        self.state().out_of_bounds
    }

    /// Records the N17 `out_of_bounds` flag of a finished render; only `Settled` updates it
    /// (`Interactive` preserves the previous settled value, CHG-0060). Returns the current flag.
    pub fn record_out_of_bounds(&self, quality: Quality, out_of_bounds: bool) -> bool {
        let mut s = self.state();
        if quality == Quality::Settled {
            s.out_of_bounds = out_of_bounds;
        }
        s.out_of_bounds
    }

    /// Cancels the running generation and drops the waiting one (image closed, export cancelled).
    pub fn cancel_all(&self) {
        let mut s = self.state();
        // Bump so a render finishing after the cancel is not presented.
        s.generation += 1;
        s.pending = None;
        s.settle = None;
        if let Some(token) = s.running.take() {
            token.cancel();
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    fn req(rev: u32) -> RenderRequest {
        RenderRequest {
            session_id: "s".into(),
            rev,
            roi: Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            level: 1,
            quality: Quality::Interactive,
            first_dirty: None,
        }
    }

    // TC-UNIT-PIPE-010: waiting requests coalesce into the latest; generations increase.
    #[test]
    fn pending_requests_coalesce_to_the_latest() {
        let s = RenderScheduler::new();
        let gens: Vec<u64> = (0..1000).map(|r| s.submit(req(r))).collect();
        assert!(gens.windows(2).all(|w| w[0] < w[1]));
        let job = s.next(Duration::ZERO).expect("job");
        assert_eq!((job.generation, job.req.rev), (gens[999], 999));
        assert!(s.next(Duration::ZERO).is_none(), "only one render starts");
        assert!(s.is_latest(job.generation));
    }

    // TC-UNIT-PIPE-010: a newer submit cancels the running generation and makes it stale.
    #[test]
    fn submit_cancels_the_running_generation() {
        let s = RenderScheduler::new();
        s.submit(req(1));
        let old = s.next(Duration::ZERO).expect("job");
        s.submit(req(2));
        assert!(old.cancel.is_cancelled());
        assert!(!s.is_latest(old.generation));
        let new = s.next(Duration::ZERO).expect("job");
        assert!(!new.cancel.is_cancelled());
        assert_eq!(new.req.rev, 2);
    }

    #[test]
    fn cancel_all_cancels_running_and_drops_pending() {
        let s = RenderScheduler::new();
        s.submit(req(1));
        let running = s.next(Duration::ZERO).expect("job");
        s.submit(req(2));
        s.cancel_all();
        assert!(running.cancel.is_cancelled());
        assert!(s.next(Duration::ZERO).is_none());
        assert!(!s.is_latest(running.generation));
    }

    // TC-UNIT-PIPE-012: patches 30 ms apart render interactive (level + 1); exactly one settled
    // render follows 120 ms after the last one (fake clock).
    #[test]
    fn settled_render_follows_120ms_after_last_patch() {
        let s = RenderScheduler::new();
        let t0 = Instant::now();
        let mut last = t0;
        for r in 0..5 {
            last = t0 + Duration::from_millis(30) * r;
            assert_eq!(s.poll_settle(last), None, "drag still going");
            s.on_patch(req(r), last);
            let job = s.next(Duration::ZERO).expect("job");
            assert_eq!(job.req.quality, Quality::Interactive);
            assert_eq!((job.req.level, job.req.roi.w, job.req.roi.h), (2, 32, 32));
        }
        assert_eq!(s.settle_deadline(), Some(last + SETTLE));
        assert_eq!(s.poll_settle(last + Duration::from_millis(119)), None);
        let generation = s.poll_settle(last + SETTLE).expect("settled");
        let job = s.next(Duration::ZERO).expect("job");
        assert_eq!(job.generation, generation);
        assert_eq!((job.req.rev, job.req.quality), (4, Quality::Settled));
        assert_eq!((job.req.level, job.req.roi.w), (1, 64));
        assert_eq!(s.poll_settle(last + SETTLE * 2), None, "fires once");
    }

    #[test]
    fn submit_and_cancel_all_disarm_the_settle_timer() {
        let s = RenderScheduler::new();
        s.on_patch(req(1), Instant::now());
        s.submit(req(2));
        assert_eq!(s.settle_deadline(), None);
        s.on_patch(req(3), Instant::now());
        s.cancel_all();
        assert_eq!(s.settle_deadline(), None);
    }

    #[test]
    fn interactive_roi_covers_odd_edges_and_stops_at_the_coarsest_level() {
        let mut r = req(1);
        r.roi = Roi {
            x: 3,
            y: 5,
            w: 4,
            h: 3,
        };
        let i = interactive(r.clone());
        assert_eq!((i.roi.x, i.roi.y, i.roi.w, i.roi.h), (1, 2, 3, 2));
        r.level = MAX_LEVEL;
        let i = interactive(r.clone());
        assert_eq!((i.level, i.roi), (MAX_LEVEL, r.roi));
    }

    // TC-UNIT-PIPE-010: 1 000 patches in ~1 s against a worker rendering 16 ms passes:
    // renders started ≤ patches, only the latest generation is presented, the last frame has
    // the last rev.
    #[test]
    fn slider_flood_presents_only_the_last_rev() {
        const PATCHES: u32 = 1000;
        let s = Arc::new(RenderScheduler::new());
        let started = Arc::new(AtomicU32::new(0));
        let worker = {
            let (s, started) = (Arc::clone(&s), Arc::clone(&started));
            thread::spawn(move || {
                let mut presented = Vec::new();
                while let Some(job) = s.next(Duration::from_millis(200)) {
                    started.fetch_add(1, Ordering::Relaxed);
                    // Mock render: 16 passes of 1 ms, token checked between passes.
                    let done = (0..16).all(|_| {
                        thread::sleep(Duration::from_millis(1));
                        !job.cancel.is_cancelled()
                    });
                    if done && s.is_latest(job.generation) {
                        presented.push(job.req.rev);
                    }
                }
                presented
            })
        };
        for r in 0..PATCHES {
            s.submit(req(r));
            thread::sleep(Duration::from_millis(1));
        }
        let presented = worker.join().expect("worker");
        assert!(started.load(Ordering::Relaxed) <= PATCHES);
        assert_eq!(presented.last(), Some(&(PATCHES - 1)));
        assert!(presented.windows(2).all(|w| w[0] < w[1]));
    }
}
