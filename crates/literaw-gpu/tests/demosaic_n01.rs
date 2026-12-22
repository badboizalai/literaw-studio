//! SPEC-P03 T-P03-05: N01 WGSL (`demosaic/n01_normalize.wgsl`) khớp CPU `normalize_tile_cpu`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

mod demosaic_util;

use demosaic_util::{XTRANS, gpu, params, readback};
use literaw_core::nodes::demosaic::DemosaicParams;
use literaw_core::nodes::demosaic::normalize::{RawMosaic, normalize_tile_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan};
use literaw_gpu::nodes::demosaic::{DemosaicGpuError, Normalize};

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

/// So GPU với CPU trên mọi tile; trả sai số ulp lớn nhất.
fn max_ulp(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    raw: &RawMosaic<'_>,
    (tile, halo): (u32, u32),
) -> u32 {
    let n01 = Normalize::new(device);
    let mosaic = n01
        .upload(device, queue, raw.mosaic, (raw.width, raw.height))
        .expect("upload");
    let roi = Roi {
        x: 0,
        y: 0,
        w: raw.width,
        h: raw.height,
    };
    let plan = TilePlan::new(raw.width, raw.height, roi, tile, halo, raw.cfa);
    let mut worst = 0;
    for t in &plan.tiles {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = n01
            .encode(device, &mut enc, &mosaic, &params(raw, t))
            .expect("encode");
        queue.submit([enc.finish()]);
        let got = readback(device, queue, &out);
        let want = normalize_tile_cpu(raw, t).expect("cpu");
        assert_eq!(got.len(), want.len());
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            assert!(g.is_finite() && *g >= 0.0, "px {i}: {g}");
            let ulp = if g == w {
                0
            } else {
                g.to_bits().abs_diff(w.to_bits())
            };
            assert!(ulp <= 1, "tile {t:?} px {i}: gpu {g} cpu {w} ({ulp} ulp)");
            worst = worst.max(ulp);
        }
    }
    worst
}

/// Mọi giá trị u16 xuất hiện (256×256): 0, < black, = white, > white.
fn all_u16() -> Vec<u16> {
    (0..=u16::MAX).collect()
}

// TC-UNIT-DEMOS-001 (AC-P03-01): GPU = CPU ±1 ulp, black 4 (Bayer) / 36 (X-Trans) mức, có pad CFA.
#[test]
fn n01_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP n01_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let mosaic = all_u16();
    let bayer = [512.0f32, 520.5, 528.0, 536.25];
    let xtrans: Vec<f32> = (0u16..36).map(|i| 1000.0 + f32::from(i) * 3.5).collect();
    for (cfa, black) in [(&RGGB, &bayer[..]), (&XTRANS, &xtrans[..])] {
        let raw = RawMosaic {
            mosaic: &mosaic,
            width: 256,
            height: 256,
            cfa,
            black_per_cfa: black,
            white: 16383.0,
            wb_ref: [2.15, 1.0, 1.62],
        };
        let whole = max_ulp(&device, &queue, &raw, (0, 0));
        let tiled = max_ulp(&device, &queue, &raw, (96, 24));
        eprintln!(
            "n01 parity P={}: max {} ulp",
            cfa.period(),
            whole.max(tiled)
        );
    }
}

// TC-UNIT-DEMOS-001: white ≤ black → 0; ảnh nhỏ hơn chu kỳ CFA, pad vẫn khớp CPU.
#[test]
fn n01_gpu_degenerate_range_and_tiny_image() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP n01_gpu_degenerate_range_and_tiny_image: không có adapter wgpu");
        return;
    };
    let mosaic: Vec<u16> = (0u16..20).map(|i| 900 + i * 37).collect();
    let black: Vec<f32> = (0u16..36)
        .map(|i| if i % 5 == 0 { 1200.0 } else { 800.0 })
        .collect();
    let raw = RawMosaic {
        mosaic: &mosaic,
        width: 5,
        height: 4,
        cfa: &XTRANS,
        black_per_cfa: &black,
        white: 1200.0,
        wb_ref: [1.9, 1.0, 1.4],
    };
    max_ulp(&device, &queue, &raw, (0, 13));
}

#[test]
fn n01_rejects_bad_input() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP n01_rejects_bad_input: không có adapter wgpu");
        return;
    };
    let n01 = Normalize::new(&device);
    assert!(matches!(
        n01.upload(&device, &queue, &[0; 3], (2, 2)),
        Err(DemosaicGpuError::BadSize { .. })
    ));
    assert!(matches!(
        n01.upload(&device, &queue, &[], (0, 0)),
        Err(DemosaicGpuError::Dimension { .. })
    ));
    let mosaic = n01
        .upload(&device, &queue, &[0; 4], (2, 2))
        .expect("upload");
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let p: DemosaicParams = bytemuck::Zeroable::zeroed();
    assert!(matches!(
        n01.encode(&device, &mut enc, &mosaic, &p),
        Err(DemosaicGpuError::Params)
    ));
}

// TC-PERF-DEMOS-001 (khung): upload + N01 24MP, p95 của 30 lần.
// `cargo test -p literaw-gpu --release --test demosaic_n01 -- --ignored --nocapture`
// shortcut: đo wall-clock, chưa xuất JSON/baseline; T-P03-18 thay bằng criterion + timestamp query.
#[test]
#[ignore = "bench thủ công"]
fn n01_perf_upload_and_normalize_24mp() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP: không có adapter wgpu");
        return;
    };
    let (w, h) = (6000u32, 4000u32);
    let mosaic: Vec<u16> = (0..w * h).map(|i| (i % 16384) as u16).collect();
    let black = [512.0f32; 4];
    let raw = RawMosaic {
        mosaic: &mosaic,
        width: w,
        height: h,
        cfa: &RGGB,
        black_per_cfa: &black,
        white: 16383.0,
        wb_ref: [2.0, 1.0, 1.5],
    };
    let full = Roi { x: 0, y: 0, w, h };
    let tile = TilePlan::new(w, h, full, 0, 0, &RGGB).tiles[0];
    let uniform = params(&raw, &tile);
    let n01 = Normalize::new(&device);
    let wait = || {
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    };
    let (mut up, mut run) = (Vec::new(), Vec::new());
    for _ in 0..30 {
        let t = std::time::Instant::now();
        let tex = n01.upload(&device, &queue, &mosaic, (w, h)).expect("up");
        queue.submit([]);
        wait();
        up.push(t.elapsed().as_secs_f64() * 1e3);
        let t = std::time::Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        n01.encode(&device, &mut enc, &tex, &uniform).expect("enc");
        queue.submit([enc.finish()]);
        wait();
        run.push(t.elapsed().as_secs_f64() * 1e3);
    }
    for (name, v) in [("upload", &mut up), ("n01", &mut run)] {
        v.sort_by(f64::total_cmp);
        eprintln!("{name} 24MP: median {:.2} ms, p95 {:.2} ms", v[15], v[28]);
    }
}
