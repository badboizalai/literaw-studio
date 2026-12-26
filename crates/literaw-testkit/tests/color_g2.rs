//! SPEC-P04 T-P04-18 — Golden hồi quy G2/G6 (`TC-GOLD-COLOR-006`) + parity GPU/CPU (`AC-P04-11`,
//! `TC-INT-COLOR-001`) + parity giữa backend DX12 và Vulkan (`TC-INT-PIPE-016`).
//!
//! Đặt trong `crates/literaw-testkit/tests/` vì crate `literaw-golden` không tồn tại trong repo
//! (mọi golden test đều nằm trong `literaw-testkit/tests/`).
// shortcut: dùng bộ G2/G6 tổng hợp xác định trong test cho tới khi bộ ảnh G2 (30 RAW) và G6
// (8 non-RAW) có bản quyền đầy đủ được đưa vào `testdata/`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::many_single_char_names
)]

#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::sync::Arc;

use demosaic_util::{block_on, read_f16, readback};
use literaw_color::cat::bradford_xy;
use literaw_color::dcp::{Dcp, DcpTables, HsmTable};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};
use literaw_color::lut::Lut3d;
use literaw_color::measure::{Mt0, image_stats, xyz_to_lab};
use literaw_color::primaries::{
    ADOBE_RGB, D50_XY, DISPLAY_P3, Primaries, REC2020, SRGB, mat_mul, mat_vec,
};
use literaw_color::transfer::Transfer;
use literaw_core::nodes::color_base::{ColorBaseParamsGpu, ColorBaseSource, color_base_px};
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::nodes::rgb_input::{RgbEncoding, RgbSource, rgb_to_working};
use literaw_core::params::{DevelopParams, Wb, WbMode};
use literaw_gpu::adapters::{Kind, Tier, classify_tier};
use literaw_gpu::nodes::color_base::ColorBase;
use literaw_gpu::nodes::output::{Output, upload_lut};
use literaw_testkit::golden::check_fingerprint;
use literaw_testkit::golden::fingerprint;
use wgpu::util::DeviceExt;

/// Kích thước khung G2/G6 tổng hợp (≥ 11×11 cho cửa sổ Gauss SSIM, đủ nhỏ để chạy nhanh trên
/// WARP/llvmpipe).
const W: u32 = 32;
const H: u32 = 32;

/// Hệ số nới dung sai parity theo adapter-class (`golden-manifest.json`, `04_GOLDEN` §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdapterClass {
    Dgpu,
    Legacy,
    Igpu,
    Software,
}

impl AdapterClass {
    const fn factor(self) -> f64 {
        match self {
            Self::Dgpu => 1.0,
            Self::Legacy => 1.25,
            Self::Igpu => 1.5,
            Self::Software => 2.0,
        }
    }
}

fn classify_adapter(info: &wgpu::AdapterInfo) -> AdapterClass {
    match info.device_type {
        wgpu::DeviceType::DiscreteGpu => {
            if classify_tier(&info.name, info.vendor, Kind::Discrete) == Tier::A {
                AdapterClass::Dgpu
            } else {
                AdapterClass::Legacy
            }
        }
        wgpu::DeviceType::IntegratedGpu => AdapterClass::Igpu,
        wgpu::DeviceType::Cpu | wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => {
            AdapterClass::Software
        }
    }
}

/// SSIM theo `docs/08-qa/04_GOLDEN_IMAGE_VISUAL_REGRESSION.md` §3: Gauss 11×11 (σ = 1,5) trên L*.
fn ssim_lab(a: &[[f64; 3]], b: &[[f64; 3]], w: usize, h: usize) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let g: Vec<f64> = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect();
    let norm = g.iter().sum::<f64>().powi(2);
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in 0..=h - 11 {
        for x0 in 0..=w - 11 {
            let mut m = [0.0; 5]; // E[p], E[q], E[p²], E[q²], E[pq]
            for i in 0..121 {
                let at = (y0 + i / 11) * w + x0 + i % 11;
                let wgt = g[i / 11] * g[i % 11] / norm;
                let (p, q) = (a[at][0] / 100.0, b[at][0] / 100.0);
                for (acc, v) in m.iter_mut().zip([p, q, p * p, q * q, p * q]) {
                    *acc += wgt * v;
                }
            }
            let [ma, mb, aa, bb, ab] = m;
            let (va, vb, cov) = (aa - ma * ma, bb - mb * mb, ab - ma * mb);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

/// Giải mã đầu ra N18 đã chuẩn hóa [0, 1] về Lab D50 (04_GOLDEN §3).
fn decoded_lab(encoded: &[[f32; 3]], primaries: Primaries, transfer: Transfer) -> Vec<[f64; 3]> {
    let adapt = bradford_xy(primaries.white, D50_XY).expect("cat");
    let to_xyz = mat_mul(&adapt, &primaries.rgb_to_xyz().expect("primaries"));
    let white = D50_XY.to_xyz().expect("d50");
    encoded
        .iter()
        .map(|&e| {
            let lin = e.map(|v| transfer.decode(f64::from(v)));
            xyz_to_lab(mat_vec(&to_xyz, lin), white)
        })
        .collect()
}

/// Ảnh G2 camera-native tổng hợp 32×32: nửa trên gồm dốc xám, tông da, cầu vồng bão hòa, highlight
/// > 1 và bóng sâu; 2 hàng cuối là mẫu stress (âm nhỏ, 0, laser đơn kênh, 2^16).
fn g2_camera_chart(include_stress: bool) -> Vec<[f32; 3]> {
    let mut px = Vec::with_capacity((W * H) as usize);
    for y in 0..H {
        for x in 0..W {
            let u = x as f32 / (W - 1) as f32;
            let v = y as f32 / (H - 1) as f32;
            let rgb = if include_stress && y >= H - 2 {
                match (x % 8, y == H - 1) {
                    (0, false) => [0.0, 0.0, 0.0],
                    (1, false) => [-0.002, 0.15, 0.12],
                    (2, false) => [1.0, 0.0, 0.0], // laser đỏ
                    (3, false) => [0.0, 1.0, 0.0], // laser lục
                    (4, false) => [0.0, 0.0, 1.0], // laser lam
                    (5, false) => [65536.0, 0.25, 0.25],
                    (6, false) => [-0.5, -0.5, -0.5],
                    (7, false) => [1e-30, 0.5, 4.0],
                    (0, true) => [0.0, 65536.0, 0.0],
                    (1, true) => [0.0, 0.0, 65536.0],
                    (2, true) => [65536.0, 65536.0, 65536.0],
                    _ => [u * 3.0, (1.0 - u) * 2.0, 0.18],
                }
            } else if y < 8 {
                // Dốc xám tuyến tính ở 8 mức sáng (từ bóng tới highlight 2.5).
                let l = 0.01 + u * (0.2 + 0.3 * y as f32);
                [l * 0.52, l, l * 0.62]
            } else if y < 16 {
                // Tông da (Fitzpatrick II–V) trong không gian cảm biến.
                let lum = 0.08 + 0.45 * u;
                let warm = 0.85 + 0.25 * ((y - 8) as f32 / 7.0);
                [lum * 0.72 * warm, lum, lum * 0.46 / warm]
            } else {
                // Vòng màu bão hòa và highlight.
                let h = u * std::f32::consts::TAU;
                let base = 0.04 + 1.6 * v * v;
                [
                    (base * (0.65 + 0.55 * h.cos())).max(0.0),
                    (base * (0.75 + 0.45 * (h - 2.094).cos())).max(0.0),
                    (base * (0.60 + 0.55 * (h + 2.094).cos())).max(0.0),
                ]
            };
            px.push(rgb);
        }
    }
    px
}

/// Ảnh G6 non-RAW tổng hợp 32×32 (encoded [0, 1]): dốc xám, tông da, màu bão hòa và vùng sáng.
fn g6_rgb_chart() -> Vec<[f32; 3]> {
    let mut px = Vec::with_capacity((W * H) as usize);
    for y in 0..H {
        for x in 0..W {
            let u = x as f32 / (W - 1) as f32;
            let v = y as f32 / (H - 1) as f32;
            let rgb = if y < 8 {
                [u, u, u]
            } else if y < 16 {
                // Tông da sRGB/P3/ProPhoto.
                let r = (0.35 + 0.55 * u).clamp(0.0, 1.0);
                let g = (0.22 + 0.46 * u).clamp(0.0, 1.0);
                let b = (0.15 + 0.38 * u).clamp(0.0, 1.0);
                [r, g, b]
            } else {
                let h = u * std::f32::consts::TAU;
                let amp = 0.15 + 0.75 * v;
                [
                    (amp * (0.5 + 0.48 * h.cos())).clamp(0.0, 1.0),
                    (amp * (0.5 + 0.48 * (h - 2.094).cos())).clamp(0.0, 1.0),
                    (amp * (0.5 + 0.48 * (h + 2.094).cos())).clamp(0.0, 1.0),
                ]
            };
            px.push(rgb);
        }
    }
    px
}

struct G2Camera {
    name: &'static str,
    source: ColorBaseSource,
    params: DevelopParams,
}

/// Ba đại diện G2 phủ đủ nhánh REQ-P04-07: DNG 2-illuminant có FM, DNG 2-illuminant không FM,
/// và LibRaw 1-illuminant `cam_xyz`.
fn g2_cameras() -> Vec<G2Camera> {
    let cm_a = [
        [0.8240, -0.2140, -0.0680],
        [-0.5120, 1.3280, 0.2150],
        [-0.0890, 0.1940, 0.6120],
    ];
    let cm_d65 = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let fm_a = [
        [0.4890, 0.3780, 0.0972],
        [0.2410, 0.7120, 0.0470],
        [0.0150, 0.0890, 0.7209],
    ];
    let fm_d65 = [
        [0.4520, 0.4040, 0.1082],
        [0.2280, 0.7250, 0.0470],
        [0.0120, 0.0820, 0.7309],
    ];

    let dual_with_fm = DngMatrices {
        cm: [Some(cm_a), Some(cm_d65)],
        fm: [Some(fm_a), Some(fm_d65)],
        illum_cct: [Some(2856.0), Some(6504.0)],
    };
    let dual_no_fm = DngMatrices {
        cm: [Some(cm_a), Some(cm_d65)],
        fm: [None, None],
        illum_cct: [Some(2856.0), Some(6504.0)],
    };

    let custom_wb = DevelopParams {
        wb: Wb {
            mode: WbMode::Custom,
            temp_k: 4500,
            tint: 5,
        },
        ..DevelopParams::default()
    };

    vec![
        G2Camera {
            name: "g2_dng_dual_fm",
            source: ColorBaseSource {
                model: CameraColorModel::new(MatrixSource::DngTags, dual_with_fm)
                    .expect("dual_with_fm"),
                wb_as_shot: Some([1.92, 1.0, 1.61]),
                base_ev: BaseEv::default(),
            },
            params: DevelopParams::default(),
        },
        G2Camera {
            name: "g2_dng_dual_cm",
            source: ColorBaseSource {
                model: CameraColorModel::new(MatrixSource::DngTags, dual_no_fm)
                    .expect("dual_no_fm"),
                wb_as_shot: Some([1.85, 1.0, 1.55]),
                base_ev: BaseEv::default(),
            },
            params: custom_wb,
        },
        G2Camera {
            name: "g2_libraw_cam_xyz",
            source: ColorBaseSource {
                model: CameraColorModel::new(
                    MatrixSource::LibRawCamXyz,
                    DngMatrices::from_libraw(cm_d65),
                )
                .expect("libraw"),
                wb_as_shot: Some([1.90, 1.0, 1.60]),
                base_ev: BaseEv::default(),
            },
            params: DevelopParams::default(),
        },
    ]
}

fn synth_dcp() -> DcpTables {
    let make = |dims: [u16; 3], srgb_gamma_v: bool, phase: f32| {
        let [hue_divs, sat_divs, val_divs] = dims;
        let mut data = Vec::with_capacity(
            usize::from(hue_divs) * usize::from(sat_divs) * usize::from(val_divs),
        );
        for v in 0..val_divs {
            for h in 0..hue_divs {
                let a = f32::from(h) / f32::from(hue_divs) * std::f32::consts::TAU + phase;
                for s in 0..sat_divs {
                    let k = f32::from(s) / f32::from(sat_divs - 1);
                    let dv = 0.08 * k * (a.cos() + f32::from(v) / f32::from(val_divs));
                    data.push([10.0 * k * a.sin(), 1.0 + 0.15 * k * a.cos(), 1.0 + dv]);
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
    };
    let dcp = Dcp {
        unique_camera_model: String::new(),
        profile_name: String::new(),
        copyright: None,
        mats: DngMatrices {
            illum_cct: [Some(2856.0), Some(6504.0)],
            ..DngMatrices::default()
        },
        hsm: [
            Some(make([36, 12, 1], false, 0.0)),
            Some(make([36, 12, 1], false, 0.6)),
        ],
        look: Some(make([18, 6, 8], true, 1.0)),
        embed_policy: 0,
        baseline_exposure_offset: 0.0,
        file_hash: [0; 32],
    };
    DcpTables::new(&dcp)
        .expect("dcp matrices")
        .expect("dcp tables")
}

fn with_dcp(p: &ColorBaseParamsGpu, t: &DcpTables, intensity: f32) -> ColorBaseParamsGpu {
    ColorBaseParamsGpu {
        work_to_prophoto: t.work_to_prophoto,
        prophoto_to_work: t.prophoto_to_work,
        hsm_dims: t.hsm_dims,
        look_dims: t.look_dims,
        hsm_blend: t.hsm_blend(4500.0),
        intensity,
        flags: p.flags | t.flags,
        ..*p
    }
}

fn cpu_color_base(
    src: &[[f32; 3]],
    params: &ColorBaseParamsGpu,
    dcp: Option<&DcpTables>,
) -> Vec<[f32; 3]> {
    src.iter()
        .map(|&c| match dcp {
            None => color_base_px(c, params),
            Some(t) => {
                let base = ColorBaseParamsGpu {
                    exposure_gain: 1.0,
                    ..*params
                };
                t.apply(color_base_px(c, &base), params.hsm_blend, params.intensity)
                    .map(|v| (v * params.exposure_gain).clamp(-65504.0, 65504.0))
            }
        })
        .collect()
}

fn make_output(
    kind: TargetKind,
    bits: BitDepth,
    dither: bool,
    lut: Option<&Arc<Lut3d>>,
) -> OutputTransform {
    OutputTransform::new(
        OutputTarget {
            kind,
            icc_hash: None,
            bits,
            dither,
        },
        lut.cloned(),
    )
    .expect("OutputTransform")
}

fn cpu_output_f32(work: &[[f32; 3]], transform: &OutputTransform) -> Vec<[f32; 3]> {
    work.iter().map(|&c| transform.encode(c)).collect()
}

fn upload_rgba32f(device: &wgpu::Device, queue: &wgpu::Queue, px: &[[f32; 3]]) -> wgpu::Texture {
    let data: Vec<[f32; 4]> = px.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("color_g2_src"),
            size: wgpu::Extent3d {
                width: W,
                height: H,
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
        bytemuck::cast_slice(&data),
    )
}

struct GpuCtx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    cb: ColorBase,
    out_node: Output,
}

impl GpuCtx {
    fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let cb = ColorBase::new(&device);
        let out_node = Output::new(&device, &queue);
        Self {
            device,
            queue,
            cb,
            out_node,
        }
    }

    fn run_color_base_and_output(
        &self,
        src_cam: &[[f32; 3]],
        cb_params: &ColorBaseParamsGpu,
        dcp: Option<&DcpTables>,
        out_transform: &OutputTransform,
        lut_tex: Option<&wgpu::Texture>,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let src_tex = upload_rgba32f(&self.device, &self.queue, src_cam);
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let work_tex = self
            .cb
            .encode(&self.device, &mut enc, &src_tex, cb_params, dcp)
            .expect("N05+N06 GPU");
        let out_tex = self
            .out_node
            .encode(
                &self.device,
                &mut enc,
                &work_tex,
                lut_tex,
                &out_transform.params([0, 0]),
            )
            .expect("N18 GPU");
        self.queue.submit([enc.finish()]);

        let work: Vec<[f32; 3]> = read_f16(&self.device, &self.queue, &work_tex)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        let encoded: Vec<[f32; 3]> = readback(&self.device, &self.queue, &out_tex)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        (work, encoded)
    }

    fn run_output_only(
        &self,
        work: &[[f32; 3]],
        out_transform: &OutputTransform,
        lut_tex: Option<&wgpu::Texture>,
    ) -> Vec<[f32; 3]> {
        let work_tex = upload_rgba32f(&self.device, &self.queue, work);
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out_tex = self
            .out_node
            .encode(
                &self.device,
                &mut enc,
                &work_tex,
                lut_tex,
                &out_transform.params([0, 0]),
            )
            .expect("N18 GPU");
        self.queue.submit([enc.finish()]);
        readback(&self.device, &self.queue, &out_tex)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect()
    }
}

struct ParityTarget<'a> {
    kind: TargetKind,
    primaries: Primaries,
    transfer: Transfer,
    cpu_lut: Option<&'a Arc<Lut3d>>,
    gpu_lut: Option<&'a wgpu::Texture>,
}

fn request_adapter_for(
    backends: wgpu::Backends,
    adapter_filter: Option<&str>,
) -> Option<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let mut adapters: Vec<wgpu::Adapter> = block_on(instance.enumerate_adapters(backends));
    if let Some(filter) = adapter_filter {
        adapters.retain(|a| {
            let class = classify_adapter(&a.get_info());
            match filter {
                "dgpu" => matches!(class, AdapterClass::Dgpu | AdapterClass::Legacy),
                "software" => class == AdapterClass::Software,
                _ => true,
            }
        });
    }
    let adapter = adapters.into_iter().next()?;
    let info = adapter.get_info();
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .ok()?;
    Some((device, queue, info))
}

/// Chia khung 32×32 thành lưới 4×4 ô (mỗi ô 8×8 px), lấy trung bình Lab D50 mỗi ô.
/// Miễn nhiễm sai số 1 ULP giữa libm Linux/Windows nhưng bắt mọi lệch màu vượt ngưỡng ΔE2000.
fn block_grid_lab(labs: &[[f64; 3]]) -> [[f64; 3]; 16] {
    let mut grid = [[0.0; 3]; 16];
    let w = W as usize;
    for by in 0..4 {
        for bx in 0..4 {
            let mut sum = [0.0; 3];
            for dy in 0..8 {
                for dx in 0..8 {
                    let p = labs[(by * 8 + dy) * w + (bx * 8 + dx)];
                    sum[0] += p[0];
                    sum[1] += p[1];
                    sum[2] += p[2];
                }
            }
            grid[by * 4 + bx] = [sum[0] / 64.0, sum[1] / 64.0, sum[2] / 64.0];
        }
    }
    grid
}

/// Baseline Lab D50 (lưới 4×4 ô) đóng băng cho bộ G2/G6 tổng hợp.
struct GoldenBaseline {
    id: &'static str,
    grid_lab: [[f64; 3]; 16],
}

const G2_R00_BASELINES: &[GoldenBaseline] = &[
    GoldenBaseline {
        id: "g2_dng_dual_fm",
        grid_lab: [
            [37.4469, -0.0427, 0.0390],
            [67.0356, -0.0463, 0.0424],
            [77.3053, -0.0382, 0.0349],
            [82.7632, -0.0319, 0.0292],
            [42.5988, 6.5533, 11.5833],
            [58.8715, 6.8203, 12.7662],
            [68.5853, 6.2541, 12.3501],
            [75.0204, 5.5238, 11.4228],
            [80.1716, 12.8699, 44.6732],
            [79.6816, -17.0740, 11.6818],
            [71.2208, 3.8834, -29.7791],
            [72.6184, 43.0340, -12.7760],
            [85.1073, 3.3977, 26.3783],
            [84.9632, -8.6121, 8.0264],
            [80.3157, 2.3759, -14.0504],
            [80.4961, 22.7579, -6.8972],
        ],
    },
    GoldenBaseline {
        id: "g2_dng_dual_cm",
        grid_lab: [
            [36.9668, -1.5735, -3.3946],
            [66.5051, -1.7702, -3.6664],
            [76.8642, -1.4844, -3.0160],
            [82.3927, -1.2526, -2.5188],
            [43.1620, 8.1583, 14.7353],
            [59.4465, 8.3492, 16.2423],
            [69.1053, 7.5380, 15.7311],
            [75.4755, 6.5687, 14.5743],
            [80.7103, 13.9692, 56.8979],
            [78.4034, -39.2936, 26.4839],
            [61.7139, 29.9380, -50.3339],
            [66.2812, 67.6365, -26.9589],
            [84.6367, 2.0833, 38.6169],
            [83.3635, -24.8393, 17.1955],
            [72.8945, 16.6435, -28.2653],
            [73.6976, 39.2331, -17.0168],
        ],
    },
    GoldenBaseline {
        id: "g2_libraw_cam_xyz",
        grid_lab: [
            [37.4163, -0.7640, 0.3038],
            [67.0020, -0.8306, 0.3299],
            [77.2775, -0.6850, 0.2719],
            [82.7399, -0.5729, 0.2273],
            [43.7476, 9.9278, 19.1500],
            [60.0369, 10.0058, 21.1437],
            [69.6333, 8.9018, 20.5286],
            [75.9331, 7.6545, 19.0702],
            [80.8904, 14.5213, 55.8266],
            [78.5788, -40.6731, 28.9292],
            [62.1038, 33.1881, -47.7628],
            [66.6444, 66.1473, -24.0118],
            [84.6589, 2.4122, 37.0551],
            [83.3960, -25.5741, 18.5010],
            [72.9286, 19.1407, -27.2751],
            [73.6317, 39.2838, -16.1906],
        ],
    },
];

const G2_R10_LUT_BASELINES: &[GoldenBaseline] = &[
    GoldenBaseline {
        id: "g2_dng_dual_fm_r10_lut",
        grid_lab: [
            [37.4343, -0.0438, 0.0395],
            [67.0324, -0.0485, 0.0429],
            [77.3033, -0.0405, 0.0351],
            [82.7616, -0.0342, 0.0295],
            [42.5923, 6.5516, 11.5864],
            [58.8685, 6.8169, 12.7668],
            [68.5828, 6.2525, 12.3503],
            [75.0185, 5.5190, 11.4244],
            [80.1680, 12.9303, 44.7185],
            [79.6796, -17.0792, 11.6826],
            [71.2182, 3.8799, -29.7811],
            [72.6030, 43.3655, -12.7894],
            [85.0783, 4.0436, 26.9470],
            [84.9466, -8.4298, 8.0785],
            [80.2621, 2.8534, -13.4349],
            [80.2293, 25.8500, -6.8350],
        ],
    },
    GoldenBaseline {
        id: "g2_dng_dual_cm_r10_lut",
        grid_lab: [
            [36.9528, -1.5779, -3.3988],
            [66.5017, -1.7731, -3.6668],
            [76.8621, -1.4879, -3.0159],
            [82.3909, -1.2560, -2.5190],
            [43.1559, 8.1569, 14.7395],
            [59.4434, 8.3459, 16.2434],
            [69.1027, 7.5363, 15.7316],
            [75.4736, 6.5638, 14.5755],
            [80.4718, 17.8150, 65.7446],
            [79.1537, -45.9161, 26.3010],
            [61.8601, 29.4156, -53.7623],
            [64.4933, 88.5364, -36.7540],
            [84.3437, 4.3663, 42.4865],
            [83.5129, -27.8318, 17.1661],
            [72.4949, 20.2539, -30.6327],
            [70.6275, 60.2431, -29.6718],
        ],
    },
    GoldenBaseline {
        id: "g2_libraw_cam_xyz_r10_lut",
        grid_lab: [
            [37.4026, -0.7686, 0.3027],
            [66.9982, -0.8345, 0.3294],
            [77.2750, -0.6886, 0.2714],
            [82.7379, -0.5762, 0.2271],
            [43.7418, 9.9270, 19.1554],
            [60.0338, 10.0026, 21.1456],
            [69.6307, 8.9003, 20.5293],
            [75.9312, 7.6498, 19.0716],
            [80.5133, 19.1550, 64.9799],
            [79.4584, -48.1639, 29.3574],
            [62.2114, 33.7654, -51.6281],
            [64.3731, 89.7188, -35.1356],
            [84.2807, 4.9077, 41.5159],
            [83.5996, -29.0922, 18.5946],
            [72.3392, 24.1500, -30.4559],
            [70.1171, 61.7816, -29.8527],
        ],
    },
];

const G6_BASELINES: &[GoldenBaseline] = &[
    GoldenBaseline {
        id: "g6_srgb",
        grid_lab: [
            [11.2214, 0.0000, 0.0000],
            [40.0107, 0.0000, 0.0000],
            [65.9400, 0.0000, 0.0000],
            [89.8992, -0.0003, 0.0002],
            [33.1939, 14.0001, 18.7003],
            [46.1910, 14.9988, 21.4674],
            [58.5543, 16.0643, 24.2028],
            [70.4305, 17.1545, 26.8946],
            [43.8972, 11.3443, 45.9539],
            [53.2295, -43.4993, 33.3963],
            [29.4777, 15.4914, -48.2930],
            [30.1296, 51.4417, -12.3670],
            [56.8489, 14.2951, 56.7025],
            [68.5066, -53.6562, 41.5221],
            [38.9381, 19.7697, -60.0008],
            [40.0539, 63.2146, -14.6460],
        ],
    },
    GoldenBaseline {
        id: "g6_display_p3",
        grid_lab: [
            [11.2201, 0.0040, -0.0021],
            [40.0101, 0.0019, -0.0010],
            [65.9398, 0.0006, -0.0003],
            [89.8986, 0.0027, -0.0009],
            [33.4808, 17.7398, 21.6997],
            [46.4977, 19.1488, 24.7866],
            [58.8823, 20.6081, 27.8665],
            [70.7804, 22.0885, 30.9031],
            [44.1909, 13.9084, 58.6749],
            [52.5438, -57.6725, 39.6309],
            [29.7768, 14.5726, -50.9451],
            [31.3068, 59.0746, -10.9946],
            [57.2194, 17.4626, 72.8338],
            [67.6623, -71.1994, 49.4340],
            [39.3221, 18.6814, -63.2428],
            [41.5042, 72.5494, -12.8575],
        ],
    },
    GoldenBaseline {
        id: "g6_prophoto_to_srgb",
        grid_lab: [
            [15.0648, 0.0000, 0.0000],
            [47.6713, 0.0000, 0.0000],
            [71.6873, 0.0000, 0.0000],
            [91.8595, 0.0000, 0.0000],
            [42.1771, 32.7013, 25.9837],
            [55.0801, 33.6400, 27.3054],
            [66.5872, 34.9114, 28.9562],
            [77.2775, 30.6641, 25.7375],
            [52.8501, 25.0822, 55.2360],
            [57.0377, -46.9513, 23.5043],
            [32.2497, -0.2076, -32.3467],
            [38.1799, 64.5464, -11.3276],
            [65.1843, 25.2578, 60.9374],
            [69.9687, -55.2639, 27.6658],
            [40.7921, -0.2446, -38.0731],
            [47.8273, 74.4469, -13.9402],
        ],
    },
];

fn check_g2_golden(
    srgb_out: &OutputTransform,
    p3_analytic_out: &OutputTransform,
    p3_icc_lut_out: &OutputTransform,
    baseline_failures: &mut Vec<String>,
) {
    let cam_chart = g2_camera_chart(true);
    for ((cam, base), lut_base) in g2_cameras()
        .iter()
        .zip(G2_R00_BASELINES)
        .zip(G2_R10_LUT_BASELINES)
    {
        assert_eq!(cam.name, base.id);
        let p = cam.source.resolve(&cam.params).expect("resolve");
        let work1 = cpu_color_base(&cam_chart, &p, None);
        let work2 = cpu_color_base(&cam_chart, &p, None);
        assert!(
            work1.as_flattened().iter().all(|v| v.is_finite()),
            "{}: NaN/Inf ở N05+N06",
            cam.name
        );

        // R00_neutral: xác định (bit-identical giữa 2 lần chạy) + khớp baseline đóng băng.
        let r00_a = cpu_output_f32(&work1, srgb_out);
        let r00_b = cpu_output_f32(&work2, srgb_out);
        assert!(
            r00_a.as_flattened().iter().all(|v| (0.0..=1.0).contains(v)),
            "{}: NaN/Inf/ngoài [0,1] ở R00_neutral",
            cam.name
        );
        let fp_a = fingerprint(r00_a.as_flattened());
        check_fingerprint(r00_b.as_flattened(), fp_a).expect("R00_neutral deterministic");
        let lab_a = decoded_lab(&r00_a, SRGB, Transfer::Srgb);
        let lab_b = decoded_lab(&r00_b, SRGB, Transfer::Srgb);
        let det = image_stats(&lab_a, &lab_b, None);
        let det_ssim = ssim_lab(&lab_a, &lab_b, W as usize, H as usize);
        assert!(
            det.mean <= 0.05 && det.p95 <= 0.15 && det_ssim >= 0.999,
            "{} R00_neutral determinism: {det:?}, SSIM {det_ssim}",
            cam.name
        );

        let grid = block_grid_lab(&lab_a);
        let base_stats = image_stats(&grid, &base.grid_lab, None);
        if base_stats.mean > 0.05 || base_stats.p95 > 0.15 {
            baseline_failures.push(format!("{} R00_neutral: {base_stats:?}", cam.name));
        }

        // R10_export_sizes: xuất Display P3 qua ICC LUT 65³ (moxcms) khớp baseline đóng băng +
        // xác định giữa 2 lần chạy; trên pixel trong gamut P3, LUT khớp đường giải tích.
        let p3_analytic = cpu_output_f32(&work1, p3_analytic_out);
        let p3_via_lut_a = cpu_output_f32(&work1, p3_icc_lut_out);
        let p3_via_lut_b = cpu_output_f32(&work2, p3_icc_lut_out);
        let fp_lut = fingerprint(p3_via_lut_a.as_flattened());
        check_fingerprint(p3_via_lut_b.as_flattened(), fp_lut).expect("R10 LUT deterministic");
        let lab_analytic = decoded_lab(&p3_analytic, DISPLAY_P3, Transfer::DISPLAY_P3);
        let lab_lut_a = decoded_lab(&p3_via_lut_a, DISPLAY_P3, Transfer::DISPLAY_P3);
        let lab_lut_b = decoded_lab(&p3_via_lut_b, DISPLAY_P3, Transfer::DISPLAY_P3);
        let lut_ssim = ssim_lab(&lab_lut_a, &lab_lut_b, W as usize, H as usize);
        assert!(lut_ssim >= 0.998, "{} R10 LUT SSIM {lut_ssim}", cam.name);

        let lut_grid = block_grid_lab(&lab_lut_a);
        let lut_base_stats = image_stats(&lut_grid, &lut_base.grid_lab, None);
        if lut_base_stats.mean > 0.10 || lut_base_stats.p95 > 0.30 {
            baseline_failures.push(format!("{}: {lut_base_stats:?}", lut_base.id));
        }

        // So LUT 65³ vs giải tích trên tập pixel nằm trong gamut Display P3 (AC-P04-06).
        let in_gamut_pairs: Vec<([f64; 3], [f64; 3])> = p3_analytic
            .iter()
            .zip(lab_lut_a.iter().zip(&lab_analytic))
            .filter(|(rgb, _)| rgb.iter().all(|&v| v > 1e-4 && v < 1.0 - 1e-4))
            .map(|(_, (&l, &a))| (l, a))
            .collect();
        let (ig_lut, ig_ana): (Vec<_>, Vec<_>) = in_gamut_pairs.into_iter().unzip();
        let exp_stats = image_stats(&ig_lut, &ig_ana, None);
        eprintln!(
            "TC-GOLD-COLOR-006 R10_export_sizes {} (in-gamut P3 LUT vs analytic, n={}): {exp_stats:?}",
            cam.name,
            ig_lut.len()
        );
        assert!(
            exp_stats.mean <= 0.10 && exp_stats.p95 <= 0.30,
            "{} R10_export_sizes in-gamut LUT vs analytic: {exp_stats:?}",
            cam.name
        );
    }
}

fn check_g6_golden(
    srgb_out: &OutputTransform,
    p3_analytic_out: &OutputTransform,
    p3_icc: &[u8],
    baseline_failures: &mut Vec<String>,
) {
    let rgb_chart = g6_rgb_chart();
    let srgb_icc = icc_bytes_for(TargetKind::Srgb).expect("srgb icc");
    let g6_cases: [(
        &str,
        RgbSource<'_>,
        &OutputTransform,
        Primaries,
        Transfer,
        bool,
    ); 3] = [
        (
            "g6_srgb",
            RgbSource::Icc(&srgb_icc),
            srgb_out,
            SRGB,
            Transfer::Srgb,
            true,
        ),
        (
            "g6_display_p3",
            RgbSource::Icc(p3_icc),
            p3_analytic_out,
            DISPLAY_P3,
            Transfer::DISPLAY_P3,
            true,
        ),
        (
            "g6_prophoto_to_srgb",
            RgbSource::Standard(RgbEncoding::ProPhoto),
            srgb_out,
            SRGB,
            Transfer::Srgb,
            false,
        ),
    ];

    for ((id, src, out_t, prim, tr, check_roundtrip), base) in g6_cases.iter().zip(G6_BASELINES) {
        assert_eq!(*id, base.id);
        let work = rgb_to_working(&rgb_chart, *src).expect("N06-RGB");
        let out = cpu_output_f32(&work, out_t);
        assert!(
            out.as_flattened().iter().all(|v| (0.0..=1.0).contains(v)),
            "{id}: NaN/Inf/ngoài [0,1]"
        );
        let out_lab = decoded_lab(&out, *prim, *tr);
        if *check_roundtrip {
            let src_lab = decoded_lab(&rgb_chart, *prim, *tr);
            let rt = image_stats(&out_lab, &src_lab, None);
            let rt_ssim = ssim_lab(&out_lab, &src_lab, W as usize, H as usize);
            eprintln!("TC-GOLD-COLOR-006 {id} round-trip: {rt:?}, SSIM={rt_ssim:.6}");
            assert!(
                rt.mean <= 0.10 && rt.p95 <= 0.30 && rt_ssim >= 0.998,
                "{id} round-trip: {rt:?}, SSIM {rt_ssim}"
            );
        }
        let grid = block_grid_lab(&out_lab);
        let base_stats = image_stats(&grid, &base.grid_lab, None);
        if base_stats.mean > 0.10 || base_stats.p95 > 0.30 {
            baseline_failures.push(format!("{id}: {base_stats:?}"));
        }
    }
}

// TC-GOLD-COLOR-006: hồi quy G2 (R00_neutral, R10_export_sizes) và G6 (sRGB, Display P3, ProPhoto).
// Ngưỡng `golden-manifest.json` & `04_GOLDEN` §4:
// - basic (`R00_neutral`): ΔE00 mean ≤ 0,05, p95 ≤ 0,15, SSIM ≥ 0,999
// - export ICC (`R10_export_sizes` & G6): ΔE00 mean ≤ 0,10, p95 ≤ 0,30, SSIM ≥ 0,998
#[test]
fn tc_gold_color_006_g2_and_g6_golden_regression() {
    let srgb_out = make_output(TargetKind::Srgb, BitDepth::F32, false, None);
    let p3_analytic_out = make_output(TargetKind::DisplayP3, BitDepth::F32, false, None);
    let p3_icc = icc_bytes_for(TargetKind::DisplayP3).expect("p3 icc");
    let p3_icc_lut = IccTransformCache::default()
        .get_or_bake(&p3_icc)
        .expect("p3 lut");
    let p3_icc_lut_out = make_output(TargetKind::IccLut, BitDepth::F32, false, Some(&p3_icc_lut));

    let mut baseline_failures = Vec::new();
    check_g2_golden(
        &srgb_out,
        &p3_analytic_out,
        &p3_icc_lut_out,
        &mut baseline_failures,
    );
    check_g6_golden(&srgb_out, &p3_analytic_out, &p3_icc, &mut baseline_failures);
    assert!(
        baseline_failures.is_empty(),
        "TC-GOLD-COLOR-006 golden drift:\n{}",
        baseline_failures.join("\n")
    );
}

#[derive(Default)]
struct WorstStats {
    mean: f64,
    p95: f64,
    max: f64,
}

impl WorstStats {
    fn record(&mut self, s: &literaw_color::measure::DeStats) {
        self.mean = self.mean.max(s.mean);
        self.p95 = self.p95.max(s.p95);
        self.max = self.max.max(s.max);
    }
}

fn check_g2_gpu_parity(
    gpu: &GpuCtx,
    targets: &[ParityTarget<'_>],
    factor: f64,
    worst: &mut WorstStats,
) {
    let mt = Mt0::new().expect("mt");
    let dcp = synth_dcp();
    let cam_chart = g2_camera_chart(true);
    for cam in g2_cameras() {
        let base_p = cam.source.resolve(&cam.params).expect("resolve");
        let variants: [(&str, ColorBaseParamsGpu, Option<&DcpTables>); 2] = [
            ("matrix", base_p, None),
            ("dcp", with_dcp(&base_p, &dcp, 1.0), Some(&dcp)),
        ];
        for (variant, p, dcp_opt) in variants {
            let cpu_work = cpu_color_base(&cam_chart, &p, dcp_opt);
            let cpu_work_lab: Vec<[f64; 3]> = cpu_work.iter().map(|&c| mt.mt1(c)).collect();

            for target in targets {
                let out_t = make_output(target.kind, BitDepth::F32, false, target.cpu_lut);
                let cpu_out = cpu_output_f32(&cpu_work, &out_t);
                let (gpu_work, gpu_out) =
                    gpu.run_color_base_and_output(&cam_chart, &p, dcp_opt, &out_t, target.gpu_lut);

                assert!(
                    gpu_work.as_flattened().iter().all(|v| v.is_finite()),
                    "{}/{variant}/{:?}: NaN/Inf ở N05+N06 GPU",
                    cam.name,
                    target.kind
                );
                assert!(
                    gpu_out
                        .as_flattened()
                        .iter()
                        .all(|v| (0.0..=1.0).contains(v)),
                    "{}/{variant}/{:?}: NaN/Inf/ngoài [0,1] ở N18 GPU",
                    cam.name,
                    target.kind
                );

                // Parity N05+N06 (MT-1).
                let gpu_work_lab: Vec<[f64; 3]> = gpu_work.iter().map(|&c| mt.mt1(c)).collect();
                let s_work = image_stats(&gpu_work_lab, &cpu_work_lab, None);
                worst.record(&s_work);
                assert!(
                    s_work.mean <= 0.1 * factor
                        && s_work.p95 <= 0.5 * factor
                        && s_work.max <= 1.0 * factor,
                    "N05+N06 {}/{variant}: {s_work:?} (factor={factor})",
                    cam.name
                );

                // Parity toàn chuỗi N05+N06 → N18 (Lab D50 đích).
                let gpu_lab = decoded_lab(&gpu_out, target.primaries, target.transfer);
                let cpu_lab = decoded_lab(&cpu_out, target.primaries, target.transfer);
                let s_out = image_stats(&gpu_lab, &cpu_lab, None);
                worst.record(&s_out);
                assert!(
                    s_out.mean <= 0.1 * factor
                        && s_out.p95 <= 0.5 * factor
                        && s_out.max <= 1.0 * factor,
                    "N05+N06->N18 {}/{variant}/{:?}: {s_out:?} (factor={factor})",
                    cam.name,
                    target.kind
                );
            }
        }
    }
}

fn check_g6_gpu_parity(
    gpu: &GpuCtx,
    targets: &[&ParityTarget<'_>],
    p3_icc: &[u8],
    factor: f64,
    worst: &mut WorstStats,
) {
    let rgb_chart = g6_rgb_chart();
    let srgb_icc = icc_bytes_for(TargetKind::Srgb).expect("srgb icc");
    for (id, src) in [
        ("g6_srgb", RgbSource::Icc(&srgb_icc)),
        ("g6_display_p3", RgbSource::Icc(p3_icc)),
        ("g6_prophoto", RgbSource::Standard(RgbEncoding::ProPhoto)),
    ] {
        let work = rgb_to_working(&rgb_chart, src).expect("N06-RGB");
        for target in targets {
            let out_t = make_output(target.kind, BitDepth::F32, false, target.cpu_lut);
            let cpu_out = cpu_output_f32(&work, &out_t);
            let gpu_out = gpu.run_output_only(&work, &out_t, target.gpu_lut);
            assert!(
                gpu_out
                    .as_flattened()
                    .iter()
                    .all(|v| (0.0..=1.0).contains(v)),
                "{id}/{:?}: NaN/Inf/ngoài [0,1] ở N18 GPU",
                target.kind
            );
            let s = image_stats(
                &decoded_lab(&gpu_out, target.primaries, target.transfer),
                &decoded_lab(&cpu_out, target.primaries, target.transfer),
                None,
            );
            worst.record(&s);
            assert!(
                s.mean <= 0.1 * factor && s.p95 <= 0.5 * factor && s.max <= 1.0 * factor,
                "G6 {id}/{:?}: {s:?} (factor={factor})",
                target.kind
            );
        }
    }
}

// TC-INT-COLOR-001 (AC-P04-11): parity GPU vs CPU trên G2 + G6 + stress (kể cả DCP HAS_DCP và
// N18 ICC LUT 65³), nới ngưỡng theo adapter-class (`dgpu` 1.0, `legacy` 1.25, `igpu` 1.5,
// `software` 2.0); 0 NaN/Inf.
#[test]
fn tc_int_color_001_g2_g6_gpu_vs_cpu_parity() {
    let backend_env = std::env::var("LITERAW_GPU_BACKEND").ok();
    let backends = match backend_env.as_deref() {
        Some("dx12") => wgpu::Backends::DX12,
        Some("vulkan") => wgpu::Backends::VULKAN,
        _ => wgpu::Backends::all(),
    };
    let adapter_env = std::env::var("LITERAW_GPU_ADAPTER").ok();
    let Some((device, queue, info)) = request_adapter_for(backends, adapter_env.as_deref()) else {
        assert!(
            adapter_env.is_none() && backend_env.is_none(),
            "LITERAW_GPU_ADAPTER={adapter_env:?} / LITERAW_GPU_BACKEND={backend_env:?} yêu cầu adapter nhưng không tìm thấy"
        );
        eprintln!("SKIP tc_int_color_001_g2_g6_gpu_vs_cpu_parity: không có adapter wgpu");
        return;
    };

    let class = classify_adapter(&info);
    let factor = class.factor();
    eprintln!("TC-INT-COLOR-001 adapter={info:?}, class={class:?}, factor={factor}");

    let gpu = GpuCtx::new(device, queue);
    let p3_icc = icc_bytes_for(TargetKind::DisplayP3).expect("p3 icc");
    let p3_icc_lut = IccTransformCache::default()
        .get_or_bake(&p3_icc)
        .expect("p3 lut");
    let p3_lut_tex = upload_lut(&gpu.device, &gpu.queue, &p3_icc_lut);

    let targets = [
        ParityTarget {
            kind: TargetKind::Srgb,
            primaries: SRGB,
            transfer: Transfer::Srgb,
            cpu_lut: None,
            gpu_lut: None,
        },
        ParityTarget {
            kind: TargetKind::DisplayP3,
            primaries: DISPLAY_P3,
            transfer: Transfer::DISPLAY_P3,
            cpu_lut: None,
            gpu_lut: None,
        },
        ParityTarget {
            kind: TargetKind::AdobeRgbCompatible,
            primaries: ADOBE_RGB,
            transfer: Transfer::AdobeRgb,
            cpu_lut: None,
            gpu_lut: None,
        },
        ParityTarget {
            kind: TargetKind::Rec2020,
            primaries: REC2020,
            transfer: Transfer::Rec2020,
            cpu_lut: None,
            gpu_lut: None,
        },
        ParityTarget {
            kind: TargetKind::IccLut,
            primaries: DISPLAY_P3,
            transfer: Transfer::DISPLAY_P3,
            cpu_lut: Some(&p3_icc_lut),
            gpu_lut: Some(&p3_lut_tex),
        },
    ];

    let mut worst = WorstStats::default();
    check_g2_gpu_parity(&gpu, &targets, factor, &mut worst);
    check_g6_gpu_parity(
        &gpu,
        &[&targets[0], &targets[1], &targets[4]],
        &p3_icc,
        factor,
        &mut worst,
    );
    eprintln!(
        "TC-INT-COLOR-001 SUMMARY ({class:?}, factor={factor}): worst mean={:.4}, p95={:.4}, max={:.4}",
        worst.mean, worst.p95, worst.max
    );
}

// Kiểm tự thân harness (04_GOLDEN §4, §10): hệ số adapter-class và độ nhạy SSIM khi dịch 1 px.
#[test]
fn harness_adapter_class_and_ssim_sanity() {
    assert!((AdapterClass::Dgpu.factor() - 1.0).abs() < f64::EPSILON);
    assert!((AdapterClass::Legacy.factor() - 1.25).abs() < f64::EPSILON);
    assert!((AdapterClass::Igpu.factor() - 1.5).abs() < f64::EPSILON);
    assert!((AdapterClass::Software.factor() - 2.0).abs() < f64::EPSILON);

    let lab = decoded_lab(&g6_rgb_chart(), SRGB, Transfer::Srgb);
    assert!((ssim_lab(&lab, &lab, W as usize, H as usize) - 1.0).abs() < 1e-12);
    let mut shifted = lab.clone();
    shifted.rotate_right(1);
    assert!(ssim_lab(&lab, &shifted, W as usize, H as usize) < 0.99);
}

// TC-INT-PIPE-016 (AC-P04-11): Backend DX12 vs Vulkan trên cùng ảnh G2/G6, ΔE2000 mean ≤ 0,3.
#[test]
fn tc_int_pipe_016_dx12_vs_vulkan_parity() {
    let require = std::env::var("LITERAW_REQUIRE_DX12_VULKAN").as_deref() == Ok("1");
    let adapter_env = std::env::var("LITERAW_GPU_ADAPTER").ok();
    let dx12 = request_adapter_for(wgpu::Backends::DX12, adapter_env.as_deref());
    let vulkan = request_adapter_for(wgpu::Backends::VULKAN, adapter_env.as_deref());

    let (Some((dx_dev, dx_q, dx_info)), Some((vk_dev, vk_q, vk_info))) = (dx12, vulkan) else {
        assert!(
            !require,
            "LITERAW_REQUIRE_DX12_VULKAN=1 nhưng thiếu adapter DX12 hoặc Vulkan"
        );
        eprintln!(
            "SKIP tc_int_pipe_016_dx12_vs_vulkan_parity: máy chỉ có một backend (cần cả DX12 và Vulkan)"
        );
        return;
    };
    eprintln!("TC-INT-PIPE-016 DX12={dx_info:?} vs Vulkan={vk_info:?}");

    let dx_gpu = GpuCtx::new(dx_dev, dx_q);
    let vk_gpu = GpuCtx::new(vk_dev, vk_q);
    let cam_chart = g2_camera_chart(true);
    let dcp = synth_dcp();
    let srgb_t = make_output(TargetKind::Srgb, BitDepth::F32, false, None);
    let p3_icc = icc_bytes_for(TargetKind::DisplayP3).expect("p3 icc");
    let p3_icc_lut = IccTransformCache::default()
        .get_or_bake(&p3_icc)
        .expect("p3 lut");
    let p3_lut_t = make_output(TargetKind::IccLut, BitDepth::F32, false, Some(&p3_icc_lut));
    let dx_lut_tex = upload_lut(&dx_gpu.device, &dx_gpu.queue, &p3_icc_lut);
    let vk_lut_tex = upload_lut(&vk_gpu.device, &vk_gpu.queue, &p3_icc_lut);

    for cam in g2_cameras() {
        let p = with_dcp(
            &cam.source.resolve(&cam.params).expect("resolve"),
            &dcp,
            1.0,
        );
        for (label, out_t, dx_l, vk_l, prim, tr) in [
            ("srgb", &srgb_t, None, None, SRGB, Transfer::Srgb),
            (
                "p3_icc_lut",
                &p3_lut_t,
                Some(&dx_lut_tex),
                Some(&vk_lut_tex),
                DISPLAY_P3,
                Transfer::DISPLAY_P3,
            ),
        ] {
            let (_, dx_px) =
                dx_gpu.run_color_base_and_output(&cam_chart, &p, Some(&dcp), out_t, dx_l);
            let (_, vk_px) =
                vk_gpu.run_color_base_and_output(&cam_chart, &p, Some(&dcp), out_t, vk_l);
            assert!(
                dx_px.as_flattened().iter().all(|v| (0.0..=1.0).contains(v))
                    && vk_px.as_flattened().iter().all(|v| (0.0..=1.0).contains(v)),
                "{}/{label}: NaN/Inf/ngoài [0,1]",
                cam.name
            );
            let s = image_stats(
                &decoded_lab(&dx_px, prim, tr),
                &decoded_lab(&vk_px, prim, tr),
                None,
            );
            eprintln!("TC-INT-PIPE-016 {}/{label}: {s:?}", cam.name);
            assert!(
                s.mean <= 0.3,
                "TC-INT-PIPE-016 {}/{label}: DX12 vs Vulkan ΔE2000 mean {:.4} > 0.3",
                cam.name,
                s.mean
            );
        }
    }
}
