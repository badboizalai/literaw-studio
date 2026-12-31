//! SPEC-R04 — CPU/GPU feature parity and shared N15 tile coverage.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

#[allow(clippy::cast_possible_truncation)]
mod demosaic_util;

use std::mem::{offset_of, size_of};
use std::sync::mpsc;

use literaw_gpu::nodes::retouch_features::{
    FEATURES_WGSL, FeatureParameters, FeatureSample, FeatureUniforms, RetouchFeatures,
};
use literaw_retouch::features::{
    EyeEnhanceParams, FeatureStats, LipColorParams, RegionStats, TeethWhitenParams,
    eye::{EyeEnhancer, EyeInput, IrisCircle},
    lip::{LipColorer, LipInput},
    teeth::{TeethInput, TeethWhitener},
};
use wgpu::util::DeviceExt;

#[cfg(not(windows))]
use demosaic_util::gpu as feature_gpu;

#[cfg(windows)]
fn feature_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    static GPU: std::sync::OnceLock<(wgpu::Device, wgpu::Queue)> = std::sync::OnceLock::new();
    Some(
        GPU.get_or_init(|| {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = wgpu::Backends::DX12;
            let instance = wgpu::Instance::new(descriptor);
            let adapter =
                demosaic_util::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    force_fallback_adapter: true,
                    ..wgpu::RequestAdapterOptions::default()
                }))
                .expect("DX12 WARP adapter");
            let info = adapter.get_info();
            assert_eq!(info.device_type, wgpu::DeviceType::Cpu);
            eprintln!("adapter: {info:?}");
            demosaic_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("WARP device")
        })
        .clone(),
    )
}

fn dispatch(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pass: &RetouchFeatures,
    source: &[[f32; 3]],
    samples: &[FeatureSample],
    uniforms: FeatureUniforms,
    params: FeatureParameters,
) -> Vec<[f32; 3]> {
    let buffer = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let input = buffer(bytemuck::cast_slice(source));
    let aux = RetouchFeatures::upload_samples(device, samples);
    let size = size_of_val(source) as u64;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let output = pass
        .encode(device, &mut encoder, &input, &aux, uniforms, params)
        .unwrap();
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let (send, receive) = mpsc::channel();
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            send.send(result).unwrap();
        });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    receive.recv().unwrap().unwrap();
    bytemuck::cast_slice(&staging.slice(..).get_mapped_range().unwrap()).to_vec()
}

// TC-UNIT-FEAT-003
#[test]
fn uniform_layout_matches_wgsl() {
    let module = naga::front::wgsl::parse_str(FEATURES_WGSL).unwrap();
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("FeatureUniforms"))
        .unwrap();
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("FeatureUniforms must be a struct");
    };
    assert_eq!(*span as usize, size_of::<FeatureUniforms>());
    assert_eq!(
        size_of::<FeatureUniforms>(),
        size_of::<literaw_retouch::features::FeatureUniforms>()
    );
    assert_eq!(size_of::<FeatureUniforms>(), 64);
    assert_eq!(members.len(), 16);
    for (index, member) in members.iter().enumerate() {
        assert_eq!(member.offset as usize, index * size_of::<f32>());
    }
    assert_eq!(offset_of!(FeatureUniforms, flags), 60);
}

// TC-UNIT-FEAT-003
#[test]
#[allow(clippy::too_many_lines)]
fn cpu_gpu_parity_and_repeatability() {
    let Some((device, queue)) = feature_gpu() else {
        eprintln!("R04 GPU parity skipped: no adapter");
        return;
    };
    let pass = RetouchFeatures::new(&device);
    // Every group is large enough that p99 measures changed pixels in each operation.
    let width = 64;
    let height = 16;
    let n = (width * height) as usize;
    let mut source = Vec::with_capacity(n);
    let mut samples = Vec::with_capacity(n);
    let (mut sclera, mut iris, mut eye, mut teeth, mut lips) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    let circle = IrisCircle {
        cx: 24.5,
        cy: 8.5,
        radius: 7.0,
    };
    let mut local_l = Vec::with_capacity(n);
    for i in 0..n {
        let x = (i % width as usize) as f32;
        let y = (i / width as usize) as f32;
        let rho = (x + 0.5 - circle.cx).hypot(y + 0.5 - circle.cy) / circle.radius;
        let lab = match i % width as usize {
            0..=15 => {
                sclera[i] = 1.0;
                eye[i] = 1.0;
                if i / width as usize == 8 && x < 8.0 {
                    [0.99, 0.012, 0.009]
                } else {
                    [0.67, 0.019 + x * 0.001, 0.012]
                }
            }
            16..=31 if rho <= 1.0 => {
                iris[i] = 1.0;
                eye[i] = 1.0;
                [0.40, 0.035, 0.036]
            }
            32..=47 => {
                teeth[i] = 1.0;
                [0.69, 0.006 + y * 0.0001, 0.045]
            }
            48..=59 => {
                lips[i] = 0.60;
                [0.54 + y * 0.008, 0.101 + x * 0.001, 0.045]
            }
            _ => [0.44, 0.03, 0.015],
        };
        local_l.push(lab[0]);
        source.push(lab);
        let iris_weight = ((rho - 0.30) / 0.15).clamp(0.0, 1.0);
        samples.push(FeatureSample {
            sclera: sclera[i],
            iris: iris[i] * iris_weight * iris_weight * (3.0 - 2.0 * iris_weight),
            vesselness: 0.5,
            pupil: u32::from(rho <= 0.30),
            vessel_l: lab[0], // Constant input luminance on unprotected sclera.
            teeth: teeth[i],
            lips: lips[i],
            ..bytemuck::Zeroable::zeroed()
        });
    }
    let sc = RegionStats {
        l_med: 0.67,
        a_med: 0.021,
        b_med: 0.012,
        c_med: 0.026,
        sigma_a: 0.005,
        p97_l: 0.99,
        area_px: 256.0,
        ..RegionStats::default()
    };
    let t = RegionStats {
        a_med: 0.0068,
        b_med: 0.045,
        sigma_a: 0.005,
        area_px: 256.0,
        ..RegionStats::default()
    };
    let stats = FeatureStats {
        face_id: "synthetic".into(),
        iod_px: 20.0,
        sclera: Some(sc),
        iris: Some(RegionStats {
            area_px: 100.0,
            ..RegionStats::default()
        }),
        teeth: Some(t),
        lips: Some(RegionStats {
            sigma_d: 0.015,
            ..RegionStats::default()
        }),
        iris_lambda_lut: [1.0; 101],
        vesselness: vec![0x3800; n], // f16 encoding of 0.5
    };
    let vessel_l = literaw_retouch::skin::gauss::normalized_gaussian(
        &local_l,
        &sclera,
        width,
        height,
        0.05 * stats.iod_px,
    );
    let lip_l = literaw_retouch::skin::gauss::normalized_gaussian(
        &local_l,
        &lips,
        width,
        height,
        0.1 * stats.iod_px,
    );
    for i in 0..n {
        samples[i].vessel_l = vessel_l[i];
        samples[i].lip_l = lip_l[i];
    }

    let opacity = 0.65;
    let uniforms = FeatureUniforms {
        s_brighten: 0.25,
        s_vessel: 0.40,
        s_teeth: 0.25,
        lip_sat: 0.37,
        lip_hue_rad: (-8.0_f32).to_radians(),
        lip_gloss: 0.54,
        iris_lambda: 1.0,
        sclera_c_floor: 0.35 * sc.c_med,
        teeth_b_floor: 0.35 * t.b_med,
        iod_px: stats.iod_px,
        p97_l: sc.p97_l,
        opacity_eye: opacity,
        opacity_teeth: opacity,
        opacity_lip: opacity,
        flags: RetouchFeatures::CATCHLIGHT | RetouchFeatures::WARM_TEETH,
        ..bytemuck::Zeroable::zeroed()
    };
    let params = FeatureParameters {
        size: [width, height],
        sclera_red: [sc.a_med, sc.b_med, sc.sigma_a, 0.0],
        teeth_gate: [t.a_med + 2.0 * t.sigma_a, t.a_med + 4.0 * t.sigma_a],
        lip_highlight_edge: 0.03,
        eye_scales: [1.0; 4],
        teeth_scales: [1.0; 2],
        ..bytemuck::Zeroable::zeroed()
    };
    let mut cpu: Vec<[f32; 3]> = source.clone();
    EyeEnhancer::new()
        .unwrap()
        .apply(
            &stats,
            &mut cpu,
            &EyeInput {
                width,
                height,
                sclera: &sclera,
                iris: &iris,
                eye: &eye,
                irises: &[circle],
            },
            &EyeEnhanceParams {
                brighten: 25,
                vessel: 40,
                detail: 0,
            },
            opacity,
        )
        .unwrap();
    TeethWhitener::new()
        .unwrap()
        .apply(
            &stats,
            &mut cpu,
            &TeethInput {
                width,
                height,
                teeth: &teeth,
                mouth_inner: &teeth,
                low_confidence: false,
            },
            TeethWhitenParams { amount: 25 },
            opacity,
        )
        .unwrap();
    LipColorer::new()
        .unwrap()
        .apply(
            &stats,
            &mut cpu,
            &LipInput {
                width,
                height,
                lips: &lips,
                lips_outer: &lips,
            },
            LipColorParams {
                saturation: 37,
                hue: -40,
                gloss: 54,
            },
            opacity,
        )
        .unwrap();

    let gpu = dispatch(&device, &queue, &pass, &source, &samples, uniforms, params);
    let repeat = dispatch(&device, &queue, &pass, &source, &samples, uniforms, params);
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&gpu),
        bytemuck::cast_slice::<_, u8>(&repeat)
    );
    for (name, cols) in [
        ("sclera", 0..16),
        ("iris", 16..32),
        ("teeth", 32..48),
        ("lip", 48..60),
    ] {
        let roi: Vec<_> = (0..n)
            .filter(|i| cols.contains(&(i % width as usize)))
            .collect();
        assert!(
            roi.iter()
                .any(|&i| source[i].map(f32::to_bits) != cpu[i].map(f32::to_bits)),
            "{name}: fixture did not change"
        );
        for channel in 0..3 {
            let mut component: Vec<_> = roi
                .iter()
                .map(|&i| (cpu[i][channel] - gpu[i][channel]).abs())
                .collect();
            component.sort_unstable_by(f32::total_cmp);
            let p99 = component[(component.len() * 99).div_ceil(100) - 1];
            eprintln!("{name} channel {channel}: p99={p99:.8}");
            assert!(p99 <= 2e-4);
        }
    }
    for i in [8 * width as usize, 24 + 8 * width as usize, n - 1] {
        assert_eq!(source[i].map(f32::to_bits), gpu[i].map(f32::to_bits));
    }
}

// TC-UNIT-FEAT-003
#[test]
fn detail_matches_reference_with_a_finite_halo() {
    let Some((device, queue)) = feature_gpu() else {
        return;
    };
    let pass = RetouchFeatures::new(&device);
    let width = 64;
    let height = 32;
    let n = (width * height) as usize;
    let iod_px = 80.0;
    let luma: Vec<f32> = (0..n)
        .map(|i| {
            if (14..16).contains(&(i / width as usize)) {
                0.38
            } else {
                0.48
            }
        })
        .collect();
    let eye = vec![1.0; n];
    let zero = vec![0.0; n];
    let blur =
        literaw_retouch::skin::gauss::fine_gaussian(&luma, &eye, width, height, 0.008 * iod_px);
    let source: Vec<_> = luma.iter().map(|&l| [l, 0.04, 0.03]).collect();
    let samples: Vec<_> = (0..n)
        .map(|i| {
            let row = i / width as usize;
            // L is constant within each row, so the 5×5 extrema follow from these five rows.
            let (lo, hi) = (row.saturating_sub(2)..=(row + 2).min(height as usize - 1))
                .map(|y| luma[y * width as usize])
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), l| {
                    (lo.min(l), hi.max(l))
                });
            FeatureSample {
                detail: 1.0,
                detail_l: blur[i],
                detail_min: lo,
                detail_max: hi,
                ..bytemuck::Zeroable::zeroed()
            }
        })
        .collect();
    let stats = FeatureStats {
        face_id: "synthetic".into(),
        iod_px,
        sclera: None,
        iris: None,
        teeth: None,
        lips: None,
        iris_lambda_lut: [0.0; 101],
        vesselness: Vec::new(),
    };
    let mut cpu: Vec<_> = source.clone();
    EyeEnhancer::new()
        .unwrap()
        .apply(
            &stats,
            &mut cpu,
            &EyeInput {
                width,
                height,
                sclera: &zero,
                iris: &zero,
                eye: &eye,
                irises: &[],
            },
            &EyeEnhanceParams {
                brighten: 0,
                vessel: 0,
                detail: 100,
            },
            1.0,
        )
        .unwrap();
    let gpu = dispatch(
        &device,
        &queue,
        &pass,
        &source,
        &samples,
        FeatureUniforms {
            s_detail: 1.0,
            iod_px,
            opacity_eye: 1.0,
            ..bytemuck::Zeroable::zeroed()
        },
        FeatureParameters {
            size: [width, height],
            eye_scales: [1.0; 4],
            ..bytemuck::Zeroable::zeroed()
        },
    );
    assert!(
        gpu.iter()
            .zip(&source)
            .any(|(got, before)| got[0].to_bits() != before[0].to_bits())
    );
    for (actual, expected) in gpu.iter().zip(cpu) {
        assert!((actual[0] - expected[0]).abs() <= 2e-4);
        assert_eq!(actual[1].to_bits(), expected[1].to_bits());
        assert_eq!(actual[2].to_bits(), expected[2].to_bits());
    }
}
