//! SPEC-M01 synthetic image fixtures. G1/G2 review is tracked in verification.md.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::unwrap_used
)]

use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_core::geom::{CropRect, GeomMap, Orientation, frames::Homography};
use literaw_core::graph::Quality;
use literaw_core::mask::analytic::{eval_analytic, sample_color};
use literaw_core::mask::combine::combine_components;
use literaw_core::mask::coord::RenderRegion;
use literaw_core::mask::feather::FeatherPlan;
use literaw_core::mask::refine::{JointBilateral, run_chain};
use literaw_core::nodes::local::{LocalPlan, LocalSources};
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::mask::{Component, Mask, Shape};
use literaw_core::tiles::plan_tiles;
use literaw_testkit::golden::{check_delta_e, check_fingerprint, fingerprint};
use serde_json::json;
use tokio_util::sync::CancellationToken;

fn mask(adjust: &serde_json::Value) -> Mask {
    serde_json::from_value(json!({
        "id": "m1", "type": "linear", "p0": [0, 0], "p1": [1, 0], "adjust": adjust
    }))
    .unwrap()
}

fn p99(mut errors: Vec<f32>) -> f32 {
    errors.sort_unstable_by(f32::total_cmp);
    errors[(errors.len() * 99).div_ceil(100) - 1]
}

// TC-GOLD-MASK-005
#[test]
fn feather_preview_matches_downsampled_export() {
    const W: usize = 2048;
    const H: usize = 64;
    let mut mask = mask(&json!({}));
    mask.invert = true;
    mask.opacity = 80;
    for amount in [0, 25, 50, 100] {
        mask.feather = amount;
        let render = |level| {
            let plan = FeatherPlan::new(mask.feather, W as u32, level);
            let edge = Plane::from_fn(W >> plan.level, H >> plan.level, |x, _| {
                f32::from(u8::from(x < (W / 2) >> plan.level))
            });
            run_chain(
                &edge,
                &[],
                &mask,
                &JointBilateral::at_level(W as u32, plan.level),
                &plan,
                level,
                [0, 0, W >> level, H >> level],
            )
        };
        let export = render(0);
        for level in 1..=3 {
            let preview = render(level);
            let scale = 1 << level;
            let expected = Plane::from_fn(preview.w, preview.h, |x, y| {
                (0..scale)
                    .flat_map(|dy| (0..scale).map(move |dx| (x * scale + dx, y * scale + dy)))
                    .map(|(x, y)| export.at(x, y))
                    .sum::<f32>()
                    / (scale * scale) as f32
            });
            let error = p99(preview
                .data
                .iter()
                .zip(expected.data)
                .map(|(a, b)| (a - b).abs())
                .collect());
            eprintln!("feather={amount} L{level} alpha p99={error:.7}");
            assert!(error <= 2.0 / 255.0);
        }
        check_fingerprint(&render(0).data, fingerprint(&export.data)).unwrap();
        let row = &export.data[..W];
        assert!(row[0] <= 1e-6 && (row[W - 1] - 0.8).abs() <= 1e-6);
        if amount == 0 {
            assert_eq!(row[W / 2 - 1].to_bits(), 0.0_f32.to_bits());
            assert_eq!(row[W / 2].to_bits(), 0.8_f32.to_bits());
        } else {
            let cross = |threshold| {
                let i = row.iter().position(|&v| v >= threshold).unwrap();
                (i - 1) as f32 + (threshold - row[i - 1]) / (row[i] - row[i - 1])
            };
            let width = cross(0.72) - cross(0.08);
            let sigma = 0.02 * (f32::from(amount) / 100.0).powi(2) * W as f32;
            assert!(
                (width / (2.563 * sigma) - 1.0).abs() <= 0.05,
                "f={amount}: width={width}, sigma={sigma}"
            );
        }
    }
}

// TC-GOLD-MASK-007
#[test]
fn export_tiles_match_full_frame() {
    check_export_tiles(1056, 1040);
}

// TC-GOLD-MASK-007
#[test]
#[ignore = "61 MP full-frame reference; run in release with --ignored"]
fn export_61mp_tiles_match_full_frame() {
    check_export_tiles(9536, 6400);
}

fn check_export_tiles(width: u32, height: u32) {
    let masks = [
        mask(&json!({"sharpness": 75})),
        mask(&json!({"sharpness": 80, "exposure": -0.25})),
    ];
    let plan = LocalPlan::new(&masks, width, width, 0, Quality::Export).unwrap();
    let render = |x, y, w: u32, h: u32| {
        let coords = || (y..y + h).flat_map(move |row| (x..x + w).map(move |col| (col, row)));
        let rgb: Vec<_> = coords()
            .map(|(x, y)| {
                let l = if (x / 17 + y / 19) % 2 == 0 {
                    0.18
                } else {
                    0.36
                };
                [l, l * 0.85, l * 1.1]
            })
            .collect();
        let alpha: Vec<_> = coords()
            .map(|(x, y)| 0.25 + ((x + 3 * y) % 89) as f32 / 128.0)
            .collect();
        plan.render_cpu(
            &rgb,
            [w, h],
            &[&alpha, &alpha],
            LocalSources::default(),
            &CancellationToken::new(),
        )
        .unwrap()
    };
    let full = render(0, 0, width, height);
    let fp = fingerprint(full.as_flattened());
    check_fingerprint(render(0, 0, width, height).as_flattened(), fp).unwrap();
    let mt = Mt0::new().unwrap();
    for edge in [512, 1024] {
        let (_, tiles) = plan_tiles(width, height, edge, plan.halo_px());
        for tile in tiles {
            let (roi, core) = (tile.with_halo, tile.core);
            let pixels = render(roi.x, roi.y, roi.w, roi.h);
            for y in core.y..core.y + core.h {
                let src = ((y - roi.y) * roi.w + core.x - roi.x) as usize;
                let dst = (y * width + core.x) as usize;
                let len = core.w as usize;
                let (actual, expected) = (&pixels[src..src + len], &full[dst..dst + len]);
                // Bit equality implies ΔE00 = 0. Evaluate color on mismatches for diagnostics.
                if actual
                    .iter()
                    .zip(expected)
                    .any(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits))
                {
                    let max = check_delta_e(&lab(&mt, actual), &lab(&mt, expected), 0.1).unwrap();
                    panic!(
                        "tile={edge} x={} y={y}: bits differ, ΔE00 max={max:.8}",
                        core.x
                    );
                }
            }
        }
        eprintln!("{width}x{height} tile={edge} ΔE00 max=0 (bit-identical)");
    }
}

fn geom(width: u32, height: u32, exif: u8) -> GeomMap {
    GeomMap {
        src_size: (width, height),
        out_size: (width, height),
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(exif),
        h: Homography::IDENTITY.h,
        h_inv: Homography::IDENTITY.h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn radial_mask(center: [f32; 2]) -> Shape {
    Shape::Radial {
        c: center,
        rx: 0.2,
        ry: 0.2,
        angle_deg: 0.0,
        edge: 1.0,
    }
}

fn eval(shape: &Shape, map: &GeomMap, region: RenderRegion, rgb: &[[f32; 3]]) -> Vec<f32> {
    eval_analytic(shape, region, map, rgb, &OklabWork::new().unwrap()).unwrap()
}

fn region(w: u32, h: u32) -> RenderRegion {
    RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w,
        h,
    }
}

fn assert_alpha(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    let max = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(max <= 1e-6, "alpha max error {max}");
}

// TC-GOLD-MASK-001
#[test]
fn radial_with_orientation_and_distortion() {
    use literaw_core::optics::{
        DistortionModel, LensResolved, TcaModel, interp::s_auto, models::radius_norm,
    };

    let (w, h) = (160, 112);
    let (wf, hf) = (f64::from(w), f64::from(h));
    let mut map = geom(w, h, 6);
    let distortion = DistortionModel::Poly3 { k1: -0.04 };
    let (r_norm_px, r_norm_vig_px) = radius_norm(wf, hf, 1.5, 1.5, 1.5);
    map.lens = Some(LensResolved {
        s_auto: s_auto(&distortion, 1.0, wf, hf, r_norm_px),
        distortion,
        tca: TcaModel::None,
        vignette: None,
        r_norm_px,
        r_norm_vig_px,
        s_dist: 1.0,
        v_vig: 0.0,
    });
    let center = [0.28, 0.62];
    let target = map.oriented_to_source(center.map(f64::from)).unwrap();
    let shape = radial_mask(center);
    for level in 0..=2 {
        let (rw, rh) = (w >> level, h >> level);
        let alpha = eval(
            &shape,
            &map,
            RenderRegion {
                level,
                ..region(rw, rh)
            },
            &[],
        );
        let scale = f64::from(1 << level);
        let expected: Vec<_> = (0..rh)
            .flat_map(|y| (0..rw).map(move |x| (x, y)))
            .map(|(x, y)| {
                let uv = map
                    .source_to_oriented([
                        (f64::from(x) + 0.5) * scale,
                        (f64::from(y) + 0.5) * scale,
                    ])
                    .unwrap();
                let dx = (uv[0] - f64::from(center[0])) * hf / wf;
                let dy = uv[1] - f64::from(center[1]);
                1.0 - smoothstep((dx.hypot(dy) / f64::from(0.2_f32)) as f32)
            })
            .collect();
        assert_alpha(&alpha, &expected);
        check_fingerprint(
            &eval(
                &shape,
                &map,
                RenderRegion {
                    level,
                    ..region(rw, rh)
                },
                &[],
            ),
            fingerprint(&alpha),
        )
        .unwrap();

        let peak = (0..alpha.len())
            .max_by(|&a, &b| alpha[a].total_cmp(&alpha[b]))
            .unwrap();
        let stride = rw as usize;
        let at = |left: usize, right: usize| {
            let [left, top, right] = [alpha[left], alpha[peak], alpha[right]].map(f64::from);
            0.5 * (left - right) / (left - 2.0 * top + right)
        };
        let x = (peak % stride) as f64 + 0.5 + at(peak - 1, peak + 1);
        let y = (peak / stride) as f64 + 0.5 + at(peak - stride, peak + stride);
        assert!((x * scale - target[0]).hypot(y * scale - target[1]) <= 0.5);
    }
}

// TC-GOLD-MASK-002
#[test]
fn exposure_gradient_has_no_10_bit_steps() {
    let w = 4000;
    let mask = mask(&json!({"exposure": -2.0}));
    let alpha = eval(&mask.base, &geom(w, 1, 1), region(w, 1), &[]);
    let expected_alpha: Vec<_> = (0..w)
        .map(|x| 1.0 - smoothstep((x as f32 + 0.5) / w as f32))
        .collect();
    assert_alpha(&alpha, &expected_alpha);
    let actual = LocalPlan::new(&[mask], w, w, 0, Quality::Export)
        .unwrap()
        .render_cpu(
            &vec![[0.5; 3]; w as usize],
            [w, 1],
            &[&alpha],
            LocalSources::default(),
            &CancellationToken::new(),
        )
        .unwrap();
    let expected: Vec<_> = expected_alpha
        .iter()
        .map(|a| [0.5 - 0.375 * a; 3])
        .collect();
    let mt = Mt0::new().unwrap();
    check_delta_e(&lab(&mt, &actual), &lab(&mt, &expected), 0.1).unwrap();
    let levels: Vec<_> = actual.iter().map(|p| (p[0] * 65535.0).round()).collect();
    assert!(
        levels
            .windows(2)
            .all(|p| (0.0..=64.0).contains(&(p[1] - p[0])))
    );
    assert!(levels[w as usize - 1] - levels[0] > 24_000.0);
}

// TC-GOLD-MASK-003
#[test]
fn color_range_selects_green_across_five_lightness_patches() {
    let work = OklabWork::new().unwrap();
    let pixels: Vec<_> = [142.0_f64, 55.0]
        .into_iter()
        .flat_map(|h| {
            [0.3, 0.4, 0.5, 0.65, 0.8].map(|l| {
                let (sin, cos) = h.to_radians().sin_cos();
                work.to_work([l, 0.15 * cos, 0.15 * sin]).map(|v| v as f32)
            })
        })
        .collect();
    let patch = |i: usize| pixels[i / 40 / 8 * 5 + i % 40 / 8];
    let rgb: Vec<_> = (0..40 * 16).map(patch).collect();
    let sample = sample_color(&work, &rgb, 40, 16, [20, 4]);
    let shape = Shape::Color {
        samples: vec![sample],
        range: 0.5,
        smooth: 0.2,
    };
    let alpha = eval(&shape, &geom(40, 16, 1), region(40, 16), &rgb);
    assert_alpha(&alpha[..40 * 8], &vec![1.0; 40 * 8]);
    assert_alpha(&alpha[40 * 8..], &vec![0.0; 40 * 8]);
}

// TC-GOLD-MASK-004
#[test]
fn intersect_matches_radial_times_luminance() {
    let (w, h) = (64, 32);
    let map = geom(w, h, 1);
    let radial = radial_mask([0.5, 0.5]);
    let component: Component = serde_json::from_value(json!({
        "cid": "c1", "type": "luminance", "lo": 0.35, "hi": 0.55,
        "smooth": 0.2, "op": "intersect"
    }))
    .unwrap();
    let rgb: Vec<_> = (0..w * h)
        .map(|p| [((p % w) as f32 / w as f32).powi(3); 3])
        .collect();
    let mut actual = eval(&radial, &map, region(w, h), &[]);
    let luma = eval(&component.shape, &map, region(w, h), &rgb);
    combine_components(&mut actual, &[(&component, &luma)]);
    let expected: Vec<_> = (0..w * h)
        .map(|i| {
            let x = (i % w) as f32 + 0.5 - w as f32 / 2.0;
            let y = (i / w) as f32 + 0.5 - h as f32 / 2.0;
            let lightness = (i % w) as f32 / w as f32;
            (1.0 - smoothstep(x.hypot(y) / (0.2 * w as f32)))
                * smoothstep((lightness - 0.25) / 0.1)
                * (1.0 - smoothstep((lightness - 0.55) / 0.1))
        })
        .collect();
    assert_alpha(&actual, &expected);
}

fn lab(mt: &Mt0, rgb: &[[f32; 3]]) -> Vec<[f32; 3]> {
    rgb.iter().map(|&p| mt.mt1(p).map(|v| v as f32)).collect()
}

// TC-GOLD-MASK-006
#[test]
fn local_adjustment_recipe_preserves_synthetic_reference() {
    use literaw_core::nodes::presence::{PRESENCE_CONSTS_V1, SKIN_BAND_V1};
    use literaw_core::nodes::tone::log_lum;
    use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};

    let rgb = [
        [0.10, 0.17, 0.30],
        [0.42, 0.25, 0.14],
        [0.18, 0.27, 0.16],
        [0.55; 3],
    ];
    let (linear, radial, brush) = (
        [0.0, 0.25, 0.7, 1.0],
        [0.3, 1.0, 0.6, 0.0],
        [1.0, 0.8, 0.3, 0.0],
    );
    let masks = [
        mask(&json!({"exposure": -0.7})),
        mask(&json!({"exposure": 0.4, "clarity": 20})),
        mask(&json!({"saturation": -30})),
    ];
    let blend = |a: [f32; 3], b: [f32; 3], t| std::array::from_fn(|c| a[c] + t * (b[c] - a[c]));
    let first = std::array::from_fn::<_, 4, _>(|i| {
        blend(rgb[i], rgb[i].map(|v| v * (-0.7_f32).exp2()), linear[i])
    });
    let boosted = first.map(|p| p.map(|v| v * 0.4_f32.exp2()));
    let log_luma = boosted.map(|p| f64::from(log_lum(p)));
    let constants = PRESENCE_CONSTS_V1;
    let sigma = f64::from(constants.clar_r_rel) * 2.0;
    let work = OklabWork::new().unwrap();
    let expected = std::array::from_fn::<_, 4, _>(|i| {
        let weights = std::array::from_fn::<_, 4, _>(|j| {
            (-0.5 * (i.abs_diff(j) as f64 / sigma).powi(2)).exp()
        });
        let base = weights
            .iter()
            .zip(log_luma)
            .map(|(w, l)| w * l)
            .sum::<f64>()
            / weights.iter().sum::<f64>();
        let mid = (-0.5 * (base / f64::from(constants.clar_mid_sigma)).powi(2)).exp();
        let gain =
            (f64::from(constants.clar_gain) * 0.2 * mid * (log_luma[i] - base)).exp2() as f32;
        let after = blend(first[i], boosted[i].map(|v| v * gain), radial[i]);
        blend(
            after,
            apply(&work, after, 0, -30, &VIBSAT_CONSTS_V1, &SKIN_BAND_V1),
            brush[i],
        )
    });
    let plan = LocalPlan::new(&masks, 4, 4, 0, Quality::Export).unwrap();
    let render = || {
        plan.render_cpu(
            &rgb,
            [4, 1],
            &[&linear, &radial, &brush],
            LocalSources::default(),
            &CancellationToken::new(),
        )
        .unwrap()
    };
    let actual = render();
    check_fingerprint(render().as_flattened(), fingerprint(actual.as_flattened())).unwrap();
    let mt = Mt0::new().unwrap();
    let actual = lab(&mt, &actual);
    let expected = lab(&mt, &expected);
    // Max ≤ 0.10 also bounds the mean and p99.
    let max = check_delta_e(&actual, &expected, 0.1).unwrap();
    let moments = |u: &[[f32; 3]], v: &[[f32; 3]]| {
        let mean = |p: &[[f32; 3]]| p.iter().map(|p| f64::from(p[0])).sum::<f64>() / 4.0;
        let (a, b) = (mean(u), mean(v));
        let cov = u
            .iter()
            .zip(v)
            .map(|(u, v)| (f64::from(u[0]) - a) * (f64::from(v[0]) - b))
            .sum::<f64>()
            / 4.0;
        (a, b, cov)
    };
    let (a, b, cov) = moments(&actual, &expected);
    let (_, _, va) = moments(&actual, &actual);
    let (_, _, vb) = moments(&expected, &expected);
    let ssim = (2.0 * a * b + 1.0) * (2.0 * cov + 9.0) / ((a * a + b * b + 1.0) * (va + vb + 9.0));
    eprintln!("synthetic N14 recipe ΔE00 max={max:.8}, SSIM={ssim:.8}");
    assert!(ssim >= 0.997);
}
