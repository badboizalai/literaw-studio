//! [`RenderScheduler`]: one per session, generation counter, latest-wins with cooperative
//! cancellation (REQ-P02-14, -15). Nodes check the token at tile/pass boundaries
//! ([`crate::graph::NodeInput::cancel`]); the scheduler only decides which generation runs.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::graph::cache::{Quality, Roi};
use crate::graph::registry::NodeId;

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
    /// so the worker only ever starts the latest. Returns the new generation.
    pub fn submit(&self, req: RenderRequest) -> u64 {
        let mut s = self.state();
        s.generation += 1;
        if let Some(token) = s.running.take() {
            token.cancel();
        }
        s.pending = Some(Job {
            generation: s.generation,
            req,
            cancel: CancellationToken::new(),
        });
        let generation = s.generation;
        drop(s);
        self.ready.notify_one();
        generation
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

    /// Cancels the running generation and drops the waiting one (image closed, export cancelled).
    pub fn cancel_all(&self) {
        let mut s = self.state();
        // Bump so a render finishing after the cancel is not presented.
        s.generation += 1;
        s.pending = None;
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
