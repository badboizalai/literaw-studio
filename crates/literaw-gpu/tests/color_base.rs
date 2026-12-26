//! SPEC-P04 T-P04-07: `color_base.wgsl` (N05+N06) khớp `color_base_px` (REQ-P04-17, -19).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16};
use literaw_color::dcp::{Dcp, DcpTables, HsmTable};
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
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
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

/// Bảng trơn, Vscale = 1 ở S = 0 như DNG Spec yêu cầu (trắng không phụ thuộc hue).
fn table(dims: [u16; 3], srgb_gamma_v: bool, phase: f32) -> HsmTable {
    let [hue_divs, sat_divs, val_divs] = dims;
    let mut data = Vec::new();
    for v in 0..val_divs {
        for h in 0..hue_divs {
            let a = f32::from(h) / f32::from(hue_divs) * std::f32::consts::TAU + phase;
            for s in 0..sat_divs {
                let k = f32::from(s) / f32::from(sat_divs - 1);
                let dv = 0.1 * k * (a.cos() + f32::from(v) / f32::from(val_divs));
                data.push([12.0 * k * a.sin(), 1.0 + 0.2 * k * a.cos(), 1.0 + dv]);
            }
        }
    }
    HsmTable {
        hue_divs,
        sat_divs,
        val_divs,
        srgb_gamma_v,
        data,
    }
}

/// HSM 2 illuminant + Look, HSM 1 illuminant, chỉ Look: đủ các tổ hợp offset trong buffer.
fn dcps() -> Vec<DcpTables> {
    let hsm = |phase| Some(table([90, 30, 1], false, phase));
    let look = || Some(table([36, 8, 16], true, 1.2));
    [
        ([hsm(0.0), hsm(0.7)], look()),
        ([Some(table([36, 8, 16], true, 0.3)), None], None),
        ([None, None], look()),
    ]
    .into_iter()
    .map(|(hsm, look)| {
        let dcp = Dcp {
            unique_camera_model: String::new(),
            profile_name: String::new(),
            copyright: None,
            mats: DngMatrices {
                illum_cct: [Some(2856.0), Some(6504.0)],
                ..DngMatrices::default()
            },
            hsm,
            look,
            embed_policy: 0,
            baseline_exposure_offset: 0.0,
            file_hash: [0; 32],
        };
        DcpTables::new(&dcp).expect("matrices").expect("tables")
    })
    .collect()
}

fn with_dcp(p: &ColorBaseParamsGpu, t: &DcpTables, intensity: f32) -> ColorBaseParamsGpu {
    ColorBaseParamsGpu {
        work_to_prophoto: t.work_to_prophoto,
        prophoto_to_work: t.prophoto_to_work,
        hsm_dims: t.hsm_dims,
        look_dims: t.look_dims,
        hsm_blend: t.hsm_blend(4000.0),
        intensity,
        flags: p.flags | t.flags,
        ..*p
    }
}

/// Tham chiếu CPU: N05+N06 ma trận → bảng DCP → gain N07.
fn cpu_px(c: [f32; 3], p: &ColorBaseParamsGpu, dcp: Option<&DcpTables>) -> [f32; 3] {
    let Some(t) = dcp else {
        return color_base_px(c, p);
    };
    let base = ColorBaseParamsGpu {
        exposure_gain: 1.0,
        ..*p
    };
    t.apply(color_base_px(c, &base), p.hsm_blend, p.intensity)
        .map(|v| (v * p.exposure_gain).clamp(-65504.0, 65504.0))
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
    let base = params();
    let dcps = dcps();
    let mut cases: Vec<_> = base.iter().map(|p| (*p, None)).collect();
    for t in &dcps {
        cases.extend([0.5, 1.0, 2.0].map(|k| (with_dcp(&base[0], t, k), Some(t))));
    }
    cases.push((with_dcp(&base[2], &dcps[0], 1.0), Some(&dcps[0])));
    let run = |p: &ColorBaseParamsGpu, dcp: Option<&DcpTables>| {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = node
            .encode(&device, &mut enc, &src, p, dcp)
            .expect("encode");
        queue.submit([enc.finish()]);
        read_f16(&device, &queue, &out)
    };
    for (i, (p, dcp)) in cases.iter().enumerate() {
        let got = run(p, *dcp);
        assert_eq!(got.len(), px.len() * 4);
        // Bảng DCP có thể đưa màu ra ngoài Rec.2020; chỉ ma trận thì không âm.
        let min = if dcp.is_some() { -65504.0 } else { 0.0 };
        let bad = px
            .iter()
            .zip(got.chunks_exact(4))
            .find(|(_, o)| !o.iter().all(|v| (min..=65504.0).contains(v)));
        assert!(bad.is_none(), "params {i}: NaN/Inf/âm {bad:?}");

        let gpu: Vec<_> = got
            .chunks_exact(4)
            .map(|c| mt.mt1([c[0], c[1], c[2]]))
            .collect();
        let cpu: Vec<_> = px
            .iter()
            .map(|c| mt.mt1(cpu_px([c[0], c[1], c[2]], p, *dcp)))
            .collect();
        let s = image_stats(&gpu, &cpu, None);
        eprintln!("color_base params {i}: {s:?}");
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "params {i}: {s:?}"
        );
    }
    // REQ-P04-09: intensity 0 = chỉ ma trận, đúng bit
    let off = with_dcp(&base[0], &dcps[0], 0.0);
    let bits = |v: Vec<f32>| v.into_iter().map(f32::to_bits).collect::<Vec<_>>();
    assert_eq!(bits(run(&off, Some(&dcps[0]))), bits(run(&base[0], None)));

    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(
        node.encode(&device, &mut enc, &src, &[0u32; 4], None)
            .is_err()
    );
}
