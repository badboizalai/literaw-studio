//! SPEC-P11 T-P11-10 — L0 zoom tile cache shrinks to 256² and fewer tiles at degrade step 3,
//! and recovers to 512² / 64 tiles when memory pressure subsides.
#![allow(
    clippy::cast_precision_loss,
    clippy::default_trait_access,
    clippy::unwrap_used
)]

use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use literaw_core::graph::{Quality, Roi};
use literaw_core::memory::{
    DegradeEvent, DegradeLadder, DegradeStep, LedgerSnapshot, MemoryBudget,
};
use literaw_core::viewport::{Viewport, ViewportRenderer};
use literaw_gpu::nodes::demosaic::wgpu;

fn viewport(x: u32, y: u32, w: u32, h: u32) -> Viewport {
    Viewport {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        zoom: 1.0,
        canvas_px_w: w,
        canvas_px_h: h,
        quality: Quality::Settled,
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        std::thread::yield_now();
    }
}

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let instance = wgpu::Instance::new(desc);
    let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
    Some(
        block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .unwrap(),
    )
}

fn texture(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn budget_256mb() -> MemoryBudget {
    MemoryBudget {
        ram_working: 800 * 1024 * 1024,
        vram_preview: 256 * 1024 * 1024,
        vram_export_peak: 450 * 1024 * 1024,
        node_cache_cpu: 256 * 1024 * 1024,
        l0_tile_cache_tiles: 64,
        max_sessions: 1,
    }
}

// TC-INT-PYR-005
#[test]
fn degrade_step_three_shrinks_tiles_to_256_and_recovers() {
    let mut renderer = ViewportRenderer::new("s".into(), [9600, 6376], 1);
    assert_eq!(renderer.tile_size(), 512);
    assert_eq!(renderer.tile_capacity(), 64);

    let vp = viewport(0, 0, 1024, 512);
    let normal_keys = renderer.plan(vp);
    assert_eq!(normal_keys.len(), 2);
    assert!(normal_keys.iter().all(|k| k.size == 512));

    // Climb the degrade ladder under 256 MB VRAM cap to step 3 (LowerLevel).
    let budget = budget_256mb();
    let mut ladder = DegradeLadder::default();
    let over = LedgerSnapshot {
        ram_used: 100 * 1024 * 1024,
        vram_used: 300 * 1024 * 1024,
        by_cat: Default::default(),
        degrade: DegradeStep::None,
    };
    assert_eq!(ladder.observe(&over, &budget, Duration::from_secs(0)), None);
    assert_eq!(ladder.step(), DegradeStep::EvictOffscreen);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 512);

    assert_eq!(
        ladder.observe(&over, &budget, Duration::from_secs(1)),
        Some(DegradeEvent::LowMemory)
    );
    assert_eq!(ladder.step(), DegradeStep::ShrinkInactive);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 512);

    // Step 3: LowerLevel -> 256² tiles and reduced cache capacity.
    assert_eq!(ladder.observe(&over, &budget, Duration::from_secs(2)), None);
    assert_eq!(ladder.step(), DegradeStep::LowerLevel);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 256);
    assert!(renderer.tile_capacity() < 64);

    let degraded_keys = renderer.plan(vp);
    assert_eq!(degraded_keys.len(), 8);
    assert!(degraded_keys.iter().all(|k| k.size == 256));
    let work = renderer.next_tile(vp, false, None).unwrap();
    assert_eq!(work.key().size, 256);
    assert_eq!(work.request.roi.w, 256);
    assert_eq!(work.request.roi.h, 256);

    // Step 4 (CpuExecutor) keeps 256² tiles.
    assert_eq!(
        ladder.observe(&over, &budget, Duration::from_secs(3)),
        Some(DegradeEvent::CpuFallback)
    );
    assert_eq!(ladder.step(), DegradeStep::CpuExecutor);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 256);

    // Recover below 70% for 10s per step: CpuExecutor -> LowerLevel -> ShrinkInactive (512²).
    let calm = LedgerSnapshot {
        ram_used: 100 * 1024 * 1024,
        vram_used: 100 * 1024 * 1024,
        by_cat: Default::default(),
        degrade: DegradeStep::None,
    };
    ladder.observe(&calm, &budget, Duration::from_secs(10));
    ladder.observe(&calm, &budget, Duration::from_secs(20));
    assert_eq!(ladder.step(), DegradeStep::LowerLevel);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 256);

    ladder.observe(&calm, &budget, Duration::from_secs(21));
    ladder.observe(&calm, &budget, Duration::from_secs(31));
    assert_eq!(ladder.step(), DegradeStep::ShrinkInactive);
    renderer.apply_degrade(ladder.step());
    assert_eq!(renderer.tile_size(), 512);
    assert_eq!(renderer.tile_capacity(), 64);

    // Late 256² work from before recovery is cleanly ignored.
    assert!(!renderer.complete_tile(work, None).unwrap());

    let recovered_keys = renderer.plan(vp);
    assert_eq!(recovered_keys.len(), 2);
    assert!(recovered_keys.iter().all(|k| k.size == 512));
}

// TC-INT-PYR-005
#[test]
fn degraded_cache_enforces_reduced_tile_limit_and_evicts_old_grid() {
    let Some((device, _queue)) = gpu() else {
        eprintln!("No Vulkan/DX12 adapter; skipping GPU tile cache degrade test");
        return;
    };

    let mut renderer = ViewportRenderer::new("s".into(), [9600, 6376], 1);
    let vp_normal = viewport(0, 0, 1024, 512);
    let w512 = renderer.next_tile(vp_normal, false, None).unwrap();
    let tex512 = texture(&device, w512.request.roi.w, w512.request.roi.h);
    assert!(renderer.complete_tile(w512, Some(tex512)).unwrap());
    assert_eq!(renderer.cached_tiles(), 1);

    // Entering step 3 clears the 512² cache and caps cached tiles at the degraded capacity.
    renderer.apply_degrade(DegradeStep::LowerLevel);
    assert_eq!(renderer.cached_tiles(), 0);
    let cap = renderer.tile_capacity();
    assert!(cap > 0 && cap < 64);

    // Fill more than `cap` tiles at 256²; cache must not exceed `cap`.
    let total = cap + 8;
    for i in 0..total {
        let idx = u32::try_from(i).unwrap();
        let tx = idx % 16;
        let ty = idx / 16;
        let vp = viewport(tx * 256, ty * 256, 256, 256);
        let work = renderer.next_tile(vp, false, None).unwrap();
        assert_eq!(
            work.request.roi,
            Roi {
                x: tx * 256,
                y: ty * 256,
                w: 256,
                h: 256,
            }
        );
        let tex = texture(&device, 256, 256);
        assert!(renderer.complete_tile(work, Some(tex)).unwrap());
    }
    assert_eq!(renderer.cached_tiles(), cap);

    // Recovering to None clears 256² tiles and restores 512² capacity.
    renderer.apply_degrade(DegradeStep::None);
    assert_eq!(renderer.cached_tiles(), 0);
    assert_eq!(renderer.tile_size(), 512);
    assert_eq!(renderer.tile_capacity(), 64);
}

// TC-INT-PYR-005
#[test]
fn degraded_cache_still_holds_a_viewport_larger_than_its_limit() {
    let Some((device, _queue)) = gpu() else {
        eprintln!("No Vulkan/DX12 adapter; skipping GPU tile cache degrade test");
        return;
    };

    let mut renderer = ViewportRenderer::new("s".into(), [9600, 6376], 1);
    renderer.apply_degrade(DegradeStep::LowerLevel);
    let vp = viewport(0, 0, 2560, 1440); // 10 × 6 = 60 tiles of 256²
    let mut renders = 0;
    while let Some(work) = renderer.next_tile(vp, true, None) {
        let tex = texture(&device, work.request.roi.w, work.request.roi.h);
        assert!(renderer.complete_tile(work, Some(tex)).unwrap());
        renders += 1;
        assert!(renders <= 60, "visible tiles evict each other");
    }
    assert_eq!(renders, 60);
    assert!(renderer.plan(vp).is_empty());
}
