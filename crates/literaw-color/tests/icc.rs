//! SPEC-P04 T-P04-09: ICC LUT bake, cache and embedded export profiles.
#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::sync::Arc;

use literaw_color::ColorError;
use literaw_color::cat::bradford_xy;
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};
use literaw_color::lut::tetra;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{
    ADOBE_RGB, D50_XY, D65_XY, DISPLAY_P3, Mat3, Primaries, REC2020, SRGB, Vec3, Xy, mat_inv,
    mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use moxcms::{
    BarycentricWeightScale, ColorProfile, InterpolationMethod, Layout, LutMultidimensionalType,
    LutStore, LutWarehouse, Matrix3d, RenderingIntent, ToneReprCurve, TransformOptions, Vector3d,
};

const TARGETS: [(TargetKind, Primaries, Transfer); 4] = [
    (TargetKind::Srgb, SRGB, Transfer::Srgb),
    (TargetKind::DisplayP3, DISPLAY_P3, Transfer::DISPLAY_P3),
    (
        TargetKind::AdobeRgbCompatible,
        ADOBE_RGB,
        Transfer::AdobeRgb,
    ),
    (TargetKind::Rec2020, REC2020, Transfer::Rec2020),
];

fn d50_colorants(p: Primaries) -> Mat3 {
    mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &p.rgb_to_xyz().unwrap(),
    )
}

// TC-UNIT-COLOR-023
#[test]
fn embedded_icc_is_valid_with_exact_primaries_trc_and_neutral_names() {
    let names = [
        "LiteRAW sRGB",
        "LiteRAW Display P3",
        "LiteRAW AdobeRGB-compatible (1998)",
        "LiteRAW Rec.2020 (gamma 2.4)",
    ];
    for ((kind, primaries, trc), name) in TARGETS.into_iter().zip(names) {
        let bytes = icc_bytes_for(kind).unwrap();
        assert_eq!(bytes, icc_bytes_for(kind).unwrap(), "deterministic");
        // Header date 2026-01-01 00:00:00, never the current time.
        assert_eq!(bytes[24..36], [0x07, 0xEA, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
        ColorProfile::new_from_slice(&bytes).unwrap();

        let p = lcms2::Profile::new_icc(&bytes).unwrap();
        assert!(p.is_matrix_shaper());
        let text = p
            .info(lcms2::InfoType::Description, lcms2::Locale::none())
            .unwrap();
        assert_eq!(text, name);

        let want = d50_colorants(primaries);
        let columns = [
            lcms2::TagSignature::RedColorantTag,
            lcms2::TagSignature::GreenColorantTag,
            lcms2::TagSignature::BlueColorantTag,
        ];
        for (col, sig) in columns.into_iter().enumerate() {
            let lcms2::Tag::CIEXYZ(got) = p.read_tag(sig) else {
                panic!("{name}: colorant missing");
            };
            for (row, v) in [got.X, got.Y, got.Z].into_iter().enumerate() {
                assert!((v - want[row][col]).abs() <= 1e-4, "{name} {row},{col}");
            }
        }
        for sig in [
            lcms2::TagSignature::RedTRCTag,
            lcms2::TagSignature::GreenTRCTag,
            lcms2::TagSignature::BlueTRCTag,
        ] {
            let lcms2::Tag::ToneCurve(curve) = p.read_tag(sig) else {
                panic!("{name}: TRC missing");
            };
            for i in 0..=1000 {
                let e = f64::from(i) / 1000.0;
                let got = f64::from(curve.eval(e as f32));
                assert!((got - trc.decode(e)).abs() <= 1e-4, "{name} TRC at {e}");
            }
        }
    }
}

#[test]
fn icc_lut_kind_has_no_embedded_bytes() {
    assert!(matches!(
        icc_bytes_for(TargetKind::IccLut),
        Err(ColorError::IccInvalid(_))
    ));
}

/// Synthetic LUT (mBA) wide-gamut monitor: P3 primaries, per-channel gamma 2.2/2.15/2.25.
fn monitor_lut_icc() -> Vec<u8> {
    const N: usize = 17;
    // u1Fixed15 PCS XYZ encoding.
    const PCS: f64 = 65535.0 / 32768.0;
    let to_p3 = mat_inv(&d50_colorants(DISPLAY_P3)).unwrap();
    let mut clut = Vec::with_capacity(N * N * N * 3);
    for i in 0..N * N * N {
        let xyz = [i / (N * N), i / N % N, i % N].map(|k| k as f64 / (N - 1) as f64 * PCS);
        let lin = mat_vec(&to_p3, xyz);
        for (v, gamma) in lin.into_iter().zip([2.2, 2.15, 2.25]) {
            clut.push((v.clamp(0.0, 1.0).powf(1.0 / gamma) * 65535.0).round() as u16);
        }
    }
    let mut grid_points = [0u8; 16];
    grid_points[..3].fill(N as u8);
    let identity = vec![ToneReprCurve::Lut(vec![]); 3];
    let b2a = LutWarehouse::Multidimensional(LutMultidimensionalType {
        num_input_channels: 3,
        num_output_channels: 3,
        grid_points,
        clut: Some(LutStore::Store16(clut)),
        a_curves: identity.clone(),
        b_curves: identity,
        m_curves: vec![],
        matrix: Matrix3d::IDENTITY,
        bias: Vector3d::default(),
    });
    let base = icc_bytes_for(TargetKind::DisplayP3).unwrap();
    let mut p = ColorProfile::new_from_slice(&base).unwrap();
    p.red_trc = None;
    p.green_trc = None;
    p.blue_trc = None;
    p.lut_b_to_a_colorimetric = Some(b2a);
    p.encode().unwrap()
}

/// Linear Rec.2020 colours inside the destination gamut (17³ grid in destination encoding).
fn in_gamut(dst: Primaries, trc: Transfer) -> Vec<f32> {
    let to_2020 = mat_mul(&REC2020.xyz_to_rgb().unwrap(), &dst.rgb_to_xyz().unwrap());
    let mut out = Vec::new();
    for i in 0..17 * 17 * 17 {
        let e: Vec3 = [i % 17, i / 17 % 17, i / 289].map(|k| trc.decode(f64::from(k) / 16.0));
        out.extend(mat_vec(&to_2020, e).map(|v| v.clamp(0.0, 1.0) as f32));
    }
    out
}

fn direct_moxcms(dst_icc: &[u8], input: &[f32]) -> Vec<f32> {
    let base = icc_bytes_for(TargetKind::Rec2020).unwrap();
    let mut src = ColorProfile::new_from_slice(&base).unwrap();
    let linear = Some(ToneReprCurve::Parametric(vec![1.0]));
    src.red_trc.clone_from(&linear);
    src.green_trc.clone_from(&linear);
    src.blue_trc = linear;
    let dst = ColorProfile::new_from_slice(dst_icc).unwrap();
    let opts = TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        allow_use_cicp_transfer: false,
        prefer_fixed_point: false,
        interpolation_method: InterpolationMethod::Tetrahedral,
        barycentric_weight_scale: BarycentricWeightScale::High,
    };
    let mut out = vec![0.0; input.len()];
    src.create_transform_f32(Layout::Rgb, &dst, Layout::Rgb, opts)
        .unwrap()
        .transform(input, &mut out)
        .unwrap();
    out
}

fn direct_lcms2(dst_icc: &[u8], input: &[f32]) -> Vec<f32> {
    let xy = |c: Xy| lcms2::CIExyY {
        x: c.x,
        y: c.y,
        Y: 1.0,
    };
    let line = lcms2::ToneCurve::new(1.0);
    let primaries = lcms2::CIExyYTRIPLE {
        Red: xy(REC2020.r),
        Green: xy(REC2020.g),
        Blue: xy(REC2020.b),
    };
    let src =
        lcms2::Profile::new_rgb(&xy(REC2020.white), &primaries, &[&line, &line, &line]).unwrap();
    let dst = lcms2::Profile::new_icc(dst_icc).unwrap();
    let t = lcms2::Transform::<[f32; 3], [f32; 3]>::new_flags(
        &src,
        lcms2::PixelFormat::RGB_FLT,
        &dst,
        lcms2::PixelFormat::RGB_FLT,
        lcms2::Intent::RelativeColorimetric,
        lcms2::Flags::NO_CACHE | lcms2::Flags::NO_OPTIMIZE,
    )
    .unwrap();
    let px: Vec<[f32; 3]> = input.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let mut out = vec![[0.0; 3]; px.len()];
    t.transform_pixels(&px, &mut out);
    out.concat()
}

/// (mean, max) ΔE00 of two sets of destination-encoded RGB.
fn de00(a: &[f32], b: &[f32], dst: Primaries, decode: &dyn Fn(usize, f64) -> f64) -> (f64, f64) {
    let m = d50_colorants(dst);
    let white = D50_XY.to_xyz().unwrap();
    let lab = |p: &[f32]| {
        let lin = [0, 1, 2].map(|c| decode(c, f64::from(p[c]).clamp(0.0, 1.0)));
        xyz_to_lab(mat_vec(&m, lin), white)
    };
    let de: Vec<f64> = a
        .chunks_exact(3)
        .zip(b.chunks_exact(3))
        .map(|(x, y)| delta_e_2000(lab(x), lab(y)))
        .collect();
    (
        de.iter().sum::<f64>() / de.len() as f64,
        de.iter().copied().fold(0.0, f64::max),
    )
}

/// Returns one line per comparison that misses its gate (REQ-P04-13, AC-P04-06).
/// `gate_lcms` is off for the mBA profile: open item of CHG-0040, reported only.
fn check_lut(
    name: &str,
    icc: &[u8],
    dst: Primaries,
    trc: Transfer,
    decode: &dyn Fn(usize, f64) -> f64,
    gate_lcms: bool,
) -> Vec<String> {
    let input = in_gamut(dst, trc);
    let mox = direct_moxcms(icc, &input);
    let lcms = direct_lcms2(icc, &input);
    let lut = IccTransformCache::default().get_or_bake(icc).unwrap();
    let got: Vec<f32> = input
        .chunks_exact(3)
        .flat_map(|p| {
            let e = [0, 1, 2].map(|c| Transfer::Srgb.encode(f64::from(p[c])) as f32);
            tetra(&lut, e)
        })
        .collect();
    let mut failed = Vec::new();
    // golden-manifest TC-GOLD-COLOR-004: LUT vs moxcms, moxcms vs lcms2.
    for (a, b, label, max_gate) in [
        (&got, &mox, "lut/moxcms", Some(0.65)),
        (&mox, &lcms, "moxcms/lcms2", gate_lcms.then_some(0.5)),
    ] {
        let (mean, max) = de00(a, b, dst, decode);
        let line = format!("{name} {label}: mean {mean:.4} max {max:.4}");
        println!("{line}");
        if max_gate.is_some_and(|gate| mean > 0.1 || max > gate) {
            failed.push(line);
        }
    }
    failed
}

// TC-GOLD-COLOR-004
#[test]
fn baked_lut_matches_direct_transform() {
    let mut failed = Vec::new();
    for (kind, primaries, trc) in TARGETS {
        let icc = icc_bytes_for(kind).unwrap();
        let name = format!("{kind:?}");
        let decode = |_, v| trc.decode(v);
        failed.extend(check_lut(&name, &icc, primaries, trc, &decode, true));
    }
    failed.extend(check_lut(
        "monitor mBA",
        &monitor_lut_icc(),
        DISPLAY_P3,
        Transfer::DISPLAY_P3,
        &|c, v| v.powf([2.2, 2.15, 2.25][c]),
        false,
    ));
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Lattice nodes are the direct transform itself: any LUT error is interpolation.
#[test]
fn lattice_nodes_equal_direct_transform() {
    let icc = icc_bytes_for(TargetKind::Rec2020).unwrap();
    let lut = IccTransformCache::default().get_or_bake(&icc).unwrap();
    let node = |i: usize| Transfer::Srgb.decode(i as f64 / 64.0) as f32;
    let input: Vec<f32> = (0..65 * 65 * 65)
        .flat_map(|i| [node(i % 65), node(i / 65 % 65), node(i / 4225)])
        .collect();
    let direct = direct_moxcms(&icc, &input);
    for (got, want) in lut.data.iter().flatten().zip(&direct) {
        // Compared in linear light: the parsed source has s15Fixed16 colorants, and the
        // γ2.4 toe magnifies that rounding near black.
        let lin = |v: f32| Transfer::Rec2020.decode(f64::from(v));
        assert!((lin(*got) - lin(*want)).abs() < 1e-4, "{got} {want}");
    }
}

#[test]
fn cache_hits_and_evicts_least_recently_used() {
    let cache = IccTransformCache::default();
    let base = icc_bytes_for(TargetKind::Srgb).unwrap();
    // Creation-date byte: distinct hash, same profile.
    let variant = |i: u8| {
        let mut b = base.clone();
        b[35] = i;
        b
    };
    let get = |i: u8| cache.get_or_bake(&variant(i)).unwrap();
    let first = get(0);
    assert_eq!(first.size, 65);
    assert_eq!(first.data.len(), 65 * 65 * 65);
    let second = get(1);
    for i in 2..8 {
        get(i);
    }
    assert!(Arc::ptr_eq(&first, &get(0)));
    get(8); // evicts variant 1
    assert!(Arc::ptr_eq(&first, &get(0)));
    assert!(!Arc::ptr_eq(&second, &get(1)));
}

#[test]
fn bad_input_is_an_error() {
    let cache = IccTransformCache::default();
    let srgb = icc_bytes_for(TargetKind::Srgb).unwrap();
    for bytes in [&b"not an icc"[..], &srgb[..100]] {
        assert!(matches!(
            cache.get_or_bake(bytes),
            Err(ColorError::IccInvalid(_))
        ));
    }
}
