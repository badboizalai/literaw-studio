//! SPEC-P03 AC-P03-10 — smoke GPU cho tile đầu của viewport L0.
#![allow(clippy::expect_used)]

use literaw_core::nodes::demosaic::{AlgoParams, DemosaicParams};
use literaw_gpu::nodes::demosaic::{
    Finalize, Hq, Normalize, ZoomDemosaic, ZoomKernel, ZoomRect, wgpu, zoom_tiles,
};

const IMAGE: [u32; 2] = [6000, 4000];

// TC-PERF-DEMOS-002: crop ROI at the sensor edge, including partial tiles.
#[test]
fn zoom_tiles_cover_only_the_visible_region() {
    let viewport = ZoomRect {
        x: 5399,
        y: 3449,
        w: 800,
        h: 800,
    };
    let tiles = zoom_tiles(IMAGE, viewport).collect::<Vec<_>>();
    assert_eq!(
        tiles
            .iter()
            .map(|t| (t.x, t.y, t.w, t.h))
            .collect::<Vec<_>>(),
        [
            (5399, 3449, 512, 512),
            (5911, 3449, 89, 512),
            (5399, 3961, 512, 39),
            (5911, 3961, 89, 39),
        ]
    );
    assert_eq!(
        zoom_tiles(
            IMAGE,
            ZoomRect {
                x: 6000,
                ..viewport
            }
        )
        .count(),
        0
    );
}

// TC-PERF-DEMOS-002: time only GPU work on the software adapter. The 200 ms
// display budget requires a separate end-to-end run on the Tier B reference machine.
#[tokio::test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
async fn zoom_first_hq_tile_gpu_smoke() {
    let mut config = wgpu::InstanceDescriptor::new_without_display_handle();
    config.backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let instance = wgpu::Instance::new(config);
    let Ok(adapter) = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            force_fallback_adapter: true,
            ..Default::default()
        })
        .await
    else {
        eprintln!("SKIP TC-PERF-DEMOS-002 GPU: no software adapter");
        return;
    };
    let features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            required_features: features,
            ..Default::default()
        })
        .await
        .expect("GPU device");
    let normalize = Normalize::new(&device);
    let hq = Hq::new(&device);
    let finalize = Finalize::new(&device);
    let zoom = ZoomDemosaic {
        normalize: &normalize,
        kernel: ZoomKernel::Hq(&hq),
        finalize: &finalize,
    };

    let mut samples = vec![0; (IMAGE[0] * IMAGE[1]) as usize];
    for row in samples.chunks_exact_mut(IMAGE[0] as usize).skip(3400) {
        row[5400..].fill(8192);
    }
    let mosaic = normalize
        .upload(&device, &queue, &samples, (IMAGE[0], IMAGE[1]))
        .expect("resident 24MP mosaic");
    let viewport = ZoomRect {
        x: 5488,
        y: 3488,
        w: 512,
        h: 512,
    };
    let tile = zoom_tiles(IMAGE, viewport)
        .next()
        .expect("first cache miss");

    let mut cfa = [[0; 4]; 9];
    cfa[0] = [0, 1, 1, 2];
    let params = DemosaicParams {
        tile_origin: [0; 2],
        tile_size: [0; 2],
        image_size: IMAGE,
        core_origin: [0; 2],
        core_size: [0; 2],
        cfa_period: 2,
        algo: 3,
        black: [[0.0; 4]; 9],
        inv_range: [[1.0 / 16384.0; 4]; 9],
        cfa,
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

    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let queries = features.contains(wgpu::Features::TIMESTAMP_QUERY).then(|| {
        device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        })
    });
    let checkpoint = |enc: &mut wgpu::CommandEncoder, index| {
        if let Some(query_set) = &queries {
            enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(index),
                    end_of_pass_write_index: None,
                }),
            });
        }
    };
    checkpoint(&mut enc, 0);
    let out = zoom
        .encode_tile(
            &device,
            &mut enc,
            &mosaic,
            tile,
            (&params, &algo),
            (8, |_, _, rgb| {
                assert_eq!((rgb.width(), rgb.height()), (560, 560));
                Ok(rgb)
            }),
        )
        .expect("HQ tile");
    checkpoint(&mut enc, 1);

    assert_eq!((out.width(), out.height()), (512, 512));
    assert_eq!(out.format(), wgpu::TextureFormat::Rgba16Float);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 32,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let resolve = queries.map(|queries| {
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        enc.resolve_query_set(&queries, 0..2, &resolve, 0);
        enc.copy_buffer_to_buffer(&resolve, 0, &readback, 16, Some(16));
        resolve
    });
    enc.copy_texture_to_buffer(
        out.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout::default(),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.expect("tile readback"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU completion");
    let bytes = readback.slice(..).get_mapped_range().expect("mapped tile");
    // RGBA16F: linear 0.5 in RGB, zero clipped channels.
    assert_eq!(&bytes[..8], &[0, 0x38, 0, 0x38, 0, 0x38, 0, 0]);
    if resolve.is_some() {
        let ticks =
            |start| u64::from_ne_bytes(bytes[start..start + 8].try_into().expect("timestamp"));
        let elapsed = ticks(24)
            .checked_sub(ticks(16))
            .expect("ordered GPU timestamps");
        assert!(elapsed > 0);
        let ms = elapsed as f64 * f64::from(queue.get_timestamp_period()) / 1e6;
        eprintln!(
            "TC-PERF-DEMOS-002: {} GPU {ms:.2} ms",
            adapter.get_info().name
        );
    } else {
        eprintln!("SKIP TC-PERF-DEMOS-002 timing: adapter has no timestamp queries");
    }
}
