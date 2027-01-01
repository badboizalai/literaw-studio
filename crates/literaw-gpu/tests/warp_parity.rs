//! SPEC-R05 CPU/GPU field, image resampling and manual dab checks.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

#[allow(clippy::expect_used)]
mod demosaic_util;

use demosaic_util::gpu;
use literaw_core::graph::Roi;
use literaw_core::nodes::retouch::liquify::{GpuTile, LiquifyWarp, WarpFilter};
use literaw_gpu::nodes::retouch_liquify::{DabParams, ManualDab, WARP_WGSL, Warp};
use literaw_retouch::liquify::{
    ControlSet, FaceFrame, FieldGrid, FieldSpline, LiquifyBrushTool, LiquifyDab, ManualGrid, V2,
    WarpUniforms, solve,
};
use wgpu::util::DeviceExt;

fn readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    size: u64,
) -> Vec<u8> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let (send, recv) = std::sync::mpsc::channel();
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            send.send(result).unwrap();
        });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    recv.recv_timeout(std::time::Duration::from_secs(5))
        .unwrap()
        .unwrap();
    staging.slice(..).get_mapped_range().unwrap().to_vec()
}

fn field(scale: f64) -> FieldGrid {
    let frame = FaceFrame {
        c: V2::new(64.0, 55.0) * scale,
        x_hat: V2::new(0.96, 0.28),
        y_hat: V2::new(0.28, -0.96),
        w: 44.0 * scale,
        h: 40.0 * scale,
        iod: 21.0 * scale,
    };
    let positions = [
        [-0.27, -0.22],
        [-0.17, -0.22],
        [0.0, 0.0],
        [0.4, 0.2],
        [-0.6, -0.4],
        [0.6, -0.4],
        [-0.6, 0.4],
        [0.6, 0.4],
    ];
    let p: Vec<_> = positions
        .iter()
        .map(|&[x, y]| frame.to_px(V2::new(x, y)))
        .collect();
    let mut q = p.clone();
    q[0] = q[0] - frame.x_hat * (0.16 * scale);
    q[1] = q[1] + frame.x_hat * (0.16 * scale);
    solve(&frame, &ControlSet { p, q })
}

// TC-UNIT-LIQ-011 — still validates the WGSL layout on hosts without an adapter.
#[test]
fn warp_uniforms_match_wgsl() {
    let module = naga::front::wgsl::parse_str(WARP_WGSL)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(WARP_WGSL)));
    let ty = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("WarpUniforms"))
        .unwrap()
        .1;
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("expected struct")
    };
    assert_eq!(*span as usize, size_of::<WarpUniforms>());
    assert_eq!(
        members
            .iter()
            .map(|m| m.offset as usize)
            .collect::<Vec<_>>(),
        [
            std::mem::offset_of!(WarpUniforms, origin),
            std::mem::offset_of!(WarpUniforms, x_hat),
            std::mem::offset_of!(WarpUniforms, scale),
            std::mem::offset_of!(WarpUniforms, n),
            std::mem::offset_of!(WarpUniforms, filter),
            std::mem::offset_of!(WarpUniforms, manual_scale),
            std::mem::offset_of!(WarpUniforms, _pad),
        ]
    );
}

// TC-UNIT-LIQ-011 — the R/G pixel ramps expose GPU source coordinates to subpixel accuracy.
#[test]
fn gpu_field_pixels_inverse_and_identity() {
    assert_eq!(size_of::<WarpUniforms>(), 48);
    let Some((device, queue)) = gpu() else { return };
    let roi = Roi {
        x: 0,
        y: 0,
        w: 128,
        h: 112,
    };
    let src: Vec<[f32; 4]> = (0..roi.h)
        .flat_map(|y| (0..roi.w).map(move |x| [x as f32 + 0.5, y as f32 + 0.5, -0.0, 1.0]))
        .collect();
    let pass = Warp::new(&device);
    let draw = |plan: &LiquifyWarp, src: &[[f32; 4]], source, output, filter| {
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(src),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = plan
            .encode(
                &pass,
                &device,
                &mut encoder,
                &buf,
                GpuTile {
                    source,
                    output,
                    level: 0,
                    filter,
                    manual: None,
                },
            )
            .unwrap();
        queue.submit([encoder.finish()]);
        readback(
            &device,
            &queue,
            &out,
            u64::from(output.w) * u64::from(output.h) * 16,
        )
    };

    let grid = field(1.0);
    let spline = FieldSpline::new(&grid);
    let plan = LiquifyWarp::new(&[("a", &grid)], None, [roi.w, roi.h]).unwrap();
    let pixels = draw(&plan, &src, roi, roi, WarpFilter::Bilinear);
    let mut max_field: f64 = 0.0;
    let mut max_inverse: f64 = 0.0;
    for (i, rgb) in bytemuck::cast_slice::<u8, [f32; 4]>(&pixels)
        .iter()
        .enumerate()
    {
        let v = V2::new(
            (i % roi.w as usize) as f64 + 0.5,
            (i / roi.w as usize) as f64 + 0.5,
        );
        let expected = v + spline.displacement(v);
        let actual = V2::new(rgb[0].into(), rgb[1].into());
        max_field = max_field.max((expected - actual).norm());
        max_inverse = max_inverse.max((spline.forward(actual) - v).norm());
    }
    eprintln!("field max {max_field:.6} px; inverse max {max_inverse:.6} px");
    assert!(max_field <= 0.02);
    assert!(max_inverse <= 0.3);
    assert_eq!(pixels, draw(&plan, &src, roi, roi, WarpFilter::Bilinear));

    let zero = LiquifyWarp::new(&[], None, [roi.w, roi.h]).unwrap();
    assert_eq!(
        draw(&zero, &src, roi, roi, WarpFilter::Lanczos2),
        bytemuck::cast_slice::<_, u8>(&src)
    );

    let mut manual = ManualGrid::for_image(roi.w, roi.h).unwrap();
    manual.apply_dab(
        LiquifyBrushTool::Push,
        LiquifyDab {
            x: 0.5,
            y: 0.4,
            dx: 0.014,
            dy: -0.02,
        },
        0.18,
        100.0,
    );
    let mut right = field(1.0);
    right.frame.c.x += 36.0;
    let plan = LiquifyWarp::new(
        &[("b", &right), ("a", &grid)],
        Some(&manual),
        [roi.w, roi.h],
    )
    .unwrap();
    let edge: Vec<_> = src
        .iter()
        .map(|p| {
            let value = if p[0] < 62.0 { -0.25 } else { 1.5 };
            [value, value, value, 1.0]
        })
        .collect();
    let warped = draw(&plan, &edge, roi, roi, WarpFilter::Lanczos2);
    let cpu = plan
        .warp_rgba(&edge, roi, roi, 0, WarpFilter::Lanczos2)
        .unwrap();
    for (gpu, cpu) in bytemuck::cast_slice::<u8, [f32; 4]>(&warped)
        .iter()
        .zip(cpu)
    {
        assert!((-0.25..=1.5).contains(&gpu[0]));
        assert!((gpu[0] - cpu[0]).abs() < 0.001);
    }
    let halo = plan.halo(0);
    assert!((4..64).contains(&halo));
    let out = Roi {
        x: 64,
        w: 64,
        ..roi
    };
    let source = Roi {
        x: 64 - halo,
        w: 64 + halo,
        ..roi
    };
    let tile: Vec<_> = edge
        .chunks_exact(128)
        .flat_map(|row| &row[source.x as usize..])
        .copied()
        .collect();
    let tiled = draw(&plan, &tile, source, out, WarpFilter::Lanczos2);
    for (full, tile) in warped
        .chunks_exact(128 * 16)
        .zip(tiled.chunks_exact(64 * 16))
    {
        assert_eq!(&full[64 * 16..], tile);
    }
}

// TC-UNIT-LIQ-011 — GPU dabs reuse the CPU Jacobian limiter's accepted scale.
#[test]
fn gpu_manual_dab_matches_guarded_grid() {
    let Some((device, queue)) = gpu() else { return };
    let pass = ManualDab::new(&device);
    let mut cpu = ManualGrid::new(64, 48).unwrap();
    for (mode, tool) in [
        LiquifyBrushTool::Push,
        LiquifyBrushTool::Pucker,
        LiquifyBrushTool::Bloat,
        LiquifyBrushTool::Reconstruct,
    ]
    .into_iter()
    .enumerate()
    {
        let dab = LiquifyDab {
            x: 0.49,
            y: 0.42,
            dx: 0.26,
            dy: -0.20,
        };
        let previous = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&cpu.u),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let result = cpu.apply_dab(tool, dab, 0.15, 100.0);
        if mode == 0 {
            assert!(result.fold_limited);
        }
        let params = DabParams {
            size: [u32::from(cpu.w), u32::from(cpu.h)],
            center: [dab.x, dab.y],
            delta: [dab.dx, dab.dy],
            radius: 0.15,
            strength: result.scale,
            limit: cpu.max_displacement() as f32,
            mode: mode as u32,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let output = pass
            .encode(&device, &mut encoder, &previous, params)
            .unwrap();
        queue.submit([encoder.finish()]);
        let bytes = readback(&device, &queue, &output, (cpu.u.len() * 8) as u64);
        for (actual, expected) in bytemuck::cast_slice::<_, [f32; 2]>(&bytes)
            .iter()
            .zip(&cpu.u)
        {
            assert!(
                (actual[0] - expected[0])
                    .abs()
                    .max((actual[1] - expected[1]).abs())
                    < 1e-6
            );
        }
    }
}

// TC-PERF-LIQ-001, TC-PERF-LIQ-002 — R05 dispatch costs, including submission and
// completion. Run in release on each target adapter for the tier thresholds.
#[test]
#[ignore = "measure a release build on the target adapter"]
fn preview_dab_and_export_p95() {
    use std::time::Instant;

    use literaw_core::tiles::plan_tiles;

    let Some((device, queue)) = gpu() else { return };
    let [w, h] = [6000, 4000];
    let mut grid = field(1500.0 / 44.0);
    grid.frame.c = V2::new(3000.0, 2000.0);
    let mut manual = ManualGrid::for_image(w, h).unwrap();
    let brush = LiquifyDab {
        x: 0.5,
        y: 0.33,
        dx: 0.002,
        dy: 0.0,
    };
    let applied = manual.apply_dab(LiquifyBrushTool::Push, brush, 0.1, 50.0);
    let dab = DabParams {
        size: [u32::from(manual.w), u32::from(manual.h)],
        center: [brush.x, brush.y],
        delta: [brush.dx, brush.dy],
        radius: 0.1,
        strength: 0.5 * applied.scale,
        limit: manual.max_displacement() as f32,
        mode: 0,
    };
    let plan = LiquifyWarp::new(&[("a", &grid)], None, [w, h]).unwrap();
    let brushed = LiquifyWarp::new(&[("a", &grid)], Some(&manual), [w, h]).unwrap();
    let dab_pass = ManualDab::new(&device);
    let warp = Warp::new(&device);
    let linear = |size| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("R05 timing input"),
            size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    };
    let complete = |body: &dyn Fn(&mut wgpu::CommandEncoder)| {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        body(&mut encoder);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let p95_ms = |samples: u32, run: &dyn Fn()| {
        run();
        let mut times: Vec<_> = (0..samples)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[(samples * 95).div_ceil(100) as usize - 1]
    };

    let preview = Roi {
        x: 0,
        y: 0,
        w: w / 4,
        h: h / 4,
    };
    let preview_input = linear(u64::from(preview.w * preview.h) * 16);
    let dab_input = linear((manual.u.len() * 8) as u64);
    let draw =
        |plan: &LiquifyWarp, encoder: &mut wgpu::CommandEncoder, manual: Option<&wgpu::Buffer>| {
            plan.encode(
                &warp,
                &device,
                encoder,
                &preview_input,
                GpuTile {
                    source: preview,
                    output: preview,
                    level: 2,
                    filter: WarpFilter::Bilinear,
                    manual,
                },
            )
            .unwrap();
        };
    let preview_ms = p95_ms(20, &|| {
        complete(&|encoder| {
            draw(&plan, encoder, None);
        });
    });
    let dab_ms = p95_ms(20, &|| {
        complete(&|encoder| {
            let updated = dab_pass.encode(&device, encoder, &dab_input, dab).unwrap();
            draw(&brushed, encoder, Some(&updated));
        });
    });

    let (_, tiles) = plan_tiles(w, h, 512, plan.halo(0));
    let mut inputs = std::collections::HashMap::new();
    for tile in &tiles {
        let roi = tile.with_halo;
        inputs
            .entry((roi.w, roi.h))
            .or_insert_with(|| linear(u64::from(roi.w * roi.h) * 16));
    }
    let export_ms = p95_ms(5, &|| {
        for tile in &tiles {
            let source = tile.with_halo;
            complete(&|encoder| {
                plan.encode(
                    &warp,
                    &device,
                    encoder,
                    &inputs[&(source.w, source.h)],
                    GpuTile {
                        source,
                        output: tile.core,
                        level: 0,
                        filter: WarpFilter::Lanczos2,
                        manual: None,
                    },
                )
                .unwrap();
            });
        }
    });
    eprintln!(
        "TC-PERF-LIQ-001: 1500×1000 bilinear warp p95 {preview_ms:.3} ms\n\
         TC-PERF-LIQ-002: dab + preview dispatch p95 {dab_ms:.3} ms, 24 MP tiled Lanczos2 p95 {export_ms:.3} ms"
    );
}
