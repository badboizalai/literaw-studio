//! SPEC-P04 T-P04-10: `output.wgsl` (N18) khớp `OutputTransform` (REQ-P04-17, -19).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]

mod demosaic_util;

use std::sync::Arc;

use demosaic_util::{gpu, readback};
use literaw_color::cat::bradford_xy;
use literaw_color::gamut::GamutMap;
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};
use literaw_color::lut::Lut3d;
use literaw_color::measure::{image_stats, xyz_to_lab};
use literaw_color::primaries::{
    ADOBE_RGB, D50_XY, D65_XY, DISPLAY_P3, Primaries, REC2020, SRGB, mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_gpu::nodes::output::{Output, OutputError, upload_lut};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wgpu::util::DeviceExt;

const OKLAB_WGSL: &str = include_str!("../shaders/color/oklab.wgsl");

#[test]
fn output_wgsl_validates() {
    let src = concat!(
        include_str!("../shaders/color/common.wgsl"),
        include_str!("../shaders/color/oklab.wgsl"),
        include_str!("../shaders/color/transfer.wgsl"),
        include_str!("../shaders/color/lut3d.wgsl"),
        include_str!("../shaders/color/bluenoise.wgsl"),
        include_str!("../shaders/color/output.wgsl"),
    );
    let module = naga::front::wgsl::parse_str(src).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
}

/// Hằng số Oklab chép trong WGSL (cho P05/P07) = ma trận dựng từ primaries.
#[test]
fn oklab_constants_match_cpu() {
    let matrices = GamutMap::new(REC2020).expect("map").gpu_matrices();
    let names = ["OKLAB_M1", "OKLAB_M1_INV", "OKLAB_M2", "OKLAB_M2_INV"];
    for (name, want) in names.into_iter().zip(&matrices[1..]) {
        let (_, body) = OKLAB_WGSL
            .split_once(&format!("const {name} = mat3x3<f32>("))
            .expect(name);
        let (body, _) = body.split_once(");\n").expect("kết thúc hằng số");
        let got: Vec<f32> = body
            .replace("vec3<f32>", "")
            .split(['(', ')', ',', '\n', ' '])
            .filter_map(|s| s.parse().ok())
            .collect();
        let want: Vec<f32> = want.iter().flat_map(|c| c[..3].to_vec()).collect();
        assert_eq!(got.len(), 9, "{name}");
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() < 1e-6, "{name}: {g} != {w}");
        }
    }
}

/// Bề rộng không chia hết cho workgroup 16 và cho mặt nạ 64.
const W: u32 = 100;

/// Working: lưới 17³ ở hai mức sáng, ramp xám và màu stress (laser, 2¹⁶, âm).
fn chart() -> Vec<[f32; 4]> {
    let mut px = Vec::new();
    let lattice = |scale: f32| (0..17u8).map(move |i| f32::from(i) / 16.0 * scale);
    let axes: [Vec<f32>; 3] = [
        lattice(1.0).collect(),
        lattice(8.0).collect(),
        vec![0.0, -1e-3, -1.0, 1e-40, 1.0, 65536.0],
    ];
    for axis in &axes {
        for &r in axis {
            for &g in axis {
                px.extend(axis.iter().map(|&b| [r, g, b, 0.0]));
            }
        }
    }
    px.extend((0..=u16::MAX).step_by(16).map(|i| {
        let v = f32::from(i) / 8192.0;
        [v, v, v, 0.0]
    }));
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, px: &[[f32; 4]]) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: W,
                height: u32::try_from(px.len()).expect("small") / W,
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
        bytemuck::cast_slice(px),
    )
}

fn transform(kind: TargetKind, bits: BitDepth, lut: Option<&Arc<Lut3d>>) -> OutputTransform {
    let target = OutputTarget {
        kind,
        icc_hash: None,
        bits,
        dither: true,
    };
    OutputTransform::new(target, lut.cloned()).expect("transform")
}

// TC-INT-COLOR-001 (N18), TC-INT-PIPE-019 (GPU): ΔE00 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 sau khi giải
// mã theo đích; 0 NaN/Inf; mã 8/16-bit khớp CPU
#[test]
fn output_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP output_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let px = chart();
    let src = upload(&device, &queue, &px);
    let node = Output::new(&device, &queue);
    let icc = icc_bytes_for(TargetKind::DisplayP3).expect("icc");
    let lut = IccTransformCache::default().get_or_bake(&icc).expect("lut");
    let lut_texture = upload_lut(&device, &queue, &lut);
    let targets: [(TargetKind, Primaries, Transfer); 5] = [
        (TargetKind::Srgb, SRGB, Transfer::Srgb),
        (TargetKind::DisplayP3, DISPLAY_P3, Transfer::DISPLAY_P3),
        (
            TargetKind::AdobeRgbCompatible,
            ADOBE_RGB,
            Transfer::AdobeRgb,
        ),
        (TargetKind::Rec2020, REC2020, Transfer::Rec2020),
        (TargetKind::IccLut, DISPLAY_P3, Transfer::DISPLAY_P3),
    ];
    let origin = [37, 21];
    for (kind, primaries, transfer) in targets {
        let is_icc = kind == TargetKind::IccLut;
        let cpu_lut = is_icc.then_some(&lut);
        let run = |t: &OutputTransform| {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let texture = is_icc.then_some(&lut_texture);
            let out = node
                .encode(&device, &mut enc, &src, texture, &t.params(origin))
                .expect("encode");
            queue.submit([enc.finish()]);
            readback(&device, &queue, &out)
        };

        let t = transform(kind, BitDepth::F32, cpu_lut);
        let want: Vec<_> = px.iter().map(|c| t.encode([c[0], c[1], c[2]])).collect();
        let got = run(&t);
        assert_eq!(got.len(), px.len() * 4);
        assert!(
            got.iter().all(|v| (0.0..=1.0).contains(v)),
            "{kind:?}: NaN/Inf/ngoài [0, 1]"
        );
        let adapt = bradford_xy(D65_XY, D50_XY).expect("cat");
        let to_xyz = mat_mul(&adapt, &primaries.rgb_to_xyz().expect("matrix"));
        let white = D50_XY.to_xyz().expect("white");
        let lab = |e: &[f32]| {
            let lin = [e[0], e[1], e[2]].map(|v| transfer.decode(f64::from(v)));
            xyz_to_lab(mat_vec(&to_xyz, lin), white)
        };
        let gpu_lab: Vec<_> = got.chunks_exact(4).map(lab).collect();
        let cpu_lab: Vec<_> = want.iter().map(|e| lab(e)).collect();
        let s = image_stats(&gpu_lab, &cpu_lab, None);
        let pairs = got.chunks_exact(4).zip(&want);
        let diff: f64 = pairs
            .flat_map(|(g, e)| (0..3).map(|c| f64::from((g[c] - e[c]).abs())))
            .sum();
        eprintln!("output {kind:?}: {s:?}");
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{kind:?}: {s:?}"
        );

        // Cùng mặt nạ dither và quy tắc làm tròn: 8-bit lệch tối đa 1 mã. Sai số e của float (LUT
        // rgba16float) lật mã dither với xác suất 255·|e|; quá mức đó là sai mặt nạ/làm tròn.
        let t = transform(kind, BitDepth::U8, cpu_lut);
        let got = run(&t);
        let got: &[u8] = bytemuck::cast_slice(&got);
        let mut off = 0;
        for (i, e) in want.iter().enumerate() {
            let (x, y) = (i as u32 % W + origin[0], i as u32 / W + origin[1]);
            let q = t.quantize(*e, x, y);
            for c in 0..3 {
                let d = (f32::from(got[i * 4 + c]) - q[c]).abs();
                assert!(d <= 1.0, "{kind:?} pixel {i}: {d} mã");
                off += u32::from(d > 0.0);
            }
        }
        let channels = (want.len() * 3) as f64;
        let (share, expected) = (f64::from(off) / channels, diff * 255.0 / channels);
        eprintln!("output {kind:?}: tỉ lệ mã 8-bit lệch 1 {share:.5}, kỳ vọng {expected:.5}");
        assert!(share < expected + 0.005, "{kind:?}: {share} > {expected}");

        // 16-bit = làm tròn của chính đầu ra float trên GPU.
        let float = run(&transform(kind, BitDepth::F32, cpu_lut));
        let got = run(&transform(kind, BitDepth::U16, cpu_lut));
        let got: &[u16] = bytemuck::cast_slice(&got);
        for (g, e) in got.chunks_exact(4).zip(float.chunks_exact(4)) {
            for c in 0..3 {
                assert!((f32::from(g[c]) - e[c] * 65535.0).abs() <= 0.51, "{kind:?}");
            }
            assert_eq!(g[3], u16::MAX);
        }
    }
}

// TC-UNIT-COLOR-021 (GPU): hai lần chạy cùng bit; tile với `roi_origin` = phần tương ứng của khung
#[test]
fn output_gpu_dither_is_static_and_tile_invariant() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP output_gpu_dither_is_static_and_tile_invariant: không có adapter wgpu");
        return;
    };
    let px = chart();
    let node = Output::new(&device, &queue);
    let t = transform(TargetKind::Srgb, BitDepth::U8, None);
    let run = |px: &[[f32; 4]], origin| {
        let src = upload(&device, &queue, px);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = node
            .encode(&device, &mut enc, &src, None, &t.params(origin))
            .expect("encode");
        queue.submit([enc.finish()]);
        let texels = readback(&device, &queue, &out);
        texels.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    };
    let full = run(&px, [0, 0]);
    assert_eq!(full, run(&px, [0, 0]));
    let skip = 21 * W as usize;
    assert_eq!(full[skip..], run(&px[skip..], [0, 21]));
}

#[test]
fn output_rejects_mismatched_params() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP output_rejects_mismatched_params: không có adapter wgpu");
        return;
    };
    let node = Output::new(&device, &queue);
    let src = upload(&device, &queue, &[[0.0; 4]; W as usize]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let size = node.encode(&device, &mut enc, &src, None, &[0u32; 4]);
    assert!(matches!(size, Err(OutputError::ParamsSize(16))));
    let mut p = transform(TargetKind::Srgb, BitDepth::U8, None).params([0, 0]);
    p.out_bits = 10;
    let bits = node.encode(&device, &mut enc, &src, None, &p);
    assert!(matches!(bits, Err(OutputError::OutBits(10))));
    p.out_bits = 8;
    p.transfer = 4;
    let lut = node.encode(&device, &mut enc, &src, None, &p);
    assert!(matches!(lut, Err(OutputError::Lut)));
}
