//! SPEC-L03 — Grain acceptance through the N16 and N17 references.
#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

use std::f64::consts::TAU;
use std::sync::Arc;

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::Roi;
use literaw_core::nodes::effects::cpu_ref::{EffectsFrame, apply};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::nodes::output_sharpen::{ExportResample, apply_export_resize};
use literaw_core::params::{Effects, Grain};
use literaw_core::pyramid::{LinearImage, downsample2x};

pub(crate) const VIEW: (u32, u32) = (8256, 5504);
pub(crate) const SAMPLE: Roi = Roi {
    x: 3072,
    y: 2048,
    w: 1024,
    h: 1024,
};
const BLOCK: usize = 32;

fn render_grain(area: Roi, level: u8, resize_scale: f64) -> LinearImage {
    let w = area.w >> level;
    let h = area.h >> level;
    let gray = perceptual_luma_inv(&DRT_V1, 0.5);
    let input: Arc<[f32]> = vec![gray; (w * h * 3) as usize].into();
    let effects = Effects {
        grain: Grain {
            amount: 60,
            size: 40,
            roughness: 60,
            seed: 0,
        },
        ..Effects::default()
    };
    let frame = EffectsFrame {
        roi: Roi {
            x: area.x >> level,
            y: area.y >> level,
            w,
            h,
        },
        level,
        source_size: VIEW,
        view_size: VIEW,
        resize_scale,
        source_fast_hash: "b3:0123456789abcdef0123456789abcdef",
        source_to_view: &Some,
    };
    let output = apply(&input, &effects, &frame, None).unwrap();
    LinearImage {
        w,
        h,
        data: output
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect(),
    }
}

// TC-GOLD-FX-002
#[test]
fn preview_averages_grain_in_linear_light() {
    let mut reference = render_grain(SAMPLE, 0, 1.0);
    for level in [1, 2] {
        reference = downsample2x(&reference);
        let preview = render_grain(SAMPLE, level, 1.0);
        let max_error = reference
            .data
            .iter()
            .zip(&preview.data)
            .map(|(reference, preview)| (reference[0] - preview[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_error <= 2.0e-7,
            "L{level}: max linear error {max_error}"
        );
    }
}

fn identity_map(image: &LinearImage) -> GeomMap {
    let size = (image.w, image.h);
    GeomMap {
        src_size: size,
        out_size: size,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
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

/// Ψ after resampling, excluding the Lanczos support at the boundary of the sampled region.
fn interior_luma(image: &LinearImage) -> Vec<f64> {
    let w = image.w as usize;
    image
        .data
        .chunks_exact(w)
        .skip(8)
        .take(image.h as usize - 16)
        .flat_map(|row| &row[8..w - 8])
        .map(|&[r, g, b, _]| f64::from(perceptual_luma(&DRT_V1, [r, g, b])))
        .collect()
}

fn stddev(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

/// Accumulate Hann-windowed horizontal and vertical periodograms. Sum energy in
/// (0, 1/8], (1/8, 1/4] and (1/4, 1/2] cycles per output pixel.
fn spectrum(image: &[f64], width: usize) -> [f64; 3] {
    let bases: [[(f64, f64); BLOCK]; BLOCK / 2] = std::array::from_fn(|k| {
        std::array::from_fn(|i| {
            let phase = TAU * i as f64 / BLOCK as f64;
            let window = 0.5 * (1.0 - phase.cos());
            let (sin, cos) = (phase * (k + 1) as f64).sin_cos();
            (window * cos, window * sin)
        })
    });
    let mut energy = [0.0; 3];
    let height = image.len() / width;
    for (lines, len, line_step, step) in [(height, width, width, 1), (width, height, 1, width)] {
        for line in 0..lines {
            for start in (0..=len - BLOCK).step_by(BLOCK / 2) {
                let first = line * line_step + start * step;
                let samples: [f64; BLOCK] = std::array::from_fn(|i| image[first + i * step]);
                let mean = samples.iter().sum::<f64>() / BLOCK as f64;
                for (k, basis) in bases.iter().enumerate() {
                    let (mut real, mut imag) = (0.0, 0.0);
                    for (&sample, &(cos, sin)) in samples.iter().zip(basis) {
                        real += (sample - mean) * cos;
                        imag += (sample - mean) * sin;
                    }
                    let band = usize::from(k >= BLOCK / 8) + usize::from(k >= BLOCK / 4);
                    energy[band] += real * real + imag * imag;
                }
            }
        }
    }
    energy
}

// TC-GOLD-FX-002
#[test]
fn preview_and_half_export_keep_l0_grain_statistics() {
    check_grain_statistics(SAMPLE, render_grain);
}

// TC-GOLD-FX-002
#[test]
#[ignore = "full 45 MP fixture for CHG-0101; run explicitly"]
fn full_frame_preview_and_half_export_keep_l0_grain_statistics() {
    check_grain_statistics(
        Roi {
            x: 0,
            y: 0,
            w: VIEW.0,
            h: VIEW.1,
        },
        render_grain,
    );
}

pub(crate) fn check_grain_statistics(area: Roi, render: impl Fn(Roi, u8, f64) -> LinearImage) {
    let area_half = downsample2x(&render(area, 0, 1.0));
    let area_quarter = downsample2x(&area_half);
    let preview = render(area, 2, 1.0);
    let preview = warp_cpu(&identity_map(&preview), &preview, WarpFilter::Bilinear).image;
    let half = render(area, 0, 0.5);
    let (map, filter) = apply_export_resize(&identity_map(&half), (area.w / 2, area.h / 2));
    assert_eq!(filter, ExportResample::Lanczos3);
    let half = warp_cpu(&map, &half, WarpFilter::Lanczos3).image;

    let preview_luma = interior_luma(&preview);
    let ref_luma = interior_luma(&area_quarter);
    let preview_sigma = stddev(&preview_luma);
    let ref_preview_sigma = stddev(&ref_luma);
    let half_sigma = stddev(&interior_luma(&half));
    let ref_half_sigma = stddev(&interior_luma(&area_half));
    let width = preview.w as usize - 16;
    let actual_spectrum = spectrum(&preview_luma, width);
    let ref_spectrum = spectrum(&ref_luma, width);
    let db =
        std::array::from_fn::<_, 3, _>(|i| 10.0 * (actual_spectrum[i] / ref_spectrum[i]).log10());

    let preview_error = preview_sigma / ref_preview_sigma - 1.0;
    let half_error = half_sigma / ref_half_sigma - 1.0;
    eprintln!(
        "L2 preview σ {preview_sigma:.6} (L0 area {ref_preview_sigma:.6}, {:+.2}%), 50% export σ {half_sigma:.6} (L0 area {ref_half_sigma:.6}, {:+.2}%), preview band error {db:+.2?} dB",
        100.0 * preview_error,
        100.0 * half_error,
    );
    assert!(
        preview_error.abs() <= 0.10
            && half_error.abs() <= 0.10
            && db.iter().all(|v| v.abs() <= 1.5),
        "AC-L03-04 requires ±10% σ and at most 1.5 dB deviation per preview band"
    );
}

mod vignette {
    use super::{
        Arc, DRT_V1, Effects, EffectsFrame, GeomMap, LinearImage, Roi, WarpFilter, apply,
        perceptual_luma_inv, warp_cpu,
    };
    use literaw_core::compare::SourceFrame;
    use literaw_core::nodes::effects::coords::ViewCoordMap;
    use literaw_core::optics::interp::s_auto;
    use literaw_core::optics::models::radius_norm;
    use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
    use literaw_core::params::{EffVignette, Geometry};

    const SOURCE: (u32, u32) = (320, 240);

    fn geometry(crop_x: f32, k1: f64) -> GeomMap {
        let mut geometry = Geometry::default();
        geometry.crop.x = crop_x;
        geometry.crop.y = 0.23;
        geometry.crop.w = 0.6;
        geometry.crop.h = 0.5;
        geometry.crop.angle = 7.0;
        let (w, h) = (f64::from(SOURCE.0), f64::from(SOURCE.1));
        let (r_norm_px, r_norm_vig_px) = radius_norm(w, h, 1.5, 1.5, 1.5);
        let distortion = DistortionModel::Poly3 { k1 };
        let lens = LensResolved {
            s_auto: s_auto(&distortion, 1.0, w, h, r_norm_px),
            distortion,
            tca: TcaModel::None,
            vignette: None,
            r_norm_px,
            r_norm_vig_px,
            s_dist: 1.0,
            v_vig: 0.0,
        };
        let source = SourceFrame {
            size: SOURCE,
            exif: 1,
            focal_35mm: None,
        };
        GeomMap::of_image(&geometry, &source, Some(lens))
    }

    fn render(map: &GeomMap, gray: f32, roundness: i16, highlights: i16) -> LinearImage {
        let coords = ViewCoordMap::new(map);
        let input: Arc<[f32]> = vec![gray; (SOURCE.0 * SOURCE.1 * 3) as usize].into();
        let frame = EffectsFrame {
            roi: Roi {
                x: 0,
                y: 0,
                w: SOURCE.0,
                h: SOURCE.1,
            },
            level: 0,
            source_size: SOURCE,
            view_size: map.out_size,
            resize_scale: 1.0,
            source_fast_hash: "",
            source_to_view: &|s| coords.source_to_view(s),
        };
        let effects = Effects {
            vignette: EffVignette {
                amount: -60,
                midpoint: 0,
                feather: 50,
                roundness,
                highlights,
            },
            ..Effects::default()
        };
        let output = apply(&input, &effects, &frame, None).unwrap();
        let source = LinearImage {
            w: SOURCE.0,
            h: SOURCE.1,
            data: output
                .pixels
                .as_chunks::<3>()
                .0
                .iter()
                .map(|&[r, g, b]| [r, g, b, 1.0])
                .collect(),
        };
        warp_cpu(map, &source, WarpFilter::Bilinear).image
    }

    fn gain(image: &LinearImage, x: u32, y: u32, gray: f32) -> f32 {
        image.data[(y * image.w + x) as usize][0] / gray
    }

    // TC-GOLD-FX-001
    #[test]
    fn vignette_follows_the_crop_through_rotation_and_distortion() {
        let gray = perceptual_luma_inv(&DRT_V1, 0.4);
        let mut source_centers = Vec::new();
        for (crop_x, k1) in [(0.12, 0.08), (0.22, 0.08), (0.12, -0.08)] {
            let map = geometry(crop_x, k1);
            let center = [
                f64::from(map.out_size.0) / 2.0,
                f64::from(map.out_size.1) / 2.0,
            ];
            let source_center = map.view_to_source(center).unwrap();
            source_centers.push(source_center);
            let grid_center = ViewCoordMap::new(&map)
                .source_to_view(source_center)
                .unwrap();
            let error = (grid_center[0] - center[0]).hypot(grid_center[1] - center[1]);
            assert!(error <= 0.5, "crop center error {error} px");

            let circular = render(&map, gray, 100, 0);
            let (x, y) = (circular.w / 2, circular.h / 2);
            assert!((gain(&circular, x, y, gray) - 1.0).abs() < 0.001);
            let edge = 2.0_f32.powf(-1.2);
            for (x, y) in [
                (0, 0),
                (0, circular.h - 1),
                (circular.w - 1, 0),
                (circular.w - 1, circular.h - 1),
            ] {
                assert!((gain(&circular, x, y, gray) / edge - 1.0).abs() < 0.01);
            }
            for (a, b) in [((x + 55, y), (x, y + 55)), ((x - 56, y), (x, y - 56))] {
                assert!(
                    (gain(&circular, a.0, a.1, gray) - gain(&circular, b.0, b.1, gray)).abs()
                        < 0.01
                );
            }

            let rounded_rect = render(&map, gray, -100, 0);
            let gain_axis = gain(&rounded_rect, x + 72, y, gray);
            let gain_diagonal = gain(&rounded_rect, x + 72, y + 44, gray);
            assert!(gain_axis < 0.75 && (gain_axis - gain_diagonal).abs() < 0.09);
        }
        for changed in &source_centers[1..] {
            assert!(
                (changed[0] - source_centers[0][0]).hypot(changed[1] - source_centers[0][1]) > 0.5
            );
        }
    }

    // TC-GOLD-FX-001
    #[test]
    fn vignette_preserves_scene_referred_highlights() {
        let map = geometry(0.12, 0.08);
        let hdr = 2.0 * perceptual_luma_inv(&DRT_V1, 1.0);
        let unprotected = render(&map, hdr, 0, 0);
        let protected = render(&map, hdr, 0, 100);
        assert!(gain(&unprotected, 0, 0, hdr) < 0.5);
        let max_error = protected
            .data
            .iter()
            .map(|pixel| (pixel[0] / hdr - 1.0).abs())
            .fold(0.0_f32, f32::max);
        eprintln!("TC-GOLD-FX-001: HDR max gain error {max_error:.2e}");
        assert!(max_error <= 0.01);
    }
}
