//! T-P03-19. Synthetic N04 regression and parity while the licensed G2 set is pending.

#![allow(clippy::expect_used)]

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::sync::Arc;

use demosaic_util::{BLACK, WB, WHITE, XTRANS, block_on, to_mosaic};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::graph::develop::{demosaic_l0, demosaic_l0_gpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{DemosaicNode, DemosaicSource, Quality};
use literaw_core::params::{DevelopParams, HlReconstruct};
use literaw_gpu::adapters::{Kind, Tier, classify_tier};
use literaw_gpu::develop::DevelopGpu;
use literaw_gpu::selftest::is_warp_adapter;
use tokio_util::sync::CancellationToken;
use wgpu::{Adapter, AdapterInfo, Backends, DeviceType, Instance, InstanceDescriptor};

const SIDE: u32 = 96;
const WIDTH: usize = SIDE as usize;
const BORDER: usize = 30;
const CORE: usize = WIDTH - BORDER * 2;
type Lab = [f64; 3];

struct Fixture {
    name: &'static str,
    node: DemosaicNode,
    xtrans: bool,
    reference: Vec<Lab>,
}

#[test]
fn demosaic_nightly() {
    let Some(adapters) = nightly_adapters() else {
        eprintln!("SKIP demosaic_nightly: no wgpu adapter");
        return;
    };
    let primary = open_gpu(&adapters[0]);

    let fixtures = fixtures();
    for fixture in &fixtures {
        let xtrans = fixture.xtrans;
        for quality in [Quality::Interactive, Quality::Settled] {
            let cpu = fixture.render_lab(quality, None);
            let gpu = fixture.render_lab(quality, Some(&primary));

            // TC-INT-PIPE-017 — all four full-resolution kernels must produce finite pixels on
            // the selected GPU, and the production GPU entry point must never fall back to CPU.
            let stats = image_stats(&gpu, &cpu, None);
            let (mean, p99) = if xtrans { (0.5, 1.5) } else { (0.3, 1.0) };
            let p95 = if xtrans {
                image_stats(&gpu, &cpu, Some(&non_edge_mask(&cpu))).p95
            } else {
                stats.p95
            };
            let factor = parity_factor(&adapters[0].get_info());
            eprintln!(
                "CPU/GPU {}/{quality:?}: {stats:?}, gated p95={p95:.6}",
                fixture.name
            );
            assert!(
                stats.count > 0
                    && stats.mean <= mean * factor
                    && p95 <= 0.5 * factor
                    && stats.p99 <= p99 * factor,
                "CPU/GPU {}/{quality:?}: {stats:?}, p95={p95:.6}, factor={factor}",
                fixture.name,
            );

            // TC-GOLD-DEMOS-004 — settled L0 regression proxy against an independent analytic
            // reference. Approved same-adapter-class G2 goldens are still required.
            if quality == Quality::Settled {
                let measured = interior(&gpu);
                let expected = interior(&fixture.reference);
                let stats = image_stats(&measured, &expected, None);
                let ssim = ssim_lstar(&measured, &expected);
                let (mean, p95, ssim_min) = if xtrans {
                    (0.10, 0.4, 0.998)
                } else {
                    (0.05, 0.2, 0.999)
                };
                eprintln!(
                    "TC-GOLD-DEMOS-004 synthetic {}: {stats:?}, SSIM={ssim:.6}",
                    fixture.name
                );
                assert!(stats.mean <= mean && stats.p95 <= p95 && ssim >= ssim_min);
            }
        }
    }

    // TC-INT-PIPE-016 — compare both backends on the same physical adapter with the fixed mean gate.
    if let Some(secondary) = adapters.get(1) {
        let vulkan = open_gpu(secondary);
        for fixture in &fixtures {
            for quality in [Quality::Interactive, Quality::Settled] {
                let dx = fixture.render_lab(quality, Some(&primary));
                let vk = fixture.render_lab(quality, Some(&vulkan));
                let stats = image_stats(&dx, &vk, None);
                eprintln!("TC-INT-PIPE-016 {}/{quality:?}: {stats:?}", fixture.name);
                assert!(stats.count > 0 && stats.mean <= 0.3);
            }
        }
    } else {
        eprintln!("SKIP TC-INT-PIPE-016: requires the dx12-vulkan lane");
    }
}

impl Fixture {
    fn render_lab(&self, quality: Quality, gpu: Option<&DevelopGpu>) -> Vec<Lab> {
        let mut params = DevelopParams::default();
        params.exposure.hl_reconstruct = HlReconstruct::Off;
        let cancel = CancellationToken::new();
        let image = if let Some(gpu) = gpu {
            demosaic_l0_gpu(&self.node, &params, quality, 0, &cancel, gpu)
                .expect("render N04 GPU")
                .unwrap_or_else(|| panic!("{}/{quality:?}: N04 GPU returned no image", self.name))
        } else {
            demosaic_l0(&self.node, &params, quality, 0, &cancel).expect("render N04 CPU")
        };
        assert_eq!([image.w, image.h], [SIDE, SIDE]);
        assert_eq!(image.data.len(), WIDTH * WIDTH);
        assert!(
            image.data.iter().flatten().all(|value| value.is_finite()),
            "{}/{quality:?}: N04 contains NaN or infinity",
            self.name,
        );
        let mt = Mt0::new().expect("MT-1");
        image
            .data
            .into_iter()
            .map(|[r, g, b, _]| {
                // The synthetic sensor's white-balanced RGB already uses Rec.2020 primaries.
                mt.mt1([r * WB[0], g * WB[1], b * WB[2]])
            })
            .collect()
    }
}

#[allow(clippy::cast_precision_loss)]
fn fixtures() -> [Fixture; 2] {
    let rgb: Vec<[f32; 3]> = (0..SIDE)
        .flat_map(|y| {
            (0..SIDE).map(move |x| {
                let u = x as f32 / SIDE as f32;
                let v = y as f32 / SIDE as f32;
                // A slanted luminance edge exercises the parity comparison outside the golden crop.
                let light = if x + y / 8 < 12 { 0.18 } else { 0.52 };
                [
                    light * (0.65 + 0.3 * u),
                    light * (0.7 + 0.2 * v),
                    light * (0.8 - 0.4 * u),
                ]
            })
        })
        .collect();
    let mt = Mt0::new().expect("MT-1");
    [
        ("Bayer RGGB", Cfa::Bayer([[0, 1], [1, 2]])),
        ("X-Trans", XTRANS),
    ]
    .map(|(name, cfa)| {
        let xtrans = matches!(cfa, Cfa::XTrans(_));
        let source = DemosaicSource {
            mosaic: to_mosaic(&rgb, SIDE, &cfa).into(),
            width: SIDE,
            height: SIDE,
            black_per_cfa: BLACK[..cfa.period().pow(2)].to_vec(),
            cfa,
            white: WHITE,
            wb_ref: WB,
            partial: false,
        };
        Fixture {
            name,
            node: DemosaicNode::after_open(Arc::new(source)),
            xtrans,
            reference: rgb.iter().map(|&pixel| mt.mt1(pixel)).collect(),
        }
    })
}

fn interior(lab: &[Lab]) -> Vec<Lab> {
    lab.chunks_exact(WIDTH)
        .skip(BORDER)
        .take(CORE)
        .flat_map(|row| row[BORDER..BORDER + CORE].iter().copied())
        .collect()
}

// Sobel(L*) > 10, dilated by one pixel (P03 golden manifest).
fn non_edge_mask(lab: &[Lab]) -> Vec<bool> {
    let luma = |x: usize, y: usize| lab[y * WIDTH + x][0];
    let mut keep = vec![true; lab.len()];
    for y in 1..WIDTH - 1 {
        for x in 1..WIDTH - 1 {
            let gx = luma(x + 1, y - 1) + 2.0 * luma(x + 1, y) + luma(x + 1, y + 1)
                - luma(x - 1, y - 1)
                - 2.0 * luma(x - 1, y)
                - luma(x - 1, y + 1);
            let gy = luma(x - 1, y + 1) + 2.0 * luma(x, y + 1) + luma(x + 1, y + 1)
                - luma(x - 1, y - 1)
                - 2.0 * luma(x, y - 1)
                - luma(x + 1, y - 1);
            if gx.hypot(gy) > 10.0 {
                for row in y - 1..=y + 1 {
                    keep[row * WIDTH + x - 1..=row * WIDTH + x + 1].fill(false);
                }
            }
        }
    }
    assert!(
        keep.contains(&true) && keep.contains(&false),
        "fixture must exercise the edge mask"
    );
    keep
}

fn ssim_lstar(measured: &[Lab], reference: &[Lab]) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let weights: Vec<f64> = (-5..=5)
        .map(|x| (-0.5 * (f64::from(x) / 1.5).powi(2)).exp())
        .collect();
    let norm = weights.iter().sum::<f64>().powi(2);
    let mut sum = 0.0;
    let mut windows = 0.0;
    for y in 0..=CORE - 11 {
        for x in 0..=CORE - 11 {
            let mut moments = [0.0; 5];
            for (dy, wy) in weights.iter().enumerate() {
                for (dx, wx) in weights.iter().enumerate() {
                    let index = (y + dy) * CORE + x + dx;
                    let (p, q) = (measured[index][0] / 100.0, reference[index][0] / 100.0);
                    let weight = wy * wx / norm;
                    for (moment, value) in moments.iter_mut().zip([p, q, p * p, q * q, p * q]) {
                        *moment += weight * value;
                    }
                }
            }
            let [ma, mb, aa, bb, ab] = moments;
            sum += ((2.0 * ma * mb + C1) * (2.0 * (ab - ma * mb) + C2))
                / ((ma * ma + mb * mb + C1) * (aa - ma * ma + bb - mb * mb + C2));
            windows += 1.0;
        }
    }
    sum / windows
}

fn enumerate(backends: Backends) -> (Instance, Vec<Adapter>) {
    let mut desc = InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    desc.flags.remove(wgpu::InstanceFlags::DEBUG);
    desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    let instance = Instance::new(desc);
    let adapters = block_on(instance.enumerate_adapters(backends));
    (instance, adapters)
}

fn nightly_adapters() -> Option<Vec<Adapter>> {
    let lane = std::env::var("LITERAW_DEMOSAIC_LANE").ok();
    match lane.as_deref() {
        None => enumerate(Backends::PRIMARY)
            .1
            .into_iter()
            .next()
            .map(|a| vec![a]),
        Some("llvmpipe") => {
            let adapter = enumerate(Backends::VULKAN)
                .1
                .into_iter()
                .find(|a| {
                    let info = a.get_info();
                    info.device_type == DeviceType::Cpu
                        && info.name.to_ascii_lowercase().contains("llvmpipe")
                })
                .expect("Vulkan llvmpipe is required");
            Some(vec![adapter])
        }
        Some("warp") => {
            let (instance, adapters) = enumerate(Backends::DX12);
            let is_warp = |a: &Adapter| {
                let info = a.get_info();
                info.device_type == DeviceType::Cpu && is_warp_adapter(&info.name, info.vendor)
            };
            let adapter = adapters
                .into_iter()
                .find(is_warp)
                .or_else(|| {
                    block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                        force_fallback_adapter: true,
                        ..Default::default()
                    }))
                    .ok()
                    .filter(is_warp)
                })
                .expect("DX12 WARP is required");
            Some(vec![adapter])
        }
        Some("dx12-vulkan") => {
            let discrete = |a: &Adapter| a.get_info().device_type == DeviceType::DiscreteGpu;
            // The runner must have an unambiguous discrete card. Do not compare two GPUs of the
            // same model by mistake, or silently substitute an integrated/software adapter.
            let mut dx = enumerate(Backends::DX12).1.into_iter().filter(discrete);
            let dx_adapter = dx.next().expect("DX12 discrete GPU is required");
            assert!(dx.next().is_none(), "multiple DX12 discrete GPUs");
            let mut vk = enumerate(Backends::VULKAN).1.into_iter().filter(discrete);
            let vk_adapter = vk.next().expect("Vulkan discrete GPU is required");
            assert!(vk.next().is_none(), "multiple Vulkan discrete GPUs");
            let (dx_info, vk_info) = (dx_adapter.get_info(), vk_adapter.get_info());
            assert_eq!(
                (dx_info.vendor, dx_info.device),
                (vk_info.vendor, vk_info.device),
                "the DX12 and Vulkan adapters must be the same GPU"
            );
            if !dx_info.device_pci_bus_id.is_empty() && !vk_info.device_pci_bus_id.is_empty() {
                assert_eq!(dx_info.device_pci_bus_id, vk_info.device_pci_bus_id);
            }
            Some(vec![dx_adapter, vk_adapter])
        }
        Some(lane) => panic!("unknown LITERAW_DEMOSAIC_LANE={lane}"),
    }
}

fn open_gpu(adapter: &Adapter) -> DevelopGpu {
    eprintln!("N04 adapter: {:?}", adapter.get_info());
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("open N04 GPU device");
    DevelopGpu::new(device, queue)
}

fn parity_factor(info: &AdapterInfo) -> f64 {
    match info.device_type {
        DeviceType::DiscreteGpu => {
            if classify_tier(&info.name, info.vendor, Kind::Discrete) == Tier::A {
                1.0
            } else {
                1.25
            }
        }
        DeviceType::IntegratedGpu => 1.5,
        _ => 2.0,
    }
}
