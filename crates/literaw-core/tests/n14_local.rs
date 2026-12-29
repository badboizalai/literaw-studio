//! SPEC-M01: N14 CPU reference, WGSL parity, and export tile dependencies.
#![allow(clippy::unwrap_used)]

use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_core::graph::Quality;
use literaw_core::nodes::local::{LocalPlan, LocalSources};
use literaw_core::params::mask::{ColorTint, LocalAdjust, Mask};
use literaw_core::tiles::plan_tiles;
use serde_json::json;
use tokio_util::sync::CancellationToken;

fn mask(adjust: LocalAdjust) -> Mask {
    let mut mask: Mask = serde_json::from_value(json!({
        "id": "m1", "type": "linear", "p0": [0.0, 0.0], "p1": [1.0, 0.0]
    }))
    .unwrap();
    mask.adjust = adjust;
    mask
}

fn render(
    masks: &[Mask],
    pixels: &[[f32; 3]],
    alpha: &[&[f32]],
    quality: Quality,
) -> Vec<[f32; 3]> {
    let width = u32::try_from(pixels.len()).unwrap();
    LocalPlan::new(masks, width, width, 0, quality)
        .unwrap()
        .render_cpu(
            pixels,
            [width, 1],
            alpha,
            LocalSources::default(),
            &CancellationToken::new(),
        )
        .unwrap()
}

fn assert_bits(actual: &[[f32; 3]], expected: &[[f32; 3]]) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

// TC-UNIT-MASK-011
#[test]
fn neutral_zero_alpha_and_disabled_preserve_bits() {
    let src = [[-0.0, -0.12, 4.0], [0.4, -0.0, 0.0]];
    let neutral = mask(LocalAdjust {
        color: Some(ColorTint { h: 120.0, s: 0.0 }),
        ..LocalAdjust::default()
    });
    let zero_alpha = mask(LocalAdjust {
        dehaze: 100,
        sharpness: 100,
        exposure: 1.0,
        ..LocalAdjust::default()
    });
    let mut disabled = zero_alpha.clone();
    disabled.enabled = false;
    let masks = [neutral, zero_alpha, disabled];
    let dst = render(
        &masks,
        &src,
        &[&[1.0; 2], &[0.0; 2], &[1.0; 2]],
        Quality::Export,
    );
    assert_bits(&dst, &src);
}

// TC-UNIT-MASK-011 (ordered compositing and the four-heavy-mask interactive budget)
#[test]
fn ordered_blend_and_interactive_heavy_budget() {
    let src = [[0.18; 3], [0.65; 3], [0.18; 3]];
    let full = [1.0; 3];
    let mask_a = mask(LocalAdjust {
        exposure: -1.0,
        ..LocalAdjust::default()
    });
    let mask_b = mask(LocalAdjust {
        contrast: 100,
        ..LocalAdjust::default()
    });
    let first = render(
        std::slice::from_ref(&mask_a),
        &src,
        &[&[0.5; 3]],
        Quality::Settled,
    );
    let expected = render(
        std::slice::from_ref(&mask_b),
        &first,
        &[&full],
        Quality::Settled,
    );
    let actual = render(
        &[mask_a, mask_b],
        &src,
        &[&[0.5; 3], &full],
        Quality::Settled,
    );
    assert_bits(&actual, &expected);
    assert!((first[0][0] - 0.18 * 0.75).abs() < 1e-7);

    let heavy = mask(LocalAdjust {
        sharpness: 100,
        ..LocalAdjust::default()
    });
    let light = mask(LocalAdjust {
        exposure: 0.4,
        ..LocalAdjust::default()
    });
    let mut masks = vec![heavy; 4];
    let mut fifth = light.clone();
    fifth.adjust.sharpness = 100;
    masks.push(fifth);
    let alpha: [&[f32]; 5] = [&full; 5];
    let settled = render(&masks, &src, &alpha, Quality::Settled);
    let interactive = render(&masks, &src, &alpha, Quality::Interactive);
    masks[4] = light;
    let expected = render(&masks, &src, &alpha, Quality::Settled);
    assert_bits(&interactive, &expected);
    assert_ne!(settled, interactive);
}

/// N14 clarity on a one-row image: Gaussian base (σ = r/2, CHG-0081 halo), not N10's bilateral grid.
fn gaussian_clarity(row: &[[f32; 3]], clarity: i16) -> Vec<[f32; 3]> {
    use literaw_core::nodes::presence::PRESENCE_CONSTS_V1 as K;
    use literaw_core::nodes::tone::log_lum;

    let luma: Vec<_> = row.iter().map(|&rgb| f64::from(log_lum(rgb))).collect();
    let sigma = f64::from(K.clar_r_rel) * f64::from(u32::try_from(row.len()).unwrap()) / 2.0;
    row.iter()
        .enumerate()
        .map(|(x, rgb)| {
            let (mut sum, mut norm) = (0.0, 0.0);
            for (i, l) in luma.iter().enumerate() {
                let distance = f64::from(u32::try_from(i.abs_diff(x)).unwrap());
                let weight = (-0.5 * (distance / sigma).powi(2)).exp();
                sum += weight * l;
                norm += weight;
            }
            let base = sum / norm;
            let midtone = (-0.5 * (base / f64::from(K.clar_mid_sigma)).powi(2)).exp();
            let k = f64::from(K.clar_gain) * f64::from(clarity) / 100.0;
            #[allow(clippy::cast_possible_truncation)]
            let gain = (k * midtone * (luma[x] - base)).exp2() as f32;
            rgb.map(|v| v * gain)
        })
        .collect()
}

// TC-GOLD-MASK-006: synthetic reference for the exposure, clarity, and saturation recipe.
// The approved G1/G2 image set is tracked separately in verification.md.
#[test]
fn local_adjust_recipe_matches_independent_synthetic_reference() {
    use literaw_color::oklab::OklabWork;
    use literaw_core::nodes::presence::SKIN_BAND_V1;
    use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};

    let src = [
        [0.1, 0.17, 0.3],
        [0.42, 0.25, 0.14],
        [0.18, 0.27, 0.16],
        [0.55; 3],
    ];
    let alpha: [&[f32]; 3] = [
        &[0.0, 0.25, 0.7, 1.0],
        &[0.3, 1.0, 0.6, 0.0],
        &[1.0, 0.8, 0.3, 0.0],
    ];
    let masks = [
        mask(LocalAdjust {
            exposure: -0.7,
            ..LocalAdjust::default()
        }),
        mask(LocalAdjust {
            exposure: 0.4,
            clarity: 20,
            ..LocalAdjust::default()
        }),
        mask(LocalAdjust {
            saturation: -30,
            ..LocalAdjust::default()
        }),
    ];
    let blend = |orig: [f32; 3], changed: [f32; 3], a: f32| {
        std::array::from_fn(|c| orig[c] + a * (changed[c] - orig[c]))
    };
    let first: Vec<_> = src
        .iter()
        .zip(alpha[0])
        .map(|(&rgb, &a)| blend(rgb, rgb.map(|v| v * (-0.7_f32).exp2()), a))
        .collect();
    let boosted: Vec<_> = first
        .iter()
        .map(|rgb| rgb.map(|v| v * 0.4_f32.exp2()))
        .collect();
    let clarity = gaussian_clarity(&boosted, 20);
    let work = OklabWork::new().unwrap();
    let expected: Vec<_> = first
        .iter()
        .zip(clarity)
        .zip(alpha[1].iter().zip(alpha[2]))
        .map(|((&rgb, changed), (&radial, &brush))| {
            let rgb = blend(rgb, changed, radial);
            blend(
                rgb,
                apply(&work, rgb, 0, -30, &VIBSAT_CONSTS_V1, &SKIN_BAND_V1),
                brush,
            )
        })
        .collect();
    let actual = render(&masks, &src, &alpha, Quality::Export);
    let mt = Mt0::new().unwrap();
    let worst = actual
        .iter()
        .zip(&expected)
        .map(|(&a, &b)| delta_e_2000(mt.mt1(a), mt.mt1(b)))
        .fold(0.0_f64, f64::max);
    eprintln!("synthetic N14 recipe ΔE00 max={worst:.8}");
    assert!(worst <= 0.1);
}

// TC-GOLD-MASK-007 (CHG-0081)
#[test]
fn composed_halo_keeps_both_export_tile_widths_bit_identical() {
    let masks = vec![
        mask(LocalAdjust {
            sharpness: 100,
            ..LocalAdjust::default()
        });
        32
    ];
    let metric = Mt0::new().unwrap();
    for edge in [512, 1024] {
        let width = edge + 128;
        let plan = LocalPlan::new(&masks, width, width, 0, Quality::Export).unwrap();
        assert_eq!(plan.halo_px(), 96);
        let full_alpha = vec![1.0; width as usize];
        let mut step = vec![[0.18; 3]; width as usize];
        step[edge as usize + 16..].fill([0.65; 3]);
        let max_error = |a: &[[f32; 3]], b: &[[f32; 3]]| {
            a.iter()
                .zip(b)
                .map(|(&a, &b)| delta_e_2000(metric.mt1(a), metric.mt1(b)))
                .fold(0.0_f64, f64::max)
        };
        let render = |src: &[[f32; 3]]| {
            plan.render_cpu(
                src,
                [u32::try_from(src.len()).unwrap(), 1],
                &[&full_alpha[..src.len()]; 32],
                LocalSources::default(),
                &CancellationToken::new(),
            )
            .unwrap()
        };
        let full = render(&step);
        let short = render(&step[..edge as usize + 16]);
        assert!(max_error(&short[..edge as usize], &full) > 0.1);
        let (tile_plan, tiles) = plan_tiles(width, 1, edge, plan.halo_px());
        for tile in tiles {
            let start = tile.with_halo.x as usize;
            let core = tile.core.x as usize;
            let len = tile.core.w as usize;
            let src = &step[start..start + tile.with_halo.w as usize];
            let tile_out = render(src);
            let actual = &tile_out[core - start..core - start + len];
            let expected = &full[core..core + len];
            assert_bits(actual, expected);
            assert_bits(&tile_out, &render(src));
            let error = max_error(actual, expected);
            eprintln!("tile={edge} halo={} ΔE00 max={error:.8}", tile_plan.halo);
            assert!(error <= 0.1);
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used
)] // shared GPU test helper
#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

// TC-GOLD-MASK-006: supplemental pointwise shader parity, including a full 32-layer stack.
#[test]
fn pointwise_gpu_matches_cpu_and_repeats_bit_identically() {
    use demosaic_util::{gpu, readback};
    use literaw_gpu::nodes::local::LocalPass;
    use wgpu::util::DeviceExt;

    let Some((device, queue)) = gpu() else {
        assert_ne!(std::env::var("LITERAW_REQUIRE_GPU").as_deref(), Ok("1"));
        eprintln!("N14 WGSL parity skipped: no adapter");
        return;
    };
    let src = [
        [-0.0, 0.0, 0.02],
        [0.08, 0.17, 0.3],
        [0.42, 0.25, 0.14],
        [0.9, 0.7, 0.8],
    ];
    let rgba = src.map(|[r, g, b]| [r, g, b, 1.0_f32]);
    let texture = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: Some("n14 parity input"),
            size: wgpu::Extent3d {
                width: 4,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&rgba),
    );
    let masks: Vec<_> = (0..32)
        .map(|i| {
            mask(LocalAdjust {
                exposure: if i % 2 == 0 { -0.1 } else { 0.09 },
                contrast: 3,
                shadows: 6,
                highlights: -4,
                whites: 5,
                blacks: -1,
                temp: if i % 2 == 0 { -4 } else { 4 },
                tint: if i % 2 == 0 { 3 } else { -3 },
                saturation: -2,
                color: Some(ColorTint { h: 30.0, s: 0.02 }),
                ..LocalAdjust::default()
            })
        })
        .collect();
    let alpha: Vec<&[f32]> = (0..32)
        .map(|i| {
            if i % 2 == 0 {
                &[0.0, 0.3, 1.0, 0.5][..]
            } else {
                &[0.0, 0.9, 0.4, 0.3][..]
            }
        })
        .collect();
    let plan = LocalPlan::new(&masks, 4, 4, 0, Quality::Settled).unwrap();
    let layers = plan.gpu_layers(&alpha).unwrap().unwrap();
    let pass = LocalPass::new(&device);
    let dispatch = || {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let dst = pass.encode(&device, &mut enc, &texture, &layers).unwrap();
        queue.submit([enc.finish()]);
        readback(&device, &queue, &dst)
    };
    let gpu = dispatch();
    assert_eq!(
        gpu.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        dispatch().iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
    assert_eq!(
        [gpu[0], gpu[1], gpu[2], gpu[3]].map(f32::to_bits),
        rgba[0].map(f32::to_bits)
    );

    let cpu = render(&masks, &src, &alpha, Quality::Settled);
    let metric = Mt0::new().unwrap();
    let worst = gpu
        .chunks_exact(4)
        .zip(cpu)
        .map(|(gpu, cpu)| {
            assert_eq!(gpu[3].to_bits(), 1.0_f32.to_bits());
            delta_e_2000(metric.mt1([gpu[0], gpu[1], gpu[2]]), metric.mt1(cpu))
        })
        .fold(0.0_f64, f64::max);
    eprintln!("32 pointwise layers Vulkan/WGSL ΔE00 max={worst:.8}");
    assert!(worst <= 0.1);
}

// TC-GOLD-MASK-007: original-alpha branch is independent of the preceding RGB path.
#[test]
fn refine_and_feather_join_kernel_dependencies_before_p11_rounding() {
    use literaw_core::compare::SourceFrame;
    use literaw_core::geom::GeomMap;
    use literaw_core::nodes::local::LocalNode;
    use literaw_core::params::DevelopParams;

    let mut first = mask(LocalAdjust {
        sharpness: 100,
        ..LocalAdjust::default()
    });
    first.feather = 40; // σ = 3.2 px, halo 10
    first.refine.smooth = 1.0; // 2 px
    let mut second = mask(LocalAdjust {
        sharpness: 100,
        ..LocalAdjust::default()
    });
    second.id = "m2".into();
    let mut third = second.clone();
    third.id = "m3".into();
    let masks = [first, second, third];
    let plan = LocalPlan::new(&masks, 1000, 1000, 0, Quality::Export).unwrap();
    assert_eq!(plan.halo_px(), 18);
    let mut frame_pass = masks.clone();
    frame_pass[0].feather = 100;
    assert_eq!(
        LocalPlan::new(&frame_pass, 1000, 1000, 0, Quality::Export)
            .unwrap()
            .halo_px(),
        9
    );

    let params = DevelopParams {
        masks: masks
            .iter()
            .map(|m| serde_json::to_value(m).unwrap())
            .collect(),
        ..DevelopParams::default()
    };
    let node = LocalNode {
        long_edge_l0: 1000,
        o_long_l0: 1000,
        prepare: (),
    };
    let source = SourceFrame {
        size: (1000, 1000),
        exif: 1,
        focal_35mm: None,
    };
    let map = GeomMap::of_image(&params.geometry, &source, None);
    let (_, tiles) = node.plan_export(&params, &map, 512, 0, 1, &[]).unwrap();
    assert_eq!(tiles.len(), 4);
    assert!(tiles.iter().all(|tile| tile.source_halo == 32));
}

// TC-GOLD-MASK-007: the declared halo covers every neighborhood kernel, alone and stacked.
#[test]
fn every_heavy_kernel_matches_full_frame_across_tiles() {
    use literaw_core::nodes::denoise::{DENOISE_IMPL, NoiseModel};

    let (width, height) = (1000_u32, 6_u32);
    let mut seed = 1_u32;
    let src: Vec<[f32; 3]> = (0..width * height)
        .map(|_| {
            std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                0.1 + 0.4 * f32::from(u16::try_from(seed >> 16).unwrap()) / 65_535.0
            })
        })
        .collect();
    let noise = NoiseModel {
        a: [0.0; 3],
        b: [0.01; 3],
        wb: [1.0; 3],
        valid_bins: [32; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    };
    let sources = LocalSources {
        noise: Some(&noise),
        ..LocalSources::default()
    };
    let heavy = |clarity, texture, sharpness, noise| {
        mask(LocalAdjust {
            clarity,
            texture,
            sharpness,
            noise,
            ..LocalAdjust::default()
        })
    };
    for masks in [
        vec![heavy(100, 0, 0, 0)],
        vec![heavy(0, 100, 0, 0)],
        vec![heavy(0, 0, 100, 0)],
        vec![heavy(0, 0, 0, 100)],
        vec![heavy(100, 100, 100, 100), heavy(-60, 80, 50, 0)],
    ] {
        let plan = LocalPlan::new(&masks, width, width, 0, Quality::Export).unwrap();
        let alpha = vec![0.8; src.len()];
        let render = |pixels: &[[f32; 3]], w: u32| {
            let alpha = vec![&alpha[..pixels.len()]; masks.len()];
            plan.render_cpu(
                pixels,
                [w, height],
                &alpha,
                sources,
                &CancellationToken::new(),
            )
            .unwrap()
        };
        let full = render(&src, width);
        assert_ne!(full, src);
        let (_, tiles) = plan_tiles(width, height, 512, plan.halo_px());
        assert_eq!(tiles.len(), 2);
        for tile in tiles {
            let (roi, core) = (tile.with_halo, tile.core);
            assert_eq!(roi.h, height);
            let crop = |x: u32, w: u32, y: u32| {
                let start = (y * width + x) as usize;
                start..start + w as usize
            };
            let pixels: Vec<_> = (0..height)
                .flat_map(|y| src[crop(roi.x, roi.w, y)].to_vec())
                .collect();
            let out = render(&pixels, roi.w);
            for y in 0..height {
                let start = (y * roi.w + core.x - roi.x) as usize;
                assert_bits(
                    &out[start..start + core.w as usize],
                    &full[crop(core.x, core.w, y)],
                );
            }
        }
    }
}
// TC-UNIT-MASK-011: local dehaze uses the shared airlight and veil (REQ-M01-14, DEC-045).
#[test]
fn dehaze_uses_shared_airlight_and_requires_it() {
    use literaw_core::nodes::local::LocalError;
    use literaw_core::nodes::presence::{HazeStats, PRESENCE_CONSTS_V1 as K};

    let src = [[0.5, 0.6, 0.7]; 2];
    let stats = HazeStats {
        atmos: [0.8, 0.9, 1.0],
        norm_s: 1.0,
    };
    let run = |amount, haze| {
        let masks = [mask(LocalAdjust {
            dehaze: amount,
            ..LocalAdjust::default()
        })];
        LocalPlan::new(&masks, 2, 2, 0, Quality::Export)
            .unwrap()
            .render_cpu(
                &src,
                [2, 1],
                &[&[1.0; 2]],
                LocalSources { haze, noise: None },
                &CancellationToken::new(),
            )
    };
    // Haze model: out = (in - airlight) * scale + airlight, floored at in / 16.
    let check = |out: [f32; 3], scale: f32| {
        for ((out, input), air) in out.into_iter().zip(src[0]).zip(stats.atmos) {
            let expected = ((input - air) * scale + air).max(input / 16.0);
            assert!((out - expected).abs() < 1e-5, "{out} != {expected}");
        }
    };
    let clear = run(100, Some((stats, &[0.0, 0.5][..]))).unwrap();
    check(clear[0], 1.0); // no veil, no change
    check(clear[1], 1.0 / (1.0 - K.haze_omega * 0.5).max(K.haze_t0));
    let hazy = run(-100, Some((stats, &[][..]))).unwrap();
    check(hazy[0], 1.0 - K.haze_neg_veil);
    assert!(matches!(run(100, None), Err(LocalError::Haze)));
}
