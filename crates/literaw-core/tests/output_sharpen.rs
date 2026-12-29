//! SPEC-P12 T-P12-10 — N19 output sharpening unit, WGSL layout, GPU/CPU parity, and TileExporter tests.
//! Covers REQ-P12-13, REQ-P12-14, AC-P12-10, AC-P12-11, DEC-020, DEC-037, DEC-046.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

mod export_util;

use std::mem::offset_of;

use export_util::{gpu, identity};
use literaw_color::cat::bradford_xy;
use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{
    ADOBE_RGB, D50_XY, D65_XY, DISPLAY_P3, Primaries, REC2020, SRGB, mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use literaw_core::export::{
    ExportRender, PyrError, RowInfo, RowSink, SinkErr, TileExporter, TilePost, TileSource,
};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::nodes::output_sharpen::{
    ExportResample, OutputSharpenAmount, OutputSharpenConfig, OutputSharpenFor,
    OutputSharpenParamsGpu, OutputSharpenResolved, OutputSharpenTilePost, SHARPEN_SIGMA, SkinMask,
    apply_export_resize, choose_export_resample,
};
use literaw_core::pyramid::LinearImage;
use literaw_core::tiles::{ExportTile, plan_tiles};
use literaw_gpu::nodes::demosaic::wgpu::{self, util::DeviceExt};
use literaw_gpu::nodes::output_sharpen::{OUTPUT_SHARPEN_WGSL, OutputSharpen, upload_skin_mask};
use tokio_util::sync::CancellationToken;

fn cfg(
    for_: OutputSharpenFor,
    amount: OutputSharpenAmount,
    skin_protect: bool,
    dpi: u16,
) -> OutputSharpenConfig {
    OutputSharpenConfig {
        for_,
        amount,
        skin_protect,
        dpi,
    }
}

fn target_to_lab_fn(kind: TargetKind) -> impl Fn([f64; 3]) -> [f64; 3] {
    let (prim, tr): (Primaries, Transfer) = match kind {
        TargetKind::Srgb | TargetKind::IccLut => (SRGB, Transfer::Srgb),
        TargetKind::DisplayP3 => (DISPLAY_P3, Transfer::DISPLAY_P3),
        TargetKind::AdobeRgbCompatible => (ADOBE_RGB, Transfer::AdobeRgb),
        TargetKind::Rec2020 => (REC2020, Transfer::Rec2020),
    };
    let to_xyz = mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &prim.rgb_to_xyz().unwrap(),
    );
    let white = D50_XY.to_xyz().unwrap();
    move |enc| {
        let lin = enc.map(|v| tr.decode(v));
        xyz_to_lab(mat_vec(&to_xyz, lin), white)
    }
}

/// Hard step edge in sRGB encoded space from `lo` (left half) to `hi` (right half).
fn step_edge_f32(w: u32, h: u32, lo: f32, hi: f32) -> Vec<[f32; 3]> {
    (0..w * h)
        .map(|i| {
            let x = i % w;
            let v = if x < w / 2 { lo } else { hi };
            [v; 3]
        })
        .collect()
}

/// Synthetic colorful scene with smooth ramps, high-contrast bars, fine texture, and neutral edges.
fn rich_scene_f32(w: u32, h: u32) -> Vec<[f32; 3]> {
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let u = x / w as f32;
            let v = y / h as f32;
            let bar = if ((i % w) / 8 + (i / w) / 16).is_multiple_of(2) {
                0.78
            } else {
                0.18
            };
            let skin = [0.76, 0.56, 0.46];
            if y < h as f32 * 0.35 {
                // High-contrast bars
                [bar, bar * 0.92 + 0.04, bar * 0.85 + 0.08]
            } else if y < h as f32 * 0.70 {
                // Skin tone with sinusoidal detail
                let detail = 0.06 * (x * 0.9).sin() * (y * 0.7).cos();
                [
                    (skin[0] + detail).clamp(0.0, 1.0),
                    (skin[1] + detail).clamp(0.0, 1.0),
                    (skin[2] + detail).clamp(0.0, 1.0),
                ]
            } else {
                // Colorful smooth ramp + sharp vertical edge in the middle
                let step = if (i % w) < w / 2 { 0.0 } else { 0.35 };
                [
                    (0.15 + 0.45 * u + step).clamp(0.0, 1.0),
                    (0.10 + 0.50 * v + step * 0.5).clamp(0.0, 1.0),
                    (0.55 - 0.35 * u + step * 0.3).clamp(0.0, 1.0),
                ]
            }
        })
        .collect()
}

// TC-GOLD-EXP-003 (unit CPU): `none` is bit-identical to no N19 for f32, u8, and u16.
#[test]
fn none_is_bit_identical_cpu() {
    let (w, h) = (64, 48);
    let src_f32 = rich_scene_f32(w, h);
    let mut out_f32 = src_f32.clone();
    let res = OutputSharpenResolved::resolve(
        cfg(OutputSharpenFor::None, OutputSharpenAmount::High, true, 300),
        TargetKind::Srgb,
    );
    assert!(res.is_none());
    assert_eq!(
        OutputSharpenResolved::halo_px(cfg(
            OutputSharpenFor::None,
            OutputSharpenAmount::High,
            true,
            300
        )),
        0
    );
    OutputSharpenResolved::apply_cpu_f32(res.as_ref(), &mut out_f32, w, h, None);
    for (a, b) in src_f32.iter().zip(&out_f32) {
        assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
    }

    let src_u8: Vec<[u8; 3]> = src_f32
        .iter()
        .map(|p| p.map(|v| (v * 255.0 + 0.5).floor() as u8))
        .collect();
    let mut out_u8 = src_u8.clone();
    OutputSharpenResolved::apply_cpu_u8(res.as_ref(), &mut out_u8, w, h, None);
    assert_eq!(src_u8, out_u8);

    let src_u16: Vec<[u16; 3]> = src_f32
        .iter()
        .map(|p| p.map(|v| (v * 65535.0 + 0.5).floor() as u16))
        .collect();
    let mut out_u16 = src_u16.clone();
    OutputSharpenResolved::apply_cpu_u16(res.as_ref(), &mut out_u16, w, h, None);
    assert_eq!(src_u16, out_u16);
}

// TC-GOLD-EXP-003 (unit CPU): sigma table, DPI scaling for print, and 3σ halo for TilePlanner.
#[test]
fn sigma_table_dpi_scaling_and_halo_3sigma() {
    let media = [
        OutputSharpenFor::Screen,
        OutputSharpenFor::Matte,
        OutputSharpenFor::Glossy,
    ];
    let amounts = [
        OutputSharpenAmount::Low,
        OutputSharpenAmount::Standard,
        OutputSharpenAmount::High,
    ];
    for (m_idx, m) in media.iter().enumerate() {
        for (a_idx, a) in amounts.iter().enumerate() {
            let c300 = cfg(*m, *a, true, 300);
            let r300 = OutputSharpenResolved::resolve(c300, TargetKind::Srgb).unwrap();
            assert_eq!(r300.sigma, SHARPEN_SIGMA[m_idx][a_idx]);
            let want_halo = (3.0 * r300.sigma).ceil() as u32;
            assert_eq!(r300.radius_px, want_halo);
            assert_eq!(OutputSharpenResolved::halo_px(c300), want_halo);

            // TilePlanner rounds halo up to multiple of 16, always >= 3σ.
            let (plan, _) = plan_tiles(2048, 1536, 512, OutputSharpenResolved::halo_px(c300));
            assert!(plan.halo >= want_halo);

            // Print DPI > 300 scales σ proportionally; Screen ignores DPI.
            let c600 = cfg(*m, *a, true, 600);
            let r600 = OutputSharpenResolved::resolve(c600, TargetKind::Srgb).unwrap();
            if *m == OutputSharpenFor::Screen {
                assert_eq!(r600.sigma, r300.sigma);
            } else {
                assert!((r600.sigma - r300.sigma * 2.0).abs() < 1e-6);
                assert_eq!(r600.radius_px, (3.0 * r600.sigma).ceil() as u32);
            }
        }
    }
}

// TC-GOLD-EXP-003 (unit CPU): overshoot ΔL* ≤ 3 on high-contrast edges across all 3×3 modes.
#[test]
fn overshoot_is_bounded_within_3_lstar_cpu() {
    let (w, h) = (96, 32);
    let lab = target_to_lab_fn(TargetKind::Srgb);
    for (lo, hi) in [(0.0f32, 1.0f32), (0.15f32, 0.85f32)] {
        let l_lo = lab([f64::from(lo); 3])[0];
        let l_hi = lab([f64::from(hi); 3])[0];
        let src = step_edge_f32(w, h, lo, hi);
        for m in [
            OutputSharpenFor::Screen,
            OutputSharpenFor::Matte,
            OutputSharpenFor::Glossy,
        ] {
            for a in [
                OutputSharpenAmount::Low,
                OutputSharpenAmount::Standard,
                OutputSharpenAmount::High,
            ] {
                let res = OutputSharpenResolved::resolve(cfg(m, a, false, 300), TargetKind::Srgb)
                    .unwrap();
                let mut out = src.clone();
                OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut out, w, h, None);
                let row = &out[(h as usize / 2) * w as usize..(h as usize / 2 + 1) * w as usize];
                let max_over_hi = row[w as usize / 2..]
                    .iter()
                    .map(|p| lab(p.map(f64::from))[0] - l_hi)
                    .fold(0.0_f64, f64::max);
                let max_under_lo = row[..w as usize / 2]
                    .iter()
                    .map(|p| l_lo - lab(p.map(f64::from))[0])
                    .fold(0.0_f64, f64::max);
                assert!(
                    max_over_hi <= 3.0 && max_under_lo <= 3.0,
                    "{m:?}/{a:?} ({lo}->{hi}): over={max_over_hi:.3}, under={max_under_lo:.3} ΔL*"
                );
            }
        }
    }
}

// TC-GOLD-EXP-003 (unit CPU): soft noise threshold prevents flat-area noise amplification, and
// missing M04 skin mask ignores `skin_protect` without error.
#[test]
fn noise_threshold_and_optional_skin_mask() {
    let (w, h) = (64u32, 64u32);
    // Tiny noise well below threshold t = 0.004 (Oklab L amplitude < 0.0015).
    let flat_noisy: Vec<[f32; 3]> = (0..w * h)
        .map(|i: u32| {
            let n = ((i.wrapping_mul(2_654_435_761) >> 16) % 100) as f32 / 100.0 - 0.5;
            [0.5 + n * 0.002; 3]
        })
        .collect();
    let res_on = OutputSharpenResolved::resolve(
        cfg(
            OutputSharpenFor::Matte,
            OutputSharpenAmount::High,
            true,
            300,
        ),
        TargetKind::Srgb,
    )
    .unwrap();
    let res_off = OutputSharpenResolved::resolve(
        cfg(
            OutputSharpenFor::Matte,
            OutputSharpenAmount::High,
            false,
            300,
        ),
        TargetKind::Srgb,
    )
    .unwrap();

    let mut out_no_mask_protect = flat_noisy.clone();
    let mut out_no_mask_unprotect = flat_noisy.clone();
    OutputSharpenResolved::apply_cpu_f32(Some(&res_on), &mut out_no_mask_protect, w, h, None);
    OutputSharpenResolved::apply_cpu_f32(Some(&res_off), &mut out_no_mask_unprotect, w, h, None);
    // Without mask, skin_protect=true and false produce identical output, and sub-threshold noise is untouched.
    assert_eq!(out_no_mask_protect, out_no_mask_unprotect);
    assert_eq!(out_no_mask_protect, flat_noisy);

    // With full skin mask (w_skin = 1.0), sharpening delta on an edge is <= 30% of unprotected.
    let scene = rich_scene_f32(w, h);
    let full_skin = SkinMask::from_weights(w, h, vec![1.0; (w * h) as usize]).unwrap();
    let mut out_skin = scene.clone();
    let mut out_noskin = scene.clone();
    OutputSharpenResolved::apply_cpu_f32(Some(&res_on), &mut out_skin, w, h, Some(&full_skin));
    OutputSharpenResolved::apply_cpu_f32(Some(&res_on), &mut out_noskin, w, h, None);
    let rms = |a: &[[f32; 3]], b: &[[f32; 3]]| {
        let s: f64 = a
            .iter()
            .zip(b)
            .map(|(p, q)| (f64::from(p[1]) - f64::from(q[1])).powi(2))
            .sum();
        (s / a.len() as f64).sqrt()
    };
    let d_skin = rms(&out_skin, &scene);
    let d_noskin = rms(&out_noskin, &scene);
    eprintln!("skin/noskin encoded-G ratio = {:.5}", d_skin / d_noskin);
    assert!(d_noskin > 0.005, "scene was not sharpened: {d_noskin}");
    assert!(
        d_skin <= d_noskin * 0.30,
        "skin delta {d_skin} > 30% of {d_noskin}, ratio {}",
        d_skin / d_noskin
    );
}

// TC-GOLD-EXP-002 (unit): N17 resample choice (Lanczos3 vs Mitchell > 8×) & GeomMap resize helper.
#[test]
fn export_resample_choice_and_geom_map_resize() {
    assert_eq!(
        choose_export_resample((6000, 4000), (2000, 1333)),
        ExportResample::Lanczos3
    );
    assert_eq!(
        choose_export_resample((6000, 4000), (750, 500)),
        ExportResample::Lanczos3
    ); // exactly 8× -> Lanczos3
    assert_eq!(
        choose_export_resample((6000, 4000), (600, 400)),
        ExportResample::Mitchell
    ); // 10× > 8× -> Mitchell

    let base = identity((6000, 4000));
    let (resized, resample) = apply_export_resize(&base, (2000, 1333));
    assert_eq!(resized.out_size, (2000, 1333));
    assert!((resized.out_scale - (2000.0 / 6000.0)).abs() < 1e-3);
    assert_eq!(resample, ExportResample::Lanczos3);
}

// Naga WGSL parse + struct layout check against Rust `OutputSharpenParamsGpu`.
#[test]
fn wgsl_parses_and_uniform_layout_matches_rust() {
    let module = naga::front::wgsl::parse_str(OUTPUT_SHARPEN_WGSL).expect("WGSL parse");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator.validate(&module).expect("WGSL validate");

    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some("OutputSharpenParams"))
        .expect("OutputSharpenParams struct in WGSL");
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("not a struct");
    };
    assert_eq!(
        *span as usize,
        core::mem::size_of::<OutputSharpenParamsGpu>()
    );
    assert_eq!(core::mem::size_of::<OutputSharpenParamsGpu>(), 160);

    let member_offset = |name: &str| {
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("missing WGSL field {name}"))
            .offset as usize
    };
    assert_eq!(
        member_offset("target_to_lms"),
        offset_of!(OutputSharpenParamsGpu, target_to_lms)
    );
    assert_eq!(
        member_offset("lms_to_target"),
        offset_of!(OutputSharpenParamsGpu, lms_to_target)
    );
    assert_eq!(
        member_offset("sigma"),
        offset_of!(OutputSharpenParamsGpu, sigma)
    );
    assert_eq!(
        member_offset("amount"),
        offset_of!(OutputSharpenParamsGpu, amount)
    );
    assert_eq!(
        member_offset("threshold"),
        offset_of!(OutputSharpenParamsGpu, threshold)
    );
    assert_eq!(
        member_offset("overshoot"),
        offset_of!(OutputSharpenParamsGpu, overshoot)
    );
    assert_eq!(
        member_offset("skin_reduce"),
        offset_of!(OutputSharpenParamsGpu, skin_reduce)
    );
    assert_eq!(
        member_offset("gamma"),
        offset_of!(OutputSharpenParamsGpu, gamma)
    );
    assert_eq!(
        member_offset("transfer"),
        offset_of!(OutputSharpenParamsGpu, transfer)
    );
    assert_eq!(
        member_offset("radius_px"),
        offset_of!(OutputSharpenParamsGpu, radius_px)
    );
    assert_eq!(
        member_offset("has_skin_mask"),
        offset_of!(OutputSharpenParamsGpu, has_skin_mask)
    );
    assert_eq!(
        member_offset("out_bits"),
        offset_of!(OutputSharpenParamsGpu, out_bits)
    );
    assert_eq!(
        member_offset("roi_origin_x"),
        offset_of!(OutputSharpenParamsGpu, roi_origin_x)
    );
    assert_eq!(
        member_offset("roi_origin_y"),
        offset_of!(OutputSharpenParamsGpu, roi_origin_y)
    );
    assert_eq!(
        member_offset("full_out_w"),
        offset_of!(OutputSharpenParamsGpu, full_out_w)
    );
    assert_eq!(
        member_offset("full_out_h"),
        offset_of!(OutputSharpenParamsGpu, full_out_h)
    );
}

fn readback_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    bytes_per_texel: u32,
) -> Vec<u8> {
    let w = tex.width();
    let h = tex.height();
    let stride = (w * bytes_per_texel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(stride) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range().unwrap();
    let row_bytes = (w * bytes_per_texel) as usize;
    let mut out = Vec::with_capacity(row_bytes * h as usize);
    for y in 0..h as usize {
        out.extend_from_slice(&data[y * stride as usize..y * stride as usize + row_bytes]);
    }
    drop(data);
    buf.unmap();
    out
}

fn p95(mut vals: Vec<f64>) -> f64 {
    vals.sort_by(f64::total_cmp);
    let idx = ((vals.len() as f64) * 0.95).ceil() as usize;
    vals[idx.saturating_sub(1).min(vals.len() - 1)]
}

// TC-GOLD-EXP-003 (DoD): GPU vs CPU parity ΔE00 p95 ≤ 0.5 across media, targets, bit depths, and skin mask.
#[test]
fn gpu_vs_cpu_parity_delta_e_p95_under_0_5() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP gpu_vs_cpu_parity: no adapter");
        return;
    };
    let gpu_node = OutputSharpen::new(&device, &queue);
    let (w, h) = (96u32, 72u32);
    let scene = rich_scene_f32(w, h);
    let mask_weights: Vec<f32> = (0..32 * 24)
        .map(|i| {
            if (i / 32) >= 8 && (i / 32) < 17 {
                1.0
            } else {
                0.0
            }
        })
        .collect();
    let skin_mask = SkinMask::from_weights(32, 24, mask_weights.clone()).unwrap();
    let skin_tex = upload_skin_mask(&device, &queue, 32, 24, &mask_weights);

    for (target, media, amount, dpi, use_mask) in [
        (
            TargetKind::Srgb,
            OutputSharpenFor::Screen,
            OutputSharpenAmount::Standard,
            300,
            false,
        ),
        (
            TargetKind::DisplayP3,
            OutputSharpenFor::Glossy,
            OutputSharpenAmount::High,
            300,
            true,
        ),
        (
            TargetKind::AdobeRgbCompatible,
            OutputSharpenFor::Matte,
            OutputSharpenAmount::High,
            600,
            true,
        ),
        (
            TargetKind::Rec2020,
            OutputSharpenFor::Matte,
            OutputSharpenAmount::Low,
            300,
            false,
        ),
    ] {
        let res =
            OutputSharpenResolved::resolve(cfg(media, amount, use_mask, dpi), target).unwrap();
        let lab = target_to_lab_fn(target);

        // 16-bit path
        let src_u16: Vec<[u16; 3]> = scene
            .iter()
            .map(|p| p.map(|v| (v * 65535.0 + 0.5).floor() as u16))
            .collect();
        let mut cpu_u16 = src_u16.clone();
        OutputSharpenResolved::apply_cpu_u16(
            Some(&res),
            &mut cpu_u16,
            w,
            h,
            use_mask.then_some(&skin_mask),
        );
        let rgba16: Vec<[u16; 4]> = src_u16.iter().map(|p| [p[0], p[1], p[2], 65535]).collect();
        let src_tex = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("src16"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Uint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&rgba16),
        );
        let params = res.gpu_params(BitDepth::U16, use_mask, [0, 0], [w, h]);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let dst_tex = gpu_node
            .encode(
                &device,
                &mut enc,
                &src_tex,
                use_mask.then_some(&skin_tex),
                &params,
            )
            .unwrap();
        queue.submit([enc.finish()]);
        let raw = readback_texture(&device, &queue, &dst_tex, 8);
        let gpu_u16: Vec<[u16; 3]> = raw
            .chunks_exact(8)
            .map(|c| {
                [
                    u16::from_le_bytes([c[0], c[1]]),
                    u16::from_le_bytes([c[2], c[3]]),
                    u16::from_le_bytes([c[4], c[5]]),
                ]
            })
            .collect();
        let des16: Vec<f64> = cpu_u16
            .iter()
            .zip(&gpu_u16)
            .map(|(a, b)| {
                let la = lab(a.map(|v| f64::from(v) / 65535.0));
                let lb = lab(b.map(|v| f64::from(v) / 65535.0));
                delta_e_2000(la, lb)
            })
            .collect();
        let p95_16 = p95(des16.clone());
        let max_16 = des16.iter().copied().fold(0.0, f64::max);
        eprintln!(
            "parity 16b {target:?}/{media:?}/{amount:?} dpi={dpi} mask={use_mask}: p95={p95_16:.5} max={max_16:.5}"
        );
        assert!(p95_16 <= 0.5, "16b ΔE00 p95={p95_16} > 0.5");

        // 8-bit path
        let src_u8: Vec<[u8; 3]> = scene
            .iter()
            .map(|p| p.map(|v| (v * 255.0 + 0.5).floor() as u8))
            .collect();
        let mut cpu_u8 = src_u8.clone();
        OutputSharpenResolved::apply_cpu_u8(
            Some(&res),
            &mut cpu_u8,
            w,
            h,
            use_mask.then_some(&skin_mask),
        );
        let rgba8: Vec<[u8; 4]> = src_u8.iter().map(|p| [p[0], p[1], p[2], 255]).collect();
        let src_tex8 = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("src8"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&rgba8),
        );
        let params8 = res.gpu_params(BitDepth::U8, use_mask, [0, 0], [w, h]);
        let mut enc8 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let dst_tex8 = gpu_node
            .encode(
                &device,
                &mut enc8,
                &src_tex8,
                use_mask.then_some(&skin_tex),
                &params8,
            )
            .unwrap();
        queue.submit([enc8.finish()]);
        let raw8 = readback_texture(&device, &queue, &dst_tex8, 4);
        let gpu_u8: Vec<[u8; 3]> = raw8.chunks_exact(4).map(|c| [c[0], c[1], c[2]]).collect();
        let des8: Vec<f64> = cpu_u8
            .iter()
            .zip(&gpu_u8)
            .map(|(a, b)| {
                let la = lab(a.map(|v| f64::from(v) / 255.0));
                let lb = lab(b.map(|v| f64::from(v) / 255.0));
                delta_e_2000(la, lb)
            })
            .collect();
        let p95_8 = p95(des8.clone());
        let max_8 = des8.iter().copied().fold(0.0, f64::max);
        eprintln!(
            "parity 8b  {target:?}/{media:?}/{amount:?} dpi={dpi} mask={use_mask}: p95={p95_8:.5} max={max_8:.5}"
        );
        assert!(p95_8 <= 0.5, "8b ΔE00 p95={p95_8} > 0.5");
    }
}

struct RgbSource(LinearImage);

impl TileSource for RgbSource {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        let roi = tile.source_roi;
        let mut region: Vec<[f32; 4]> = Vec::with_capacity((roi.w * roi.h) as usize);
        for y in roi.y..roi.y + roi.h {
            let at = (y * self.0.w + roi.x) as usize;
            region.extend_from_slice(&self.0.data[at..at + roi.w as usize]);
        }
        Ok(device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("rgb src"),
                size: wgpu::Extent3d {
                    width: roi.w,
                    height: roi.h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&region),
        ))
    }
}

#[derive(Default)]
struct CollectSink {
    pixels: Vec<u8>,
}

impl RowSink for CollectSink {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.pixels.extend_from_slice(rows);
        Ok(())
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

// TC-GOLD-EXP-003 (TileExporter + TilePlanner): tiled N19 matches full-frame bit-identically
// (both with and without skin mask), and `OutputSharpenFor::None` matches `post: None` bit-identically.
#[test]
fn tile_exporter_n19_is_seam_free_and_none_matches_no_post() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP tile_exporter_n19: no adapter");
        return;
    };
    let (w, h) = (320u32, 260u32);
    let data: Vec<[f32; 4]> = rich_scene_f32(w, h)
        .into_iter()
        .map(|p| [p[0] * 0.5, p[1] * 0.5, p[2] * 0.5, 1.0])
        .collect();
    let image = LinearImage { w, h, data };
    let map = identity((w, h));
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let exporter = TileExporter::new(&device, &queue);
    let never = CancellationToken::new();

    let run = |post: Option<&dyn TilePost>, tile: u32| -> Vec<u8> {
        let mut src = RgbSource(image.clone());
        let mut sink = CollectSink::default();
        let req = ExportRender {
            session: "t-p12-10",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: 0,
            heal_ops: &[],
            post,
            tile,
        };
        exporter
            .export(&req, &mut src, &mut sink, &never, &|_, _| {})
            .unwrap();
        sink.pixels
    };

    // 1. `None` via TilePost == `post: None` bit-identically
    let none_post = OutputSharpenTilePost::new(
        &device,
        &queue,
        cfg(OutputSharpenFor::None, OutputSharpenAmount::High, true, 300),
        TargetKind::Srgb,
        [w, h],
        None,
    );
    assert_eq!(none_post.halo_px(), 0);
    assert_eq!(run(None, 128), run(Some(&none_post), 128));

    // 2. Active N19 with lower-res skin mask: 128-px tiles == full-frame bit-identically
    let mask_weights: Vec<f32> = (0..64 * 52)
        .map(|i| {
            if (i % 64) > 16 && (i % 64) < 48 {
                1.0
            } else {
                0.0
            }
        })
        .collect();
    let mask = SkinMask::from_weights(64, 52, mask_weights).unwrap();
    let active_post = OutputSharpenTilePost::new(
        &device,
        &queue,
        cfg(
            OutputSharpenFor::Matte,
            OutputSharpenAmount::High,
            true,
            600,
        ),
        TargetKind::Srgb,
        [w, h],
        Some(&mask),
    );
    assert!(active_post.halo_px() >= 9);
    let full = run(Some(&active_post), 1024);
    let tiled = run(Some(&active_post), 128);
    assert_eq!(full, tiled, "tiled N19 differed from full-frame N19");
}

// Covers F32 GPU path (`apply_f32`), `SkinMask::from_u8`, and non-finite input safety.
#[test]
fn f32_gpu_parity_and_non_finite_safety() {
    let (w, h) = (32u32, 32u32);
    let mut img = rich_scene_f32(w, h);
    img[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let res = OutputSharpenResolved::resolve(
        cfg(
            OutputSharpenFor::Screen,
            OutputSharpenAmount::High,
            true,
            300,
        ),
        TargetKind::Srgb,
    )
    .unwrap();
    let mask_u8 = SkinMask::from_u8(8, 8, &[255u8; 64]).unwrap();
    let mut cpu = img.clone();
    OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut cpu, w, h, Some(&mask_u8));
    assert!(
        cpu.iter()
            .flatten()
            .all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
    );

    let Some((device, queue)) = gpu() else {
        return;
    };
    let clean = rich_scene_f32(w, h);
    let mut cpu_clean = clean.clone();
    OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut cpu_clean, w, h, None);
    let rgba32: Vec<[f32; 4]> = clean.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect();
    let src_tex = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: Some("src32"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&rgba32),
    );
    let gpu_node = OutputSharpen::new(&device, &queue);
    let params = res.gpu_params(BitDepth::F32, false, [0, 0], [w, h]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let dst = gpu_node
        .encode(&device, &mut enc, &src_tex, None, &params)
        .unwrap();
    queue.submit([enc.finish()]);
    let raw = readback_texture(&device, &queue, &dst, 16);
    let gpu_f32: Vec<[f32; 3]> = raw
        .chunks_exact(16)
        .map(|c| {
            [
                f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            ]
        })
        .collect();
    let lab = target_to_lab_fn(TargetKind::Srgb);
    let des: Vec<f64> = cpu_clean
        .iter()
        .zip(&gpu_f32)
        .map(|(a, b)| delta_e_2000(lab(a.map(f64::from)), lab(b.map(f64::from))))
        .collect();
    assert!(p95(des) <= 0.05);
}
