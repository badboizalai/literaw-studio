//! SPEC-P11 memory budget, ledger and machine info (T-P11-06).

#![allow(clippy::expect_used)]

use std::sync::Arc;

use literaw_core::graph::{
    CacheBudget, CacheEntry, CacheKey, CachePayload, MemoryNodeCache, NodeCache, NodeId,
};
use literaw_core::memory::{
    AtomicLedger, Category, MachineInfo, MemoryBudget, MemoryLedger, compute_budget,
};
use literaw_core::pyramid::level::GpuTier;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

fn machine(vram: u64, uma: bool, ram_total: u64, ram_available: u64) -> MachineInfo {
    MachineInfo {
        ram_total,
        ram_available,
        vram_dedicated: vram,
        uma,
        tier: GpuTier::B,
        ai_resident_vram: 0,
    }
}

fn table() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-P11-preview-pyramid-memory/contracts/memory-budget.json"
    ))
    .expect("memory-budget.json")
}

fn num(v: &serde_json::Value) -> u64 {
    v.as_u64().expect("integer")
}

// TC-UNIT-PYR-003
#[test]
fn vram_preview_of_the_simulated_machines() {
    let cases = [
        (machine(4 * GB, false, 16 * GB, 8 * GB), 3 * GB / 2), // 0.45·4 GB capped at 1.5 GB
        (machine(2 * GB, false, 16 * GB, 8 * GB), 2 * GB / 20 * 9),
        (machine(0, true, 8 * GB, 2 * GB), GB / 2), // 0.25·available
        (machine(0, true, 16 * GB, 10 * GB), GB),   // capped at 1 GB
    ];
    for (mut m, expected) in cases {
        assert_eq!(compute_budget(&m, 24.0, 3).vram_preview, expected, "{m:?}");
        m.ai_resident_vram = 300 * MB;
        assert_eq!(
            compute_budget(&m, 24.0, 3).vram_preview,
            expected - 300 * MB,
            "{m:?}"
        );
        m.ai_resident_vram = 64 * GB;
        assert_eq!(compute_budget(&m, 24.0, 3).vram_preview, 0, "{m:?}");
    }
}

// TC-UNIT-PYR-003: constants stay in sync with memory-budget.json (DEC-012).
#[test]
fn constants_match_the_contract_table() {
    let t = table();
    let m = machine(64 * GB, false, 64 * GB, 32 * GB);
    let b = compute_budget(&m, 24.0, 3);
    assert_eq!(
        b.vram_preview,
        num(&t["vram_preview"]["discrete"]["cap_bytes"])
    );
    let uma = compute_budget(&machine(0, true, 64 * GB, 32 * GB), 24.0, 3);
    assert_eq!(
        uma.vram_preview,
        num(&t["vram_preview"]["uma"]["cap_bytes"])
    );
    assert_eq!(b.vram_export_peak, num(&t["vram_export_peak_bytes"]));
    assert_eq!(
        u64::from(b.l0_tile_cache_tiles),
        num(&t["l0_tile"]["max_tiles"])
    );
    assert_eq!(b.node_cache_cpu, 512 * MB);
    for row in t["ram_working_target"].as_array().expect("rows") {
        #[allow(clippy::cast_precision_loss)]
        let mp = num(&row["megapixels"]) as f32;
        assert_eq!(compute_budget(&m, mp, 3).ram_working, num(&row["bytes"]));
    }
    assert_eq!(
        u64::from(b.max_sessions),
        num(&t["max_sessions"]["default"])
    );
    let floor = num(&t["max_sessions"]["when_ram_below_bytes"]);
    let at = |ram| compute_budget(&machine(0, true, ram, GB), 24.0, 3).max_sessions;
    assert_eq!(u64::from(at(floor - 1)), num(&t["max_sessions"]["then"]));
    assert_eq!(at(floor), 3);
}

// TC-UNIT-PYR-003
#[test]
fn ram_working_interpolates_and_sessions_are_clamped() {
    let m = machine(0, true, 16 * GB, 8 * GB);
    let ram = |mp| compute_budget(&m, mp, 3).ram_working;
    assert_eq!(ram(1.0), ram(24.0));
    assert_eq!(ram(150.0), ram(102.0));
    assert_eq!(ram(f32::NAN), ram(102.0));
    assert_eq!(ram(42.5), u64::midpoint(ram(24.0), ram(61.0)));
    let sessions = |s| compute_budget(&m, 24.0, s).max_sessions;
    assert_eq!((sessions(0), sessions(2), sessions(9)), (1, 2, 3));
}

fn budget() -> MemoryBudget {
    let mut b = compute_budget(&machine(4 * GB, false, 16 * GB, 8 * GB), 24.0, 3);
    b.vram_preview = 100 * MB;
    b.ram_working = 50 * MB;
    b.node_cache_cpu = 10 * MB;
    b
}

fn entry(payload: CachePayload, bytes: u64) -> CacheEntry {
    CacheEntry::new(payload, bytes, NodeId("N07"), 0, "s".into())
}

// TC-INT-PYR-004
#[test]
fn ledger_reserves_releases_and_counts_the_node_cache() {
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 100 * MB,
        cpu_bytes: 10 * MB,
    }));
    let ledger = AtomicLedger::new(&budget(), cache.clone());

    let a = ledger
        .reserve("s", Category::Pyramid, 60 * MB, true)
        .expect("fits");
    cache
        .insert(
            CacheKey([1; 32]),
            entry(CachePayload::Gpu(Arc::new(())), 30 * MB),
        )
        .expect("fits");
    let over = ledger
        .reserve("s", Category::Masks, 11 * MB, true)
        .expect_err("over budget");
    assert_eq!(
        (over.cat, over.need, over.free),
        (Category::Masks, 11 * MB, 10 * MB)
    );
    // RAM and VRAM are separate pools.
    let c = ledger
        .reserve("s", Category::Mosaic, 50 * MB, false)
        .expect("fits");

    let s = ledger.snapshot();
    assert_eq!((s.vram_used, s.ram_used), (90 * MB, 50 * MB));
    assert_eq!(
        s.by_cat,
        vec![
            (Category::Mosaic, 50 * MB, false),
            (Category::Pyramid, 60 * MB, true),
            (Category::NodeCache, 30 * MB, true),
        ]
    );

    drop(a);
    drop(c);
    cache.clear_session("s");
    let s = ledger.snapshot();
    assert_eq!((s.vram_used, s.ram_used), (0, 0));
    assert!(s.by_cat.is_empty());
}

// TC-INT-PYR-004: reservations never exceed the budget under contention.
#[test]
fn concurrent_reservations_stay_within_budget() {
    let ledger = AtomicLedger::new(
        &budget(),
        Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 0,
        })),
    );
    let held: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    (0..50)
                        .filter_map(|_| ledger.reserve("s", Category::Staging, MB, true).ok())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("worker"))
            .collect()
    });
    assert_eq!(held.len(), 100);
    assert_eq!(ledger.snapshot().vram_used, 100 * MB);
}

// TC-INT-PYR-004 (AC-P11-08): ledger total matches the wgpu allocator report within 5 %.
#[test]
fn ledger_matches_the_wgpu_allocator_report() {
    let Some((device, _queue)) =
        adapter().and_then(|a| block_on(a.request_device(&wgpu::DeviceDescriptor::default())).ok())
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let allocated = || {
        device
            .generate_allocator_report()
            .map(|r| r.total_allocated_bytes)
    };
    let Some(before) = allocated() else {
        eprintln!("skip: backend has no allocator report");
        return;
    };

    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 0,
    }));
    let ledger = AtomicLedger::new(&budget(), cache);
    let _held: Vec<_> = (0..4)
        .map(|_| {
            let reservation = ledger
                .reserve("s", Category::Pyramid, 16 * MB, true)
                .expect("fits");
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16 * MB,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            });
            (reservation, buffer)
        })
        .collect();
    let real = allocated().expect("report") - before;
    let counted = ledger.snapshot().vram_used;
    assert!(
        real.abs_diff(counted) <= counted / 20,
        "allocator {real} vs ledger {counted}"
    );
}

/// One adapter per test process: creating Vulkan instances in parallel makes the loader SIGSEGV
/// (see `literaw-gpu/tests/demosaic_util/mod.rs`).
fn adapter() -> Option<&'static wgpu::Adapter> {
    static ADAPTER: std::sync::OnceLock<Option<wgpu::Adapter>> = std::sync::OnceLock::new();
    ADAPTER
        .get_or_init(|| {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
        })
        .as_ref()
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

// TC-UNIT-PYR-003: the real OS queries answer (DXGI and GlobalMemoryStatusEx on Windows).
#[test]
fn detect_reads_this_machine() {
    let info = adapter().map(wgpu::Adapter::get_info);
    let (vendor, device, integrated) = info.as_ref().map_or((0, 0, false), |i| {
        let integrated = i.device_type != wgpu::DeviceType::DiscreteGpu;
        (i.vendor, i.device, integrated)
    });
    let m = MachineInfo::detect(vendor, device, integrated, GpuTier::B);
    eprintln!("{info:?}\n{m:?}");
    assert!(m.ram_available > 0 && m.ram_available <= m.ram_total);
    assert_eq!(m.uma, m.vram_dedicated == 0);
}
