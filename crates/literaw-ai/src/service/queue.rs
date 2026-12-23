//! Waiting requests by priority, latest-wins per `(session, task)` (REQ-M02-16).

use std::{
    cmp::Ordering,
    collections::BinaryHeap,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use tokio_util::sync::CancellationToken;

/// Declared from most to least urgent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// A mask the user waits for.
    Interactive,
    AutoRetouch,
    /// Denoise, large inpaint, batch.
    Background,
}

/// `(session, task)`.
pub type CoalesceKey = (u64, &'static str);

struct Waiting<T> {
    priority: Priority,
    seq: u64,
    key: Option<CoalesceKey>,
    cancel: CancellationToken,
    item: T,
}

/// The greatest one runs first: most urgent, then oldest.
impl<T> Ord for Waiting<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        (other.priority, other.seq).cmp(&(self.priority, self.seq))
    }
}

impl<T> PartialOrd for Waiting<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> PartialEq for Waiting<T> {
    fn eq(&self, other: &Self) -> bool {
        self.seq == other.seq
    }
}

impl<T> Eq for Waiting<T> {}

pub(super) enum Next<T> {
    Run(T),
    /// The wake-up time came first.
    Wake,
    Closed,
}

struct State<T> {
    waiting: BinaryHeap<Waiting<T>>,
    running: Option<(Option<CoalesceKey>, CancellationToken)>,
    next_seq: u64,
    /// Background requests do not start before this.
    hold: Option<Instant>,
    closed: bool,
}

pub(super) struct Queue<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

impl<T> Queue<T> {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                waiting: BinaryHeap::new(),
                running: None,
                next_seq: 0,
                hold: None,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Cancels the waiting or running request with the same `key`. Cancelled items are dropped.
    pub fn push(
        &self,
        priority: Priority,
        key: Option<CoalesceKey>,
        cancel: CancellationToken,
        item: T,
    ) {
        let mut state = self.state();
        if key.is_some() {
            let running = state.running.iter().map(|(k, cancel)| (*k, cancel));
            let waiting = state.waiting.iter().map(|w| (w.key, &w.cancel));
            for (_, older) in running.chain(waiting).filter(|(k, _)| *k == key) {
                older.cancel();
            }
        }
        let seq = state.next_seq;
        state.next_seq += 1;
        state.waiting.push(Waiting {
            priority,
            seq,
            key,
            cancel,
            item,
        });
        state.waiting.retain(|w| !w.cancel.is_cancelled());
        drop(state);
        self.changed.notify_one();
    }

    /// Ends the running request and waits for the next one, at most until `wake`.
    pub fn next(&self, wake: Option<Instant>) -> Next<T> {
        let mut state = self.state();
        state.running = None;
        loop {
            if state.closed {
                return Next::Closed;
            }
            let now = Instant::now();
            state.waiting.retain(|w| !w.cancel.is_cancelled());
            // With a background request on top, nothing more urgent is waiting.
            let top = state.waiting.peek().map(|w| w.priority);
            let hold = state
                .hold
                .filter(|&until| until > now && top == Some(Priority::Background));
            if hold.is_none()
                && let Some(next) = state.waiting.pop()
            {
                state.running = Some((next.key, next.cancel));
                return Next::Run(next.item);
            }
            if wake.is_some_and(|at| at <= now) {
                return Next::Wake;
            }
            state = if let Some(until) = wake.into_iter().chain(hold).min() {
                let wait = self.changed.wait_timeout(state, until - now);
                wait.unwrap_or_else(PoisonError::into_inner).0
            } else {
                let wait = self.changed.wait(state);
                wait.unwrap_or_else(PoisonError::into_inner)
            };
        }
    }

    /// Holds background requests back for `time` if a request is running now.
    pub fn hold_background(&self, time: Duration) {
        let mut state = self.state();
        if state.running.is_some() {
            state.hold = Some(Instant::now() + time);
        }
    }

    /// Drops what is waiting and cancels what is running; `next` returns `Closed` from now on.
    pub fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        state.waiting.clear();
        if let Some((_, cancel)) = &state.running {
            cancel.cancel();
        }
        drop(state);
        self.changed.notify_one();
    }
}
