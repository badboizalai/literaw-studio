//! Prefetch of the next filmstrip image in Develop (SPEC-P11 REQ-P11-27), behind the
//! `preview-prefetch` feature until TC-PERF-PYR-007 passes.
//!
//! shortcut: nothing calls this yet. The Develop open flow (T-P11-20) passes the decode + L2
//! render as `load` and takes the result when the filmstrip moves.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use tokio_util::sync::CancellationToken;

use super::thumbnail::PriorityGate;

/// Below a nominal 16 GB machine; the OS reports a little less than the fitted RAM.
const MIN_RAM: u64 = 15_000_000_000;

/// RAM of the machine and the working budget, in bytes.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub ram_total: u64,
    pub budget: u64,
    pub used: u64,
}

impl Memory {
    /// 16 GB of RAM or more and at least 30 % of the budget free.
    #[must_use]
    pub fn allows_prefetch(self) -> bool {
        let free = u128::from(self.budget.saturating_sub(self.used));
        self.ram_total >= MIN_RAM && self.budget > 0 && free * 10 >= u128::from(self.budget) * 3
    }
}

struct Slot<T> {
    image_id: String,
    cancel: CancellationToken,
    thread: JoinHandle<Option<T>>,
}

/// Holds at most one prefetched image.
pub struct NextImage<T> {
    gate: Arc<PriorityGate>,
    slot: Option<Slot<T>>,
}

impl<T: Send + 'static> NextImage<T> {
    #[must_use]
    pub fn new(gate: Arc<PriorityGate>) -> Self {
        Self { gate, slot: None }
    }

    /// Runs `load` for `image_id` once no interactive render is running, replacing any other
    /// prefetch. `load` must stop when the token fires. Does nothing but cancel when `memory`
    /// does not allow it.
    pub fn start(
        &mut self,
        image_id: &str,
        memory: Memory,
        load: impl FnOnce(&CancellationToken) -> Option<T> + Send + 'static,
    ) {
        if !memory.allows_prefetch() {
            self.cancel();
            return;
        }
        if self.slot.as_ref().is_some_and(|s| s.image_id == image_id) {
            return;
        }
        self.cancel();
        let cancel = CancellationToken::new();
        let (gate, token) = (Arc::clone(&self.gate), cancel.clone());
        let thread = thread::Builder::new()
            .name("develop-prefetch".into())
            .spawn(move || {
                gate.wait_idle(&token).ok()?;
                load(&token)
            });
        match thread {
            Ok(thread) => {
                self.slot = Some(Slot {
                    image_id: image_id.to_owned(),
                    cancel,
                    thread,
                });
            }
            Err(e) => tracing::warn!(error = %e, "prefetch thread not started"),
        }
    }

    /// The result for `image_id` if it is ready. Anything else is cancelled: the open that
    /// follows never waits for a prefetch.
    pub fn take(&mut self, image_id: &str) -> Option<T> {
        let slot = self.slot.take()?;
        if slot.image_id != image_id || !slot.thread.is_finished() {
            slot.cancel.cancel();
            return None;
        }
        slot.thread.join().ok().flatten()
    }

    pub fn cancel(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.cancel.cancel();
        }
    }
}

impl<T> Drop for NextImage<T> {
    fn drop(&mut self) {
        if let Some(slot) = &self.slot {
            slot.cancel.cancel();
        }
    }
}

// TC-PERF-PYR-007 (AC-P11-23): the gates and the slot; the ≤ 300 ms timing needs the open flow.
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    const GB: u64 = 1_000_000_000;
    const ROOMY: Memory = Memory {
        ram_total: 16 * GB,
        budget: 10 * GB,
        used: 7 * GB,
    };

    fn ready(next: &NextImage<u32>) {
        while !next.slot.as_ref().unwrap().thread.is_finished() {
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn needs_16_gb_and_30_percent_of_the_budget_free() {
        assert!(ROOMY.allows_prefetch());
        for memory in [
            Memory {
                ram_total: 8 * GB,
                ..ROOMY
            },
            Memory {
                used: 7 * GB + 1,
                ..ROOMY
            },
            Memory {
                budget: 0,
                used: 0,
                ..ROOMY
            },
        ] {
            assert!(!memory.allows_prefetch(), "{memory:?}");
            let mut next = NextImage::new(Arc::default());
            next.start("a", memory, |_| Some(1));
            assert!(next.slot.is_none());
        }
    }

    #[test]
    fn hands_over_only_a_finished_result_for_the_same_image() {
        let mut next = NextImage::new(Arc::default());
        next.start("a", ROOMY, |_| Some(1));
        ready(&next);
        next.start("a", ROOMY, |_| Some(2));
        assert_eq!(next.take("a"), Some(1));
        assert_eq!(next.take("a"), None);

        next.start("a", ROOMY, |_| Some(1));
        ready(&next);
        assert_eq!(next.take("b"), None);
    }

    #[test]
    fn waits_for_interaction_and_is_cancelled_by_a_newer_image() {
        let gate = Arc::new(PriorityGate::default());
        let mut next = NextImage::new(Arc::clone(&gate));
        let (started, starts) = mpsc::channel();
        let dragging = gate.interacting();
        for (id, value) in [("a", 1), ("b", 2)] {
            let started = started.clone();
            next.start(id, ROOMY, move |_| {
                started.send(value).unwrap();
                Some(value)
            });
        }
        assert!(starts.recv_timeout(Duration::from_millis(50)).is_err());
        drop(dragging);
        assert_eq!(starts.recv_timeout(Duration::from_secs(5)), Ok(2));
        ready(&next);
        assert_eq!(next.take("b"), Some(2));
        assert!(starts.try_recv().is_err(), "the replaced image was loaded");
    }
}
