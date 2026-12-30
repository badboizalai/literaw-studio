//! R01 GPU correctness on deterministic, synthetic skin.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

#[allow(clippy::cast_possible_truncation)]
mod demosaic_util;
#[path = "../../literaw-retouch/src/skin/gauss.rs"]
mod gauss;
#[path = "../../literaw-retouch/src/skin/stats.rs"]
mod stats;
#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use std::mem::{offset_of, size_of};
use std::sync::OnceLock;

use demosaic_util::block_on;
use literaw_color::oklab::OklabWork;
use literaw_gpu::nodes::retouch_skin::{
    GaussianKind, SKIN_SMOOTH_WGSL, SkinInputs, SkinMode, SkinPass, SkinPlane, SkinSmoothUniforms,
    SkinTile,
};
use wgpu::util::DeviceExt;

const P99_LIMIT: f32 = 2e-4;

// TC-UNIT-SKIN-007
#[test]
fn uniform_layout_matches_wgsl() {
    let module = naga::front::wgsl::parse_str(SKIN_SMOOTH_WGSL).expect("skin shader parses");
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("SkinSmoothUniforms"))
        .expect("SkinSmoothUniforms WGSL type");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("SkinSmoothUniforms must be a WGSL struct");
    };
    assert_eq!(*span as usize, 64);
    assert_eq!(size_of::<SkinSmoothUniforms>(), 64);
    let offsets = [
        offset_of!(SkinSmoothUniforms, s),
        offset_of!(SkinSmoothUniforms, g_p),
        offset_of!(SkinSmoothUniforms, w_low),
        offset_of!(SkinSmoothUniforms, w_high),
        offset_of!(SkinSmoothUniforms, g_dnb),
        offset_of!(SkinSmoothUniforms, sigma_t),
        offset_of!(SkinSmoothUniforms, sigma_m),
        offset_of!(SkinSmoothUniforms, sigma_d),
        offset_of!(SkinSmoothUniforms, opacity),
        offset_of!(SkinSmoothUniforms, roi_scale),
        offset_of!(SkinSmoothUniforms, mode),
        offset_of!(SkinSmoothUniforms, pad),
        offset_of!(SkinSmoothUniforms, pad) + 4,
        offset_of!(SkinSmoothUniforms, pad) + 8,
        offset_of!(SkinSmoothUniforms, pad) + 12,
        offset_of!(SkinSmoothUniforms, pad) + 16,
    ];
    assert_eq!(
        members
            .iter()
            .map(|m| m.offset as usize)
            .collect::<Vec<_>>(),
        offsets
    );
}

fn adapters() -> &'static [wgpu::Adapter] {
    static ADAPTERS: OnceLock<Vec<wgpu::Adapter>> = OnceLock::new();
    ADAPTERS.get_or_init(|| {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::PRIMARY;
        let instance = wgpu::Instance::new(desc);
        let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
        #[cfg(windows)]
        let adapters = {
            let mut adapters = adapters;
            if !adapters
                .iter()
                .any(|a| a.get_info().device_type == wgpu::DeviceType::Cpu)
                && let Ok(warp) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    force_fallback_adapter: true,
                    ..Default::default()
                }))
            {
                adapters.push(warp);
            }
            adapters
        };
        if adapters.is_empty() {
            eprintln!("SKIP GPU execution: no Vulkan, DX12 or Metal adapter");
        }
        adapters
    })
}

fn device(adapter: &wgpu::Adapter) -> (wgpu::Device, wgpu::Queue) {
    eprintln!("R01 adapter: {:?}", adapter.get_info());
    block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("compute device")
}

fn upload<T: bytemuck::Pod>(device: &wgpu::Device, data: &[T]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn read<T: bytemuck::Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    buffer: &wgpu::Buffer,
) -> Vec<T> {
    let download = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(buffer, 0, &download, 0, buffer.size());
    queue.submit([encoder.finish()]);
    let slice = download.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU completes");
    rx.recv().expect("map callback").expect("map readback");
    bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped bytes")).to_vec()
}

// TC-UNIT-SKIN-007 / CHG-0079
#[test]
fn coarse_gaussian_meets_both_energy_limits_over_impulse_phases() {
    let Some(adapter) = adapters().first() else {
        return;
    };
    let (device, queue) = device(adapter);
    let pass = SkinPass::new(&device);
    // One-dimensional slices are separable. The 2D energy and the cross term
    // are products of their respective 1D measurements.
    for sigma in [
        0.48_f32, 1.5, 3.999, 4.0, 4.001, 6.0, 15.99, 16.0, 31.99, 32.0, 63.99, 64.0, 80.0, 127.99,
        128.0, 200.0,
    ] {
        let radius = (8.0 * sigma).ceil() as u32;
        let width = 2 * radius + 33;
        let support = upload(&device, &vec![1.0_f32; width as usize]);
        let g = |offset: u32| {
            let x = f64::from(offset) / f64::from(sigma);
            (-0.5 * x * x).exp()
        };
        let sum = 1.0 + 2.0 * (1..=radius).map(g).sum::<f64>();
        let center_weight = 1.0 / sum;
        // A one-row input still gets the centered Y kernel. Measure
        // its response separately so X and Y may have different phases.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let center = upload(&device, &[1.0_f32]);
        let unit = pass.gaussian(
            &device,
            &mut encoder,
            SkinPlane {
                values: &center,
                support: &center,
                size: [1, 1],
            },
            sigma,
            GaussianKind::Coarse,
            0.0,
        );
        let y_center = f64::from(read::<[f32; 2]>(&device, &queue, encoder, &unit)[0][0]).sqrt();
        assert!(
            (y_center / center_weight - 1.0).abs() < 0.02,
            "sigma {sigma}, y_center {y_center}"
        );
        let mut phases = Vec::new();
        for phase in 0..16 {
            for pos in [radius + phase, phase, width - 1 - phase] {
                let mut impulse = vec![0.0; width as usize];
                impulse[pos as usize] = 1.0_f32;
                let values = upload(&device, &impulse);
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let result = pass.gaussian(
                    &device,
                    &mut encoder,
                    SkinPlane {
                        values: &values,
                        support: &support,
                        size: [width, 1],
                    },
                    sigma,
                    GaussianKind::Coarse,
                    0.0,
                );
                let pairs = read::<[f32; 2]>(&device, &queue, encoder, &result);
                let (h2, g2, hg) =
                    pairs
                        .iter()
                        .enumerate()
                        .fold((0.0, 0.0, 0.0), |(h2, g2, hg), (i, sample)| {
                            let h = f64::from(sample[0]) / y_center;
                            let g = g((i as u32).abs_diff(pos)) / sum;
                            (h2 + h * h, g2 + g * g, hg + h * g)
                        });
                phases.push((h2 / g2, hg / g2));
            }
        }
        let mut errors = [0_f64; 2];
        for &(energy_x, overlap_x) in &phases {
            for &(energy_y, overlap_y) in &phases {
                let energy = energy_x * energy_y;
                errors[0] = errors[0].max((energy - 1.0).abs());
                errors[1] = errors[1].max(energy + 1.0 - 2.0 * overlap_x * overlap_y);
            }
        }
        eprintln!(
            "sigma {sigma:7.3}: E diff {:.5}%, residual {:.5}%",
            errors[0] * 100.0,
            errors[1] * 100.0
        );
        assert!(
            errors.into_iter().all(|v| v <= 0.01),
            "sigma {sigma}: {errors:?}"
        );
    }
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dnb_cpu(l: &[f32], b0: &[f32], support: &[f32], [w, h]: [u32; 2], face: f32) -> Vec<f32> {
    let blur = |input, sigma| gauss::normalized_gaussian(input, support, w, h, sigma);
    let r = blur(l, 0.03 * face);
    let residual: Vec<_> = b0.iter().zip(r).map(|(a, b)| a - b).collect();
    let contour = blur(&residual, 0.06 * face);
    let mut effective: Vec<_> = residual
        .iter()
        .zip(contour)
        .map(|(a, b)| a - 0.5 * b)
        .collect();
    let sigma = stats::robust_sigma(&effective, support).max(1e-6);
    for x in &mut effective {
        *x = -*x * smoothstep(0.4, 1.2, x.abs() / sigma) * if *x > 0.0 { 0.7 } else { 1.0 };
    }
    let mean = mean(&effective, support);
    for x in &mut effective {
        *x -= mean;
    }
    blur(&effective, 0.004 * face)
}

fn mean(values: &[f32], alpha: &[f32]) -> f32 {
    let (sum, weight) = values
        .iter()
        .zip(alpha)
        .fold((0.0, 0.0), |(sum, weight), (&value, &a)| {
            (sum + f64::from(value) * f64::from(a), weight + f64::from(a))
        });
    (sum / weight) as f32
}

// TC-UNIT-SKIN-007
#[test]
#[allow(clippy::too_many_lines)] // One fixture runs preparation, recombination and readback together.
fn modes_match_cpu_and_repeated_runs_are_bit_identical() {
    let [width, height] = [321, 289];
    let face = 280.0;
    let (luma, support) = syn_skin::sample(width, height, face, 2026);
    let work = OklabWork::new().expect("Oklab Rec.2020");
    let rgba: Vec<[f32; 4]> = luma
        .iter()
        .zip(&support)
        .map(|(&sample, &a)| {
            let [red, green, blue] = work
                .to_work([f64::from(sample), 0.045, 0.05])
                .map(|c| c as f32);
            [red, green, blue, -a]
        })
        .collect();
    let b0 = gauss::fine_gaussian(&luma, &support, width, height, 0.006 * face);
    let b2 = gauss::normalized_gaussian(&luma, &support, width, height, 0.08 * face);
    let hs = dnb_cpu(&luma, &b0, &support, [width, height], face);
    for adapter in adapters() {
        let (device, queue) = device(adapter);
        let pass = SkinPass::new(&device);
        let rgb = upload(&device, &rgba);
        let mask = upload(&device, &support);
        let mut alpha = support.clone();
        alpha[0] = 0.2; // Faint mask alpha where the convolution has no support.
        let alpha = upload(&device, &alpha);
        let size = [width, height];
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let lightness = pass.luminance(&device, &mut encoder, &rgb, size);
        let plane = SkinPlane {
            values: &lightness,
            support: &mask,
            size,
        };
        let fine = pass.gaussian(
            &device,
            &mut encoder,
            plane,
            0.006 * face,
            GaussianKind::Fine,
            0.0,
        );
        let coarse = pass.gaussian(
            &device,
            &mut encoder,
            plane,
            0.08 * face,
            GaussianKind::Coarse,
            0.0,
        );
        let reference = pass.gaussian(
            &device,
            &mut encoder,
            plane,
            0.03 * face,
            GaussianKind::Coarse,
            0.0,
        );
        let residual = pass.dnb_residual(&device, &mut encoder, size, &fine, &reference);
        let contour = pass.gaussian(
            &device,
            &mut encoder,
            SkinPlane {
                values: &residual,
                ..plane
            },
            0.06 * face,
            GaussianKind::Coarse,
            0.0,
        );
        let eff = pass.dnb_effective(&device, &mut encoder, size, &residual, &contour, 0.5);
        let vals = read::<f32>(&device, &queue, encoder, &eff);
        let sigma_d = stats::robust_sigma(&vals, &support);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let correction = pass.dnb_correction(&device, &mut encoder, size, &eff, sigma_d, 0.7);
        let raw = read::<f32>(&device, &queue, encoder, &correction);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let smoothed = pass.gaussian(
            &device,
            &mut encoder,
            SkinPlane {
                values: &correction,
                ..plane
            },
            0.004 * face,
            GaussianKind::Coarse,
            mean(&raw, &support),
        );
        queue.submit([encoder.finish()]);

        for (mode, radius, dnb) in [
            (SkinMode::Highpass, 1.0, 0.0),
            (SkinMode::Highpass, 1.0, 0.5),
            (SkinMode::Freqsep, 1.6, 0.5),
            (SkinMode::NeutralGray, 1.0, 1.0),
        ] {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let b1_gpu = pass.gaussian(
                &device,
                &mut encoder,
                plane,
                0.016 * face * radius,
                GaussianKind::Coarse,
                0.0,
            );
            let cache = pass.pack_coarse(
                &device,
                &mut encoder,
                size,
                [&b1_gpu, &coarse, &reference, &smoothed],
            );
            queue.submit([encoder.finish()]);
            let b1 =
                gauss::normalized_gaussian(&luma, &support, width, height, 0.016 * face * radius);
            let fine_band: Vec<_> = b0.iter().zip(&b1).map(|(a, b)| a - b).collect();
            let medium_band: Vec<_> = b1.iter().zip(&b2).map(|(a, b)| a - b).collect();
            let params = SkinSmoothUniforms {
                s: 0.65,
                g_p: 1.0 - 0.65 * 0.3,
                w_low: 0.8,
                w_high: 0.6,
                g_dnb: 0.9 * dnb,
                sigma_t: stats::robust_sigma(&fine_band, &support),
                sigma_m: stats::robust_sigma(&medium_band, &support),
                sigma_d,
                opacity: 0.85,
                roi_scale: 1.0,
                mode: mode as u32,
                ..bytemuck::Zeroable::zeroed()
            };
            let run = |uniforms| {
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let result = pass.recombine(
                    &device,
                    &mut encoder,
                    SkinTile {
                        size,
                        offset: [0, 0],
                        output_size: size,
                        coarse_size: size,
                        coarse_origin: [0.0; 2],
                    },
                    SkinInputs {
                        rgba: &rgb,
                        alpha: &alpha,
                        fine: &fine,
                        coarse: &cache,
                    },
                    uniforms,
                );
                read::<[f32; 4]>(&device, &queue, encoder, &result)
            };
            let output = run(params);
            assert_eq!(
                bytemuck::cast_slice::<_, u32>(&output),
                bytemuck::cast_slice::<_, u32>(&run(params))
            );
            assert_eq!(
                bytemuck::cast_slice::<_, u32>(&rgba),
                bytemuck::cast_slice::<_, u32>(&run(SkinSmoothUniforms {
                    opacity: 0.0,
                    ..params
                })),
            );
            if mode == SkinMode::Freqsep {
                check_halo_tile(
                    (&device, &queue, &pass),
                    &rgba,
                    &support,
                    size,
                    face,
                    &cache,
                    params,
                    &output,
                );
            }
            let mut errors = Vec::new();
            for (i, got) in output.iter().enumerate() {
                assert_eq!(got[3].to_bits(), rgba[i][3].to_bits());
                if support[i] == 0.0 {
                    assert_eq!(got.map(f32::to_bits), rgba[i].map(f32::to_bits));
                    continue;
                }
                let p = (params.g_p - 1.0) * (luma[i] - b0[i]);
                let t_gate =
                    1.0 - smoothstep(3.0, 6.0, fine_band[i].abs() / params.sigma_t.max(1e-6));
                let m_gate =
                    1.0 - smoothstep(2.5, 5.0, medium_band[i].abs() / params.sigma_m.max(1e-6));
                let bands = match mode {
                    SkinMode::Highpass => -params.s * 0.85 * t_gate * fine_band[i],
                    SkinMode::Freqsep => {
                        -params.s
                            * (params.w_high * 0.85 * t_gate * fine_band[i]
                                + params.w_low * 0.75 * m_gate * medium_band[i])
                    }
                    SkinMode::NeutralGray => 0.0,
                };
                let cap = 0.12_f32.min(0.25 * b1[i].max(0.0));
                let tone = smoothstep(0.02, 0.10, b1[i]) * (1.0 - smoothstep(0.92, 1.0, b1[i]));
                let delta = support[i]
                    * params.opacity
                    * (p + bands + tone * (params.g_dnb * hs[i]).clamp(-cap, cap));
                let [actual, a, b] = work.from_work([got[0], got[1], got[2]].map(f64::from));
                assert!(
                    (a - 0.045).abs() < 1e-6 && (b - 0.05).abs() < 1e-6,
                    "pixel {i}"
                );
                errors.push((actual as f32 - luma[i] - delta).abs());
            }
            errors.sort_by(f32::total_cmp);
            let p99 = errors[(99_usize * errors.len()).div_ceil(100) - 1];
            eprintln!("{mode:?} dnb {dnb}: |delta L| p99 {p99:.8}");
            assert!(p99 <= P99_LIMIT, "{mode:?} dnb {dnb}: {p99}");
        }
    }
}

// TC-UNIT-SKIN-007 / REQ-R01-15
#[allow(clippy::too_many_arguments)] // Compare the same fixture and cache through both entry paths.
fn check_halo_tile(
    (device, queue, pass): (&wgpu::Device, &wgpu::Queue, &SkinPass),
    rgba: &[[f32; 4]],
    support: &[f32],
    [w, h]: [u32; 2],
    face: f32,
    cache: &wgpu::Buffer,
    u: SkinSmoothUniforms,
    full: &[[f32; 4]],
) {
    fn crop<T: Copy>(values: &[T], width: u32, [x, y]: [u32; 2], [w, h]: [u32; 2]) -> Vec<T> {
        (y..y + h)
            .flat_map(|row| {
                let start = (row * width + x) as usize;
                values[start..start + w as usize].iter().copied()
            })
            .collect()
    }

    let output_size = [37, 27];
    let origin = [w / 2, h / 2];
    // 3σ_P = 5.04 px for the shared parity fixture.
    let halo = 6;
    let padded_origin = origin.map(|n| n - halo);
    let size = output_size.map(|n| n + 2 * halo);
    let pixels = upload(device, &crop(rgba, w, padded_origin, size));
    let mask = upload(device, &crop(support, w, padded_origin, size));
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let l = pass.luminance(device, &mut encoder, &pixels, size);
    let fine = pass.gaussian(
        device,
        &mut encoder,
        SkinPlane {
            values: &l,
            support: &mask,
            size,
        },
        0.006 * face,
        GaussianKind::Fine,
        0.0,
    );
    let tile = pass.recombine(
        device,
        &mut encoder,
        SkinTile {
            size,
            offset: [halo; 2],
            output_size,
            coarse_size: [w, h],
            coarse_origin: padded_origin.map(|n| n as f32),
        },
        SkinInputs {
            rgba: &pixels,
            alpha: &mask,
            fine: &fine,
            coarse: cache,
        },
        u,
    );
    let actual = read::<[f32; 4]>(device, queue, encoder, &tile);
    let expected = crop(full, w, origin, output_size);
    assert_eq!(
        bytemuck::cast_slice::<_, u32>(&actual),
        bytemuck::cast_slice::<_, u32>(&expected)
    );
}

// TC-PERF-SKIN-001 (kernel portion, one face with the canonical cache populated).
#[test]
#[ignore = "reports timing on the local adapter; run explicitly on Tier B for acceptance"]
#[allow(clippy::too_many_lines)] // Keep setup and the timed portion in one runnable test.
fn cached_preview_budget() {
    let size = [640, 512];
    let [width, height] = size;
    let face = 480.0;
    let work = OklabWork::new().expect("Oklab Rec.2020");
    let (luma, alpha) = syn_skin::sample(width, height, face, 2026);
    let rgb: Vec<_> = luma
        .iter()
        .map(|&sample| {
            let [red, green, blue] = work
                .to_work([f64::from(sample), 0.045, 0.05])
                .map(|c| c as f32);
            [red, green, blue, 1.0]
        })
        .collect();
    for adapter in adapters() {
        let (device, queue) = device(adapter);
        let pass = SkinPass::new(&device);
        let rgba = upload(&device, &rgb);
        let mask = upload(&device, &alpha);
        let fields = |sigma| gauss::normalized_gaussian(&luma, &alpha, width, height, sigma);
        let b0 = gauss::fine_gaussian(&luma, &alpha, width, height, 0.006 * face);
        let b1 = fields(0.016 * face);
        let b2 = fields(0.08 * face);
        let reference = fields(0.03 * face);
        let hs = dnb_cpu(&luma, &b0, &alpha, size, face);
        let fine_band: Vec<_> = b0.iter().zip(&b1).map(|(a, b)| a - b).collect();
        let medium_band: Vec<_> = b1.iter().zip(&b2).map(|(a, b)| a - b).collect();
        let params = SkinSmoothUniforms {
            s: 0.5,
            g_p: 1.0 - 0.5 * 0.45,
            w_low: 0.8,
            w_high: 0.6,
            g_dnb: 0.45,
            sigma_t: stats::robust_sigma(&fine_band, &alpha),
            sigma_m: stats::robust_sigma(&medium_band, &alpha),
            opacity: 1.0,
            roi_scale: 1.0,
            mode: SkinMode::Freqsep as u32,
            ..bytemuck::Zeroable::zeroed()
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [b1, b2, reference, hs] = [b1, b2, reference, hs].map(|v| {
            upload(
                &device,
                &v.into_iter().map(|x| [x, 1.0]).collect::<Vec<_>>(),
            )
        });
        let cache = pass.pack_coarse(&device, &mut encoder, size, [&b1, &b2, &reference, &hs]);
        queue.submit([encoder.finish()]);

        let mut samples = Vec::new();
        for i in 0..35 {
            let start = std::time::Instant::now();
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let lightness = pass.luminance(&device, &mut encoder, &rgba, size);
            let fine = pass.gaussian(
                &device,
                &mut encoder,
                SkinPlane {
                    values: &lightness,
                    support: &mask,
                    size,
                },
                0.006 * face,
                GaussianKind::Fine,
                0.0,
            );
            let _output = pass.recombine(
                &device,
                &mut encoder,
                SkinTile {
                    size,
                    offset: [0, 0],
                    output_size: size,
                    coarse_size: size,
                    coarse_origin: [0.0; 2],
                },
                SkinInputs {
                    rgba: &rgba,
                    alpha: &mask,
                    fine: &fine,
                    coarse: &cache,
                },
                params,
            );
            queue.submit([encoder.finish()]);
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("preview submission completes");
            if i >= 5 {
                samples.push(start.elapsed());
            }
        }
        samples.sort_unstable();
        let p95 = samples[(95_usize * samples.len()).div_ceil(100) - 1];
        eprintln!("R01 {width}x{height} B+C cached preview (30 samples): p95 {p95:.3?}");
    }
}
