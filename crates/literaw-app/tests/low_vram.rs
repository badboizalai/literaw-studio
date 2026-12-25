//! SPEC-P11 T-P11-07 — simulated 256 MB VRAM: `dev://degraded` is emitted once per reason
//! (AC-P11-09).

use std::time::Duration;

use literaw_app::ipc::events::{DegradeReason, DevDegraded};
use literaw_core::memory::{
    DegradeEvent, DegradeLadder, DegradeStep, LedgerSnapshot, MemoryBudget,
};

// TC-INT-PIPE-015, TC-INT-PYR-005
#[test]
fn low_memory_and_cpu_fallback_each_emitted_once() {
    const MB: u64 = 1 << 20;
    let budget = MemoryBudget {
        vram_preview: 256 * MB,
        vram_export_peak: 0,
        ram_working: 2048 * MB,
        node_cache_cpu: 0,
        l0_tile_cache_tiles: 64,
        max_sessions: 3,
    };
    let snap = LedgerSnapshot {
        ram_used: 0,
        vram_used: 400 * MB,
        by_cat: vec![],
        degrade: DegradeStep::None,
    };
    let mut ladder = DegradeLadder::default();
    let emitted: Vec<DevDegraded> = (0..30)
        .filter_map(|s| ladder.observe(&snap, &budget, Duration::from_secs(s)))
        .map(|e| DevDegraded {
            session_id: "s".into(),
            reason: match e {
                DegradeEvent::LowMemory => DegradeReason::LowMemory,
                DegradeEvent::CpuFallback => DegradeReason::CpuFallback,
            },
            path: None,
        })
        .collect();
    let reasons: Vec<_> = emitted.iter().map(|d| d.reason).collect();
    assert_eq!(
        reasons,
        [DegradeReason::LowMemory, DegradeReason::CpuFallback]
    );
}
