//! T-M06-04 — linear ROI parity before the Develop colour stages.
#![allow(
    clippy::cast_precision_loss,
    clippy::default_trait_access,
    clippy::unwrap_used
)]

#[allow(clippy::cast_possible_truncation, clippy::expect_used)]
mod demosaic_util;

use demosaic_util::gpu;
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, SRGB, mat_vec};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::params::DevelopParams;
use literaw_gpu::develop::{DevelopFrame, DevelopGpu, DevelopSource};
use literaw_gpu::heal::{HealMode, HealPatch, HealRoi, heal_or_cpu};
use literaw_retouch::heal::{CancelToken, PoissonParams, RoiAlpha, RoiImage, clone, poisson};

struct Running;
impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

fn cpu(roi: &HealRoi<'_>) -> Vec<[f32; 4]> {
    let img = RoiImage {
        w: roi.width,
        h: roi.height,
        px: roi.rgba.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
    };
    let alpha = RoiAlpha {
        w: roi.width,
        h: roi.height,
        a: roi.alpha.to_vec(),
    };
    let out = match roi.mode {
        HealMode::Clone => clone::clone(&img, &alpha, roi.offset).unwrap(),
        HealMode::Poisson => {
            poisson::heal(
                &img,
                &alpha,
                roi.offset,
                &PoissonParams::default(),
                &Running,
            )
            .unwrap()
            .0
        }
    };
    out.px
        .chunks_exact(3)
        .zip(roi.rgba)
        .map(|(p, original)| [p[0], p[1], p[2], original[3]])
        .collect()
}

fn measure(roi: &HealRoi<'_>, expected: &[[f32; 4]], actual: &[[f32; 4]]) -> (f64, f64) {
    let matrix = SRGB.rgb_to_xyz().unwrap();
    let white = [
        D65_XY.x / D65_XY.y,
        1.0,
        (1.0 - D65_XY.x - D65_XY.y) / D65_XY.y,
    ];
    let lab = |p: [f32; 4]| xyz_to_lab(mat_vec(&matrix, [p[0], p[1], p[2]].map(f64::from)), white);
    let mut relative = 0.0_f64;
    let mut de00 = 0.0_f64;
    assert_eq!(actual.len(), expected.len());
    for (i, (&a, &b)) in expected.iter().zip(actual).enumerate() {
        assert!(b.iter().all(|v| v.is_finite()));
        assert_eq!(a[3].to_bits(), b[3].to_bits());
        let threshold = if roi.mode == HealMode::Clone {
            0.0
        } else {
            0.01
        };
        if roi.alpha[i] <= threshold {
            assert_eq!(roi.rgba[i].map(f32::to_bits), b.map(f32::to_bits));
        } else {
            for c in 0..3 {
                relative = relative.max(
                    (f64::from(a[c]) - f64::from(b[c])).abs() / f64::from(a[c]).abs().max(1e-8),
                );
            }
            de00 = de00.max(delta_e_2000(lab(a), lab(b)));
        }
    }
    (relative, de00)
}

fn fixture(w: u32, h: u32, scale: f32) -> (Vec<[f32; 4]>, Vec<f32>) {
    let mut rgba = Vec::new();
    let mut alpha = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let l = 0.38 + 0.14 * (x as f32 * 0.24).sin() + 0.1 * (y as f32 * 0.38).cos();
            rgba.push([l * scale, l * 0.7 * scale, (0.15 + l * 0.65) * scale, 0.6]);
            let r =
                ((x as f32 - w as f32 * 0.5).powi(2) + (y as f32 - h as f32 * 0.45).powi(2)).sqrt();
            alpha.push(((w.min(h) as f32 * 0.33 - r) * 0.45).clamp(0.0, 1.0));
        }
    }
    alpha[(w + 1) as usize] = 0.01;
    (rgba, alpha)
}

// TC-INT-HEAL-005
#[test]
fn clone_and_poisson_match_the_f64_roi() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-HEAL-005 GPU parity: no adapter");
        return;
    };
    let gpu = DevelopGpu::new(device.clone(), queue.clone());
    for (width, height, scale, offset) in [
        (20, 15, 1.0, [0.25, 0.75]),
        (83, 70, 1.0, [6.25, -0.5]),
        (100, 96, 1e-5, [9.75, 1.125]),
    ] {
        let (rgba, alpha) = fixture(width, height, scale);
        for mode in [HealMode::Clone, HealMode::Poisson] {
            let roi = HealRoi {
                width,
                height,
                rgba: &rgba,
                alpha: &alpha,
                offset,
                mode,
            };
            let expected = cpu(&roi);
            let actual = gpu.heal_roi(&roi).unwrap();
            let (relative, de00) = measure(&roi, &expected, &actual);
            eprintln!(
                "{mode:?} {width}x{height} scale={scale}: relative={relative:.6e}, ΔE00={de00:.6e}"
            );
            assert!(relative <= 1e-3, "{mode:?}: relative {relative:.6e}");
            assert!(de00 <= 0.5, "{mode:?}: ΔE00 {de00:.6e}");
        }
    }
}

// TC-INT-HEAL-005
#[test]
fn missing_gpu_uses_the_exact_cpu_result() {
    let (rgba, alpha) = fixture(38, 32, 1.0);
    for mode in [HealMode::Clone, HealMode::Poisson] {
        let roi = HealRoi {
            width: 38,
            height: 32,
            rgba: &rgba,
            alpha: &alpha,
            offset: [2.25, 3.0],
            mode,
        };
        let expected = cpu(&roi);
        let actual = heal_or_cpu(
            None,
            &roi,
            |_| panic!("no GPU patch to check"),
            || Ok::<_, ()>(cpu(&roi)),
        )
        .unwrap();
        assert_eq!(actual, expected);
    }
}

// TC-INT-HEAL-005
#[test]
fn rejected_gpu_result_uses_the_exact_cpu_result() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-HEAL-005 rejection: no adapter");
        return;
    };
    let gpu = DevelopGpu::new(device.clone(), queue.clone());
    let (rgba, alpha) = fixture(38, 32, 1.0);
    let roi = HealRoi {
        width: 38,
        height: 32,
        rgba: &rgba,
        alpha: &alpha,
        offset: [2.25, 3.0],
        mode: HealMode::Poisson,
    };
    let expected = cpu(&roi);
    let mut checked = false;
    let actual = heal_or_cpu(
        Some(&gpu),
        &roi,
        |_| {
            checked = true;
            false
        },
        || Ok::<_, ()>(cpu(&roi)),
    )
    .unwrap();
    assert!(checked, "the shader output must reach the parity check");
    assert_eq!(actual, expected);
}

fn develop_frame() -> DevelopFrame {
    let model = CameraColorModel::new(
        MatrixSource::LibRawCamXyz,
        DngMatrices::from_libraw([
            [0.6722, -0.0635, -0.0963],
            [-0.4287, 1.2460, 0.2028],
            [-0.0908, 0.2162, 0.5668],
        ]),
    )
    .unwrap();
    let exec = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::Raw(std::sync::Arc::new(ColorBaseSource {
                model,
                wb_as_shot: Some([1.85, 1.0, 1.45]),
                base_ev: Default::default(),
            })),
            long_edge_l0: 48,
            noise_model: None,
            cfa: None,
            lut_loader: None,
        },
        std::sync::Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 1 << 20,
        })),
    )
    .unwrap();
    let params = DevelopParams::default();
    let map = GeomMap::of_image(
        &params.geometry,
        &SourceFrame {
            size: (48, 40),
            exif: 1,
            focal_35mm: None,
        },
        None,
    );
    exec.gpu_frame(&PreviewRequest {
        params: &params,
        map: &map,
        ctx: &RenderCtx {
            source_fast_hash: "heal-parity".into(),
            decoder_version: "test".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        },
        session: "heal-parity",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &Default::default(),
    })
    .unwrap()
    .unwrap()
}

// TC-INT-HEAL-005
#[test]
fn p11_applies_resolved_patches_before_color_and_keeps_the_cached_source() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP TC-INT-HEAL-005 P11 integration: no adapter");
        return;
    };
    let mut gpu = DevelopGpu::new(device.clone(), queue.clone());
    let (rgba, alpha) = fixture(38, 32, 1.0);
    let roi = HealRoi {
        width: 38,
        height: 32,
        rgba: &rgba,
        alpha: &alpha,
        offset: [2.25, 3.0],
        mode: HealMode::Clone,
    };
    let patch = gpu.heal_roi(&roi).unwrap();
    let place_roi = |pixels: &[[f32; 4]]| {
        let mut image = vec![[0.2, 0.2, 0.2, 1.0]; 48 * 40];
        for (y, row) in pixels.chunks_exact(38).enumerate() {
            let i = (y + 4) * 48 + 3;
            image[i..i + 38].copy_from_slice(row);
        }
        image
    };
    let image = place_roi(&rgba);
    let patched = place_roi(&patch);

    let frame = develop_frame();
    let original = DevelopSource {
        key: 1,
        width: 48,
        height: 40,
        rgba: &image,
    };
    let before = gpu.render(&original, &frame, false).unwrap();
    let actual = gpu
        .render_with_heal_patches(
            &original,
            &frame,
            false,
            &[HealPatch {
                origin: [3, 4],
                size: [38, 32],
                rgba: &patch,
            }],
        )
        .unwrap();
    let expected = gpu
        .render(
            &DevelopSource {
                key: 2,
                rgba: &patched,
                ..original
            },
            &frame,
            false,
        )
        .unwrap();
    assert_eq!(actual.rgba8, expected.rgba8);
    assert_ne!(actual.rgba8, before.rgba8);
    assert_eq!(
        gpu.render(&original, &frame, false).unwrap().rgba8,
        before.rgba8
    );
}
