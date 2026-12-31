//! Run on Tier B with `cargo --config profile.release.debug-assertions=true test --release -p literaw-retouch --bench features_gpu -- --ignored --nocapture`.
#![allow(clippy::unwrap_used)]

use std::time::Instant;

use literaw_gpu::nodes::{
    demosaic::wgpu,
    retouch_features::{FeatureParameters, FeatureSample, FeatureUniforms, RetouchFeatures},
};
use wgpu::util::DeviceExt;

fn block_on<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

// TC-PERF-FEAT-001 — GPU pixel dispatch with source, A04 mask weights and local fields resident.
#[test]
#[ignore = "measure a release build on the target adapter"]
fn cached_roi_pixel_pass() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).unwrap();
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let pass = RetouchFeatures::new(&device);
    let size = [960, 640];
    let n = (size[0] * size[1]) as usize;
    let buffer = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let pix: Vec<_> = (0..n)
        .map(|i| {
            let l = if i % 2 == 0 { 0.65_f32 } else { 0.68 };
            [l, 0.032, 0.045]
        })
        .collect();
    let samples: Vec<_> = (0..n)
        .map(|i| FeatureSample {
            sclera: f32::from(i / (size[0] as usize) < 160),
            iris: 0.0,
            vesselness: 0.75,
            vessel_l: 0.68,
            detail: f32::from(i / (size[0] as usize) < 160),
            detail_l: 0.68,
            detail_min: 0.62,
            detail_max: 0.76,
            teeth: f32::from((320..480).contains(&(i / size[0] as usize))),
            lips: f32::from(i / size[0] as usize >= 480),
            lip_l: 0.66,
            pupil: 0,
        })
        .collect();
    let input = buffer(bytemuck::cast_slice(&pix));
    let aux = RetouchFeatures::upload_samples(&device, &samples);
    let params = FeatureParameters {
        size,
        sclera_red: [0.02, 0.01, 0.005, 0.0],
        teeth_gate: [0.045, 0.065],
        lip_highlight_edge: 0.04,
        eye_scales: [1.0; 4],
        teeth_scales: [1.0; 2],
        ..bytemuck::Zeroable::zeroed()
    };
    let mut times = Vec::new();
    for step in 0..105_u16 {
        let uniforms = FeatureUniforms {
            s_brighten: f32::from(step % 101) / 100.0,
            s_vessel: 0.40,
            s_detail: 0.15,
            s_teeth: 0.25,
            lip_sat: 0.25,
            lip_hue_rad: 0.12,
            lip_gloss: 0.25,
            iris_lambda: 1.0,
            sclera_c_floor: 0.012,
            teeth_b_floor: 0.016,
            iod_px: 400.0,
            p97_l: 0.90,
            opacity_eye: 1.0,
            opacity_teeth: 1.0,
            opacity_lip: 1.0,
            flags: RetouchFeatures::CATCHLIGHT | RetouchFeatures::WARM_TEETH,
        };
        let start = Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let _output = pass
            .encode(&device, &mut encoder, &input, &aux, uniforms, params)
            .unwrap();
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if step >= 5 {
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    times.sort_unstable_by(f64::total_cmp);
    let p95 = times[94];
    println!(
        "{:?}; 960×640 ROI, IOD 400, 100 samples, p95={p95:.3} ms",
        adapter.get_info()
    );
    if std::env::var_os("LITERAW_R04_TIER_B").is_some() {
        assert!(p95 <= 2.0, "Tier B R04 pixel pass exceeded 2 ms");
    }
}
