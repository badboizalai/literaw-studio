//! Four-level thumbnail priority queue with `(imageId, size)` deduplication and
//! per-folder cancellation (SPEC-U02 REQ-U02-04, contracts/thumb-protocol.md §3).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use super::ThumbSize;

/// Four scheduling levels ordered from most urgent (`Visible`) to least urgent (`Edited`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ThumbPriority {
    /// Level 1: tiles currently visible in the viewport or requested directly by the protocol.
    Visible = 0,
    /// Level 2: ±2 screens around the viewport.
    Near = 1,
    /// Level 3: remaining images in the open folder (background fill).
    Background = 2,
    /// Level 4: edited thumbnails rendered by P11 (lowest priority).
    Edited = 3,
}

/// Deduplication key `(imageId, size)` (REQ-U02-04, T-U02-05).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbJobKey {
    pub image_id: String,
    pub size: ThumbSize,
}

impl ThumbJobKey {
    #[must_use]
    pub fn new(image_id: impl Into<String>, size: ThumbSize) -> Self {
        Self {
            image_id: image_id.into(),
            size,
        }
    }
}

/// Request submitted to [`ThumbQueue`].
#[derive(Debug, Clone)]
pub struct ThumbRequest {
    pub image_id: String,
    pub folder_id: String,
    pub size: ThumbSize,
    pub priority: ThumbPriority,
    /// Grid position within the folder, used by [`ThumbQueue::update_viewport`].
    pub index: Option<usize>,
}

/// Result of submitting a [`ThumbRequest`] to [`ThumbQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnqueueOutcome {
    Enqueued,
    Promoted,
    Deduplicated,
    AlreadyInFlight,
}

/// Job popped by a worker thread.
#[derive(Debug, Clone)]
pub struct QueuedJob {
    pub key: ThumbJobKey,
    pub folder_id: String,
    pub priority: ThumbPriority,
    pub index: Option<usize>,
    pub token: CancellationToken,
}

#[derive(Debug, Clone)]
struct PendingEntry {
    folder_id: String,
    priority: ThumbPriority,
    index: Option<usize>,
    epoch: u64,
    generation: u64,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct HeapItem {
    priority: ThumbPriority,
    epoch: u64,
    seq: u64,
    generation: u64,
    key: ThumbJobKey,
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        // Higher priority = smaller discriminant (Visible=0 > Near=1 > Background=2 > Edited=3).
        other
            .priority
            .cmp(&self.priority)
            .then_with(|| {
                // Newer viewport scroll epoch beats stale visible/near requests.
                if matches!(self.priority, ThumbPriority::Visible | ThumbPriority::Near) {
                    self.epoch.cmp(&other.epoch)
                } else {
                    Ordering::Equal
                }
            })
            // FIFO within the same priority & epoch.
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Default)]
struct QueueState {
    heap: BinaryHeap<HeapItem>,
    pending: HashMap<ThumbJobKey, PendingEntry>,
    in_flight: HashSet<ThumbJobKey>,
    folder_tokens: HashMap<String, CancellationToken>,
    epoch: u64,
    next_seq: u64,
    next_gen: u64,
    closed: bool,
}

impl QueueState {
    fn token_for(&mut self, folder_id: &str) -> CancellationToken {
        self.folder_tokens
            .entry(folder_id.to_owned())
            .or_default()
            .clone()
    }

    fn alloc_seq(&mut self) -> u64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        s
    }

    fn alloc_gen(&mut self) -> u64 {
        let g = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1);
        g
    }

    fn pop_live(&mut self) -> Option<QueuedJob> {
        while let Some(item) = self.heap.pop() {
            let matches = self
                .pending
                .get(&item.key)
                .is_some_and(|e| e.generation == item.generation);
            if !matches {
                continue;
            }
            if let Some(entry) = self.pending.remove(&item.key) {
                let token = self.token_for(&entry.folder_id);
                if token.is_cancelled() {
                    continue;
                }
                self.in_flight.insert(item.key.clone());
                return Some(QueuedJob {
                    key: item.key,
                    folder_id: entry.folder_id,
                    priority: entry.priority,
                    index: entry.index,
                    token,
                });
            }
        }
        None
    }
}

/// Thread-safe priority queue for thumbnail generation jobs.
pub struct ThumbQueue {
    state: Mutex<QueueState>,
    ready: Condvar,
    idle: Condvar,
}

impl Default for ThumbQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbQueue {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(QueueState::default()),
            ready: Condvar::new(),
            idle: Condvar::new(),
        }
    }

    /// Submits a thumbnail job with `(imageId, size)` deduplication and priority promotion.
    pub fn enqueue(&self, req: ThumbRequest) -> EnqueueOutcome {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed {
            return EnqueueOutcome::Deduplicated;
        }
        let key = ThumbJobKey::new(req.image_id, req.size);
        if st.in_flight.contains(&key) {
            return EnqueueOutcome::AlreadyInFlight;
        }
        let _ = st.token_for(&req.folder_id);
        let epoch = st.epoch;

        if let Some(existing) = st.pending.get(&key).cloned() {
            let should_promote = req.priority < existing.priority
                || (req.priority == existing.priority && epoch > existing.epoch);
            if !should_promote {
                if existing.index.is_none()
                    && req.index.is_some()
                    && let Some(entry) = st.pending.get_mut(&key)
                {
                    entry.index = req.index;
                }
                return EnqueueOutcome::Deduplicated;
            }
            let generation = st.alloc_gen();
            let seq = st.alloc_seq();
            st.pending.insert(
                key.clone(),
                PendingEntry {
                    folder_id: req.folder_id,
                    priority: req.priority,
                    index: req.index.or(existing.index),
                    epoch,
                    generation,
                },
            );
            st.heap.push(HeapItem {
                priority: req.priority,
                epoch,
                seq,
                generation,
                key,
            });
            self.ready.notify_one();
            return EnqueueOutcome::Promoted;
        }

        let generation = st.alloc_gen();
        let seq = st.alloc_seq();
        st.pending.insert(
            key.clone(),
            PendingEntry {
                folder_id: req.folder_id,
                priority: req.priority,
                index: req.index,
                epoch,
                generation,
            },
        );
        st.heap.push(HeapItem {
            priority: req.priority,
            epoch,
            seq,
            generation,
            key,
        });
        self.ready.notify_one();
        EnqueueOutcome::Enqueued
    }

    /// Pops the highest-priority job without blocking.
    #[must_use]
    pub fn try_pop(&self) -> Option<QueuedJob> {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.pop_live()
    }

    /// Blocks until a job is available or the queue is shut down (`None`).
    #[must_use]
    pub fn pop_blocking(&self) -> Option<QueuedJob> {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(job) = st.pop_live() {
                return Some(job);
            }
            if st.closed {
                return None;
            }
            st = self.ready.wait(st).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Marks an in-flight job completed and wakes idle waiters when the queue drains.
    pub fn finish(&self, key: &ThumbJobKey) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.in_flight.remove(key);
        if st.pending.is_empty() && st.in_flight.is_empty() {
            self.idle.notify_all();
        }
    }

    /// Removes a pending job (for example, when its sibling size already generated both sizes).
    pub fn remove_pending(&self, key: &ThumbJobKey) -> bool {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = st.pending.remove(key).is_some();
        if removed && st.pending.is_empty() && st.in_flight.is_empty() {
            self.idle.notify_all();
        }
        removed
    }

    /// Returns the active [`CancellationToken`] for `folder_id` (creating one if absent).
    #[must_use]
    pub fn token_for_folder(&self, folder_id: &str) -> CancellationToken {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.token_for(folder_id)
    }

    /// Cancels `folder_id`'s token and drops all its pending jobs. Returns the number dropped.
    pub fn cancel_folder(&self, folder_id: &str) -> usize {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tok) = st.folder_tokens.remove(folder_id) {
            tok.cancel();
        }
        let before = st.pending.len();
        st.pending.retain(|_, e| e.folder_id != folder_id);
        let removed = before - st.pending.len();
        if st.pending.is_empty() && st.in_flight.is_empty() {
            self.idle.notify_all();
        }
        removed
    }

    /// Cancels every folder except `keep_folder_id` (REQ-U02-04: switching folders).
    pub fn switch_folder(&self, keep_folder_id: &str) -> usize {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let to_cancel: Vec<String> = st
            .folder_tokens
            .keys()
            .filter(|id| id.as_str() != keep_folder_id)
            .cloned()
            .collect();
        for id in &to_cancel {
            if let Some(tok) = st.folder_tokens.remove(id) {
                tok.cancel();
            }
        }
        let before = st.pending.len();
        st.pending.retain(|_, e| e.folder_id == keep_folder_id);
        let removed = before - st.pending.len();
        let _ = st.token_for(keep_folder_id);
        if st.pending.is_empty() && st.in_flight.is_empty() {
            self.idle.notify_all();
        }
        removed
    }

    /// Re-prioritizes pending jobs in `folder_id` around the current viewport `[first, last]`:
    /// - `first..=last` → [`ThumbPriority::Visible`]
    /// - within `±2 * screen_tiles` → [`ThumbPriority::Near`]
    /// - previously visible/near items outside `±2 * screen_tiles` → demoted to [`ThumbPriority::Background`]
    pub fn update_viewport(&self, folder_id: &str, first: usize, last: usize, screen_tiles: usize) {
        let (lo, hi) = if first <= last {
            (first, last)
        } else {
            (last, first)
        };
        let near_margin = screen_tiles.max(1).saturating_mul(2);
        let near_lo = lo.saturating_sub(near_margin);
        let near_hi = hi.saturating_add(near_margin);

        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.epoch = st.epoch.wrapping_add(1);
        let epoch = st.epoch;

        let mut updates: Vec<(ThumbJobKey, ThumbPriority)> = Vec::new();
        for (key, entry) in &st.pending {
            if entry.folder_id != folder_id || entry.priority == ThumbPriority::Edited {
                continue;
            }
            let Some(idx) = entry.index else {
                continue;
            };
            let target = if (lo..=hi).contains(&idx) {
                ThumbPriority::Visible
            } else if (near_lo..=near_hi).contains(&idx) {
                ThumbPriority::Near
            } else if matches!(entry.priority, ThumbPriority::Visible | ThumbPriority::Near) {
                ThumbPriority::Background
            } else {
                continue;
            };
            if target != entry.priority
                || matches!(target, ThumbPriority::Visible | ThumbPriority::Near)
            {
                updates.push((key.clone(), target));
            }
        }

        // Keep natural viewport order when promoting visible/near tiles.
        updates.sort_by_key(|(k, p)| {
            (
                *p,
                st.pending
                    .get(k)
                    .and_then(|e| e.index)
                    .unwrap_or(usize::MAX),
            )
        });

        for (key, target) in updates {
            let generation = st.alloc_gen();
            let seq = st.alloc_seq();
            if let Some(entry) = st.pending.get_mut(&key) {
                entry.priority = target;
                entry.epoch = epoch;
                entry.generation = generation;
                st.heap.push(HeapItem {
                    priority: target,
                    epoch,
                    seq,
                    generation,
                    key,
                });
            }
        }
        // Compact stale heap nodes if lazy invalidations grew large.
        if st.heap.len() > st.pending.len().saturating_mul(4).saturating_add(256) {
            let QueueState { heap, pending, .. } = &mut *st;
            let live: Vec<HeapItem> = heap
                .drain()
                .filter(|item| {
                    pending
                        .get(&item.key)
                        .is_some_and(|e| e.generation == item.generation)
                })
                .collect();
            *heap = BinaryHeap::from(live);
        }
        self.ready.notify_all();
    }

    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending
            .len()
    }

    #[must_use]
    pub fn in_flight_len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .in_flight
            .len()
    }

    /// Waits up to `timeout` until no jobs are pending or in flight.
    #[must_use]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while !st.pending.is_empty() || !st.in_flight.is_empty() {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, timed_out) = self
                .idle
                .wait_timeout(st, rem)
                .unwrap_or_else(PoisonError::into_inner);
            st = guard;
            if timed_out.timed_out() {
                return st.pending.is_empty() && st.in_flight.is_empty();
            }
        }
        true
    }

    /// Closes the queue, cancels all active folder tokens, and wakes all workers.
    pub fn shutdown(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.closed = true;
        st.pending.clear();
        st.heap.clear();
        for (_, tok) in st.folder_tokens.drain() {
            tok.cancel();
        }
        self.ready.notify_all();
        self.idle.notify_all();
    }
}
