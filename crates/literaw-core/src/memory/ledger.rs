//! Byte accounting for every large (> 1 MB) CPU or GPU allocation (REQ-P11-10).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::MemoryBudget;
use crate::graph::NodeCache;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Mosaic,
    Pyramid,
    L0Tiles,
    NodeCache,
    Masks,
    Export,
    EmbeddedPrefetch,
    Staging,
}

const CATEGORIES: [Category; 8] = [
    Category::Mosaic,
    Category::Pyramid,
    Category::L0Tiles,
    Category::NodeCache,
    Category::Masks,
    Category::Export,
    Category::EmbeddedPrefetch,
    Category::Staging,
];

/// Degradation ladder (REQ-P11-11); applied by T-P11-07.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DegradeStep {
    #[default]
    None = 0,
    EvictOffscreen = 1,
    ShrinkInactive = 2,
    LowerLevel = 3,
    CpuExecutor = 4,
}

#[derive(Debug, thiserror::Error)]
#[error("over budget: {cat:?} needs {need} bytes, {free} free")]
pub struct OverBudget {
    pub cat: Category,
    pub need: u64,
    pub free: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerSnapshot {
    pub ram_used: u64,
    pub vram_used: u64,
    /// Non-empty `(category, bytes, gpu)` rows.
    pub by_cat: Vec<(Category, u64, bool)>,
    pub degrade: DegradeStep,
}

pub trait MemoryLedger: Send + Sync {
    /// # Errors
    /// `OverBudget` if `bytes` do not fit in the pool selected by `gpu`.
    fn reserve(
        &self,
        session: &str,
        cat: Category,
        bytes: u64,
        gpu: bool,
    ) -> Result<Reservation, OverBudget>;
    fn snapshot(&self) -> LedgerSnapshot;
}

/// Bytes held per `[gpu][category]`.
type Used = [[u64; CATEGORIES.len()]; 2];

/// Returns its bytes to the ledger on drop.
#[derive(Debug)]
#[must_use = "dropping the reservation releases the bytes"]
pub struct Reservation {
    used: Arc<Mutex<Used>>,
    cat: Category,
    bytes: u64,
    gpu: bool,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        lock(&self.used)[usize::from(self.gpu)][self.cat as usize] -= self.bytes;
    }
}

fn lock(used: &Mutex<Used>) -> MutexGuard<'_, Used> {
    used.lock().unwrap_or_else(PoisonError::into_inner)
}

/// [`MemoryLedger`] over the budget of one machine. The node cache is registered here: its own
/// byte counters are the `NodeCache` category, so they are never booked twice.
// shortcut: a mutex, not atomics, so check-and-add is one step; use atomics if profiles show
// contention. Cache inserts do not check the ledger; the P02 cache bounds itself and T-P11-07
// evicts it under pressure. No per-session totals until T-P11-08 needs them.
pub struct AtomicLedger {
    used: Arc<Mutex<Used>>,
    cache: Arc<dyn NodeCache>,
    ram_budget: u64,
    vram_budget: u64,
}

impl AtomicLedger {
    /// RAM pool: `ram_working + node_cache_cpu`; VRAM pool: `vram_preview`.
    #[must_use]
    pub fn new(budget: &MemoryBudget, cache: Arc<dyn NodeCache>) -> Self {
        Self {
            used: Arc::default(),
            cache,
            ram_budget: budget.ram_working + budget.node_cache_cpu,
            vram_budget: budget.vram_preview,
        }
    }

    /// Own reservations plus what the node cache holds now.
    fn totals(&self, used: &Used) -> Used {
        let stats = self.cache.stats();
        let mut all = *used;
        all[0][Category::NodeCache as usize] += stats.cpu_bytes;
        all[1][Category::NodeCache as usize] += stats.gpu_bytes;
        all
    }
}

impl MemoryLedger for AtomicLedger {
    fn reserve(
        &self,
        _session: &str,
        cat: Category,
        bytes: u64,
        gpu: bool,
    ) -> Result<Reservation, OverBudget> {
        let budget = if gpu {
            self.vram_budget
        } else {
            self.ram_budget
        };
        let mut used = lock(&self.used);
        let pool: u64 = self.totals(&used)[usize::from(gpu)].iter().sum();
        let free = budget.saturating_sub(pool);
        if bytes > free {
            return Err(OverBudget {
                cat,
                need: bytes,
                free,
            });
        }
        used[usize::from(gpu)][cat as usize] += bytes;
        Ok(Reservation {
            used: Arc::clone(&self.used),
            cat,
            bytes,
            gpu,
        })
    }

    fn snapshot(&self) -> LedgerSnapshot {
        let all = self.totals(&lock(&self.used));
        let by_cat = CATEGORIES
            .iter()
            .flat_map(|&cat| {
                [false, true].map(|gpu| (cat, all[usize::from(gpu)][cat as usize], gpu))
            })
            .filter(|&(_, bytes, _)| bytes > 0)
            .collect();
        LedgerSnapshot {
            ram_used: all[0].iter().sum(),
            vram_used: all[1].iter().sum(),
            by_cat,
            degrade: DegradeStep::None,
        }
    }
}
