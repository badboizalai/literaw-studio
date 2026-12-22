//! How much VRAM the AI may hold and how much it holds (REQ-M02-14).

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const BYTES_PER_MB: u64 = 1_000_000;
const MAX_MB: u64 = 1200;
/// Integrated GPUs share the system RAM (plan §6).
const MAX_INTEGRATED_MB: u64 = 512;
/// Plan §2.6.
pub(super) const POLL_EVERY: Duration = Duration::from_secs(5);

/// What the OS says about one adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoMemory {
    /// Bytes this process may use now (DXGI `Budget`).
    pub budget: u64,
    pub integrated: bool,
}

struct Poll {
    adapter_luid: u64,
    at: Instant,
    ai_budget_mb: Option<u32>,
}

#[derive(Default)]
struct State {
    poll: Option<Poll>,
    /// MB per model id.
    reserved: HashMap<String, u32>,
}

type Query = Box<dyn Fn(u64) -> Option<VideoMemory> + Send + Sync>;

/// Counts in decimal MB. Its lock is never held during a query or a model load, so any thread may
/// ask for [`resident_mb`](Self::resident_mb).
pub struct VramBudgeter {
    query: Query,
    state: Mutex<State>,
}

impl VramBudgeter {
    pub(super) fn new(query: Query) -> Self {
        Self {
            query,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks the OS again if the last answer is 5 s old or is about another adapter.
    pub(super) fn refresh(&self, adapter_luid: u64, now: Instant) {
        let is_fresh = |p: &Poll| p.adapter_luid == adapter_luid && now < p.at + POLL_EVERY;
        if self.state().poll.as_ref().is_some_and(is_fresh) {
            return;
        }
        let ai_budget_mb = (self.query)(adapter_luid).and_then(ai_budget);
        self.state().poll = Some(Poll {
            adapter_luid,
            at: now,
            ai_budget_mb,
        });
    }

    /// `None` until a model wants the GPU, and if the adapter cannot be queried.
    #[must_use]
    pub fn ai_budget_mb(&self) -> Option<u32> {
        self.state().poll.as_ref()?.ai_budget_mb
    }

    /// VRAM held by AI sessions, for `MachineInfo.ai_resident_vram` (REQ-P11-10; that is in bytes).
    #[must_use]
    pub fn resident_mb(&self) -> u32 {
        self.state().reserved.values().sum()
    }

    /// Sets the share of `model_id` to `mb`. Changes nothing if the total would exceed the budget.
    #[must_use]
    pub fn try_reserve(&self, model_id: &str, mb: u32) -> bool {
        let mut state = self.state();
        let budget = state.poll.as_ref().and_then(|p| p.ai_budget_mb);
        let others = state.reserved.iter().filter(|(id, _)| *id != model_id);
        let total = others.map(|(_, mb)| mb).sum::<u32>().saturating_add(mb);
        let fits = budget.is_some_and(|budget| total <= budget);
        if fits {
            state.reserved.insert(model_id.to_owned(), mb);
        }
        fits
    }

    pub fn release(&self, model_id: &str) {
        self.state().reserved.remove(model_id);
    }
}

/// `min(0.4 x budget, 1.2 GB)`.
fn ai_budget(memory: VideoMemory) -> Option<u32> {
    let max = if memory.integrated {
        MAX_INTEGRATED_MB
    } else {
        MAX_MB
    };
    u32::try_from((memory.budget / BYTES_PER_MB * 2 / 5).min(max)).ok()
}

/// The [`VideoMemory`] of the adapter with this LUID (`HighPart << 32 | LowPart`), from DXGI.
#[cfg(windows)]
#[must_use]
pub fn dxgi_video_memory(adapter_luid: u64) -> Option<VideoMemory> {
    use windows::Win32::{
        Foundation::LUID,
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
            IDXGIAdapter3, IDXGIFactory4,
        },
    };

    /// Less dedicated memory than this means an integrated GPU, as in `literaw-core::memory`.
    const INTEGRATED_BELOW: usize = 512 << 20;

    let luid = LUID {
        LowPart: u32::try_from(adapter_luid & 0xffff_ffff).ok()?,
        HighPart: u32::try_from(adapter_luid >> 32).ok()?.cast_signed(),
    };
    // SAFETY: plain COM factory creation; the returned interface is reference counted.
    let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory1() }.ok()?;
    // SAFETY: `factory` is live; an unknown LUID gives an error.
    let adapter: IDXGIAdapter3 = unsafe { factory.EnumAdapterByLuid(luid) }.ok()?;
    // SAFETY: `adapter` is a live interface.
    let desc = unsafe { adapter.GetDesc1() }.ok()?;
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: node 0 always exists and `info` is a live, writable out-parameter.
    unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &raw mut info) }
        .ok()?;
    Some(VideoMemory {
        budget: info.Budget,
        integrated: desc.DedicatedVideoMemory < INTEGRATED_BELOW,
    })
}

/// There is no DirectML outside Windows.
#[cfg(not(windows))]
#[must_use]
pub fn dxgi_video_memory(_adapter_luid: u64) -> Option<VideoMemory> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

    // TC-INT-AI-008: the real query, on whatever adapter the machine has.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn dxgi_reports_a_budget() {
        // SAFETY: plain COM calls on live interfaces.
        let luid = unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
            let adapter = factory.EnumAdapters1(0).unwrap();
            adapter.GetDesc1().unwrap().AdapterLuid
        };
        let luid = (u64::from(luid.HighPart.cast_unsigned()) << 32) | u64::from(luid.LowPart);
        assert!(dxgi_video_memory(luid).unwrap().budget > 0);
        assert_eq!(dxgi_video_memory(u64::MAX), None);
    }
}
