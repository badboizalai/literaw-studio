//! SPEC-P04 T-P04-10 — N18 CPU: layout uniform, dither, lượng tử hóa, đường ICC, stress, key.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]
use std::mem::{offset_of, size_of};
use std::sync::Arc;

use literaw_color::cat::bradford_xy;
use literaw_color::drt::{DRT_V1, forward, inverse};
use literaw_color::gamut::GamutMap;
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};
use literaw_color::measure::{image_stats, xyz_to_lab};
use literaw_color::primaries::{
    ADOBE_RGB, D50_XY, D65_XY, DISPLAY_P3, Primaries, REC2020, SRGB, mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use literaw_core::graph::cache::{CacheEntry, CachePayload, Quality, Roi};
use literaw_core::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::output::{
    BitDepth, OutputNode, OutputParamsGpu as P, OutputTarget, OutputTransform,
};
use literaw_core::params::DevelopParams;
use tokio_util::sync::CancellationToken;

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

fn target(kind: TargetKind, bits: BitDepth, dither: bool) -> OutputTarget {
    OutputTarget {
        kind,
        icc_hash: None,
        bits,
        dither,
    }
}

fn transform(kind: TargetKind, bits: BitDepth, dither: bool) -> Arc<OutputTransform> {
    Arc::new(OutputTransform::new(target(kind, bits, dither), None).unwrap())
}

fn run(
    t: &Arc<OutputTransform>,
    px: &[[f32; 3]],
    roi: Roi,
    cancel: bool,
) -> Result<CachePayload, ExecError> {
    let entry = CacheEntry::new(
        CachePayload::Cpu(Arc::from(px.as_flattened())),
        0,
        NodeId("N17"),
        0,
        String::new(),
    );
    let token = CancellationToken::new();
    if cancel {
        token.cancel();
    }
    let input = NodeInput {
        inputs: &[Arc::new(entry)],
        roi,
        level: 0,
        quality: Quality::Export,
        cancel: &token,
    };
    let out = OutputNode(Arc::clone(t)).run_cpu(&DevelopParams::default(), input)?;
    Ok(out.payload)
}

fn codes(t: &Arc<OutputTransform>, px: &[[f32; 3]], roi: Roi) -> Vec<u16> {
    match run(t, px, roi, false).unwrap() {
        CachePayload::CpuU16(d) => d.to_vec(),
        _ => unreachable!("8/16-bit trả u16"),
    }
}

const FULL: Roi = Roi {
    x: 0,
    y: 0,
    w: 256,
    h: 256,
};

/// Ramp xám 16-bit sau DRT, 256 × 256; `eotf` giải mã mức ramp về tuyến tính.
fn grey_ramp(eotf: impl Fn(f64) -> f64) -> Vec<[f32; 3]> {
    (0..=u16::MAX)
        .map(|i| inverse([eotf(f64::from(i) / 65535.0) as f32; 3], &DRT_V1))
        .collect()
}

// Contract color_uniforms.wgsl: OutputParams = 288 B, offset khớp naga reflect từ output.wgsl
#[test]
fn uniform_layout_matches_naga() {
    let wgsl = include_str!("../../literaw-gpu/shaders/color/output.wgsl");
    let decl = wgsl
        .split_once("@group")
        .map(|(decl, _)| decl)
        .expect("struct đứng trước binding");
    let module = naga::front::wgsl::parse_str(decl).unwrap();
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { members, span } => Some((members, *span)),
            _ => None,
        })
        .unwrap();
    assert_eq!((size_of::<P>(), span), (288, 288));
    let got: Vec<_> = members
        .iter()
        .map(|m| (m.name.as_deref().unwrap(), m.offset as usize))
        .collect();
    let pad = offset_of!(P, pad);
    let want = [
        ("work_to_target", offset_of!(P, work_to_target)),
        ("work_to_lms", offset_of!(P, work_to_lms)),
        ("lms_to_work", offset_of!(P, lms_to_work)),
        ("oklab_m2", offset_of!(P, oklab_m2)),
        ("oklab_m2_inv", offset_of!(P, oklab_m2_inv)),
        ("transfer", offset_of!(P, transfer)),
        ("gamma", offset_of!(P, gamma)),
        ("knee", offset_of!(P, knee)),
        ("search_iters", offset_of!(P, search_iters)),
        ("out_bits", offset_of!(P, out_bits)),
        ("dither", offset_of!(P, dither)),
        ("lut_size", offset_of!(P, lut_size)),
        ("roi_origin_x", offset_of!(P, roi_origin_x)),
        ("roi_origin_y", offset_of!(P, roi_origin_y)),
        ("_pad0", pad),
        ("_pad1", pad + 4),
        ("_pad2", pad + 8),
    ];
    assert_eq!(got, want);
}

// TC-UNIT-COLOR-021 (AC-P04-07): đủ 256 mức, lệch < 1 LSB, hai lần chạy cùng bit
#[test]
fn dithered_grey_ramp_has_no_histogram_holes() {
    for (kind, _, transfer) in TARGETS {
        let t = transform(kind, BitDepth::U8, true);
        // Gamma thuần dốc vô hạn tại 0: bước tuyến tính 1/65535 đã nhảy 1,6 (AdobeRGB) và 2,5
        // (Rec.2020) mức 8-bit, nên hai đích này dùng ramp 16-bit đều trong miền mã hóa.
        let px = match kind {
            TargetKind::Srgb | TargetKind::DisplayP3 => grey_ramp(|v| v),
            _ => grey_ramp(|v| transfer.decode(v)),
        };
        let out = codes(&t, &px, FULL);
        let mut histogram = [0u32; 256];
        for (q, x) in out.chunks_exact(3).zip(&px) {
            let e = t.encode(*x);
            for c in 0..3 {
                histogram[usize::from(q[c])] += 1;
                assert!(
                    (f32::from(q[c]) - e[c] * 255.0).abs() < 1.0,
                    "{kind:?} {x:?}"
                );
            }
        }
        let hole = histogram.iter().position(|&n| n == 0);
        assert_eq!(hole, None, "{kind:?}: mức trống");
        assert_eq!(out, codes(&t, &px, FULL));
    }
}

// TC-UNIT-COLOR-021: dither theo toạ độ toàn ảnh, ghép tile cho đúng bit của cả khung
#[test]
fn dithered_tiles_equal_full_frame() {
    let t = transform(TargetKind::Srgb, BitDepth::U8, true);
    let px = grey_ramp(|v| v);
    let full = codes(&t, &px, FULL);
    // Mép tile không trùng bội của 64.
    for (x, w) in [(0, 100), (100, 156)] {
        for (y, h) in [(0, 37), (37, 219)] {
            let rows = (y..y + h).map(|r| (r * 256 + x) as usize);
            let tile: Vec<_> = rows
                .clone()
                .flat_map(|i| px[i..i + w as usize].to_vec())
                .collect();
            let want: Vec<_> = rows
                .flat_map(|i| full[i * 3..(i + w as usize) * 3].to_vec())
                .collect();
            assert_eq!(codes(&t, &tile, Roi { x, y, w, h }), want, "{x},{y}");
        }
    }
}

// REQ-P04-12: 8-bit không dither và 16-bit làm tròn gần nhất, F32 giữ nguyên; xám giữa = 119 (P05)
#[test]
fn quantization_rounds_and_float_passes_through() {
    let one = Roi {
        x: 5,
        y: 9,
        w: 1,
        h: 1,
    };
    for x in [[0.1845; 3], [0.7, 0.2, 0.05], [0.0; 3], [8.0; 3]] {
        let t = transform(TargetKind::Srgb, BitDepth::F32, true);
        let e = t.encode(x);
        let CachePayload::Cpu(f) = run(&t, &[x], one, false).unwrap() else {
            panic!("F32 trả f32");
        };
        assert_eq!(f[..], e);
        for (bits, max) in [(BitDepth::U8, 255.0), (BitDepth::U16, 65535.0f32)] {
            let t = transform(TargetKind::Srgb, bits, false);
            let got = codes(&t, &[x], one);
            assert_eq!(got, e.map(|v| (v * max).round() as u16));
        }
    }
    let grey = transform(TargetKind::Srgb, BitDepth::U8, false);
    assert_eq!(codes(&grey, &[[0.1845; 3]], one), [119; 3]);
}

// AC-P04-06: đường giải tích và đường LUT ICC của cùng đích, trên màu mà knee của cả hai không đụng
// tới (màu sát biên gamut: CHG-0041)
#[test]
fn analytic_and_icc_paths_agree_below_the_knee() {
    let cache = IccTransformCache::default();
    let wide = GamutMap::new(REC2020).unwrap();
    for (kind, primaries, transfer) in TARGETS {
        let direct = transform(kind, BitDepth::F32, false);
        let lut = cache.get_or_bake(&icc_bytes_for(kind).unwrap()).unwrap();
        let icc_target = target(TargetKind::IccLut, BitDepth::F32, false);
        let icc = OutputTransform::new(icc_target, Some(lut)).unwrap();
        let narrow = GamutMap::new(primaries).unwrap();
        let to_target = mat_mul(
            &primaries.xyz_to_rgb().unwrap(),
            &REC2020.rgb_to_xyz().unwrap(),
        );
        let to_xyz = mat_mul(
            &bradford_xy(D65_XY, D50_XY).unwrap(),
            &primaries.rgb_to_xyz().unwrap(),
        );
        let white = D50_XY.to_xyz().unwrap();
        let lab = |e: [f32; 3]| {
            let lin = e.map(|v| transfer.decode(f64::from(v)));
            xyz_to_lab(mat_vec(&to_xyz, lin), white)
        };
        let same = |a: [f32; 3], b: [f64; 3]| (0..3).all(|c| (f64::from(a[c]) - b[c]).abs() < 1e-6);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for i in 0..17 * 17 * 17 {
            let v = |k: i32| Transfer::Srgb.decode(f64::from(k) / 16.0) as f32;
            let x = inverse([v(i % 17), v(i / 17 % 17), v(i / 289)], &DRT_V1);
            let y = forward(x, &DRT_V1);
            let linear = mat_vec(&to_target, y.map(f64::from));
            if same(narrow.map(y), linear) && same(wide.map(y), y.map(f64::from)) {
                a.push(lab(direct.encode(x)));
                b.push(lab(icc.encode(x)));
            }
        }
        let s = image_stats(&a, &b, None);
        println!("{kind:?}: {s:?}");
        assert!(s.count > 500 && s.mean <= 0.1 && s.max <= 0.65, "{kind:?}");
    }
}

// TC-INT-PIPE-019 (N18 CPU), REQ-P04-19: đầu ra hữu hạn trong [0, 1]
#[test]
fn stress_inputs_stay_in_range() {
    let v = [0.0, -1e-3, -1.0, 1e-40, 1.0, 65536.0];
    for (kind, _, _) in TARGETS {
        let t = transform(kind, BitDepth::F32, false);
        for r in v {
            for g in v {
                for b in v {
                    let out = t.encode([r, g, b]);
                    assert!(
                        out.iter().all(|c| (0.0..=1.0).contains(c)),
                        "{kind:?} {:?} -> {out:?}",
                        [r, g, b]
                    );
                }
            }
        }
    }
}

#[test]
fn rejects_bad_input_and_cancels() {
    let t = transform(TargetKind::Srgb, BitDepth::U8, true);
    let one = Roi { w: 1, h: 1, ..FULL };
    let two = [[0.0; 3]; 2];
    assert!(matches!(
        run(&t, &two, one, false),
        Err(ExecError::Other(_))
    ));
    assert!(matches!(
        run(&t, &two[..1], one, true),
        Err(ExecError::Cancelled)
    ));
    let icc = target(TargetKind::IccLut, BitDepth::U8, true);
    assert!(OutputTransform::new(icc, None).is_err());
}

// REQ-P04-22: key ext N18 đổi theo đích, ICC, bit depth và dither
#[test]
fn key_ext_tracks_the_target() {
    let base = target(TargetKind::Srgb, BitDepth::U8, true);
    let icc = |h| OutputTarget {
        kind: TargetKind::IccLut,
        icc_hash: h,
        ..base.clone()
    };
    let all = [
        base.clone(),
        target(TargetKind::DisplayP3, BitDepth::U8, true),
        target(TargetKind::Srgb, BitDepth::U16, true),
        target(TargetKind::Srgb, BitDepth::U8, false),
        icc(None),
        icc(Some([0; 16])),
        icc(Some([1; 16])),
    ]
    .map(|t| t.key_ext());
    assert_eq!(all[0], base.key_ext());
    for (i, a) in all.iter().enumerate() {
        assert!(!all[..i].contains(a), "trùng key #{i}");
    }
}
