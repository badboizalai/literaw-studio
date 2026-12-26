//! SPEC-P11 T-P11-09 — plan, render and compose at 1:1.
#![allow(
    clippy::cast_precision_loss,
    clippy::default_trait_access,
    clippy::unwrap_used
)]

use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use literaw_core::graph::{NodeId, Quality, Roi};
use literaw_core::nodes::demosaic::{AlgoParams, DemosaicParams};
use literaw_core::viewport::{Viewport, ViewportComposer, ViewportRenderer};
use literaw_gpu::nodes::demosaic::{
    Finalize, Hq, Normalize, ZoomDemosaic, ZoomKernel, ZoomRect, wgpu,
};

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

// TC-INT-PYR-002
#[test]
fn fixed_grid_center_first_and_at_most_two_in_flight() {
    let mut renderer = ViewportRenderer::new("s".into(), [1025, 1500], 0);
    let vp = viewport(240, 0, 785, 512);
    let keys = renderer.plan(vp);
    assert_eq!(
        keys.iter()
            .map(|k| (k.tx, k.ty, k.size))
            .collect::<Vec<_>>(),
        [(1, 0, 512), (0, 0, 512), (2, 0, 512)]
    );
    for (i, key) in keys[..2].iter().enumerate() {
        let work = renderer.next_tile(vp, false, None).unwrap();
        assert_eq!(work.key(), key);
        assert_eq!(
            work.request.roi,
            Roi {
                x: [512, 0][i],
                y: 0,
                w: 512,
                h: 512
            }
        );
        assert_eq!(
            (work.request.level, work.request.quality),
            (0, Quality::Settled)
        );
    }
    assert!(renderer.next_tile(vp, false, None).is_none());
    assert!(renderer.plan(viewport(u32::MAX, 0, 100, 1)).is_empty());
    assert!(renderer.plan(viewport(200, 0, 0, 1)).is_empty());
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
    eprintln!("Viewport GPU: {}", adapter.get_info().name);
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

fn paint(queue: &wgpu::Queue, tex: &wgpu::Texture, value: u16) {
    let pixels = vec![[value, 0, 0, 0x3c00_u16]; (tex.width() * tex.height()) as usize];
    queue.write_texture(
        tex.as_image_copy(),
        bytemuck::cast_slice(&pixels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(tex.width() * 8),
            rows_per_image: None,
        },
        tex.size(),
    );
}

// TC-INT-PYR-002
#[test]
fn gpu_composes_l0_and_l1_then_reuses_lru_tiles() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-002 GPU: no adapter");
        return;
    };
    let image = [70 * 512 + 1, 1];
    let mut cache = ViewportRenderer::new("s".into(), image, 0);
    let tail = viewport(70 * 512 - 2, 0, 3, 1);
    let work = cache
        .next_tile(viewport(70 * 512, 0, 1, 1), false, None)
        .unwrap();
    assert_eq!(
        work.request.roi,
        Roi {
            x: 70 * 512,
            y: 0,
            w: 1,
            h: 1
        }
    );
    let l0 = texture(&device, 1, 1);
    paint(&queue, &l0, 0x4000);
    assert!(cache.complete_tile(work, Some(l0)).unwrap());

    // Use a small separate image to exercise GPU placement and the odd L0 edge.
    let mut renderer = ViewportRenderer::new("s".into(), [513, 1], 0);
    let vp = viewport(510, 0, 3, 1);
    let l1 = texture(&device, 257, 1);
    paint(&queue, &l1, 0x3800);
    let edge = renderer
        .next_tile(viewport(512, 0, 1, 1), false, None)
        .unwrap();
    let tile = texture(&device, 1, 1);
    paint(&queue, &tile, 0x4000);
    assert!(renderer.complete_tile(edge, Some(tile)).unwrap());

    let composer = ViewportComposer::new(&device);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 24,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    let frame = composer
        .encode(&device, &mut enc, &mut renderer, vp, &l1)
        .unwrap();
    assert!(!frame.is_final);
    enc.copy_texture_to_buffer(
        frame.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: Default::default(),
        },
        frame.texture.size(),
    );
    queue.submit([enc.finish()]);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = readback.slice(..).get_mapped_range().unwrap();
    assert_eq!([bytes[1], bytes[9], bytes[17]], [0x38, 0x38, 0x40]);
    drop(bytes);

    let work = renderer.next_tile(vp, false, None).unwrap();
    assert!(
        renderer
            .complete_tile(work, Some(texture(&device, 512, 1)))
            .unwrap()
    );
    let mut enc = device.create_command_encoder(&Default::default());
    assert!(
        composer
            .encode(&device, &mut enc, &mut renderer, vp, &l1)
            .unwrap()
            .is_final
    );
    queue.submit([enc.finish()]);

    for tx in 0..64 {
        assert_eq!(cache.plan(tail).len(), 1); // touch the partial tile before each insertion
        let v = viewport(tx * 512, 0, 1, 1);
        let work = cache.next_tile(v, false, None).unwrap();
        assert!(
            cache
                .complete_tile(work, Some(texture(&device, 512, 1)))
                .unwrap()
        );
    }
    assert_eq!(cache.cached_tiles(), 64);
    assert!(cache.plan(viewport(70 * 512, 0, 1, 1)).is_empty());
    assert_eq!(cache.plan(viewport(0, 0, 1, 1)).len(), 1);
    assert!(cache.plan(viewport(512, 0, 1, 1)).is_empty());
}

// TC-INT-PYR-003
#[test]
fn refreshes_only_twelve_visible_tiles_and_discards_late_results() {
    let Some((device, _)) = gpu() else {
        eprintln!("SKIP TC-INT-PYR-003 GPU: no adapter");
        return;
    };
    let all = viewport(0, 0, 10 * 512, 4 * 512);
    let vp = viewport(3 * 512, 512, 4 * 512, 3 * 512);
    let mut renderer = ViewportRenderer::new("s".into(), [all.canvas_px_w, all.canvas_px_h], 1);
    let tile = texture(&device, 512, 512);
    while let Some(work) = renderer.next_tile(all, false, None) {
        assert!(renderer.complete_tile(work, Some(tile.clone())).unwrap());
    }
    assert_eq!(renderer.cached_tiles(), 40);
    renderer.invalidate_offscreen(2);
    let late = renderer.next_tile(vp, false, None).unwrap();
    renderer.invalidate_offscreen(3);
    assert!(!renderer.complete_tile(late, Some(tile.clone())).unwrap());
    let mut dispatched = 0;
    while let Some(work) = renderer.next_tile(vp, true, Some(NodeId("N08"))) {
        assert_eq!(work.request.rev, 3);
        assert_eq!(work.request.first_dirty, None); // tiles missed more than one revision
        assert!((3..7).contains(&work.key().tx) && (1..4).contains(&work.key().ty));
        assert!(renderer.complete_tile(work, Some(tile.clone())).unwrap());
        dispatched += 1;
    }
    assert_eq!(dispatched, 12);
    assert_eq!(renderer.cached_tiles(), 40);
    let left = viewport(0, 0, 512, 512);
    assert_eq!(renderer.plan(left).len(), 1);
    let work = renderer
        .next_tile(left, false, Some(NodeId("N08")))
        .unwrap();
    assert_eq!(work.request.rev, 3);
    assert!(renderer.complete_tile(work, Some(tile.clone())).unwrap());
    renderer.invalidate_offscreen(4);
    let work = renderer
        .next_tile(left, false, Some(NodeId("N08")))
        .unwrap();
    assert_eq!(work.request.first_dirty, Some(NodeId("N08")));
    assert!(renderer.complete_tile(work, Some(tile)).unwrap());
}

// TC-PERF-PYR-003 — headless GPU smoke with a resident synthetic 61 MP mosaic.
// Tier B timings from input to presentation require a native app run.
#[test]
#[ignore = "GPU timing smoke, run explicitly with --ignored --nocapture"]
fn first_tile_and_pan_gpu_timing() {
    let (device, queue) = gpu().unwrap();
    let image = [9600, 6376];
    let normalize = Normalize::new(&device);
    let hq = Hq::new(&device);
    let finalize = Finalize::new(&device);
    let zoom = ZoomDemosaic {
        normalize: &normalize,
        kernel: ZoomKernel::Hq(&hq),
        finalize: &finalize,
    };
    let samples = vec![8192; (image[0] * image[1]) as usize];
    let mosaic = normalize
        .upload(&device, &queue, &samples, (image[0], image[1]))
        .unwrap();
    drop(samples);
    let params = DemosaicParams {
        tile_origin: [0; 2],
        tile_size: [0; 2],
        image_size: image,
        core_origin: [0; 2],
        core_size: [0; 2],
        cfa_period: 2,
        algo: 3,
        black: [[0.0; 4]; 9],
        inv_range: [[1.0 / 16384.0; 4]; 9],
        cfa: [[0, 1, 1, 2]; 9],
        wb_ref: [1.0; 4],
    };
    let algo = AlgoParams {
        eps: 1e-5,
        clip_frac: 0.995,
        green_clamp: 0.25,
        decide_tau: 0.1,
        homog_k: 8.0,
        select_frac: 0.875,
        n_dirs: 0,
        pass_index: 0,
    };
    let l1 = texture(&device, image[0].div_ceil(2), image[1].div_ceil(2));
    let composer = ViewportComposer::new(&device);
    let frame = |renderer: &mut ViewportRenderer, vp| {
        let mut enc = device.create_command_encoder(&Default::default());
        if let Some(work) = renderer.next_tile(vp, false, None) {
            let Roi { x, y, w, h } = work.request.roi;
            let tile = zoom
                .encode_tile(
                    &device,
                    &mut enc,
                    &mosaic,
                    ZoomRect { x, y, w, h },
                    (&params, &algo),
                    (0, |_, _, rgb| Ok(rgb)),
                )
                .unwrap();
            assert!(renderer.complete_tile(work, Some(tile)).unwrap());
        }
        let _frame = composer
            .encode(&device, &mut enc, renderer, vp, &l1)
            .unwrap();
        queue.submit([enc.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let mut renderer = ViewportRenderer::new("s".into(), image, 0);
    frame(&mut renderer, viewport(4480, 2800, 1280, 720)); // warm shader and upload
    let mut first = [Duration::ZERO; 30];
    for elapsed in &mut first {
        let mut cold = ViewportRenderer::new("s".into(), image, 0);
        let start = Instant::now();
        frame(&mut cold, viewport(4480, 2800, 1280, 720));
        *elapsed = start.elapsed();
    }
    first.sort_unstable();
    let start = Instant::now();
    let mut pan = Vec::new();
    for i in 0.. {
        let before = Instant::now();
        frame(
            &mut renderer,
            viewport(3600 + 8 * (i % 250), 2800, 1280, 720),
        );
        pan.push(before.elapsed());
        if start.elapsed() >= Duration::from_secs(5) {
            break;
        }
    }
    pan.sort_unstable();
    assert!(renderer.cached_tiles() > 1 && renderer.cached_tiles() <= 64);
    eprintln!(
        "TC-PERF-PYR-003 GPU: first p95 {:?}; pan p5 {:.1} FPS ({} frames)",
        first[28],
        1.0 / pan[(pan.len() * 95).div_ceil(100) - 1].as_secs_f64(),
        pan.len()
    );
}
