//! SPEC-P04 T-P04-13 — RGB input round-trip.
#![allow(clippy::cast_possible_truncation, clippy::unwrap_used)]

use literaw_color::cat::bradford_xy;
use literaw_color::drt::{DRT_V1, forward};
use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, DISPLAY_P3, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};

use literaw_core::nodes::rgb_input::{RgbEncoding, RgbSource, WGSL, rgb_to_working};

fn output(kind: TargetKind, bits: BitDepth) -> OutputTransform {
    OutputTransform::new(
        OutputTarget {
            kind,
            icc_hash: None,
            bits,
            dither: false,
        },
        None,
    )
    .unwrap()
}

// TC-GOLD-COLOR-005
#[test]
fn embedded_rgb_round_trips_within_delta_e_limit() {
    for kind in [TargetKind::Srgb, TargetKind::DisplayP3] {
        let icc = icc_bytes_for(kind).unwrap();
        let pixels: Vec<_> = [0u8, 1, 16, 32, 64, 96, 120, 128, 192, 224, 254, 255]
            .into_iter()
            .flat_map(|r| [0u8, 16, 64, 128, 254, 255].map(|g| [r, g, r.abs_diff(g)]))
            .chain((0..=255).map(|v| [v; 3]))
            .map(|px| px.map(|v| f32::from(v) / 255.0))
            .collect();
        let source = RgbSource::from_metadata(Some(&icc), Some([9, 1]));
        let working = rgb_to_working(&pixels, source).unwrap();
        let target = output(kind, BitDepth::U8);
        let primaries = if kind == TargetKind::Srgb {
            SRGB
        } else {
            DISPLAY_P3
        };
        let to_xyz = mat_mul(
            &bradford_xy(primaries.white, D50_XY).unwrap(),
            &primaries.rgb_to_xyz().unwrap(),
        );
        let lab = |encoded: [f32; 3]| {
            let linear = encoded.map(|v| Transfer::Srgb.decode(f64::from(v)));
            xyz_to_lab(mat_vec(&to_xyz, linear), D50_XY.to_xyz().unwrap())
        };
        let mut max = 0.0f64;
        for (original, work) in pixels.into_iter().zip(working) {
            let exported = target
                .quantize(target.encode(work), 0, 0)
                .map(|v| v / 255.0);
            let de = delta_e_2000(lab(original), lab(exported));
            assert!(
                de <= 0.5,
                "{kind:?}: {original:?} -> {exported:?}, ΔE00 {de}"
            );
            max = max.max(de);
        }
        eprintln!("{kind:?}: ΔE00 max {max:.6}");
    }
}

#[test]
fn rgb_shader_validates() {
    let module = naga::front::wgsl::parse_str(WGSL).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
fn cicp_display_p3_matches_embedded_profile() {
    let pixel = [[0.80, 0.22, 0.18]];
    let icc = icc_bytes_for(TargetKind::DisplayP3).unwrap();
    let embedded = rgb_to_working(&pixel, RgbSource::Icc(&icc)).unwrap()[0];
    let cicp = rgb_to_working(&pixel, RgbSource::from_metadata(None, Some([12, 13]))).unwrap()[0];
    let fallback = rgb_to_working(&pixel, RgbSource::from_metadata(None, None)).unwrap()[0];
    for i in 0..3 {
        assert!((embedded[i] - cicp[i]).abs() < 0.0001);
    }
    assert!((cicp[0] - fallback[0]).abs() > 0.02);
    assert!(rgb_to_working(&pixel, RgbSource::Icc(b"broken")).is_err());
    assert!(rgb_to_working(&pixel, RgbSource::Cicp([255, 255])).is_err());
}

#[test]
fn clamps_highlights_before_inverting_drt() {
    let input = [[1.0, 0.5, 0.25]];
    let work = rgb_to_working(&input, RgbSource::Standard(RgbEncoding::LinearRec2020)).unwrap();
    let display = forward(work[0], &DRT_V1);
    for (actual, expected) in display.into_iter().zip([DRT_V1.y_max as f32, 0.5, 0.25]) {
        assert!((actual - expected).abs() < 1e-6);
    }
}
