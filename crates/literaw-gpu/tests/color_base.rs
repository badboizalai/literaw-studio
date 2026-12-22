//! SPEC-P04 T-P04-07: `color_base.wgsl` (N05+N06) khớp `color_base_px` (REQ-P04-17, -19).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::nodes::color_base::{ColorBaseParamsGpu, ColorBaseSource, color_base_px};
use literaw_core::params::{DevelopParams, Wb, WbMode};
use literaw_gpu::nodes::color_base::ColorBase;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wgpu::util::DeviceExt;

#[test]
fn color_base_wgsl_validates() {
    let src = concat!(
        include_str!("../shaders/color/common.wgsl"),
        include_str!("../shaders/color/color_base.wgsl"),
    );
    let module = naga::front::wgsl::parse_str(src).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
}

/// Bề rộng không chia hết cho workgroup 16.
const W: u32 = 100;

/// G1-RAMP tổng hợp trong không gian camera: lưới 17³, ramp xám 16-bit, màu stress (laser, 2¹⁶, âm).
fn chart() -> Vec<[f32; 4]> {
    let mut px = Vec::new();
    let lattice: Vec<f32> = (0..17u8).map(|i| f32::from(i) / 16.0).collect();
    let stress = [0.0, -1e-3, -1.0, 1e-40, 1.0, 65536.0];
    for axis in [&lattice[..], &stress] {
        for &r in axis {
            for &g in axis {
                px.extend(axis.iter().map(|&b| [r, g, b, 0.0]));
            }
        }
    }
    px.extend((0..=u16::MAX).step_by(16).map(|i| {
        let v = f32::from(i) / 65535.0;
        [v, v, v, 0.0]
    }));
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

fn params() -> Vec<ColorBaseParamsGpu> {
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let src = ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm))
            .expect("camera"),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
    };
    let tungsten = DevelopParams {
        wb: Wb {
            mode: WbMode::Custom,
            temp_k: 2850,
            tint: 20,
        },
        ..DevelopParams::default()
    };
    let as_shot = src.resolve(&DevelopParams::default()).expect("as shot");
    vec![
        as_shot,
        src.resolve(&tungsten).expect("custom"),
        // Đường gộp N07 (T-P05-06 đặt gain).
        ColorBaseParamsGpu {
            exposure_gain: 2.0,
            ..as_shot
        },
    ]
}

// TC-INT-COLOR-001 (N05+N06), TC-INT-PIPE-019 (GPU): MT-1 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0; 0 NaN/Inf
#[test]
fn color_base_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP color_base_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let px = chart();
    let src = device.create_texture_with_data(
        &queue,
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
            // N04 là rgba16float; f32 giữ nguyên bit đầu vào giữa CPU và GPU.
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    );
    let node = ColorBase::new(&device);
    let mt = Mt0::new().expect("mt");
    for (i, p) in params().iter().enumerate() {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = node.encode(&device, &mut enc, &src, p).expect("encode");
        queue.submit([enc.finish()]);
        let got = read_f16(&device, &queue, &out);
        assert_eq!(got.len(), px.len() * 4);
        assert!(got.iter().all(|&v| v <= 65504.0), "params {i}: NaN/Inf/âm");

        let gpu: Vec<_> = got
            .chunks_exact(4)
            .map(|c| mt.mt1([c[0], c[1], c[2]]))
            .collect();
        let cpu: Vec<_> = px
            .iter()
            .map(|c| mt.mt1(color_base_px([c[0], c[1], c[2]], p)))
            .collect();
        let s = image_stats(&gpu, &cpu, None);
        eprintln!("color_base params {i}: {s:?}");
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "params {i}: {s:?}"
        );
    }
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(node.encode(&device, &mut enc, &src, &[0u32; 4]).is_err());
}
