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

const VIEW: (u32, u32) = (8256, 5504);
const SIDE: u32 = 1024;
const BLOCK: usize = 32;

fn render_grain(level: u8, resize_scale: f64) -> LinearImage {
    let w = SIDE >> level;
    let gray = perceptual_luma_inv(&DRT_V1, 0.5);
    let input: Arc<[f32]> = vec![gray; (w * w * 3) as usize].into();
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
            x: 3072 >> level,
            y: 2048 >> level,
            w,
            h: w,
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
        h: w,
        data: output
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect(),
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
    for line in 0..width {
        for start in (0..=width - BLOCK).step_by(BLOCK / 2) {
            for (first, step) in [(line * width + start, 1), (start * width + line, width)] {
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
    let full = render_grain(0, 1.0);
    let area_half = downsample2x(&full);
    let area_quarter = downsample2x(&area_half);
    let preview = render_grain(2, 1.0);
    let preview = warp_cpu(&identity_map(&preview), &preview, WarpFilter::Bilinear).image;
    let half = render_grain(0, 0.5);
    let (map, filter) = apply_export_resize(&identity_map(&half), (SIDE / 2, SIDE / 2));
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
        "L2 preview σ {preview_sigma:.6} (L0 area {ref_preview_sigma:.6}, {:+.2}%),          50% export σ {half_sigma:.6} (L0 area {ref_half_sigma:.6}, {:+.2}%),          preview band error {db:+.2?} dB",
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
