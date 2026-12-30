#![allow(clippy::unwrap_used)]

use literaw_color::oklab::OklabWork;
use literaw_core::mask::{
    coord::{CoordMap, RenderRegion},
    stroke::{CpuStrokes, StrokeRasterizer},
    stroke_codec::{QPoint, encode_quantized},
};
use literaw_core::nodes::retouch::manual::{DnbManualParams, DnbSign, DnbStroke, apply_manual};

use literaw_core::params::mask::{PressureMap, Stroke};

struct Frame([u16; 2]);

impl CoordMap for Frame {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
        let scale = 2f32.powi(i32::from(level));
        [0, 1].map(|i| px[i] * scale / f32::from(self.0[i]))
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.0.map(u32::from)
    }
}

fn centered_stroke(flow_pct: f32) -> DnbStroke {
    DnbStroke {
        sign: DnbSign::Dodge,
        flow_pct,
        radius: 0.2,
        feather: 80,
        pts: encode_quantized(
            &[QPoint {
                x: 32768,
                y: 32768,
                p: 255,
            }],
            false,
        )
        .unwrap(),
    }
}

fn lightness(work: &OklabWork, pixel: [f32; 3]) -> f64 {
    work.from_work(pixel.map(f64::from))[0]
}

// TC-GOLD-DB-002
#[test]
fn overlapping_dodge_strokes_are_smooth_and_preserve_pixels_outside_skin() {
    let work = OklabWork::new().unwrap();
    let frame = Frame([256, 192]);
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: 256,
        h: 192,
    };
    let width = region.w as usize;
    let len = width * region.h as usize;
    let source = [0.28, 0.19, 0.13];
    let mut pixels = vec![source; len];
    // The mask has a soft edge within the brush footprint, then falls to zero.
    let alpha: Vec<_> = (0..len)
        .map(|i| f32::from(u8::try_from((i % width).saturating_sub(112).min(16)).unwrap()) / 16.0)
        .collect();
    let pts = encode_quantized(
        &[
            QPoint {
                x: 17408,
                y: 32768,
                p: 64,
            },
            QPoint {
                x: 48128,
                y: 32768,
                p: 255,
            },
        ],
        true,
    )
    .unwrap();
    let params = DnbManualParams {
        skin_only: true,
        strokes: vec![
            DnbStroke {
                pts: pts.clone(),
                ..centered_stroke(2.0)
            };
            20
        ],
    };
    let brush = Stroke {
        r: 0.2,
        feather: 0.8,
        flow: 0.02,
        density: 1.0,
        erase: false,
        auto_mask: false,
        pressure: PressureMap::None,
        pts,
    };
    let footprint = CpuStrokes::default()
        .rasterize(&[brush], region, &frame, None)
        .unwrap();

    apply_manual(
        &work,
        &mut pixels,
        &vec![0.5; len],
        Some(&alpha),
        &params,
        region,
        &frame,
    )
    .unwrap();

    let before = lightness(&work, source);
    let deltas: Vec<_> = pixels
        .iter()
        .map(|&p| lightness(&work, p) - before)
        .collect();
    let peak = deltas.iter().copied().fold(0.0_f64, f64::max);
    assert!(peak > 0.005, "peak {peak}");
    for ((&d, &coverage), &mask) in deltas.iter().zip(&footprint).zip(&alpha) {
        let expected = 20.0 * 0.1 * 0.02 * f64::from(coverage) / 65535.0 * f64::from(mask);
        assert!(
            (d - expected).abs() < 1e-6,
            "delta {d}, expected {expected}"
        );
    }
    assert!(deltas.iter().all(|d| (0.0..=0.15).contains(d)));
    let max_step = deltas.iter().enumerate().fold(0.0_f64, |step, (i, &d)| {
        let horizontal = if i % width == 0 {
            0.0
        } else {
            (d - deltas[i - 1]).abs()
        };
        let vertical = if i < width {
            0.0
        } else {
            (d - deltas[i - width]).abs()
        };
        step.max(horizontal).max(vertical)
    });
    assert!(max_step <= 0.005, "adjacent step {max_step}");
    for (&pixel, &alpha) in pixels.iter().zip(&alpha) {
        if alpha == 0.0 {
            assert_eq!(pixel.map(f32::to_bits), source.map(f32::to_bits));
        }
    }
    println!("20 strokes: peak ΔL = {peak:.8}, max adjacent step = {max_step:.8}");
}

// TC-GOLD-DB-002
#[test]
fn signed_sum_clips_once_before_tone_and_skin_weights() {
    let work = OklabWork::new().unwrap();
    let frame = Frame([256, 192]);
    let region = RenderRegion {
        level: 1,
        x: 63,
        y: 47,
        w: 2,
        h: 1,
    };
    let source = [0.28, 0.19, 0.13];
    let input = [source; 2];
    let before = lightness(&work, source);
    let dodge = centered_stroke(10.0);
    let burn = DnbStroke {
        sign: DnbSign::Burn,
        ..dodge.clone()
    };
    let mut params = DnbManualParams {
        skin_only: false,
        strokes: vec![dodge; 200],
    };

    let mut pixels = input;
    apply_manual(
        &work,
        &mut pixels,
        &[0.5, 1.0],
        None,
        &params,
        region,
        &frame,
    )
    .unwrap();
    assert!((lightness(&work, pixels[0]) - before - 0.15).abs() < 1e-6);
    assert_eq!(pixels[1].map(f32::to_bits), source.map(f32::to_bits));

    params.skin_only = true;
    pixels = input;
    apply_manual(&work, &mut pixels, &[0.5; 2], None, &params, region, &frame).unwrap();
    assert_eq!(
        pixels.map(|p| p.map(f32::to_bits)),
        input.map(|p| p.map(f32::to_bits))
    );

    params.strokes.extend(vec![burn.clone(); 100]);
    apply_manual(
        &work,
        &mut pixels,
        &[0.5, 0.06],
        Some(&[0.5, 1.0]),
        &params,
        region,
        &frame,
    )
    .unwrap();
    let net = 100.0 * 0.1 * 0.1 * (0.1_f64 * 65535.0).round() / 65535.0;
    assert!((lightness(&work, pixels[0]) - before - net * 0.5).abs() < 1e-6);
    assert!((lightness(&work, pixels[1]) - before - net * 0.5).abs() < 1e-6);

    params.strokes = vec![burn; 200];
    pixels = input;
    apply_manual(
        &work,
        &mut pixels,
        &[0.5; 2],
        Some(&[1.0; 2]),
        &params,
        region,
        &frame,
    )
    .unwrap();
    assert!((lightness(&work, pixels[0]) - before + 0.15).abs() < 1e-6);
}
