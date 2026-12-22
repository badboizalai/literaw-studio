//! Degradation ladder state machine (REQ-P11-11): escalate one step per over-budget
//! observation, recover one step after usage stays below 70 % of budget for 10 s.

use std::time::Duration;

use super::{DegradeStep, LedgerSnapshot, MemoryBudget};

/// Usage must stay under this fraction of the budget to recover.
const RECOVER_FRACTION: f64 = 0.7;
const RECOVER_HOLD: Duration = Duration::from_secs(10);

/// Event the app maps to `dev://degraded{reason}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DegradeEvent {
    LowMemory,
    CpuFallback,
}

fn pools(snap: &LedgerSnapshot, budget: &MemoryBudget) -> [(u64, u64); 2] {
    [
        (snap.ram_used, budget.ram_working + budget.node_cache_cpu),
        (snap.vram_used, budget.vram_preview),
    ]
}

fn up(step: DegradeStep) -> DegradeStep {
    match step {
        DegradeStep::None => DegradeStep::EvictOffscreen,
        DegradeStep::EvictOffscreen => DegradeStep::ShrinkInactive,
        DegradeStep::ShrinkInactive => DegradeStep::LowerLevel,
        DegradeStep::LowerLevel | DegradeStep::CpuExecutor => DegradeStep::CpuExecutor,
    }
}

fn down(step: DegradeStep) -> DegradeStep {
    match step {
        DegradeStep::None | DegradeStep::EvictOffscreen => DegradeStep::None,
        DegradeStep::ShrinkInactive => DegradeStep::EvictOffscreen,
        DegradeStep::LowerLevel => DegradeStep::ShrinkInactive,
        DegradeStep::CpuExecutor => DegradeStep::LowerLevel,
    }
}

/// Pure ladder: the step after one observation, ignoring recovery hysteresis.
/// Over budget in either pool climbs one step; under 70 % in both pools descends one.
#[must_use]
pub fn next_step(
    current: DegradeStep,
    snap: &LedgerSnapshot,
    budget: &MemoryBudget,
) -> DegradeStep {
    let p = pools(snap, budget);
    if p.iter().any(|&(used, cap)| used > cap) {
        up(current)
    } else if p.iter().all(|&(used, cap)| below_recover(used, cap)) {
        down(current)
    } else {
        current
    }
}

#[allow(clippy::cast_precision_loss)]
fn below_recover(used: u64, cap: u64) -> bool {
    (used as f64) < (cap as f64) * RECOVER_FRACTION
}

/// Applies [`next_step`] with the 10 s recovery hold and the once-per-episode events.
#[derive(Debug, Default)]
pub struct DegradeLadder {
    step: DegradeStep,
    calm_since: Option<Duration>,
    low_memory_sent: bool,
    cpu_sent: bool,
}

impl DegradeLadder {
    #[must_use]
    pub fn step(&self) -> DegradeStep {
        self.step
    }

    /// Feeds one observation taken at monotonic time `now`; returns the event to emit, if any.
    pub fn observe(
        &mut self,
        snap: &LedgerSnapshot,
        budget: &MemoryBudget,
        now: Duration,
    ) -> Option<DegradeEvent> {
        let target = next_step(self.step, snap, budget);
        if target > self.step {
            self.calm_since = None;
            self.step = target;
            return self.event_for(target);
        }
        if target < self.step {
            let since = *self.calm_since.get_or_insert(now);
            if now.saturating_sub(since) >= RECOVER_HOLD {
                self.step = target;
                self.calm_since = None;
                if self.step < DegradeStep::ShrinkInactive {
                    self.low_memory_sent = false;
                }
                if self.step < DegradeStep::CpuExecutor {
                    self.cpu_sent = false;
                }
            }
        } else {
            self.calm_since = None;
        }
        None
    }

    fn event_for(&mut self, step: DegradeStep) -> Option<DegradeEvent> {
        match step {
            DegradeStep::ShrinkInactive | DegradeStep::LowerLevel
                if !std::mem::replace(&mut self.low_memory_sent, true) =>
            {
                Some(DegradeEvent::LowMemory)
            }
            DegradeStep::CpuExecutor if !std::mem::replace(&mut self.cpu_sent, true) => {
                Some(DegradeEvent::CpuFallback)
            }
            _ => None,
        }
    }
}
