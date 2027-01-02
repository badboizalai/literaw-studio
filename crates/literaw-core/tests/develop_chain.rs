//! SPEC-P11 T-P11-19 (CHG-0085) — shared CPU Develop executor for preview and export.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

mod export_util;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use export_util::{gpu, identity};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::compare::SourceFrame;
use literaw_core::export::{
    DevelopTileSource, ExportRender, ExportSource, PyrError, RowInfo, RowSink, SinkErr,
    TileExporter,
};
use literaw_core::geom::{CropRect, GeomMap, VignetteParamsGpu};
use literaw_core::graph::registry::{DenoiseNode, SharpenNode};
use literaw_core::graph::{
    AdapterClass, CacheBudget, CacheEntry, CacheError, CacheKey, CachePayload, CacheStats,
    DevelopConfig, DevelopExecutor, ExecError, MemoryNodeCache, NodeCache, NodeExec, NodeId,
    NodeInput, PreviewRequest, Quality, RenderCtx, Roi, SourceColor,
};
use literaw_core::nodes::color_base::{ColorBaseNode, ColorBaseSource, WhiteBalanceNode};
use literaw_core::nodes::curve::node::CurveNode;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource};
use literaw_core::nodes::denoise::{DENOISE_IMPL, NoiseModel};
use literaw_core::nodes::exposure::{BaseEv, ExposureNode};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::nodes::grading::node::GradingNode;
use literaw_core::nodes::hsl::node::HslNode;
use literaw_core::nodes::output::{BitDepth, OutputNode, OutputTarget, OutputTransform};
use literaw_core::nodes::presence::PresenceNode;
use literaw_core::nodes::tone::ToneNode;
use literaw_core::optics::db::LensDb;
use literaw_core::optics::resolve::ImageLens;
use literaw_core::optics::{ExifLensQuery, TcaModel};
use literaw_core::params::{DemosaicMethod, DevelopParams, HlReconstruct, HslBand, WbMode};
use literaw_core::pyramid::{LinearImage, PreviewPyramid, downsample2x};
use literaw_core::stats::awb::seed_auto_wb;
use literaw_gpu::develop::{DevelopGpu, DevelopSource};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

// TC-GOLD-EXP-005, TC-INT-PIPE-001: the actual L0 export seed must match the CPU
// demosaic, including highlights crossing tile edges and nonuniform black levels.
#[test]
fn export_gpu_bayer_seed_matches_cpu() {
    use literaw_color::measure::{Mt0, image_stats};
    use literaw_core::graph::develop::{demosaic_l0, demosaic_l0_gpu};
    use literaw_gpu::nodes::demosaic::wgpu;
    use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};

    let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) else {
        eprintln!("SKIP GPU export seed parity: no wgpu adapter");
        return;
    };
    let (device, queue) = export_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let gpu = DevelopGpu::new(device, queue);
    let (w, h) = (547, 151);
    let mosaic = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if (497..527).contains(&x) && (52..85).contains(&y) {
                [18000, 7800, 11800][((x % 2) + (y % 2)) as usize]
            } else {
                (1100 + 11 * x + 17 * y + (x / 18 % 2) * 2500) as u16
            }
        })
        .collect();
    let node = DemosaicNode::after_open(Arc::new(DemosaicSource {
        mosaic,
        width: w,
        height: h,
        cfa: Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: vec![512.0, 576.0, 530.0, 600.0],
        white: 16383.0,
        wb_ref: [1.7, 1.0, 1.4],
        partial: false,
    }));
    let cancel = CancellationToken::new();
    let mt = Mt0::new().unwrap();
    let lab = |img: &LinearImage| {
        img.data
            .iter()
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    for method in [DemosaicMethod::Auto, DemosaicMethod::Rcd] {
        let mut params = DevelopParams::default();
        params.demosaic.method = method;
        params.exposure.hl_reconstruct = HlReconstruct::Opposed;
        let cpu = demosaic_l0(&node, &params, Quality::Export, 0, &cancel).unwrap();
        let got = demosaic_l0_gpu(&node, &params, Quality::Export, 0, &cancel, &gpu)
            .unwrap()
            .expect("Bayer must run on GPU");
        assert!(got.data.iter().flatten().all(|v| v.is_finite()));
        assert!(
            got.data
                .iter()
                .zip(&cpu.data)
                .all(|(a, b)| a[3].to_bits() == b[3].to_bits())
        );
        let stats = image_stats(&lab(&got), &lab(&cpu), None);
        eprintln!("export N04 {method:?} MT-1 {stats:?}");
        assert!(
            stats.mean <= 0.3 && stats.p95 <= 0.5 && stats.p99 <= 1.0,
            "{stats:?}"
        );
    }
    gpu.device().destroy();
    assert!(
        demosaic_l0_gpu(
            &node,
            &DevelopParams::default(),
            Quality::Export,
            0,
            &cancel,
            &gpu
        )
        .unwrap()
        .is_none(),
        "device loss must allow the CPU seed to run"
    );
}

// TC-GOLD-EXP-005, TC-INT-PIPE-001: X-Trans L0 export GPU seed matches CPU for M3 and M1.
#[test]
fn export_gpu_xtrans_seed_matches_cpu() {
    use literaw_color::measure::{Mt0, image_stats};
    use literaw_core::graph::develop::{demosaic_l0, demosaic_l0_gpu};
    use literaw_gpu::nodes::demosaic::wgpu;
    use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};

    const XTRANS: [[u8; 6]; 6] = [
        [1, 1, 0, 1, 1, 2],
        [1, 1, 2, 1, 1, 0],
        [2, 0, 1, 0, 2, 1],
        [1, 1, 2, 1, 1, 0],
        [1, 1, 0, 1, 1, 2],
        [0, 2, 1, 2, 0, 1],
    ];

    let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) else {
        eprintln!("SKIP GPU X-Trans export seed parity: no wgpu adapter");
        return;
    };
    let (device, queue) = export_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let gpu = DevelopGpu::new(device, queue);
    let (w, h) = (132, 96);
    let mosaic = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if (50..80).contains(&x) && (30..60).contains(&y) {
                [18000, 7800, 11800][usize::from(XTRANS[(y % 6) as usize][(x % 6) as usize])]
            } else {
                (1100 + 29 * x + 23 * y + (x / 12 % 2) * 2100) as u16
            }
        })
        .collect();
    let node = DemosaicNode::after_open(Arc::new(DemosaicSource {
        mosaic,
        width: w,
        height: h,
        cfa: Cfa::XTrans(XTRANS),
        black_per_cfa: vec![512.0; 36],
        white: 16383.0,
        wb_ref: [1.65, 1.0, 1.45],
        partial: false,
    }));
    let cancel = CancellationToken::new();
    let mt = Mt0::new().unwrap();
    let lab = |img: &LinearImage| {
        img.data
            .iter()
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    for method in [DemosaicMethod::Auto, DemosaicMethod::Markesteijn1] {
        let mut params = DevelopParams::default();
        params.demosaic.method = method;
        params.exposure.hl_reconstruct = HlReconstruct::Opposed;
        let cpu = demosaic_l0(&node, &params, Quality::Export, 0, &cancel).unwrap();
        let got = demosaic_l0_gpu(&node, &params, Quality::Export, 0, &cancel, &gpu)
            .unwrap()
            .expect("X-Trans must run on GPU");
        assert!(got.data.iter().flatten().all(|v| v.is_finite()));
        assert!(
            got.data
                .iter()
                .zip(&cpu.data)
                .all(|(a, b)| a[3].to_bits() == b[3].to_bits())
        );
        let stats = image_stats(&lab(&got), &lab(&cpu), None);
        eprintln!("export N04 X-Trans {method:?} MT-1 {stats:?}");
        assert!(
            stats.mean <= 0.3 && stats.p95 <= 0.5 && stats.p99 <= 1.0,
            "{stats:?}"
        );
    }
}

// TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-014: GPU N05..N13 tiled export matches GPU full
// frame and CPU reference, and falls back transparently to CPU when the GPU device is lost.
#[test]
fn export_gpu_working_tiles_match_full_frame_and_cpu() {
    use literaw_gpu::nodes::demosaic::wgpu;
    use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};

    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP GPU export working parity: no wgpu adapter");
        return;
    };
    let (w, h) = (256, 192);
    let img = Arc::new(synthetic_camera_image(w, h));
    let mut params = DevelopParams::default();
    params.exposure.ev = 0.4;
    params.tone.highlights = -35;
    params.tone.shadows = 30;
    params.tone.contrast = 18;
    params.curve.parametric.lights = 10;
    params.curve.parametric.darks = -8;
    params.presence.texture = 30;
    params.presence.clarity = 25;
    params.sharpen.amount = 50;
    params.sharpen.radius = 1.5;
    params.vibrance = 25;
    params.hsl.orange = HslBand { h: 8, s: -12, l: 6 };
    params.grading.shadows = literaw_core::params::Wheel {
        h: 215,
        s: 20,
        l: -5,
    };

    let map = identity((w, h));
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let exporter = TileExporter::new(&device, &queue);
    let cancel = CancellationToken::new();

    let run = |p: &DevelopParams, tile: u32, dev_gpu: Option<Arc<Mutex<DevelopGpu>>>| {
        let exec = make_executor(w.max(h), cache(), false);
        let mut src = exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&img)),
                p.clone(),
                render_ctx("export-gpu-working"),
                "export-gpu-working",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(&map);
        src.set_gpu(dev_gpu);
        let req = ExportRender {
            session: "export-gpu-working",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: src.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut src, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        sink.pixels
    };

    let shared_gpu = Arc::new(Mutex::new(DevelopGpu::new(device.clone(), queue.clone())));
    let srgb_u16_to_lab = |rgb: [u16; 3]| -> [f64; 3] {
        let lin = rgb.map(|c| Transfer::Srgb.decode(f64::from(c) / 65535.0));
        let d65_to_d50 = literaw_color::cat::bradford_xy(D65_XY, D50_XY).unwrap();
        let m = mat_mul(&d65_to_d50, &SRGB.rgb_to_xyz().unwrap());
        xyz_to_lab(mat_vec(&m, lin), D50_XY.to_xyz().unwrap())
    };
    let delta_e_u16 = |a: &[u8], b: &[u8]| -> (f64, f64, f64) {
        let mut deltas: Vec<f64> = a
            .chunks_exact(6)
            .zip(b.chunks_exact(6))
            .map(|(x, y)| {
                let px = |s: &[u8]| {
                    [
                        u16::from_le_bytes([s[0], s[1]]),
                        u16::from_le_bytes([s[2], s[3]]),
                        u16::from_le_bytes([s[4], s[5]]),
                    ]
                };
                delta_e_2000(srgb_u16_to_lab(px(x)), srgb_u16_to_lab(px(y)))
            })
            .collect();
        deltas.sort_by(f64::total_cmp);
        let max = deltas.last().copied().unwrap_or(0.0);
        let p95 = deltas[(95 * deltas.len()).div_ceil(100).saturating_sub(1)];
        let p99 = deltas[(99 * deltas.len()).div_ceil(100).saturating_sub(1)];
        (max, p95, p99)
    };
    let to_u8 = |u16_bytes: &[u8]| -> Vec<u8> {
        u16_bytes
            .chunks_exact(2)
            .map(|c| (u16::from_le_bytes([c[0], c[1]]) >> 8) as u8)
            .collect()
    };
    let u16_max_diff = |a: &[u8], b: &[u8]| -> u16 {
        a.chunks_exact(2)
            .zip(b.chunks_exact(2))
            .map(|(x, y)| {
                u16::from_le_bytes([x[0], x[1]]).abs_diff(u16::from_le_bytes([y[0], y[1]]))
            })
            .max()
            .unwrap_or(0)
    };
    let cpu_tiled = run(&params, 128, None);
    let gpu_tiled = run(&params, 128, Some(Arc::clone(&shared_gpu)));
    let gpu_full = run(&params, 512, Some(shared_gpu));

    let tf_max16 = u16_max_diff(&gpu_tiled, &gpu_full);
    let (tf_max, tf_p95, tf_p99) = delta_e_u16(&gpu_tiled, &gpu_full);
    let tf_ssim = ssim_luma(&to_u8(&gpu_tiled), 3, &to_u8(&gpu_full), 3);
    eprintln!(
        "export GPU tile vs full: max16={tf_max16}, ΔE00 max={tf_max:.4}, p95={tf_p95:.4}, p99={tf_p99:.4}, SSIM={tf_ssim:.6}"
    );
    assert!(
        tf_max16 <= 1 && tf_p99 <= 0.3 && tf_max <= 1.0,
        "tile vs full max16={tf_max16} ΔE00 p99={tf_p99} max={tf_max}"
    );

    let gc_max16 = u16_max_diff(&gpu_tiled, &cpu_tiled);
    let (gc_max, gc_p95, gc_p99) = delta_e_u16(&gpu_tiled, &cpu_tiled);
    let gc_ssim = ssim_luma(&to_u8(&gpu_tiled), 3, &to_u8(&cpu_tiled), 3);
    eprintln!(
        "export GPU vs CPU: max16={gc_max16}, ΔE00 max={gc_max:.4}, p95={gc_p95:.4}, p99={gc_p99:.4}, SSIM={gc_ssim:.6}"
    );
    assert!(
        gc_p95 <= 0.5 && gc_ssim >= 0.995,
        "GPU vs CPU ΔE00 p95={gc_p95} SSIM={gc_ssim}"
    );

    // Lost DevelopGpu must fall back transparently to CPU and match CPU bit-identically.
    if let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) {
        let (dead_dev, dead_queue) =
            export_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits: adapter.limits(),
                ..Default::default()
            }))
            .unwrap();
        let dead = DevelopGpu::new(dead_dev, dead_queue);
        dead.device().destroy();
        let fallback = run(&params, 128, Some(Arc::new(Mutex::new(dead))));
        assert_eq!(fallback, cpu_tiled, "lost GPU must fall back to CPU");
    }
}

// TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-014: tiled GPU N04N matches CPU reference
// across tile boundaries and preserves the CPU fallback when the GPU is lost.
#[test]
fn export_gpu_denoise_tiles_match_cpu_and_fallback() {
    use literaw_gpu::nodes::demosaic::wgpu;
    use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};

    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP GPU export denoise parity: no wgpu adapter");
        return;
    };
    let (w, h) = (900, 320); // spans multiple 768-px tiles to exercise halo + band stitching
    let mut img = synthetic_camera_image(w, h);
    let mut rng = 0x51a7_u32;
    for px in &mut img.data {
        for c in &mut px[..3] {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (f64::from(rng >> 16) / 65535.0 - 0.5) as f32 * 0.04;
            *c = (*c + n).max(0.0);
        }
    }
    let img = Arc::new(img);
    let mut params = DevelopParams::default();
    params.denoise.luma = 45;
    params.denoise.chroma = 55;
    params.exposure.ev = 0.25;

    let map = identity((w, h));
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let exporter = TileExporter::new(&device, &queue);
    let cancel = CancellationToken::new();

    let run = |dev_gpu: Option<Arc<Mutex<DevelopGpu>>>| {
        let exec = make_executor(w.max(h), cache(), true);
        let mut src = exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&img)),
                params.clone(),
                render_ctx("export-gpu-denoise"),
                "export-gpu-denoise",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(&map);
        src.set_gpu(dev_gpu);
        let req = ExportRender {
            session: "export-gpu-denoise",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: src.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile: 256,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut src, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        sink.pixels
    };

    let shared_gpu = Arc::new(Mutex::new(DevelopGpu::new(device.clone(), queue.clone())));
    let cpu = run(None);
    let gpu_out = run(Some(shared_gpu));
    let srgb_u16_to_lab = |rgb: [u16; 3]| -> [f64; 3] {
        let lin = rgb.map(|c| Transfer::Srgb.decode(f64::from(c) / 65535.0));
        let d65_to_d50 = literaw_color::cat::bradford_xy(D65_XY, D50_XY).unwrap();
        let m = mat_mul(&d65_to_d50, &SRGB.rgb_to_xyz().unwrap());
        xyz_to_lab(mat_vec(&m, lin), D50_XY.to_xyz().unwrap())
    };
    let mut deltas: Vec<f64> = gpu_out
        .chunks_exact(6)
        .zip(cpu.chunks_exact(6))
        .map(|(x, y)| {
            let px = |s: &[u8]| {
                [
                    u16::from_le_bytes([s[0], s[1]]),
                    u16::from_le_bytes([s[2], s[3]]),
                    u16::from_le_bytes([s[4], s[5]]),
                ]
            };
            delta_e_2000(srgb_u16_to_lab(px(x)), srgb_u16_to_lab(px(y)))
        })
        .collect();
    deltas.sort_by(f64::total_cmp);
    let max = deltas.last().copied().unwrap_or(0.0);
    let p95 = deltas[(95 * deltas.len()).div_ceil(100).saturating_sub(1)];
    let p99 = deltas[(99 * deltas.len()).div_ceil(100).saturating_sub(1)];
    let to_u8 = |b: &[u8]| -> Vec<u8> {
        b.chunks_exact(2)
            .map(|c| (u16::from_le_bytes([c[0], c[1]]) >> 8) as u8)
            .collect()
    };
    let ssim = ssim_luma(&to_u8(&gpu_out), 3, &to_u8(&cpu), 3);
    eprintln!(
        "export GPU N04N vs CPU (16-bit): ΔE00 max={max:.4}, p95={p95:.4}, p99={p99:.4}, SSIM={ssim:.6}"
    );
    assert!(
        p95 <= 0.5 && ssim >= 0.995,
        "GPU N04N vs CPU ΔE00 p95={p95} SSIM={ssim}"
    );

    if let Ok((adapter, _)) = acquire_adapter(&SelftestConfig::default()) {
        let (dead_dev, dead_queue) =
            export_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits: adapter.limits(),
                ..Default::default()
            }))
            .unwrap();
        let dead = DevelopGpu::new(dead_dev, dead_queue);
        dead.device().destroy();
        let fallback = run(Some(Arc::new(Mutex::new(dead))));
        assert_eq!(fallback, cpu, "lost GPU N04N must fall back to CPU");
    }
}

// ── Shared tracing warning capture (global subscriber avoids callsite-cache races) ──

static WARN_LOG: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static WARN_INSTALLED: OnceLock<()> = OnceLock::new();

struct WarnCapture;

struct FieldCollector(String);

impl Visit for FieldCollector {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        let _ = write!(self.0, "{}={value:?}", field.name());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        let _ = write!(self.0, "{}={value}", field.name());
    }
}

impl<S: Subscriber> Layer<S> for WarnCapture {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        if *event.metadata().level() != Level::WARN {
            return;
        }
        let mut fields = FieldCollector(String::new());
        event.record(&mut fields);
        if let Some(log) = WARN_LOG.get() {
            log.lock().unwrap().push(fields.0);
        }
    }
}

fn capture_warns<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
    static TEST_GUARD: Mutex<()> = Mutex::new(());
    let _guard = TEST_GUARD.lock().unwrap();
    let log = WARN_LOG.get_or_init(|| Mutex::new(Vec::new()));
    WARN_INSTALLED.get_or_init(|| {
        let _ = tracing::subscriber::set_global_default(
            tracing_subscriber::registry().with(WarnCapture),
        );
    });
    log.lock().unwrap().clear();
    let out = f();
    let captured = std::mem::take(&mut *log.lock().unwrap());
    (out, captured)
}

// ── Synthetic camera/image fixtures ──

fn camera_source() -> Arc<ColorBaseSource> {
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    Arc::new(ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm))
            .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: BaseEv::default(),
    })
}

fn noise_model() -> NoiseModel {
    NoiseModel {
        a: [1e-4, 1e-4, 1e-4],
        b: [1e-6, 1e-6, 1e-6],
        wb: [1.9, 1.0, 1.6],
        valid_bins: [8, 8, 8],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    }
}

fn render_ctx(hash: &str) -> RenderCtx {
    RenderCtx {
        source_fast_hash: hash.into(),
        decoder_version: "test-1".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

fn cache() -> Arc<MemoryNodeCache> {
    Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 256 << 20,
    }))
}

fn make_executor(
    long_edge_l0: u32,
    node_cache: Arc<dyn NodeCache>,
    with_noise: bool,
) -> Arc<DevelopExecutor> {
    Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::Raw(camera_source()),
                long_edge_l0,
                noise_model: with_noise.then(noise_model),
                cfa: Some(CfaKind::Bayer),
                lut_loader: None,
            },
            node_cache,
        )
        .unwrap(),
    )
}

/// Smooth synthetic camera-native RGBA image (wb_ref already removed, like post-N04) with
/// gradients, an orange patch on the left, a neutral grey patch on the right, and varied tones.
fn synthetic_camera_image(width: u32, height: u32) -> LinearImage {
    let wb = [1.9_f32, 1.0, 1.6];
    let mut data = Vec::with_capacity((width * height) as usize);
    for row in 0..height {
        let ny = (row as f32 + 0.5) / height as f32;
        for col in 0..width {
            let nx = (col as f32 + 0.5) / width as f32;
            // Balanced-space smooth colours, then divide by wb_ref to produce camera-native.
            let rgb = if (0.10..0.35).contains(&nx) && (0.20..0.75).contains(&ny) {
                // Warm orange / skin-like region
                [0.42, 0.20, 0.08]
            } else if (0.65..0.90).contains(&nx) && (0.20..0.75).contains(&ny) {
                // Neutral grey patch
                [0.18, 0.18, 0.18]
            } else {
                // Smooth luminance & hue ramp
                let base = 0.04 + 0.45 * ny;
                [
                    base * (0.7 + 0.6 * nx),
                    base * (0.85 + 0.2 * (1.0 - nx)),
                    base * (0.6 + 0.7 * (1.0 - nx)),
                ]
            };
            data.push([rgb[0] / wb[0], rgb[1] / wb[1], rgb[2] / wb[2], 0.0]);
        }
    }
    LinearImage {
        w: width,
        h: height,
        data,
    }
}

fn srgb_u8_to_lab(rgb: [u8; 3]) -> [f64; 3] {
    let lin = rgb.map(|c| Transfer::Srgb.decode(f64::from(c) / 255.0));
    let d65_to_d50 = literaw_color::cat::bradford_xy(D65_XY, D50_XY).unwrap();
    let m = mat_mul(&d65_to_d50, &SRGB.rgb_to_xyz().unwrap());
    xyz_to_lab(mat_vec(&m, lin), D50_XY.to_xyz().unwrap())
}

fn srgb_u8_to_linear_image(rgba_or_rgb: &[u8], channels: usize, w: u32, h: u32) -> LinearImage {
    let data = rgba_or_rgb
        .chunks_exact(channels)
        .map(|px| {
            [
                Transfer::Srgb.decode(f64::from(px[0]) / 255.0) as f32,
                Transfer::Srgb.decode(f64::from(px[1]) / 255.0) as f32,
                Transfer::Srgb.decode(f64::from(px[2]) / 255.0) as f32,
                1.0,
            ]
        })
        .collect();
    LinearImage { w, h, data }
}

fn linear_to_srgb_rgb8(img: &LinearImage) -> Vec<u8> {
    img.data
        .iter()
        .flat_map(|px| {
            [0, 1, 2].map(|c| {
                let e = Transfer::Srgb.encode(f64::from(px[c].clamp(0.0, 1.0)));
                (e * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
            })
        })
        .collect()
}

fn delta_e_stats(a_rgb: &[u8], a_ch: usize, b_rgb: &[u8], b_ch: usize) -> (f64, f64, f64) {
    let mut deltas: Vec<f64> = a_rgb
        .chunks_exact(a_ch)
        .zip(b_rgb.chunks_exact(b_ch))
        .map(|(a, b)| {
            delta_e_2000(
                srgb_u8_to_lab([a[0], a[1], a[2]]),
                srgb_u8_to_lab([b[0], b[1], b[2]]),
            )
        })
        .collect();
    deltas.sort_by(f64::total_cmp);
    let max = deltas.last().copied().unwrap_or(0.0);
    let p95 = deltas[(95 * deltas.len()).div_ceil(100).saturating_sub(1)];
    let p99 = deltas[(99 * deltas.len()).div_ceil(100).saturating_sub(1)];
    (max, p95, p99)
}

fn ssim_luma(a_rgb: &[u8], a_ch: usize, b_rgb: &[u8], b_ch: usize) -> f64 {
    let luma = |px: &[u8]| {
        0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])
    };
    let a: Vec<f64> = a_rgb.chunks_exact(a_ch).map(luma).collect();
    let b: Vec<f64> = b_rgb.chunks_exact(b_ch).map(luma).collect();
    let n = a.len() as f64;
    let mu_a = a.iter().sum::<f64>() / n;
    let mu_b = b.iter().sum::<f64>() / n;
    let mut var_a = 0.0;
    let mut var_b = 0.0;
    let mut cov = 0.0;
    for (&x, &y) in a.iter().zip(&b) {
        let da = x - mu_a;
        let db = y - mu_b;
        var_a += da * da;
        var_b += db * db;
        cov += da * db;
    }
    var_a /= n;
    var_b /= n;
    cov /= n;
    let c1 = (0.01 * 255.0_f64).powi(2);
    let c2 = (0.03 * 255.0_f64).powi(2);
    ((2.0 * mu_a * mu_b + c1) * (2.0 * cov + c2))
        / ((mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2))
}

#[derive(Default)]
struct RecordingSink {
    info: Option<RowInfo>,
    next_y: u32,
    pixels: Vec<u8>,
    finished: u32,
    aborted: u32,
    cancel_after_band: Option<(u32, CancellationToken)>,
}

impl RowSink for RecordingSink {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        self.info = Some(info);
        self.next_y = 0;
        self.pixels.clear();
        Ok(())
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        assert_eq!(y0, self.next_y, "bands must arrive in order");
        self.next_y += height;
        self.pixels.extend_from_slice(rows);
        if let Some((limit, tok)) = &self.cancel_after_band
            && self.next_y >= *limit
        {
            tok.cancel();
        }
        Ok(())
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        self.next_y = 0;
        self.pixels.clear();
        Ok(())
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        self.finished += 1;
        Ok(())
    }

    fn abort(&mut self) {
        self.aborted += 1;
    }
}

/// Cache wrapper that records inserted node IDs and fires `cancel` after `trigger` is inserted.
struct CancelOnNodeCache {
    inner: MemoryNodeCache,
    trigger: NodeId,
    cancel: CancellationToken,
    inserted: Mutex<Vec<NodeId>>,
}

impl NodeCache for CancelOnNodeCache {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>> {
        self.inner.get(key)
    }

    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError> {
        let id = entry.node;
        let out = self.inner.insert(key, entry)?;
        self.inserted.lock().unwrap().push(id);
        if id == self.trigger {
            self.cancel.cancel();
        }
        Ok(out)
    }

    fn evict_to(&self, target_bytes: u64) {
        self.inner.evict_to(target_bytes);
    }

    fn relieve(&self) {
        self.inner.relieve();
    }

    fn stats(&self) -> CacheStats {
        self.inner.stats()
    }

    fn clear_session(&self, session: &str) {
        self.inner.clear_session(session);
    }
}

// ── TC-INT-PYR-013 (T-P11-19): default params match calling every node one by one ──
#[test]
fn default_params_match_manual_node_by_node_chain() {
    let l0 = synthetic_camera_image(128, 96);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let level = 2u8;
    let l2 = pyramid.level(level).unwrap();
    let roi = Roi {
        x: 0,
        y: 0,
        w: l2.w,
        h: l2.h,
    };
    let map = identity((l2.w, l2.h));
    let params = DevelopParams::default();
    let ctx = render_ctx("b3:default");
    let cancel = CancellationToken::new();

    let node_cache = cache();
    let exec = make_executor(l0.w.max(l0.h), Arc::clone(&node_cache) as _, true);
    let req = PreviewRequest {
        params: &params,
        map: &map,
        ctx: &ctx,
        session: "s1",
        level,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &cancel,
    };
    let frame = exec.render_preview(&pyramid, &req).unwrap();
    assert_eq!((frame.width, frame.height), (l2.w, l2.h));
    assert_eq!(frame.rgba8.len(), (l2.w * l2.h * 4) as usize);
    assert!(!frame.out_of_bounds);

    // Second identical render hits cache cleanly (0 extra misses).
    let misses_after_first = node_cache.stats().misses;
    let frame2 = exec.render_preview(&pyramid, &req).unwrap();
    assert_eq!(frame.rgba8, frame2.rgba8);
    assert_eq!(node_cache.stats().misses, misses_after_first);

    // Manual sequential invocation of each node in registry order.
    let raw_rgba: Arc<[f32]> = l2.data.iter().flatten().copied().collect();
    let seed = Arc::new(CacheEntry::new(
        CachePayload::Cpu(raw_rgba),
        0,
        NodeId("N04"),
        level,
        String::new(),
    ));
    let run_one = |node: &dyn NodeExec, prev: Arc<CacheEntry>| -> Arc<CacheEntry> {
        Arc::new(
            node.run_cpu(
                &params,
                NodeInput {
                    inputs: &[prev],
                    roi,
                    level,
                    quality: Quality::Settled,
                    cancel: &cancel,
                },
            )
            .unwrap(),
        )
    };
    let src = camera_source();
    let e = run_one(&DenoiseNode::new(noise_model(), Some(CfaKind::Bayer)), seed);
    let e = run_one(&WhiteBalanceNode(Arc::clone(&src)), e);
    let e = run_one(&ColorBaseNode(Arc::clone(&src)), e);
    let e = run_one(&ExposureNode(src.base_ev), e);
    let e = run_one(&ToneNode::new(), e);
    let e = run_one(&CurveNode, e);
    let e = run_one(&PresenceNode::new(l0.w.max(l0.h)), e);
    let e = run_one(&SharpenNode, e);
    let e = run_one(&HslNode::new().unwrap(), e);
    let e = run_one(&GradingNode::new().unwrap(), e);
    let CachePayload::Cpu(working_rgb) = &e.payload else {
        panic!("expected f32 RGB");
    };
    let working_img = LinearImage {
        w: l2.w,
        h: l2.h,
        data: working_rgb
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2], 1.0])
            .collect(),
    };
    let warped = warp_cpu(&map, &working_img, WarpFilter::Lanczos3);
    let warped_rgb: Arc<[f32]> = warped
        .image
        .data
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let warped_entry = Arc::new(CacheEntry::new(
        CachePayload::Cpu(warped_rgb),
        0,
        NodeId("N17"),
        level,
        String::new(),
    ));
    let out_transform = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: true,
            },
            None,
        )
        .unwrap(),
    );
    let n18 = run_one(&OutputNode(out_transform), warped_entry);
    let CachePayload::CpuU16(codes) = &n18.payload else {
        panic!("expected u16 codes");
    };
    let manual_rgba: Vec<u8> = codes
        .chunks_exact(3)
        .flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255])
        .collect();

    assert_eq!(frame.rgba8, manual_rgba);
}

// ── TC-INT-PYR-013 (T-P11-19): exposure, HSL, and crop move the image in the right direction ──
#[test]
fn exposure_hsl_and_crop_change_output_in_expected_direction() {
    let l0 = synthetic_camera_image(128, 96);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let level = 1u8; // 64x48
    let dims = pyramid.dims(level);
    let base_map = identity(dims);
    let ctx = render_ctx("b3:edits");
    let cancel = CancellationToken::new();
    let node_cache = cache();
    let exec = make_executor(l0.w.max(l0.h), Arc::clone(&node_cache) as _, false);

    let render = |params: &DevelopParams, map: &GeomMap| {
        exec.render_preview(
            &pyramid,
            &PreviewRequest {
                params,
                map,
                ctx: &ctx,
                session: "s2",
                level,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
    };

    let mean_luma = |rgba: &[u8]| -> f64 {
        let sum: f64 = rgba
            .chunks_exact(4)
            .map(|p| {
                0.2126 * Transfer::Srgb.decode(f64::from(p[0]) / 255.0)
                    + 0.7152 * Transfer::Srgb.decode(f64::from(p[1]) / 255.0)
                    + 0.0722 * Transfer::Srgb.decode(f64::from(p[2]) / 255.0)
            })
            .sum();
        sum / (rgba.len() / 4) as f64
    };

    let base_params = DevelopParams {
        denoise: literaw_core::params::Denoise {
            chroma: 0,
            ..Default::default()
        },
        ..DevelopParams::default()
    };
    let base = render(&base_params, &base_map);

    // 1. Exposure +1 EV brightens, -1 EV darkens.
    let mut brighter = base_params.clone();
    brighter.exposure.ev = 1.0;
    let mut darker = base_params.clone();
    darker.exposure.ev = -1.0;
    let f_bright = render(&brighter, &base_map);
    let f_dark = render(&darker, &base_map);
    assert!(mean_luma(&f_bright.rgba8) > mean_luma(&base.rgba8) * 1.4);
    assert!(mean_luma(&f_dark.rgba8) < mean_luma(&base.rgba8) * 0.7);

    // 2. HSL orange saturation -80 desaturates the orange patch while preserving neutral grey.
    let mut hsl_p = base_params.clone();
    hsl_p.hsl.orange = HslBand { h: 0, s: -80, l: 0 };
    let hits_before = node_cache.stats().hits;
    let f_hsl = render(&hsl_p, &base_map);
    assert!(
        node_cache.stats().hits > hits_before,
        "changing only HSL must reuse upstream cached nodes"
    );
    let px_at = |frame: &literaw_core::graph::PreviewFrame, x: u32, y: u32| {
        let i = (y * frame.width + x) as usize * 4;
        [frame.rgba8[i], frame.rgba8[i + 1], frame.rgba8[i + 2]]
    };
    let chroma = |rgb: [u8; 3]| {
        let lab = srgb_u8_to_lab(rgb);
        (lab[1] * lab[1] + lab[2] * lab[2]).sqrt()
    };
    // Orange patch center (~u=0.22, v=0.5)
    let ox = (dims.0 as f32 * 0.22) as u32;
    let oy = dims.1 / 2;
    assert!(
        chroma(px_at(&f_hsl, ox, oy)) < chroma(px_at(&base, ox, oy)) - 5.0,
        "orange saturation -80 must visibly reduce chroma"
    );
    // Neutral grey patch center (~u=0.78, v=0.5)
    let gx = (dims.0 as f32 * 0.78) as u32;
    let g_base = px_at(&base, gx, oy);
    let g_hsl = px_at(&f_hsl, gx, oy);
    for c in 0..3 {
        assert!(
            (i16::from(g_base[c]) - i16::from(g_hsl[c])).abs() <= 1,
            "neutral grey must stay neutral under orange HSL"
        );
    }

    // 3. Crop to center 50%×50%: output size halves and matches the center of the uncropped frame.
    let mut crop_map = identity(dims);
    crop_map.crop = CropRect {
        x: 0.25,
        y: 0.25,
        w: 0.5,
        h: 0.5,
        angle_deg: 0.0,
    };
    crop_map.out_size = (dims.0 / 2, dims.1 / 2);
    let f_crop = render(&base_params, &crop_map);
    assert_eq!((f_crop.width, f_crop.height), (dims.0 / 2, dims.1 / 2));
    assert!(!f_crop.out_of_bounds);
    let crop_center = px_at(&f_crop, f_crop.width / 2, f_crop.height / 2);
    let base_center = px_at(&base, dims.0 / 2, dims.1 / 2);
    for c in 0..3 {
        assert!(
            (i16::from(crop_center[c]) - i16::from(base_center[c])).abs() <= 2,
            "cropped center {crop_center:?} must match uncropped center {base_center:?}"
        );
    }
}

// ── TC-GOLD-PYR-001 / TC-INT-PIPE-009 (REQ-P11-17): tiled export matches full-frame render ──
#[test]
fn tiled_export_matches_full_frame_render() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP tiled_export_matches_full_frame_render: no wgpu adapter");
        return;
    };
    let l0 = Arc::new(synthetic_camera_image(256, 192));
    let exec = make_executor(l0.w.max(l0.h), cache(), false);
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U8,
            dither: true,
        },
        None,
    )
    .unwrap();
    let ctx = render_ctx("b3:tile-vs-full");
    let cancel = CancellationToken::new();

    // Case A: local nodes + crop/rotate (exposure, curve, sharpen, HSL, grading).
    let mut local_params = DevelopParams::default();
    local_params.denoise.chroma = 0;
    local_params.exposure.ev = 0.4;
    local_params.curve.lift_blacks = 10;
    local_params.sharpen.amount = 40;
    local_params.hsl.orange = HslBand {
        h: 5,
        s: -25,
        l: 10,
    };
    local_params.vibrance = 20;
    let mut map = identity((l0.w, l0.h));
    map.crop = CropRect {
        x: 0.05,
        y: 0.05,
        w: 0.90,
        h: 0.90,
        angle_deg: 1.5,
    };
    map.out_size = (230, 172);

    let run_export = |params: &DevelopParams, tile_size: u32| -> Vec<u8> {
        let mut source: DevelopTileSource = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "exp",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "exp",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile: tile_size,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        sink.pixels
    };

    let tiled_local = run_export(&local_params, 128);
    let full_local = run_export(&local_params, 1024);
    let (max_de, _, _) = delta_e_stats(&tiled_local, 3, &full_local, 3);
    assert!(
        max_de <= 0.1,
        "local tile vs full ΔE00 max = {max_de:.5} > 0.1"
    );

    // Also compare tiled GPU export against pure-CPU full-frame render from the same executor.
    let cpu_full = exec
        .render_linear(
            &l0,
            &PreviewRequest {
                params: &local_params,
                map: &map,
                ctx: &ctx,
                session: "cpu-ref",
                level: 0,
                quality: Quality::Export,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap();
    let (_, _, p99_cpu) = delta_e_stats(&tiled_local, 3, &cpu_full.rgba8, 4);
    assert!(
        p99_cpu <= 0.3,
        "tiled GPU export vs CPU full ΔE00 p99 = {p99_cpu:.5} > 0.3"
    );

    // Case B: with global N08 tone (highlights/shadows) — shared bilateral grid keeps tiles seam-free.
    let mut global_params = local_params.clone();
    global_params.tone.highlights = -40;
    global_params.tone.shadows = 50;
    let tiled_global = run_export(&global_params, 128);
    let full_global = run_export(&global_params, 1024);
    let (max_g, _, p99_g) = delta_e_stats(&tiled_global, 3, &full_global, 3);
    assert!(
        p99_g <= 0.3,
        "global N08 tile vs full ΔE00 p99 = {p99_g:.5} (max = {max_g:.5}) > 0.3"
    );
}

// ── TC-GOLD-PYR-001 / TC-GOLD-PYR-002 (REQ-P11-17, -18): preview L2 ≈ downscaled export ──
#[test]
fn preview_l2_matches_downscaled_export_within_threshold() {
    let l0 = Arc::new(synthetic_camera_image(256, 192));
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let exec = make_executor(l0.w.max(l0.h), cache(), false);
    let ctx = render_ctx("b3:l2-vs-export");
    let cancel = CancellationToken::new();

    let mut params = DevelopParams::default();
    params.denoise.chroma = 0;
    params.sharpen.amount = 0; // focus on tone/color parity between L2 and L0
    params.exposure.ev = 0.3;
    params.tone.shadows = 30;
    params.tone.contrast = 15;
    params.hsl.orange = HslBand { h: 0, s: -20, l: 5 };
    params.vibrance = 15;

    let l2_dims = pyramid.dims(2);
    let l2_map = identity(l2_dims);
    let preview_l2 = exec
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &params,
                map: &l2_map,
                ctx: &ctx,
                session: "prev",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap();

    // Render L0 export through the same executor (TileExporter when GPU adapter is present,
    // otherwise CPU render_linear).
    let l0_map = identity((l0.w, l0.h));
    let export_lin = if let Some((device, queue)) = gpu() {
        let output = OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: true,
            },
            None,
        )
        .unwrap();
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "exp-l0",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "exp-l0",
            map: &l0_map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile: 128,
        };
        let mut sink = RecordingSink::default();
        TileExporter::new(&device, &queue)
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        srgb_u8_to_linear_image(&sink.pixels, 3, l0.w, l0.h)
    } else {
        let full = exec
            .render_linear(
                &l0,
                &PreviewRequest {
                    params: &params,
                    map: &l0_map,
                    ctx: &ctx,
                    session: "exp-l0",
                    level: 0,
                    quality: Quality::Export,
                    pyramid_gen: 0,
                    output: None,
                    cancel: &cancel,
                },
            )
            .unwrap();
        srgb_u8_to_linear_image(&full.rgba8, 4, l0.w, l0.h)
    };

    // Downscale L0 export to L2 via linear 2× box filter (REQ-P11-18).
    let export_l2_lin = downsample2x(&downsample2x(&export_lin));
    assert_eq!((export_l2_lin.w, export_l2_lin.h), l2_dims);
    let export_l2_rgb8 = linear_to_srgb_rgb8(&export_l2_lin);

    let (max_de, p95_de, _) = delta_e_stats(&preview_l2.rgba8, 4, &export_l2_rgb8, 3);
    let ssim = ssim_luma(&preview_l2.rgba8, 4, &export_l2_rgb8, 3);
    eprintln!(
        "preview L2 vs downscaled export: ΔE00 p95={p95_de:.4} max={max_de:.4} SSIM={ssim:.6}"
    );
    assert!(p95_de <= 1.0, "ΔE00 p95 = {p95_de:.4} > 1.0");
    assert!(ssim >= 0.98, "SSIM = {ssim:.6} < 0.98");
}

// ── TC-INT-PYR-008 (T-P11-19): cancellation stops early in preview and tiled export ──
#[test]
fn cancellation_stops_early_before_later_nodes_and_tiles() {
    let l0 = Arc::new(synthetic_camera_image(256, 192));
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let l2_dims = pyramid.dims(2);
    let map = identity(l2_dims);
    let ctx = render_ctx("b3:cancel");

    let mut params = DevelopParams::default();
    params.denoise.chroma = 0;
    params.exposure.ev = 0.5;
    params.hsl.orange = HslBand { h: 10, s: 20, l: 0 };

    // Subcase A: already cancelled before starting → 0 nodes execute.
    let pre_cache = cache();
    let exec_pre = make_executor(l0.w.max(l0.h), Arc::clone(&pre_cache) as _, false);
    let pre_cancel = CancellationToken::new();
    pre_cancel.cancel();
    let err = exec_pre
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &params,
                map: &map,
                ctx: &ctx,
                session: "c0",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &pre_cancel,
            },
        )
        .unwrap_err();
    assert!(matches!(err, ExecError::Cancelled));
    assert_eq!(pre_cache.stats().misses, 0);

    // Subcase B: cancel right after N06 finishes → N07, N11, N17, N18 never run.
    let mid_cancel = CancellationToken::new();
    let mid_cache = Arc::new(CancelOnNodeCache {
        inner: MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        }),
        trigger: NodeId("N06"),
        cancel: mid_cancel.clone(),
        inserted: Mutex::new(Vec::new()),
    });
    let exec_mid = make_executor(l0.w.max(l0.h), Arc::clone(&mid_cache) as _, false);
    let err = exec_mid
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &params,
                map: &map,
                ctx: &ctx,
                session: "c1",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &mid_cancel,
            },
        )
        .unwrap_err();
    assert!(matches!(err, ExecError::Cancelled));
    let ran = mid_cache.inserted.lock().unwrap().clone();
    assert!(ran.contains(&NodeId("N06")), "expected N06 to run: {ran:?}");
    for skipped in ["N07", "N11", "N17", "N18"] {
        assert!(
            !ran.contains(&NodeId(skipped)),
            "{skipped} must not run after cancel: {ran:?}"
        );
    }

    // Subcase C: cancel during tiled export stops before remaining tiles run.
    if let Some((device, queue)) = gpu() {
        let exp_cancel = CancellationToken::new();
        let l0_map = identity((l0.w, l0.h));
        let output = OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: true,
            },
            None,
        )
        .unwrap();
        let mut source = exec_pre.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "exp-cancel",
            0,
            false,
            exp_cancel.clone(),
        );
        let req = ExportRender {
            session: "exp-cancel",
            map: &l0_map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile: 128,
        };
        let mut sink = RecordingSink {
            cancel_after_band: Some((128, exp_cancel.clone())),
            ..Default::default()
        };
        let done_tiles = AtomicU32::new(0);
        let cancelled = AtomicBool::new(false);
        let res = TileExporter::new(&device, &queue).export(
            &req,
            &mut source,
            &mut sink,
            &exp_cancel,
            &|done, total| {
                done_tiles.store(done, Ordering::Relaxed);
                if done == 1 && total > 1 {
                    cancelled.store(true, Ordering::Relaxed);
                    exp_cancel.cancel();
                }
            },
        );
        assert!(matches!(res, Err(PyrError::Cancelled)), "{res:?}");
        assert_eq!(sink.aborted, 1);
        assert!(
            done_tiles.load(Ordering::Relaxed) < 4,
            "export must stop early after cancel"
        );
    }
}

// ── CHG-0085 (T-P11-19): unwired non-neutral nodes warn once; neutral stays silent ──
#[test]
fn unwired_non_neutral_nodes_warn_once_and_neutral_stays_silent() {
    let l0 = synthetic_camera_image(64, 48);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let dims = pyramid.dims(2);
    let map = identity(dims);
    let ctx = render_ctx("b3:warn");
    let cancel = CancellationToken::new();

    // Neutral params with a noise model → zero warnings.
    let exec_ok = make_executor(l0.w.max(l0.h), cache(), true);
    let neutral = DevelopParams::default();
    let (res, warns) = capture_warns(|| {
        exec_ok.render_preview(
            &pyramid,
            &PreviewRequest {
                params: &neutral,
                map: &map,
                ctx: &ctx,
                session: "w0",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
    });
    assert!(res.is_ok());
    assert!(warns.is_empty(), "neutral params must not warn: {warns:?}");

    // Non-neutral unwired nodes warn once each; second render emits no extra warnings.
    let exec_warn = make_executor(l0.w.max(l0.h), cache(), false);
    let mut dirty = DevelopParams::default();
    dirty.look.lut_id = Some("missing_lut".into());
    // N14 itself is wired; what this executor lacks is the AI plane.
    dirty.masks = vec![n14_ai_mask()];
    dirty.retouch.layers = vec![json!({"id": "r1", "type": "skin_smooth"})];
    dirty.effects.glow.amount = 35;

    let (res1, warns1) = capture_warns(|| {
        exec_warn.render_preview(
            &pyramid,
            &PreviewRequest {
                params: &dirty,
                map: &map,
                ctx: &ctx,
                session: "w1",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
    });
    assert!(res1.is_ok());
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for expected in ["N04N", "N13", "N14", "N15", "N16"] {
        let n = warns1
            .iter()
            .filter(|w| w.contains(&format!("node={expected}")))
            .count();
        counts.insert(expected, n);
        assert_eq!(
            n, 1,
            "expected exactly 1 warning for {expected}, got {n}: {warns1:?}"
        );
    }
    assert_eq!(counts.len(), 5);

    // Second render (with slightly different exposure to avoid full cache hit) must NOT re-warn.
    let mut dirty2 = dirty.clone();
    dirty2.exposure.ev = 0.25;
    let (res2, warns2) = capture_warns(|| {
        exec_warn.render_preview(
            &pyramid,
            &PreviewRequest {
                params: &dirty2,
                map: &map,
                ctx: &ctx,
                session: "w1",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
    });
    assert!(res2.is_ok());
    assert!(
        warns2.is_empty(),
        "unwired nodes must warn at most once per executor: {warns2:?}"
    );
}

// ── CHG-0085 (T-P11-19): WorkingRgb source runs post-N06 chain and warns on non-neutral WB ──
#[test]
fn working_rgb_source_runs_chain_and_warns_once_on_custom_wb() {
    let w = 32u32;
    let h = 24u32;
    let img = LinearImage {
        w,
        h,
        data: vec![[0.18, 0.18, 0.18, 1.0]; (w * h) as usize],
    };
    let exec = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: w,
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            cache(),
        )
        .unwrap(),
    );
    let map = identity((w, h));
    let ctx = render_ctx("b3:rgb");
    let cancel = CancellationToken::new();
    let base_p = DevelopParams::defaults_for(literaw_core::params::SourceKind::Rgb);
    let (base, warns_base) = capture_warns(|| {
        exec.render_linear(
            &img,
            &PreviewRequest {
                params: &base_p,
                map: &map,
                ctx: &ctx,
                session: "rgb",
                level: 0,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
    });
    assert!(warns_base.is_empty(), "{warns_base:?}");

    let mut custom_wb = base_p.clone();
    custom_wb.wb.mode = literaw_core::params::WbMode::Custom;
    custom_wb.exposure.ev = 1.0;
    let (bright, warns_wb) = capture_warns(|| {
        exec.render_linear(
            &img,
            &PreviewRequest {
                params: &custom_wb,
                map: &map,
                ctx: &ctx,
                session: "rgb",
                level: 0,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
    });
    assert_eq!(
        warns_wb.iter().filter(|w| w.contains("node=N05")).count(),
        1,
        "{warns_wb:?}"
    );
    assert!(bright.rgba8[0] > base.rgba8[0]);
}

// TC-UNIT-GEO-005, TC-GOLD-OPT-001: N02 uses the source origin at its edges
// and leaves both the raw clip mask and highlight classification at N01.
#[test]
fn vignette_demosaic_keeps_n01_clipping_and_source_coordinates() {
    let (w, h) = (1040u32, 520u32);
    let source = Arc::new(DemosaicSource {
        mosaic: vec![8100; (w * h) as usize].into(),
        width: w,
        height: h,
        cfa: Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: vec![100.0; 4],
        white: 10_100.0,
        wb_ref: [1.0; 3],
        partial: false,
    });
    let vignette = VignetteParamsGpu {
        center: [(w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0],
        r_norm: (w as f32).hypot(h as f32) / 2.0,
        v: 1.0,
        k: [-0.4, 0.0, 0.0, 0.0],
        enabled: 1,
        _pad: [0; 3],
    };
    let node = DemosaicNode::new(Arc::clone(&source)).with_vignette(vignette);
    let cancel = CancellationToken::new();
    let mut params = DevelopParams::default();
    params.exposure.hl_reconstruct = HlReconstruct::Clip;
    let run = |node: &DemosaicNode, roi| {
        let result = node
            .run_cpu(
                &params,
                NodeInput {
                    inputs: &[],
                    roi,
                    level: 0,
                    quality: Quality::Export,
                    cancel: &cancel,
                },
            )
            .unwrap();
        let CachePayload::Cpu(pixels) = result.payload else {
            panic!("expected CPU demosaic");
        };
        pixels
    };
    let full_roi = Roi { x: 0, y: 0, w, h };
    let half = run(&node, full_roi);
    let full = run(&node, full_roi);
    let crop = run(
        &node,
        Roi {
            x: w - 4,
            y: h - 4,
            w: 4,
            h: 4,
        },
    );
    let neutral = DemosaicNode::new(source);
    let _ = run(&neutral, full_roi);
    let neutral_full = run(&neutral, full_roi);
    let center = ((h / 2 * w + w / 2) * 4) as usize;
    let corner_r2 =
        (vignette.center[0].powi(2) + vignette.center[1].powi(2)) / vignette.r_norm.powi(2);
    let expected_corner = 0.8 / (1.0 - 0.4 * corner_r2);
    assert!((full[0] - expected_corner).abs() < 1e-5);
    assert!(half[0] > 1.25);
    assert!((full[center] - neutral_full[center]).abs() < 0.001);
    assert!(
        full.chunks_exact(4)
            .chain(half.chunks_exact(4))
            .all(|p| p[3].to_bits() == 0)
    );
    for (y, row) in crop.chunks_exact(16).enumerate() {
        let offset = ((h as usize - 4 + y) * w as usize + w as usize - 4) * 4;
        assert_eq!(row, &full[offset..offset + 16]);
    }

    assert_vignette_export_tiles(
        LinearImage {
            w,
            h,
            data: full.as_chunks::<4>().0.to_vec(),
        },
        params,
    );
}

// TC-INT-PIPE-010: same corrected seed at tile boundaries and in one full-frame pass.
fn assert_vignette_export_tiles(l0: LinearImage, mut params: DevelopParams) {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N02 tile parity: no wgpu adapter");
        return;
    };
    let map = identity((l0.w, l0.h));
    let exec = make_executor(l0.w, cache(), false);
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let l0 = Arc::new(l0);
    let cancel = CancellationToken::new();
    params.exposure.ev = -1.0;
    let render = |tile| {
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            render_ctx("b3:n02-tile-parity"),
            "n02-export",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "n02-export",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        assert_eq!(sink.pixels.len(), (l0.w * l0.h * 6) as usize);
        sink.pixels
    };
    let full = render(2048);
    assert!(render(512) == full, "512² tiles vs full-frame");
    assert!(render(1024) == full, "1024² tiles vs full-frame");
    eprintln!("N02 export 512² / 1024² / full: 0 LSB (sRGB 16-bit)");
}

// TC-INT-HEAL-004: the production tile source exposes the same ordered regions it renders.
#[test]
fn heal_tile_source_plans_transitive_reads_and_preserves_16_bit_pixels() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N04R tile parity: no wgpu adapter");
        return;
    };
    let l0 = Arc::new(synthetic_camera_image(1152, 160));
    let map = identity((l0.w, l0.h));
    let mut params = DevelopParams::default();
    params.denoise.chroma = 0;
    params.sharpen.amount = 0;
    params.heal.ops = [(920.5, 1080.5), (740.5, 920.5), (506.5, 740.5)]
        .into_iter()
        .enumerate()
        .map(|(i, (x, source))| {
            json!({
                "id": format!("01J{i:023}"),
                "mode": "clone", "enabled": true, "feather": 30, "opacity": 1,
                "shape": {"kind": "spot", "c": [x / 1152.0, 0.5], "r": 16.0 / 1152.0},
                "source": {"offset": [(source - x) / 1152.0, 0.0], "picked": "manual"}
            })
        })
        .collect();
    let ctx = render_ctx("heal-plan");
    let cancel = CancellationToken::new();
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let exporter = TileExporter::new(&device, &queue);
    let develop_gpu = Arc::new(Mutex::new(DevelopGpu::new(device.clone(), queue.clone())));
    let export = |tile| {
        let exec = make_executor(l0.w, cache(), false);
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "heal-plan",
            0,
            false,
            cancel.clone(),
        );
        if tile < 2048 {
            source.set_gpu(Some(Arc::clone(&develop_gpu)));
        }
        let regions = source.heal_regions(&map).unwrap();
        let halo = source.pre_n17_halo();
        if tile == 512 {
            let (_, tiles) = literaw_core::tiles::plan_export_tiles(&map, tile, 0, halo, &regions);
            assert!(tiles[0].n17_source_roi.w < 600);
            assert!(tiles[0].source_roi.x + tiles[0].source_roi.w > 1096);
        }
        let req = ExportRender {
            session: "heal-plan",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: halo,
            heal_ops: &regions,
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!(sink.info.unwrap().bits, 16);
        sink.pixels
    };
    let full = export(2048);
    for size in [512, 1024] {
        let tiled = export(size);
        assert_eq!(full.len(), tiled.len());
        let max_lsb = full
            .as_chunks::<2>()
            .0
            .iter()
            .zip(tiled.as_chunks::<2>().0)
            .map(|(&a, &b)| u16::from_le_bytes(a).abs_diff(u16::from_le_bytes(b)))
            .max()
            .unwrap();
        eprintln!("N04R {size} vs full: max 16-bit LSB={max_lsb}");
        assert!(max_lsb <= 1);
    }
}

// TC-INT-HEAL-004: a locked classic Remove is reported, not skipped (CHG-0076).
// A workspace test build unlocks the engine, so the answer must match what the render does.
#[test]
fn locked_classic_remove_reports_engine_unavailable() {
    let l0 = synthetic_camera_image(64, 48);
    let map = identity((l0.w, l0.h));
    let mut params = DevelopParams::default();
    params.denoise.chroma = 0; // no warning for the tests that count them
    let op = json!({
        "id": "01J00000000000000000000001", "mode": "remove", "engine": "classic",
        "shape": {"kind": "spot", "c": [0.5, 0.5], "r": 0.1},
        "enabled": true, "feather": 30, "opacity": 1
    });
    params.heal.ops = vec![op];
    let ctx = render_ctx("heal-locked");
    let cancel = CancellationToken::new();
    let render = |params: &DevelopParams| {
        make_executor(l0.w, cache(), false).render_linear(
            &l0,
            &PreviewRequest {
                params,
                map: &map,
                ctx: &ctx,
                session: "heal-locked",
                level: 0,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
    };
    match render(&params) {
        Ok(_) => assert!(!DevelopExecutor::heal_engine_unavailable(&params)),
        Err(e) => {
            assert!(e.to_string().contains("engine_unavailable"), "{e}");
            assert!(DevelopExecutor::heal_engine_unavailable(&params));
        }
    }

    params.heal.ops[0]["enabled"] = json!(false);
    assert!(!DevelopExecutor::heal_engine_unavailable(&params));
    render(&params).unwrap();
}

// TC-INT-PIPE-005, TC-INT-PIPE-010: N04N stays active on a compatible GPU preview
// and yields identical 16-bit output at both tile sizes with the registered halo.
#[test]
fn denoise_gpu_preview_and_export_tiles() {
    let l0 = Arc::new(synthetic_camera_image(1056, 144));
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let exec = make_executor(l0.w, cache(), true);
    let ctx = render_ctx("b3:denoise-tiles");
    let cancel = CancellationToken::new();
    let params = DevelopParams {
        denoise: literaw_core::params::Denoise {
            luma: 60,
            luma_detail: 35,
            ..DevelopParams::default().denoise
        },
        sharpen: literaw_core::params::Sharpen {
            amount: 0,
            ..DevelopParams::default().sharpen
        },
        ..DevelopParams::default()
    };
    let l2_map = identity(pyramid.dims(2));
    let preview = PreviewRequest {
        params: &params,
        map: &l2_map,
        ctx: &ctx,
        session: "denoise-preview",
        level: 2,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &cancel,
    };
    let gpu_frame = exec.gpu_frame_after_n04n(&preview).unwrap().unwrap();
    let level = pyramid.level(2).unwrap();
    let (key, denoised) = exec.gpu_camera_input(level, &preview).unwrap().unwrap();
    assert_ne!(denoised.as_chunks::<4>().0, level.data.as_slice());
    let (repeat_key, repeat) = exec.gpu_camera_input(level, &preview).unwrap().unwrap();
    assert_eq!(key, repeat_key);
    assert!(
        Arc::ptr_eq(&denoised, &repeat),
        "N04N output should hit the node cache"
    );
    let mut hq = params.clone();
    hq.demosaic.method = DemosaicMethod::Hq;
    let hq_preview = PreviewRequest {
        params: &hq,
        output: None,
        ..preview
    };
    let (hq_key, _) = exec.gpu_camera_input(level, &hq_preview).unwrap().unwrap();
    assert_ne!(
        key, hq_key,
        "chroma gains depend on the selected N04 method"
    );
    let mut off = params.clone();
    off.denoise.chroma = 0;
    off.denoise.luma = 0;
    let neutral = PreviewRequest {
        params: &off,
        output: None,
        ..preview
    };
    assert!(exec.gpu_camera_input(level, &neutral).unwrap().is_none());
    assert_eq!(exec.pre_n17_halo(&params), 126);

    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N04N tile parity: no wgpu adapter");
        return;
    };
    let mut renderer = DevelopGpu::new(device.clone(), queue.clone());
    let gpu_preview = renderer
        .render(
            &DevelopSource {
                key: 1,
                width: level.w,
                height: level.h,
                rgba: denoised.as_chunks::<4>().0,
            },
            &gpu_frame,
            false,
        )
        .unwrap();
    let cpu_preview = exec.render_preview(&pyramid, &preview).unwrap();
    let (max, p95, _) = delta_e_stats(&gpu_preview.rgba8, 4, &cpu_preview.rgba8, 4);
    let ssim = ssim_luma(&gpu_preview.rgba8, 4, &cpu_preview.rgba8, 4);
    eprintln!("N04N GPU/CPU preview: ΔE00 p95={p95:.4} max={max:.4}, SSIM={ssim:.6}");
    // REQ-P09-14: max 1.0, doubled for software adapters (04_GOLDEN AC-sw).
    let software = device.adapter_info().device_type == wgpu::DeviceType::Cpu;
    let max_limit = if software { 2.0 } else { 1.0 };
    assert!(ssim >= 0.995 && p95 <= 0.5 && max <= max_limit);
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let map = identity((l0.w, l0.h));
    let render = |params: &DevelopParams, tile| {
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "denoise-export",
            0,
            false,
            cancel.clone(),
        );
        let request = ExportRender {
            session: "denoise-export",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&request, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        assert_eq!(sink.pixels.len(), (l0.w * l0.h * 6) as usize);
        sink.pixels
    };
    let full = render(&params, 2048);
    assert_ne!(full, render(&off, 2048));
    assert!(render(&params, 512) == full, "512² tiles vs full-frame");
    assert!(render(&params, 1024) == full, "1024² tiles vs full-frame");
    eprintln!("N04N export 512² / 1024² / full: 0 LSB (sRGB 16-bit)");

    // TC-INT-DET-002, TC-INT-PIPE-010: a missing AI backend gives the same classic
    // pixels through the executor, including across tile boundaries.
    let mut ai = params.clone();
    ai.denoise.mode = literaw_core::params::DenoiseMode::Ai;
    ai.denoise.ai_strength = 73;
    let ai_preview = exec
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &ai,
                ..preview
            },
        )
        .unwrap();
    assert_eq!(ai_preview.rgba8, cpu_preview.rgba8);
    for tile in [512, 1024, 2048] {
        assert!(render(&ai, tile) == full, "AI fallback at tile size {tile}");
    }
    eprintln!("N04N AI fallback vs classic: 0 LSB across both tile sizes and full frame");
}

// TC-INT-PIPE-010: N04 (opposed) and N04N run once for the whole export and give the pixels of
// the separate nodes, at every tile size.
#[test]
fn raw_opposed_export_matches_separate_n04_and_n04n() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP raw_opposed_export_matches_separate_n04_and_n04n: no wgpu adapter");
        return;
    };
    let (w, h) = (700u32, 300u32);
    let raw = Arc::new(DemosaicSource {
        // Ramp into clipping, with a deterministic ripple for the denoiser.
        mosaic: (0..w * h)
            .map(|i| (200 + (i % w) * 16 + i * 7919 % 97).min(10_100) as u16)
            .collect(),
        width: w,
        height: h,
        cfa: Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: vec![100.0; 4],
        white: 10_100.0,
        wb_ref: [1.9, 1.0, 1.6],
        partial: false,
    });
    let cancel = CancellationToken::new();
    let mut params = DevelopParams::default();
    params.exposure.hl_reconstruct = HlReconstruct::Opposed;
    params.exposure.ev = -1.0;
    params.denoise.luma = 60;
    params.sharpen.amount = 0;
    let run = |node: &dyn NodeExec, inputs: &[Arc<CacheEntry>]| {
        let input = NodeInput {
            inputs,
            roi: Roi { x: 0, y: 0, w, h },
            level: 0,
            quality: Quality::Export,
            cancel: &cancel,
        };
        Arc::new(node.run_cpu(&params, input).unwrap())
    };
    let demosaic = DemosaicNode::new(Arc::clone(&raw));
    let _ = run(&demosaic, &[]); // the first render is half-size
    let n04 = run(&demosaic, &[]);
    let n04n = run(
        &DenoiseNode::new(noise_model(), Some(CfaKind::Bayer)),
        std::slice::from_ref(&n04),
    );
    let pixels = |entry: &CacheEntry| {
        let CachePayload::Cpu(px) = &entry.payload else {
            panic!("expected f32 RGBA");
        };
        px.as_chunks::<4>().0.to_vec()
    };
    let (before, after) = (pixels(&n04), pixels(&n04n));
    assert_ne!(before, after, "N04N must change this image");
    let linear = |data: &[[f32; 4]]| {
        ExportSource::Linear(Arc::new(LinearImage {
            w,
            h,
            data: data.to_vec(),
        }))
    };

    let map = identity((w, h));
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let export = |source, with_noise, tile| {
        let mut source = make_executor(w, cache(), with_noise).tile_source(
            source,
            params.clone(),
            render_ctx("b3:raw-opposed"),
            "raw-opposed",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "raw-opposed",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        sink.pixels
    };
    // Without a noise model the executor skips N04N, so this input is not denoised twice.
    let (expected, _) = capture_warns(|| export(linear(&after), false, 2048));
    for tile in [256, 2048] {
        assert!(
            export(ExportSource::Raw(Arc::clone(&raw)), true, tile) == expected,
            "RAW source, {tile}² tiles"
        );
        assert!(
            export(linear(&before), true, tile) == expected,
            "linear source, {tile}² tiles"
        );
    }
}

// TC-GOLD-TONE-004, TC-INT-TONE-004, TC-INT-PIPE-010: every signed Presence edit
// changes the output, with the same result across tile boundaries and full-frame rendering.
#[test]
fn presence_export_tiles_match_full_frame() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N10 export parity: no wgpu adapter");
        return;
    };
    let mut scene = synthetic_camera_image(1056, 544);
    for (i, pixel) in scene.data.iter_mut().enumerate() {
        let x = i % scene.w as usize;
        let y = i / scene.w as usize;
        let object = if (y % 448).abs_diff(70 + x % 67) < 16 {
            0.9
        } else {
            1.0
        };
        let texture = 1.0 + 0.05 * (x as f32 * 0.4).sin();
        for channel in &mut pixel[..3] {
            *channel = 0.55 * *channel * object * texture + 0.08;
        }
    }
    let l0 = Arc::new(scene);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let exec = make_executor(l0.w, cache(), false);
    let ctx = render_ctx("b3:presence-tiles");
    let cancel = CancellationToken::new();
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let map = identity((l0.w, l0.h));
    let level = pyramid.level(2).unwrap();
    let l2_map = identity(pyramid.dims(2));
    let mut renderer = DevelopGpu::new(device.clone(), queue.clone());
    let render = |params: &DevelopParams, tile| {
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&l0)),
            params.clone(),
            ctx.clone(),
            "presence-export",
            0,
            false,
            cancel.clone(),
        );
        let request = ExportRender {
            session: "presence-export",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&request, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!(sink.pixels.len(), (l0.w * l0.h * 6) as usize);
        sink.pixels
    };
    let mut neutral = DevelopParams::default();
    neutral.denoise.chroma = 0;
    neutral.sharpen.amount = 0;
    for (index, (texture, clarity, dehaze, shadows)) in [
        (100, 0, 0, 0),
        (-100, 0, 0, 0),
        (0, 100, 0, 0),
        (0, -100, 0, 0),
        (0, 0, 50, 0),
        (0, 0, -50, 0),
        (50, 40, 25, 35),
    ]
    .into_iter()
    .enumerate()
    {
        let mut params = neutral.clone();
        params.tone.shadows = shadows;
        let baseline = render(&params, 2048);
        params.presence.texture = texture;
        params.presence.clarity = clarity;
        params.presence.dehaze = dehaze;
        let full = render(&params, 2048);
        let label =
            format!("texture={texture} clarity={clarity} dehaze={dehaze} shadows={shadows}");
        assert!(
            baseline != full,
            "{label}: edit must affect full-frame output"
        );
        let request = PreviewRequest {
            params: &params,
            map: &l2_map,
            ctx: &ctx,
            session: "presence-preview",
            level: 2,
            quality: Quality::Settled,
            pyramid_gen: 0,
            output: None,
            cancel: &cancel,
        };
        let cpu = exec.render_preview(&pyramid, &request).unwrap();
        let gpu_frame = exec.gpu_frame(&request).unwrap();
        let preview = if dehaze == 0 {
            let gpu = renderer
                .render(
                    &DevelopSource {
                        key: index as u64,
                        width: level.w,
                        height: level.h,
                        rgba: &level.data,
                    },
                    &gpu_frame.unwrap(),
                    false,
                )
                .unwrap();
            let (max, p95, _) = delta_e_stats(&gpu.rgba8, 4, &cpu.rgba8, 4);
            let ssim = ssim_luma(&gpu.rgba8, 4, &cpu.rgba8, 4);
            eprintln!("N10 {label}, GPU/CPU L2: ΔE00 p95={p95:.4} max={max:.4}, SSIM={ssim:.6}");
            assert!(p95 <= 0.5 && ssim >= 0.995);
            gpu.rgba8
        } else {
            assert!(gpu_frame.is_none(), "{label}: dehaze uses the CPU preview");
            cpu.rgba8
        };
        let linear = LinearImage {
            w: l0.w,
            h: l0.h,
            data: full
                .as_chunks::<6>()
                .0
                .iter()
                .map(|pixel| {
                    let channel = |i| {
                        let code = u16::from_le_bytes([pixel[i], pixel[i + 1]]);
                        Transfer::Srgb.decode(f64::from(code) / 65535.0) as f32
                    };
                    [channel(0), channel(2), channel(4), 1.0]
                })
                .collect(),
        };
        let export_l2 = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&linear)));
        let (_, p95, _) = delta_e_stats(&preview, 4, &export_l2, 3);
        let ssim = ssim_luma(&preview, 4, &export_l2, 3);
        eprintln!("N10 {label}, preview/export L2: ΔE00 p95={p95:.4}, SSIM={ssim:.6}");
        assert!(p95 <= 1.0 && ssim >= 0.98);
        for size in [512, 1024] {
            let tiled = render(&params, size);
            let max = tiled
                .chunks_exact(2)
                .zip(full.chunks_exact(2))
                .map(|(a, b)| {
                    u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]]))
                })
                .max()
                .unwrap();
            eprintln!("N10 {label}, tile {size}: max {max} LSB");
            assert!(max <= 1, "{label}: tile {size} differs by {max} LSB");
        }
    }
}

// TC-UNIT-PRF-004, TC-INT-PIPE-010: a built-in ID can keep its spelling while
// its local LUT content or encoding changes. A cached N13 must follow the resource.
#[test]
fn n13_cache_tracks_the_resolved_lut() {
    use literaw_core::nodes::look::encode::InputSpace;

    let revision = Arc::new(AtomicU32::new(0));
    let current = Arc::clone(&revision);
    let image = synthetic_camera_image(48, 32);
    let executor = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::WorkingRgb,
            long_edge_l0: image.w,
            noise_model: None,
            cfa: None,
            lut_loader: Some(Arc::new(move |_| {
                let n = current.load(Ordering::Relaxed);
                let cube = n13_lut([[0.0; 3], if n == 2 { [0.85; 3] } else { [0.95; 3] }]);
                let space = if n == 0 {
                    InputSpace::DisplaySrgb
                } else {
                    InputSpace::SceneLogLiteraw
                };
                Some((cube, space))
            })),
        },
        cache(),
    )
    .unwrap();
    let mut params = DevelopParams::default();
    params.look.film_sim = Some("b_test_neg".into());
    params.denoise.chroma = 0;
    params.sharpen.amount = 0;
    let req = PreviewRequest {
        params: &params,
        map: &identity((image.w, image.h)),
        ctx: &render_ctx("b3:n13-resource"),
        session: "n13-resource",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &CancellationToken::new(),
    };
    let render = || executor.render_linear(&image, &req).unwrap().rgba8;
    let original = render();
    revision.store(1, Ordering::Relaxed);
    let reencoded = render();
    assert_ne!(original, reencoded, "encoding is part of the N13 cache key");
    revision.store(2, Ordering::Relaxed);
    assert_ne!(
        reencoded,
        render(),
        "LUT samples are part of the N13 cache key"
    );
    revision.store(0, Ordering::Relaxed);
    assert_eq!(original, render(), "the original result remains reusable");
}

fn n13_lut(data: [[f32; 3]; 2]) -> Arc<literaw_color::lut::CubeFile> {
    Arc::new(literaw_color::lut::CubeFile {
        title: None,
        shaper: Some(literaw_color::lut::Lut1d {
            size: 2,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data: data.into(),
        }),
        lut3d: None,
    })
}

// AC-P08-08, TC-INT-PRF-001, TC-UNIT-PRF-004, TC-INT-PIPE-010
#[test]
fn n13_order_amount_skin_and_tiles() {
    use literaw_color::oklab::OklabWork;
    use literaw_color::skin::protect_weight;
    use literaw_core::graph::registry::default_registry;
    use literaw_core::nodes::grading::{GradingResolved, masks::GRADING_CONSTS};
    use literaw_core::nodes::look::{LookResolved, encode::InputSpace};
    use literaw_core::params::SkinProtectScope;

    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N13 tile parity: no wgpu adapter");
        return;
    };
    let size = (1056, 32);
    let skin = [0.35, 0.20, 0.13];
    assert!(protect_weight(skin, None) > 0.25);
    let img = Arc::new(LinearImage {
        w: size.0,
        h: size.1,
        data: vec![[skin[0], skin[1], skin[2], 1.0]; (size.0 * size.1) as usize],
    });
    let film = (
        n13_lut([[0.02; 3], [0.94, 0.98, 1.0]]),
        InputSpace::SceneLogLiteraw,
    );
    let user = (
        n13_lut([[0.01; 3], [0.88, 0.94, 0.98]]),
        InputSpace::DisplayRec709G24,
    );
    let (film_lut, user_lut) = (film.clone(), user.clone());
    let exec = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: size.0,
                noise_model: None,
                cfa: None,
                lut_loader: Some(Arc::new(move |id| match id {
                    "b_test_neg" => Some(film_lut.clone()),
                    "u_test" => Some(user_lut.clone()),
                    _ => None,
                })),
            },
            cache(),
        )
        .unwrap(),
    );
    let cancel = CancellationToken::new();
    let ctx = render_ctx("b3:n13-tiles");
    let map = identity(size);
    let exporter = TileExporter::new(&device, &queue);
    let output = |bits| {
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits,
                dither: false,
            },
            None,
        )
        .unwrap()
    };
    let preview_output = Arc::new(output(BitDepth::U8));
    let export_output = output(BitDepth::U16);
    assert_eq!(
        default_registry().get(NodeId("N14")).unwrap().inputs[0],
        NodeId("N13")
    );
    let render = |p: &DevelopParams, tile| {
        let mut source = exec.tile_source(
            ExportSource::Linear(Arc::clone(&img)),
            p.clone(),
            ctx.clone(),
            "n13-export",
            0,
            false,
            cancel.clone(),
        );
        let req = ExportRender {
            session: "n13-export",
            map: &map,
            output: &export_output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!(sink.pixels.len(), (size.0 * size.1 * 6) as usize);
        sink.pixels
    };

    let mut p = DevelopParams::default();
    p.sharpen.amount = 0;
    p.denoise.chroma = 0;
    p.grading.global.s = 20;
    p.grading.global.h = 180;
    p.look.film_sim = Some("b_test_neg".into());
    p.look.lut_id = Some("u_test".into());
    p.look.amount = 65;
    p.look.skin_protect = 60;
    p.look.skin_protect_scope = SkinProtectScope::ColorStack;
    let graded = GradingResolved::from_params(&p.grading)
        .apply(
            &OklabWork::new().unwrap(),
            &GRADING_CONSTS,
            skin.map(f64::from),
        )
        .map(|v| v as f32);
    let reference = LookResolved {
        chain: vec![film, user],
        amount: 0.65,
        skin_protect: 0.60,
        skin_scope: SkinProtectScope::ColorStack,
    };
    let expected = reference.apply_with_color_stack(graded, skin, None);
    let rgb8 = preview_output
        .quantize(preview_output.encode(expected), 0, 0)
        .map(|v| v as u8);
    let preview = exec
        .render_linear(
            &img,
            &PreviewRequest {
                params: &p,
                map: &map,
                ctx: &ctx,
                session: "n13-preview",
                level: 0,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: Some(preview_output),
                cancel: &cancel,
            },
        )
        .unwrap();
    assert!(
        preview
            .rgba8
            .chunks_exact(4)
            .all(|pixel| pixel[..3] == rgb8)
    );
    let full = render(&p, 2048);
    let rgb16 = export_output
        .quantize(export_output.encode(expected), 0, 0)
        .map(|v| v as u16);
    let max_lsb = full
        .chunks_exact(2)
        .zip(rgb16.into_iter().cycle())
        .map(|(a, b)| u16::from_le_bytes([a[0], a[1]]).abs_diff(b))
        .max()
        .unwrap();
    assert!(
        max_lsb <= 1,
        "export differs from the reference by {max_lsb} LSB"
    );
    for tile in [512, 1024] {
        assert_eq!(
            render(&p, tile),
            full,
            "tile {tile} differs from full frame"
        );
    }
    std::mem::swap(&mut p.look.film_sim, &mut p.look.lut_id);
    assert_ne!(
        render(&p, 512),
        full,
        "the two input spaces and LUTs do not commute"
    );
    eprintln!(
        "N13 preview/reference: 0 LSB; 16-bit export/reference: {max_lsb} LSB; 512²/1024²/full: 0 LSB"
    );
}
// ── T-M01-17: N14 masks on both routes ──

fn n14_scene() -> LinearImage {
    let mut scene = synthetic_camera_image(1056, 544);
    for (i, pixel) in scene.data.iter_mut().enumerate() {
        let (x, y) = (i % scene.w as usize, i / scene.w as usize);
        // Auto Mask stops at fine detail that only L0 shows (SPEC-M01 verification §6), so the
        // part under that brush stays smooth.
        let amount = if x < 640 { 0.05 } else { 0.0 };
        let texture = 1.0 + amount * (x as f32 * 0.4).sin() * (y as f32 * 0.3).cos();
        for channel in &mut pixel[..3] {
            *channel = 0.6 * *channel * texture + 0.05;
        }
    }
    scene
}

/// Rotated by EXIF 6, then straightened and cropped, so S, O and V all differ.
fn n14_map(size: (u32, u32)) -> GeomMap {
    let mut geometry = DevelopParams::default().geometry;
    geometry.crop.x = 0.125;
    geometry.crop.y = 0.125;
    geometry.crop.w = 0.75;
    geometry.crop.h = 0.75;
    geometry.crop.angle = 2.0;
    GeomMap::of_image(
        &geometry,
        &literaw_core::compare::SourceFrame {
            size,
            exif: 6,
            focal_35mm: None,
        },
        None,
    )
}

fn with_fields(mut base: serde_json::Value, extra: &serde_json::Value) -> serde_json::Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

/// `lrs1` stroke through points of the O frame.
fn n14_stroke(points: &[[f32; 2]], extra: &serde_json::Value) -> serde_json::Value {
    use literaw_core::mask::stroke_codec::{QPoint, encode_quantized};
    let points: Vec<_> = points
        .iter()
        .map(|p| QPoint {
            x: (p[0] * 65535.0) as u16,
            y: (p[1] * 65535.0) as u16,
            p: 255,
        })
        .collect();
    with_fields(
        json!({
            "r": 0.08, "feather": 0.5, "flow": 1.0, "density": 1.0,
            "pts": encode_quantized(&points, false).unwrap()
        }),
        extra,
    )
}

/// A04 result with body skin on the upper half of the O frame.
fn n14_analysis(size: (u32, u32)) -> literaw_core::graph::develop::FeatureAnalysis {
    use literaw_core::analysis::mask_refine::{
        Affine2, Capability, MaskClass, MaskPlane, MaskSet, MaskSource,
    };
    use literaw_core::mask::{coord::RenderRegion, stroke::GuideSource};
    use literaw_core::params::mask::MaskError;
    struct Grey;
    impl GuideSource for Grey {
        fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(vec![[0.6, 0.0, 0.0]; (region.w * region.h) as usize])
        }
    }
    let plane = MaskPlane::new(
        32,
        64,
        Affine2 {
            m: [[1.0 / 32.0, 0.0, 0.0], [0.0, 1.0 / 64.0, 0.0]],
        },
        (0..64 * 32)
            .map(|i| if i / 32 < 32 { 255 } else { 0 })
            .collect::<Vec<u8>>()
            .into(),
        1.0,
        MaskSource::Classic,
    );
    literaw_core::graph::develop::FeatureAnalysis {
        key: [7; 32],
        source_size_l0: [size.0, size.1],
        coords: Arc::new(n14_map(size)),
        guide: Arc::new(Grey),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: 32,
            mask_h: 64,
            global: [(MaskClass::BodySkin, plane)].into(),
            faces: Vec::new(),
            face_owner: None,
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    }
}

fn n14_ai_mask() -> serde_json::Value {
    json!({
        "id": "m1", "type": "ai", "adjust": {"exposure": 1.0},
        "ai": {"task": "person", "classes": ["body_skin"], "model": "classic@1"}
    })
}

fn n14_params(masks: Vec<serde_json::Value>) -> DevelopParams {
    let mut p = DevelopParams::default();
    p.denoise.chroma = 0;
    p.sharpen.amount = 0;
    p.vibrance = 15;
    p.masks = masks;
    p
}

/// A mask list, a point of the O frame it must change and one it must leave alone.
struct N14Case(&'static str, Vec<serde_json::Value>, [f64; 2], [f64; 2]);

fn n14_cases() -> Vec<N14Case> {
    let radial = |id: &str, c: [f64; 2], extra: &serde_json::Value| {
        with_fields(
            json!({
                "id": id, "type": "radial", "c": c, "rx": 0.2, "ry": 0.16,
                "angle_deg": 20.0, "edge": 0.4
            }),
            extra,
        )
    };
    let brighter = json!({"exposure": 1.0});
    // The orange patch of the scene, as the eyedropper would read it after N06.
    let orange = {
        use literaw_core::nodes::color_base::color_base_px;
        let camera = [0.42 / 1.9, 0.20, 0.08 / 1.6].map(|v: f32| 0.6 * v + 0.05);
        let color = camera_source().resolve(&DevelopParams::default()).unwrap();
        let [l, a, b] = literaw_color::oklab::OklabWork::new()
            .unwrap()
            .from_work(color_base_px(camera, &color).map(f64::from));
        json!({"l": l, "a": a, "b": b})
    };
    vec![
        N14Case(
            "linear",
            vec![json!({
                "id": "m1", "type": "linear", "p0": [0.5, 0.3], "p1": [0.5, 0.6],
                "adjust": {"exposure": -1.0}
            })],
            [0.5, 0.25],
            [0.5, 0.7],
        ),
        N14Case(
            "radial",
            vec![radial("m1", [0.4, 0.4], &json!({"adjust": brighter}))],
            [0.4, 0.4],
            [0.5, 0.8],
        ),
        N14Case(
            "radial, feather in the tile",
            vec![radial(
                "m1",
                [0.4, 0.4],
                &json!({"feather": 55, "adjust": brighter}),
            )],
            [0.4, 0.4],
            [0.5, 0.8],
        ),
        N14Case(
            "radial, whole-image feather",
            vec![radial(
                "m1",
                [0.4, 0.4],
                &json!({"feather": 100, "adjust": brighter}),
            )],
            [0.4, 0.4],
            [0.5, 0.85],
        ),
        N14Case(
            "brush and erase",
            vec![json!({
                "id": "m1", "type": "brush", "adjust": brighter,
                "strokes": [
                    n14_stroke(&[[0.3, 0.3], [0.7, 0.7]], &json!({})),
                    n14_stroke(
                        &[[0.5, 0.5], [0.5, 0.501]],
                        &json!({"erase": true, "feather": 0.1})
                    )
                ]
            })],
            [0.32, 0.32],
            [0.5, 0.5],
        ),
        N14Case(
            "auto mask brush, smoothed",
            vec![json!({
                "id": "m1", "type": "brush", "adjust": brighter,
                "refine": {"contrast": 0.2, "smooth": 1.0},
                "strokes": [n14_stroke(
                    &[[0.5, 0.75], [0.5, 0.8]],
                    &json!({"auto_mask": true})
                )]
            })],
            [0.5, 0.77],
            [0.5, 0.4],
        ),
        N14Case(
            "luminance in a radial, whole-image feather",
            vec![json!({
                "id": "m1", "type": "luminance", "lo": 0.0, "hi": 1.0, "smooth": 0.2,
                "feather": 100, "adjust": {"exposure": -0.7},
                "components": [{
                    "cid": "c1", "op": "intersect", "type": "radial", "c": [0.4, 0.4],
                    "rx": 0.2, "ry": 0.16, "angle_deg": 0.0, "edge": 0.4
                }]
            })],
            [0.4, 0.4],
            [0.5, 0.85],
        ),
        N14Case(
            "colour of the orange patch",
            vec![json!({
                "id": "m1", "type": "color", "range": 0.15, "smooth": 0.05,
                "samples": [orange], "adjust": {"saturation": -100}
            })],
            [0.5, 0.22],
            [0.5, 0.78],
        ),
        N14Case("ai plane", vec![n14_ai_mask()], [0.5, 0.3], [0.5, 0.7]),
        N14Case(
            "overlapping clarity and dehaze",
            vec![
                radial(
                    "m1",
                    [0.45, 0.45],
                    &json!({"adjust": {"clarity": 50, "dehaze": 40, "sharpness": 40}}),
                ),
                radial(
                    "m2",
                    [0.55, 0.55],
                    &json!({"adjust": {
                        "dehaze": -40, "texture": 40, "noise": 60, "exposure": 0.3
                    }}),
                ),
            ],
            [0.4, 0.42],
            [0.8, 0.2],
        ),
    ]
}

// TC-GOLD-MASK-007, TC-INT-PIPE-010: every mask source reaches preview and export,
// changes the area of its alpha only and leaves no seam at either tile size.
#[test]
fn n14_masks_reach_preview_and_export_tiles() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N14 export parity: no wgpu adapter");
        return;
    };
    let l0 = Arc::new(n14_scene());
    let size = (l0.w, l0.h);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let mut exec = make_executor(l0.w, cache(), true);
    Arc::get_mut(&mut exec)
        .unwrap()
        .set_feature_analysis(n14_analysis(size));
    let ctx = render_ctx("b3:n14-tiles");
    let cancel = CancellationToken::new();
    let exporter = TileExporter::new(&device, &queue);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let map = n14_map(size);
    let l2_map = n14_map(pyramid.dims(2));
    let (width, height) = map.out_size;
    let develop_gpu = Arc::new(Mutex::new(DevelopGpu::new(device.clone(), queue.clone())));
    let export = |params: &DevelopParams, tile| {
        let mut source = exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&l0)),
                params.clone(),
                ctx.clone(),
                "n14-export",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(&map);
        if !params.masks.is_empty() {
            source.set_gpu(Some(Arc::clone(&develop_gpu)));
        }
        let request = ExportRender {
            session: "n14-export",
            map: &map,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&request, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!(sink.pixels.len(), (width * height * 6) as usize);
        let codes = sink.pixels.as_chunks::<2>().0;
        codes
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect::<Vec<_>>()
    };
    let at = |pixels: &[u16], uv: [f64; 2]| {
        let [x, y] = map
            .source_to_view(map.oriented_to_source(uv).unwrap())
            .unwrap();
        let i = (y as usize * width as usize + x as usize) * 3;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let baseline = export(&n14_params(Vec::new()), 2048);
    for N14Case(label, masks, inside, outside) in n14_cases() {
        let params = n14_params(masks);
        let full = export(&params, 2048);
        assert!(
            at(&full, inside)
                .iter()
                .zip(at(&baseline, inside))
                .any(|(a, b)| a.abs_diff(b) > 300),
            "{label}: no effect inside the mask"
        );
        assert_eq!(
            at(&full, outside),
            at(&baseline, outside),
            "{label}: changed outside the mask"
        );
        for tile in [512, 1024] {
            let max = export(&params, tile)
                .iter()
                .zip(&full)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            eprintln!("N14 {label}, tile {tile}: max {max} LSB");
            assert!(max <= 1, "{label}: tile {tile} differs by {max} LSB");
        }

        let request = PreviewRequest {
            params: &params,
            map: &l2_map,
            ctx: &ctx,
            session: "n14-preview",
            level: 2,
            quality: Quality::Settled,
            pyramid_gen: 0,
            output: None,
            cancel: &cancel,
        };
        assert!(exec.gpu_frame_after_n04n(&request).unwrap().is_none());
        let preview = exec.render_preview(&pyramid, &request).unwrap();
        // The crop rounds to whole pixels at each level, so compare the common area.
        let (cw, ch) = (preview.width.min(width / 4), preview.height.min(height / 4));
        let mut reduced = Vec::new();
        let mut shown = Vec::new();
        let mut unmasked = Vec::new();
        for y in 0..ch {
            for x in 0..cw {
                let reduce = |pixels: &[u16]| {
                    let mut sum = [0.0_f64; 3];
                    for i in 0..16 {
                        let p = (((y * 4 + i / 4) * width + x * 4 + i % 4) * 3) as usize;
                        for (s, code) in sum.iter_mut().zip(&pixels[p..p + 3]) {
                            *s += Transfer::Srgb.decode(f64::from(*code) / 65535.0) / 16.0;
                        }
                    }
                    sum.map(|v| (Transfer::Srgb.encode(v) * 255.0).round() as u8)
                };
                reduced.extend(reduce(&full));
                unmasked.extend(reduce(&baseline));
                let p = ((y * preview.width + x) * 4) as usize;
                shown.extend_from_slice(&preview.rgba8[p..p + 3]);
            }
        }
        // ΔE00 over the pixels the mask changes; the rest would hide a small mask.
        let touched = |pixels: &[u8]| -> Vec<u8> {
            let changed = reduced.chunks_exact(3).zip(unmasked.chunks_exact(3));
            let kept = pixels.chunks_exact(3).zip(changed);
            kept.filter(|(_, (a, b))| a != b)
                .flat_map(|(px, _)| px.to_vec())
                .collect()
        };
        let (_, p95, _) = delta_e_stats(&shown, 3, &reduced, 3);
        let (_, inside, _) = delta_e_stats(&touched(&shown), 3, &touched(&reduced), 3);
        let ssim = ssim_luma(&shown, 3, &reduced, 3);
        eprintln!(
            "N14 {label}, preview/export L2: ΔE00 p95={p95:.4}, masked p95={inside:.4}, SSIM={ssim:.6}"
        );
        assert!(p95 <= 1.0 && ssim >= 0.98, "{label}");
        // A colour key on an L2 pixel that mixes both sides of a hard edge is not the mean of the
        // keys at L0; those outline pixels are more than 5 % of the small patch.
        let limit = if label.starts_with("colour") {
            2.0
        } else {
            1.0
        };
        assert!(inside <= limit, "{label}: inside the mask");
    }
}

fn n14_late_request<'a>(
    params: &'a DevelopParams,
    map: &'a GeomMap,
    ctx: &'a RenderCtx,
    cancel: &'a CancellationToken,
) -> PreviewRequest<'a> {
    PreviewRequest {
        params,
        map,
        ctx,
        session: "n14-late",
        level: 2,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel,
    }
}

// TC-INT-MASK-003: a plane that is not there yet has no effect, even inverted, and is reported;
// the frame after it arrives shows it. Neutral and disabled masks keep every bit and the GPU path.
#[test]
fn n14_late_ai_plane_and_inactive_masks() {
    let l0 = n14_scene();
    let size = (l0.w, l0.h);
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let map = n14_map(pyramid.dims(2));
    let ctx = render_ctx("b3:n14-late");
    let cancel = CancellationToken::new();
    let mut exec = make_executor(l0.w, cache(), false);
    let render = |exec: &DevelopExecutor, masks| {
        let params = n14_params(masks);
        exec.render_preview(&pyramid, &n14_late_request(&params, &map, &ctx, &cancel))
            .unwrap()
            .rgba8
    };
    let baseline = render(&exec, Vec::new());
    let inverted = with_fields(n14_ai_mask(), &json!({"invert": true}));
    let (missing, warns) = capture_warns(|| render(&exec, vec![n14_ai_mask()]));
    assert!(missing == baseline, "a missing plane must have no effect");
    assert_eq!(warns.iter().filter(|w| w.contains("node=N14")).count(), 1);
    assert!(
        render(&exec, vec![inverted.clone()]) == baseline,
        "an inverted missing plane must not cover the image"
    );

    let disabled = with_fields(n14_ai_mask(), &json!({"enabled": false}));
    let neutral = json!({"id": "m2", "type": "linear", "p0": [0.0, 0.0], "p1": [1.0, 1.0]});
    let params = n14_params(vec![disabled, neutral]);
    let gpu_frame = exec.gpu_frame_after_n04n(&n14_late_request(&params, &map, &ctx, &cancel));
    assert!(gpu_frame.unwrap().is_some());
    assert_eq!(render(&exec, params.masks.clone()), baseline);

    Arc::get_mut(&mut exec)
        .unwrap()
        .set_feature_analysis(n14_analysis(size));
    let late = render(&exec, vec![n14_ai_mask()]);
    let late_inverted = render(&exec, vec![inverted]);
    assert!(late != baseline && late_inverted != baseline && late != late_inverted);
}

// TC-INT-PIPE-010: a range mask follows the global edit upstream of it, through a warm cache too.
#[test]
fn n14_range_alpha_follows_the_global_edit() {
    let l0 = n14_scene();
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, &l0).unwrap();
    let map = n14_map(pyramid.dims(2));
    let ctx = render_ctx("b3:n14-range");
    let cancel = CancellationToken::new();
    let render = |exec: &DevelopExecutor, ev, masks| {
        let mut params = n14_params(masks);
        params.exposure.ev = ev;
        exec.render_preview(
            &pyramid,
            &PreviewRequest {
                params: &params,
                map: &map,
                ctx: &ctx,
                session: "n14-range",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };
    for feather in [0, 100] {
        let bright = json!({
            "id": "m1", "type": "luminance", "lo": 0.75, "hi": 1.0, "smooth": 0.05,
            "feather": feather, "adjust": {"saturation": -100}
        });
        let changed = |exec: &DevelopExecutor, ev| {
            let with = render(exec, ev, vec![bright.clone()]);
            let without = render(exec, ev, Vec::new());
            let pairs = with.chunks_exact(4).zip(without.chunks_exact(4));
            let n = pairs.filter(|(a, b)| a != b).count();
            (with, n)
        };
        let warm = make_executor(l0.w, cache(), false);
        let (_, dark) = changed(&warm, -2.0);
        let (after, light) = changed(&warm, 1.0);
        eprintln!("N14 luminance feather={feather}: {dark} px at -2 EV, {light} px at +1 EV");
        assert!(light > dark + 1000);
        let fresh = make_executor(l0.w, cache(), false);
        assert!(after == changed(&fresh, 1.0).0, "stale range alpha");
    }
}
// TC-GOLD-TONE-001, TC-INT-PIPE-010 (T-P05-35): N05/N06 use the Auto WB statistics of the preview
// seed, the same in preview and tiled export, with the as-shot fallback.
#[test]
fn auto_wb_statistics_reach_preview_and_export() {
    // A grey ramp with a grey card under a light the as-shot multipliers [1.9, 1, 1.6] miss.
    let (w, h) = (256_u32, 192_u32);
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let card = (96..160).contains(&x) && (64..128).contains(&y);
            let g = if card {
                0.18
            } else {
                0.05 + 0.4 * x as f32 / w as f32
            };
            [g / 1.4, g, g / 2.2, 0.0]
        })
        .collect();
    let l0 = Arc::new(LinearImage { w, h, data });
    let mut pyramid = PreviewPyramid::new(w, h);
    pyramid.build_from(0, &l0).unwrap();

    let color = camera_source();
    let ctx = render_ctx("b3:auto-wb");
    let auto = seed_auto_wb(&ctx, &color, None, || Ok::<_, ()>(&pyramid)).unwrap();
    assert!(
        (auto.mul[0] - 1.4).abs() < 0.03 && (auto.mul[2] - 2.2).abs() < 0.05,
        "{:?}",
        auto.mul
    );
    // Same image and seed: no second statistics pass.
    let again = seed_auto_wb(&ctx, &color, None, || Err::<PreviewPyramid, _>(()));
    assert_eq!(again, Ok(auto));

    let mut exec = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::Raw(Arc::clone(&color)),
            long_edge_l0: w,
            noise_model: None,
            cfa: Some(CfaKind::Bayer),
            lut_loader: None,
        },
        cache(),
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let map = identity(pyramid.dims(2));
    let preview = |exec: &DevelopExecutor, mode: WbMode| {
        let mut params = DevelopParams::default();
        params.denoise.chroma = 0;
        params.sharpen.amount = 0;
        params.wb.mode = mode;
        let frame = exec
            .render_preview(
                &pyramid,
                &PreviewRequest {
                    params: &params,
                    map: &map,
                    ctx: &ctx,
                    session: "awb",
                    level: 2,
                    quality: Quality::Settled,
                    pyramid_gen: 0,
                    output: None,
                    cancel: &cancel,
                },
            )
            .unwrap();
        (params, frame.rgba8)
    };
    let (_, as_shot) = preview(&exec, WbMode::AsShot);
    // Statistics not supplied yet: as-shot, with a warning.
    let ((_, unfed), warns) = capture_warns(|| preview(&exec, WbMode::Auto));
    assert_eq!(unfed, as_shot);
    assert!(warns.iter().any(|w| w.contains("node=N05")), "{warns:?}");
    exec.set_auto_wb(Some(auto));
    let (params, corrected) = preview(&exec, WbMode::Auto);
    // Switching the mode back and forth reuses no stale node output.
    assert_eq!(preview(&exec, WbMode::AsShot).1, as_shot);
    let chroma = |rgba: &[u8]| {
        let start = (24 * 64 + 32) * 4;
        let lab = srgb_u8_to_lab([rgba[start], rgba[start + 1], rgba[start + 2]]);
        lab[1].hypot(lab[2])
    };
    assert!(
        chroma(&as_shot) > 8.0 && chroma(&corrected) <= 2.0,
        "grey card chroma as-shot {} auto {}",
        chroma(&as_shot),
        chroma(&corrected)
    );

    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP Auto WB export parity: no wgpu adapter");
        return;
    };
    let exec = Arc::new(exec);
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U8,
            dither: true,
        },
        None,
    )
    .unwrap();
    let mut source = exec.tile_source(
        ExportSource::Linear(Arc::clone(&l0)),
        params,
        ctx.clone(),
        "awb-export",
        0,
        false,
        cancel.clone(),
    );
    let l0_map = identity((w, h));
    let req = ExportRender {
        session: "awb-export",
        map: &l0_map,
        output: &output,
        lut: None,
        pre_n17_halo: source.pre_n17_halo(),
        heal_ops: &[],
        post: None,
        tile: 128,
    };
    let mut sink = RecordingSink::default();
    TileExporter::new(&device, &queue)
        .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
        .unwrap();
    let export = srgb_u8_to_linear_image(&sink.pixels, 3, w, h);
    let export = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&export)));
    let (_, p95, _) = delta_e_stats(&corrected, 4, &export, 3);
    assert!(p95 <= 1.0, "Auto WB preview vs export ΔE00 p95 = {p95:.4}");
}

// TC-GOLD-TONE-001: an image with no usable pixel (all clipped) falls back to as-shot.
#[test]
fn auto_wb_without_usable_pixels_is_as_shot() {
    let mut pyramid = PreviewPyramid::new(64, 64);
    pyramid
        .build_from(
            0,
            &LinearImage {
                w: 64,
                h: 64,
                data: vec![[1.0, 1.0, 1.0, 0.0]; 64 * 64],
            },
        )
        .unwrap();
    let color = camera_source();
    let auto = seed_auto_wb(&render_ctx("b3:clipped"), &color, None, || {
        Ok::<_, ()>(&pyramid)
    })
    .unwrap();
    assert_eq!(
        auto.mul.map(f32::to_bits),
        [1.9_f32, 1.0, 1.6].map(f32::to_bits)
    );
}

// TC-INT-SKIN-004, TC-INT-SKIN-005, TC-INT-PIPE-010 (T-R01-14): R01 skin_smooth + dnb_manual
// must run through DevelopExecutor (not pass through unchanged).
#[test]
fn n15_skin_retouch_runs_through_executor() {
    use literaw_core::mask::stroke_codec::{StrokePoint, encode as encode_stroke};
    let (w, h) = (320_u32, 160_u32);
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let l = 0.25
                + 0.02 * (x as f32 * 0.31).sin() * (y as f32 * 0.27).cos()
                + 0.03 * (x as f32 * 0.09 + y as f32 * 0.07).sin();
            [l + 0.045, l, l - 0.02, 0.0]
        })
        .collect();
    let l0 = Arc::new(LinearImage { w, h, data });
    let mut pyramid = PreviewPyramid::new(w, h);
    pyramid.build_from(0, &l0).unwrap();
    let map = identity(pyramid.dims(1));
    let ctx = render_ctx("b3:n15-skin-red");
    let cancel = CancellationToken::new();
    let exec = make_executor(w, cache(), false);

    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;
    let baseline = exec
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &base_params,
                map: &map,
                ctx: &ctx,
                session: "n15-skin",
                level: 1,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8;

    let mut params = base_params;
    params.masks.push(json!({
        "id": "m1",
        "type": "radial",
        "c": [0.35, 0.5],
        "rx": 0.25,
        "ry": 0.35,
        "angle_deg": 0.0,
        "edge": 0.8,
        "feather": 10
    }));
    let pts = encode_stroke(
        &[
            StrokePoint {
                u: [0.25, 0.5],
                pressure: 1.0,
            },
            StrokePoint {
                u: [0.45, 0.5],
                pressure: 1.0,
            },
        ],
        false,
        (w as f32, h as f32),
    )
    .unwrap();
    params.retouch.layers.push(json!({
        "id": "r_smooth",
        "type": "skin_smooth",
        "enabled": true,
        "opacity": 100,
        "mask": {"ref": "m1"},
        "params": {"mode": "highpass", "amount": 80, "texture": 50, "dnb": 40}
    }));
    params.retouch.layers.push(json!({
        "id": "r_dnb",
        "type": "dnb_manual",
        "enabled": true,
        "opacity": 100,
        "params": {
            "skin_only": false,
            "strokes": [{"sign": "dodge", "flow_pct": 10.0, "radius": 0.08, "feather": 80, "pts": pts}]
        }
    }));
    let edited = exec
        .render_preview(
            &pyramid,
            &PreviewRequest {
                params: &params,
                map: &map,
                ctx: &ctx,
                session: "n15-skin",
                level: 1,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8;
    assert_ne!(
        edited, baseline,
        "N15 R01 skin_smooth + dnb_manual must modify pixels through DevelopExecutor"
    );
}

// TC-INT-SKIN-004, TC-INT-SKIN-005, TC-INT-PIPE-010 (T-R01-14):
// Two faces crossing the 512 px tile boundary, modes A/B/C + combined D&B + dnb_manual with brush
// mask, neutral identity, face isolation, strength change (no stale cache), upstream edit order,
// tiled vs full-frame export (ΔE00 max ≤ 0.1), and L2 preview vs L0 export parity.
#[test]
fn n15_skin_two_faces_modes_dnb_tile_and_preview_export_parity() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            PointN, Pose, RectN,
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_core::{
        graph::develop::FeatureAnalysis,
        mask::{
            coord::{CoordMap, RenderRegion},
            stroke::GuideSource,
            stroke_codec::{StrokePoint, encode as encode_stroke},
        },
        params::mask::MaskError,
    };

    const W: u32 = 1152;
    const H: u32 = 256;

    struct Grid;
    impl CoordMap for Grid {
        fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
            let s = 2_f32.powi(i32::from(level));
            [x * s / W as f32, y * s / H as f32]
        }
        fn o_pixel_size(&self) -> [u32; 2] {
            [W, H]
        }
        fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
            Some([f64::from(u) * f64::from(W), f64::from(v) * f64::from(H)])
        }
    }
    impl GuideSource for Grid {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    // Two faces: Face 1 crosses x = 512 (320..704, W_f = 384), Face 2 is on the right (800..1056).
    let make_face = |id: u64, x0: f32, fw: f32| Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: x0 / W as f32,
            y: 32.0 / H as f32,
            w: fw / W as f32,
            h: 192.0 / H as f32,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: fw / 2.0,
        face_w_px: fw,
        face_h_px: 192.0,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    };
    let faces = Arc::new(FaceSet {
        faces: vec![make_face(1, 320.0, 384.0), make_face(2, 800.0, 256.0)],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });

    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / W as f32, 0.0, 0.0], [0.0, 1.0 / H as f32, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1_mask = vec![0u8; (W * H) as usize];
    let mut f2_mask = vec![0u8; (W * H) as usize];
    let mut owner = vec![255u8; (W * H) as usize];
    for y in 40..216 {
        for x in 336..688 {
            let i = (y * W + x) as usize;
            f1_mask[i] = 255;
            owner[i] = 0;
        }
        for x in 816..1040 {
            let i = (y * W + x) as usize;
            f2_mask[i] = 255;
            owner[i] = 1;
        }
    }
    let analysis = FeatureAnalysis {
        key: *blake3::hash(b"t-r01-14-two-faces").as_bytes(),
        source_size_l0: [W, H],
        coords: Arc::new(Grid),
        guide: Arc::new(Grid),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [7; 32],
            mask_w: W,
            mask_h: H,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [(MaskClass::FaceSkin, make_plane(f1_mask))].into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [(MaskClass::FaceSkin, make_plane(f2_mask))].into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    };

    // Gentle skin-tone scene with medium-frequency texture well below L2 Nyquist for clean parity.
    let data = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .map(|(x, y)| {
            let l = 0.28
                + 0.014 * (x as f32 * 0.08).sin() * (y as f32 * 0.07).cos()
                + 0.022 * (x as f32 * 0.035 + y as f32 * 0.025).sin();
            [l + 0.04, l, l - 0.02, 0.0]
        })
        .collect();
    let l0 = Arc::new(LinearImage { w: W, h: H, data });
    let mut pyramid = PreviewPyramid::new(W, H);
    pyramid.build_from(0, &l0).unwrap();
    let l2_map = identity(pyramid.dims(2));
    let ctx = render_ctx("b3:n15-skin-two-faces");
    let cancel = CancellationToken::new();

    let make_exec = |with_ai: bool| {
        let mut e = DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: W,
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            cache(),
        )
        .unwrap();
        if with_ai {
            e.set_feature_analysis(analysis.clone());
            e.set_face_set(Arc::clone(&faces));
        }
        Arc::new(e)
    };

    let render_l2 = |exec: &DevelopExecutor, params: &DevelopParams| {
        exec.render_preview(
            &pyramid,
            &PreviewRequest {
                params,
                map: &l2_map,
                ctx: &ctx,
                session: "r01-14",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };

    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;

    let exec = make_exec(true);
    let baseline = render_l2(&exec, &base_params);

    // 1. Missing analysis warns once and leaves baseline unchanged.
    let no_ai_exec = make_exec(false);
    let mut ai_only = base_params.clone();
    ai_only.retouch.layers.push(json!({
        "id": "r_a",
        "type": "skin_smooth",
        "enabled": true,
        "opacity": 100,
        "face_ref": {"faceId": "0000000000000001"},
        "ai": {"task": "face_parts", "classes": ["face_skin"]},
        "params": {"mode": "highpass", "amount": 60, "texture": 70, "dnb": 30}
    }));
    let (missing_out, warns) = capture_warns(|| render_l2(&no_ai_exec, &ai_only));
    assert_eq!(missing_out, baseline);
    assert!(warns.iter().any(|w| w.contains("node=N15")), "{warns:?}");

    // 2. Neutral layer (amount=0, dnb=0) is bit-identical to baseline.
    let mut neutral = base_params.clone();
    neutral.retouch.layers.push(json!({
        "id": "r_zero",
        "type": "skin_smooth",
        "enabled": true,
        "opacity": 100,
        "face_ref": {"faceId": "0000000000000001"},
        "ai": {"task": "face_parts", "classes": ["face_skin"]},
        "params": {"mode": "highpass", "amount": 0, "texture": 100, "dnb": 0}
    }));
    assert_eq!(render_l2(&exec, &neutral), baseline);

    // 3. Modes A (highpass), B (freqsep), C (neutral_gray) on Face 1 leave Face 2 bit-identical.
    let (l2_w, l2_h) = pyramid.dims(2);
    let face_slice = |rgba: &[u8], x0: u32, x1: u32| -> Vec<u8> {
        let mut out = Vec::new();
        for y in 12..l2_h - 12 {
            for x in x0..x1 {
                let i = (y * l2_w + x) as usize * 4;
                out.extend_from_slice(&rgba[i..i + 4]);
            }
        }
        out
    };
    let f1_base = face_slice(&baseline, 88, 168);
    let f2_base = face_slice(&baseline, 208, 256);
    let mut modes = Vec::new();
    for (mode, params_json) in [
        (
            "highpass",
            json!({"mode": "highpass", "amount": 75, "texture": 50, "dnb": 0}),
        ),
        (
            "freqsep",
            json!({"mode": "freqsep", "amount": 75, "texture": 50, "fs_low": 80, "fs_high": 60, "dnb": 30}),
        ),
        (
            "neutral_gray",
            json!({"mode": "neutral_gray", "amount": 50, "texture": 80, "dnb": 70}),
        ),
    ] {
        let mut p = base_params.clone();
        p.retouch.layers.push(json!({
            "id": format!("r_{mode}"),
            "type": "skin_smooth",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001"},
            "ai": {"task": "face_parts", "classes": ["face_skin"]},
            "params": params_json
        }));
        let out = render_l2(&exec, &p);
        assert_ne!(
            face_slice(&out, 88, 168),
            f1_base,
            "mode {mode} must change Face 1"
        );
        assert_eq!(
            face_slice(&out, 208, 256),
            f2_base,
            "mode {mode} must leave Face 2 bit-identical"
        );
        modes.push((mode, p, out));
    }

    // 4. Combined A+C + dnb_manual with brush mask crossing x = 512, strength change & upstream EV.
    let pts = encode_stroke(
        &[
            StrokePoint {
                u: [460.0 / W as f32, 0.5],
                pressure: 1.0,
            },
            StrokePoint {
                u: [564.0 / W as f32, 0.5],
                pressure: 1.0,
            },
        ],
        false,
        (W as f32, H as f32),
    )
    .unwrap();
    let make_combo = |amount: u8, ev: f32| {
        let mut p = base_params.clone();
        p.exposure.ev = ev;
        p.masks.push(json!({
            "id": "m1",
            "type": "brush",
            "strokes": [n14_stroke(
                &[[460.0 / W as f32, 0.5], [564.0 / W as f32, 0.5]],
                &json!({}),
            )]
        }));
        p.retouch.layers.push(json!({
            "id": "r_ac",
            "type": "skin_smooth",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001"},
            "ai": {"task": "face_parts", "classes": ["face_skin"]},
            "params": {"mode": "highpass", "amount": amount, "texture": 60, "dnb": 40}
        }));
        p.retouch.layers.push(json!({
            "id": "r_dnb",
            "type": "dnb_manual",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001"},
            "mask": {"ref": "m1"},
            "params": {
                "skin_only": true,
                "strokes": [{"sign": "dodge", "flow_pct": 8.0, "radius": 0.05, "feather": 80, "pts": pts}]
            }
        }));
        p
    };

    let p35 = make_combo(35, 0.0);
    let p75 = make_combo(75, 0.0);
    let out35 = render_l2(&exec, &p35);
    let out75 = render_l2(&exec, &p75);
    assert_ne!(out35, out75, "strength change must update output");
    let mut smooth_only = p75.clone();
    smooth_only.retouch.layers.pop();
    assert!(
        face_slice(&render_l2(&exec, &smooth_only), 88, 168) != face_slice(&out75, 88, 168),
        "masked manual D&B must change the smoothed face"
    );
    assert_eq!(
        out75,
        render_l2(&make_exec(true), &p75),
        "warm cache must match fresh executor"
    );
    let p75_ev = make_combo(75, 0.5);
    let out_ev = render_l2(&exec, &p75_ev);
    assert_ne!(out_ev, out75, "upstream exposure must feed N15");
    assert_eq!(out_ev, render_l2(&make_exec(true), &p75_ev));

    // 5. Export tiled (512²) vs full-frame (1536) and L2 preview vs shrunk L0 export parity.
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N15 R01 export parity: no wgpu adapter");
        return;
    };
    let output = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U8,
            dither: false,
        },
        None,
    )
    .unwrap();
    let l0_map = identity((W, H));
    let run_export = |params: &DevelopParams, tile: u32, output: &OutputTransform| -> Vec<u8> {
        let export_exec = make_exec(true);
        let mut source = export_exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&l0)),
                params.clone(),
                ctx.clone(),
                "r01-export",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(&l0_map);
        let req = ExportRender {
            session: "r01-export",
            map: &l0_map,
            output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        TileExporter::new(&device, &queue)
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        sink.pixels
    };
    let tiled = run_export(&p75, 512, &output);
    let tiled_1024 = run_export(&p75, 1024, &output);
    let full = run_export(&p75, 1536, &output);
    let (t_mean, t_p95, t_max) = delta_e_stats(&tiled, 3, &full, 3);
    eprintln!("N15 R01 tile(512) vs full: ΔE00 mean={t_mean:.6} p95={t_p95:.6} max={t_max:.6}");
    assert!(t_max <= 0.1, "tile vs full ΔE00 max={t_max:.6} > 0.1");
    assert_eq!(tiled, tiled_1024, "512 and 1024 tiles must match in 8-bit");
    let output16 = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U16,
            dither: false,
        },
        None,
    )
    .unwrap();
    let a = run_export(&p75, 512, &output16);
    let b = run_export(&p75, 1024, &output16);
    assert_eq!(a.len(), (W * H * 6) as usize);
    assert_eq!(a.len(), b.len());
    let lsb = a
        .as_chunks::<2>()
        .0
        .iter()
        .zip(b.as_chunks::<2>().0)
        .map(|(&x, &y)| u16::from_le_bytes(x).abs_diff(u16::from_le_bytes(y)))
        .max()
        .unwrap();
    eprintln!("N15 R01 512 vs 1024: {lsb} LSB (sRGB 16-bit)");
    assert!(lsb <= 1);

    // For the 384 px synthetic face, recover scene-linear pixels from the
    // 16-bit in-gamut export and measure P over two interior cheek rectangles.
    let mut natural = p35.clone();
    natural.retouch.layers.truncate(1);
    natural.retouch.layers[0]["params"] =
        serde_json::to_value(literaw_retouch::skin::SkinSmoothParams::default()).unwrap();
    let input = run_export(&base_params, 512, &output16);
    let natural = run_export(&natural, 512, &output16);
    let to_work = mat_mul(
        &literaw_color::primaries::REC2020.xyz_to_rgb().unwrap(),
        &SRGB.rgb_to_xyz().unwrap(),
    );
    let oklab = literaw_color::oklab::OklabWork::new().unwrap();
    let load_l = |pixels: &[u8]| {
        (32..224)
            .flat_map(|y| (320..704).map(move |x| (y * W + x) as usize * 6))
            .map(|i| {
                let rgb = [0, 2, 4].map(|c| {
                    let code = u16::from_le_bytes([pixels[i + c], pixels[i + c + 1]]);
                    Transfer::Srgb.decode(f64::from(code) / 65_535.0)
                });
                let work = mat_vec(&to_work, rgb).map(|c| c as f32);
                let scene = literaw_color::drt::inverse(work, &literaw_color::drt::DRT_V1);
                oklab.from_work(scene.map(f64::from))[0] as f32
            })
            .collect::<Vec<_>>()
    };
    let support = |x, y| (16..368).contains(&x) && (8..184).contains(&y);
    let cheek =
        |x, y| ((60..150).contains(&x) || (235..325).contains(&x)) && (95..156).contains(&y);
    let weights = |inside: fn(u32, u32) -> bool| {
        (0..192)
            .flat_map(|y| (0..384).map(move |x| f32::from(u8::from(inside(x, y)))))
            .collect::<Vec<_>>()
    };
    let support = weights(support);
    let pores = |l: &[f32]| {
        let b0 = literaw_retouch::skin::gauss::normalized_gaussian(l, &support, 384, 192, 2.3);
        l.iter().zip(b0).map(|(l, b)| l - b).collect::<Vec<_>>()
    };
    let before = load_l(&input);
    let after = load_l(&natural);
    let trs = literaw_retouch::skin::metrics::trs(&pores(&before), &pores(&after), &weights(cheek))
        .unwrap();
    eprintln!("N15 R01 natural on synthetic cheeks: TRS={trs:.6}");
    assert!(trs >= literaw_retouch::skin::TRS_MIN[2]);
    let edge = weights(|x, y| {
        ((14..18).contains(&x) || (366..370).contains(&x)) && (6..186).contains(&y)
            || ((6..10).contains(&y) || (182..186).contains(&y)) && (14..370).contains(&x)
    });
    let edge_dl = before
        .iter()
        .zip(&after)
        .zip(edge)
        .fold(0.0_f32, |max_dl, ((before, after), weight)| {
            max_dl.max(weight * (before - after).abs())
        });
    eprintln!("N15 R01 boundary: max |ΔL|={edge_dl:.6}");
    assert!(edge_dl <= 0.01);

    let shrunk = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&srgb_u8_to_linear_image(
        &tiled, 3, W, H,
    ))));
    let (p_mean, p_p95, _) = delta_e_stats(&out75, 4, &shrunk, 3);
    let ssim = ssim_luma(&out75, 4, &shrunk, 3);
    eprintln!(
        "N15 R01 preview L2 vs export L0: ΔE00 mean={p_mean:.4} p95={p_p95:.4} SSIM={ssim:.5}"
    );
    assert!(
        p_p95 <= 1.0 && p_mean <= 1.0 && ssim >= 0.98,
        "preview/export parity failed: mean={p_mean:.4} p95={p_p95:.4} ssim={ssim:.5}"
    );
    for (mode, params, preview) in modes {
        let export = run_export(&params, 512, &output);
        let reduced = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&srgb_u8_to_linear_image(
            &export, 3, W, H,
        ))));
        let (mean, p95, _) = delta_e_stats(&preview, 4, &reduced, 3);
        let ssim = ssim_luma(&preview, 4, &reduced, 3);
        eprintln!("N15 R01 {mode}: ΔE00 mean={mean:.4} p95={p95:.4}, SSIM={ssim:.5}");
        assert!(mean <= 1.0 && p95 <= 1.0 && ssim >= 0.98);
    }
}

// TC-UNIT-DEMOS-004: prep is keyed by the resolved algorithm, H and the N02 calibration.
#[test]
fn n04_prep_key_tracks_resolved_algorithm_and_highlight_mode() {
    use literaw_core::graph::develop::demosaic_seed_key;

    let source = Arc::new(DemosaicSource {
        mosaic: Arc::from([10_000; 64]),
        width: 8,
        height: 8,
        cfa: Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: vec![0.0; 4],
        white: 65_535.0,
        wb_ref: [1.0; 3],
        partial: false,
    });
    let ctx = render_ctx("n04-prep");
    let mut node = DemosaicNode::after_open(source);
    let mut params = DevelopParams::default();
    assert_ne!(
        demosaic_seed_key(&ctx, &node, &params, Quality::Settled, 2),
        demosaic_seed_key(&ctx, &node, &params, Quality::Export, 0),
        "Auto: RCD at fit, HQ for export"
    );
    let key = |p: &DevelopParams| demosaic_seed_key(&ctx, &node, p, Quality::Export, 0);
    let auto = key(&params);
    params.demosaic.method = DemosaicMethod::Hq;
    assert_eq!(auto, key(&params));
    params.demosaic.method = DemosaicMethod::Markesteijn3;
    assert_eq!(auto, key(&params));
    params.demosaic.method = DemosaicMethod::Rcd;
    let rcd = key(&params);
    assert_ne!(auto, rcd);
    params.exposure.hl_reconstruct = HlReconstruct::Clip;
    assert_ne!(rcd, key(&params));
    let clip = key(&params);
    params.exposure.ev = -1.0;
    assert_eq!(clip, key(&params));
    let mut vignette = VignetteParamsGpu::of_lens(None, (8, 8));
    (vignette.enabled, vignette.v, vignette.r_norm) = (1, 1.0, 4.0);
    node.set_vignette(vignette);
    let corrected = demosaic_seed_key(&ctx, &node, &params, Quality::Export, 0);
    assert_ne!(clip, corrected);
    vignette.r_norm = vignette.r_norm.next_up();
    node.set_vignette(vignette);
    assert_eq!(
        corrected,
        demosaic_seed_key(&ctx, &node, &params, Quality::Export, 0),
        "levels differ only in the rounding of the radius"
    );
}

// TC-GOLD-TONE-002, TC-INT-PIPE-010: a highlight crossing both export tile boundaries.
#[test]
fn n04_opposed_preserves_channels_and_recovers_scene_hue_across_tiles() {
    use literaw_color::oklab::OklabWork;
    use literaw_core::graph::develop::demosaic_l0;

    let (w, h) = (1056, 80);
    let scene = |x: u32| [1.7, 1.0, 0.8].map(|c| c * (0.3 + f64::from(x) * 0.00056));
    let cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    let mosaic: Vec<_> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            (scene(x)[usize::from(cfa.color_at(y, x))].min(1.0) * 65_535.0).round() as u16
        })
        .collect();
    let source = DemosaicSource {
        mosaic: Arc::from(mosaic),
        width: w,
        height: h,
        cfa,
        black_per_cfa: vec![0.0; 4],
        white: 65_535.0,
        wb_ref: [1.0; 3],
        partial: false,
    };
    let mut params = DevelopParams::defaults_for(literaw_core::params::SourceKind::Rgb);
    let cancel = CancellationToken::new();
    let vignette = VignetteParamsGpu::of_lens(None, (w, h));
    let node = DemosaicNode::after_open(Arc::new(source)).with_vignette(vignette);
    let off = demosaic_l0(&node, &params, Quality::Export, 0, &cancel).unwrap();
    params.exposure.hl_reconstruct = HlReconstruct::Opposed;
    let opposed = demosaic_l0(&node, &params, Quality::Export, 0, &cancel).unwrap();
    let oklab = OklabWork::new().unwrap();
    let mut errors = Vec::new();
    for (i, (before, after)) in off.data.iter().zip(&opposed.data).enumerate() {
        let bits = before[3] as u8;
        assert_eq!(after[3].to_bits(), before[3].to_bits());
        for c in 0..3 {
            if bits & (1 << c) == 0 {
                assert_eq!(before[c].to_bits(), after[c].to_bits());
            } else {
                assert!((before[c]..=8.0 * 0.995).contains(&after[c]));
            }
        }
        if bits == 1 {
            let rgb = [after[0], after[1], after[2]].map(f64::from);
            let hue = oklab.lch_from_work(rgb)[2];
            let gt = oklab.lch_from_work(scene((i % w as usize) as u32))[2];
            let diff = (hue - gt).abs().to_degrees();
            errors.push(diff.min(360.0 - diff));
        }
    }
    errors.sort_by(f64::total_cmp);
    let median = errors[errors.len() / 2];
    eprintln!(
        "N04 opposed: median hue error {median:.4}° over {} clipped pixels",
        errors.len()
    );
    assert!(median <= 10.0);
    assert_vignette_export_tiles(opposed, params);
}

// TC-INT-GEO-001, TC-GOLD-OPT-001: auto TCA enters the shared GeomMap only when the profile has
// none (REQ-P10-06); G, the reference channel, does not move.
#[test]
fn auto_tca_fills_only_what_the_profile_lacks() {
    let db = LensDb::parse(
        br#"<lensdatabase>
  <camera><maker>Literaw</maker><model>Synthetic</model><mount>fixed</mount><cropfactor>1</cropfactor></camera>
  <lens><maker>Literaw</maker><model>Fixture 35mm F4</model><mount>fixed</mount><cropfactor>1</cropfactor>
    <calibration><tca model="linear" focal="35" kr="1.001" kb="0.999"/></calibration>
  </lens>
</lensdatabase>"#,
    )
    .unwrap();
    let shot = ExifLensQuery {
        cam_maker: "Literaw".into(),
        cam_model: "Synthetic".into(),
        lens_model: None,
        focal_mm: Some(35.0),
        focal35_mm: None,
        aperture: Some(4.0),
        distance_m: None,
    };
    let size = (640, 480);
    let auto = TcaModel::Linear {
        k_r: 1.0016,
        k_b: 0.9984,
    };
    let never = || -> TcaModel { panic!("auto TCA must not run") };
    let found = ImageLens::new(&db, shot);
    let lens = DevelopParams::default().lens;
    let profile = found.resolve_with_auto_tca(&lens, size, never).unwrap();
    assert_eq!(
        profile.tca,
        TcaModel::Linear {
            k_r: 1.001,
            k_b: 0.999
        }
    );

    let mut off = lens.clone();
    off.ca = false;
    let resolved = found.resolve_with_auto_tca(&off, size, never).unwrap();
    assert_eq!(resolved.tca, TcaModel::None);
    let mut disabled = lens.clone();
    disabled.enable = false;
    assert!(
        found
            .resolve_with_auto_tca(&disabled, size, never)
            .is_none()
    );

    let mut manual = lens.clone();
    manual.profile_id = "none".into();
    let identity = TcaModel::Linear { k_r: 1.0, k_b: 1.0 };
    assert!(
        found
            .resolve_with_auto_tca(&manual, size, || identity)
            .is_none()
    );
    let resolved = found
        .resolve_with_auto_tca(&manual, size, || auto.clone())
        .unwrap();
    assert_eq!(resolved.tca, auto);
    assert!(resolved.vignette.is_none());

    let frame = SourceFrame {
        size,
        exif: 1,
        focal_35mm: None,
    };
    let geometry = DevelopParams::default().geometry;
    let map = GeomMap::of_image(&geometry, &frame, Some(resolved));
    let plain = GeomMap::of_image(&geometry, &frame, None);
    for v in [[10.5, 20.5], [600.5, 400.5]] {
        let [r, g, b] = map.view_to_source_rgb(v).unwrap();
        let reference = plain.view_to_source(v).unwrap();
        assert!((g[0] - reference[0]).abs() < 1e-6 && (g[1] - reference[1]).abs() < 1e-6);
        assert!((r[0] - 320.0 - 1.0016 * (g[0] - 320.0)).abs() < 1e-6);
        assert!((b[1] - 240.0 - 0.9984 * (g[1] - 240.0)).abs() < 1e-6);
    }
}

// TC-INT-FX-002
#[test]
fn n16_cpu_preview_uses_effects_and_bypasses_neutral() {
    let image = synthetic_camera_image(640, 128);
    let exec = make_executor(image.w, cache(), false);
    let map = identity((image.w, image.h));
    let ctx = render_ctx("b3:0123456789abcdef0123456789abcdef");
    let cancel = CancellationToken::new();
    let neutral = DevelopParams {
        denoise: literaw_core::params::Denoise {
            chroma: 0,
            ..DevelopParams::default().denoise
        },
        ..DevelopParams::default()
    };
    let render = |params: &DevelopParams| {
        exec.render_linear(
            &image,
            &PreviewRequest {
                params,
                map: &map,
                ctx: &ctx,
                session: "n16-preview",
                level: 0,
                quality: Quality::Interactive,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };
    let original = render(&neutral);
    let mut params = neutral.clone();
    params.effects.grain.size = 100;
    params.effects.grain.seed = 19;
    params.effects.vignette.midpoint = 0;
    assert_eq!(render(&params), original);

    for (grain, vignette) in [(60, 0), (0, -35), (60, -35)] {
        params.effects.grain.amount = grain;
        params.effects.vignette.amount = vignette;
        let (edited, warnings) = capture_warns(|| render(&params));
        assert!(edited != original, "grain={grain}, vignette={vignette}");
        assert_eq!(edited, render(&params));
        assert!(warnings.iter().all(|w| !w.contains("node=N16")));
    }
}

// TC-INT-FX-002
#[test]
fn n16_gpu_preview_and_resized_export_use_the_same_effects() {
    let size = (768, 256);
    let mut image = synthetic_camera_image(size.0, size.1);
    for (index, px) in image.data.iter_mut().enumerate() {
        let gray = 0.18 + 0.25 * (index / size.0 as usize) as f32 / size.1 as f32;
        *px = [gray / 1.9, gray, gray / 1.6, 1.0];
    }
    let image = Arc::new(image);
    let exec = make_executor(image.w, cache(), false);
    let ctx = render_ctx("b3:0123456789abcdef0123456789abcdef");
    let cancel = CancellationToken::new();
    let mut params = DevelopParams::default();
    params.denoise.chroma = 0;
    params.sharpen.amount = 0;
    params.effects.grain.size = 100;
    params.effects.vignette.midpoint = 0;
    let mut map = identity(size);
    map.crop = CropRect {
        x: 0.125,
        y: 0.125,
        w: 0.75,
        h: 0.625,
        angle_deg: 3.0,
    };
    map.out_size = (576, 160);
    let (resized, _) = literaw_core::nodes::output_sharpen::apply_export_resize(&map, (288, 80));
    let output = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .unwrap(),
    );
    let request = PreviewRequest {
        params: &params,
        map: &resized,
        ctx: &ctx,
        session: "n16-resize",
        level: 0,
        quality: Quality::Export,
        pyramid_gen: 0,
        output: Some(Arc::clone(&output)),
        cancel: &cancel,
    };
    let neutral_cpu = exec.render_linear(&image, &request).unwrap().rgba8;
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N16 GPU and tiled export parity: no wgpu adapter");
        return;
    };
    let exporter = TileExporter::new(&device, &queue);
    let mut gpu = DevelopGpu::new(device.clone(), queue.clone());
    let export_gpu = Arc::new(Mutex::new(DevelopGpu::new(device, queue)));
    let src = DevelopSource {
        key: 1,
        width: image.w,
        height: image.h,
        rgba: &image.data,
    };
    let mut render_gpu = |params: &DevelopParams| {
        let frame = exec
            .gpu_frame(&PreviewRequest {
                params,
                output: request.output.clone(),
                ..request
            })
            .unwrap()
            .expect("N16 should use WGSL");
        gpu.render(&src, &frame, false).unwrap().rgba8
    };
    let wgsl_baseline = render_gpu(&params);
    let export = |params: &DevelopParams, tile, geometry: &GeomMap| {
        let mut source = exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&image)),
                params.clone(),
                ctx.clone(),
                "n16-export",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(geometry)
            .with_gpu(Arc::clone(&export_gpu));
        let req = ExportRender {
            session: "n16-export",
            map: &resized,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        sink.pixels
    };
    for (grain, vignette) in [(60, 0), (0, -35), (60, -35)] {
        let mut edited = params.clone();
        edited.effects.grain.amount = grain;
        edited.effects.vignette.amount = vignette;
        let gpu = render_gpu(&edited);
        let cpu = exec
            .render_linear(
                &image,
                &PreviewRequest {
                    params: &edited,
                    output: request.output.clone(),
                    ..request
                },
            )
            .unwrap()
            .rgba8;
        assert_ne!(gpu, wgsl_baseline);
        assert_ne!(cpu, neutral_cpu);
        let (max, p95, _) = delta_e_stats(&gpu, 4, &cpu, 4);
        let ssim = ssim_luma(&gpu, 4, &cpu, 4);
        let tiled = export(&edited, 128, &resized);
        let full = export(&edited, 1024, &resized);
        if grain != 0 {
            assert_ne!(
                tiled,
                export(&edited, 128, &map),
                "grain should use the resize footprint"
            );
        }
        let (tile_max, _, _) = delta_e_stats(&tiled, 3, &full, 3);
        let preview_export_ssim = ssim_luma(&gpu, 4, &tiled, 3);
        eprintln!(
            "N16 grain={grain}, vignette={vignette}: GPU/CPU ΔE00 p95={p95:.4} max={max:.4} SSIM={ssim:.6}; tile/full max={tile_max:.4}; preview/export SSIM={preview_export_ssim:.6}"
        );
        assert!(p95 <= 0.5 && ssim >= 0.98 && preview_export_ssim >= 0.98);
        assert!(tile_max <= 0.1);
    }
}

// TC-INT-FX-002 — Glow (Bloom/Orton) and halation through the shared CPU/GPU executor and tiled
// export: N15 L3 upstream input, shared GlobalPasses field hit/miss, fx-light gate, and parity.
#[test]
fn n16_light_effects_share_l3_field_across_preview_and_export() {
    use literaw_core::params::GlowMode;

    let size = (512, 256);
    // Start with a dark scene + a dim spot below halation threshold Ψ⁻¹(0.80) in raw N04,
    // so only an upstream exposure boost (+3 EV) pushes the spot above the threshold.
    let mut raw_img = synthetic_camera_image(size.0, size.1);
    for px in &mut raw_img.data {
        let base = 0.04_f32;
        *px = [base / 1.9, base, base / 1.6, 1.0];
    }
    let center = (size.0 / 2, size.1 / 2);
    for dy in 0..16 {
        for dx in 0..16 {
            let x = center.0 - 8 + dx;
            let y = center.1 - 8 + dy;
            let v = 0.55_f32; // Below Ψ⁻¹(0.80) ≈ 0.87 at EV=0, well above at EV=+3 (≈4.4).
            raw_img.data[(y * size.0 + x) as usize] = [v / 1.9, v, v / 1.6, 1.0];
        }
    }
    let image = Arc::new(raw_img);
    let mut pyramid = PreviewPyramid::new(size.0, size.1);
    pyramid.build_from(0, &image).unwrap();

    let ctx = render_ctx("b3:fedcba9876543210fedcba9876543210");
    let cancel = CancellationToken::new();
    let map = identity(size);
    let output = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .unwrap(),
    );

    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;
    base_params.exposure.ev = 3.0;

    // 1. Default executor keeps fx-light OFF: skips glow/halation and warns once.
    let gated_exec = make_executor(size.0, cache(), false);
    assert!(!gated_exec.fx_light_enabled());
    let mut gated_params = base_params.clone();
    gated_params.effects.halation.amount = 70;
    let gated_req = PreviewRequest {
        params: &gated_params,
        map: &map,
        ctx: &ctx,
        session: "n16-gated",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: Some(Arc::clone(&output)),
        cancel: &cancel,
    };
    let neutral_req = PreviewRequest {
        params: &base_params,
        output: Some(Arc::clone(&output)),
        ..gated_req
    };
    let neutral_frame = gated_exec.render_linear(&image, &neutral_req).unwrap();
    let (gated_frame, gated_warns) =
        capture_warns(|| gated_exec.render_linear(&image, &gated_req).unwrap());
    assert_eq!(gated_frame.rgba8, neutral_frame.rgba8);
    assert!(
        gated_warns.iter().any(|w| w.contains("node=N16")),
        "expected fx-light gate warning: {gated_warns:?}"
    );

    // 2. Enabled executor runs glow/Orton/halation with zero WARN_N16_EFFECTS warnings.
    let exec = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::Raw(camera_source()),
                long_edge_l0: size.0,
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            cache(),
        )
        .unwrap()
        .with_fx_light(true),
    );
    assert!(exec.fx_light_enabled());

    // Neutral bypass: non-default radius/threshold/mode with amount = 0 is bit-exact.
    let mut neutral_non_default = base_params.clone();
    neutral_non_default.effects.glow.radius = 85;
    neutral_non_default.effects.glow.threshold = 20;
    neutral_non_default.effects.glow.mode = GlowMode::Orton;
    neutral_non_default.effects.halation.radius = 90;
    let neutral_cpu = exec
        .render_linear(
            &image,
            &PreviewRequest {
                params: &neutral_non_default,
                output: Some(Arc::clone(&output)),
                ..gated_req
            },
        )
        .unwrap()
        .rgba8;
    assert_eq!(neutral_cpu, neutral_frame.rgba8);
    assert_eq!(exec.effects_light_prep_count(), 0);

    // 3. Prove prep receives N15 L3 (including upstream exposure +3 EV, NOT raw N04):
    //    With EV=0 the spot is below Ψ⁻¹(0.80) so halation does nothing;
    //    with EV=+3 the spot exceeds Ψ⁻¹(0.80) so halation adds a visible red-orange halo.
    let mut hal_ev0 = DevelopParams::default();
    hal_ev0.denoise.chroma = 0;
    hal_ev0.sharpen.amount = 0;
    hal_ev0.exposure.ev = 0.0;
    let ev0_neutral = exec
        .render_linear(
            &image,
            &PreviewRequest {
                params: &hal_ev0,
                output: Some(Arc::clone(&output)),
                ..gated_req
            },
        )
        .unwrap()
        .rgba8;
    hal_ev0.effects.halation.amount = 70;
    hal_ev0.effects.halation.radius = 40;
    let ev0_hal = exec
        .render_linear(
            &image,
            &PreviewRequest {
                params: &hal_ev0,
                output: Some(Arc::clone(&output)),
                ..gated_req
            },
        )
        .unwrap()
        .rgba8;
    assert_eq!(
        ev0_hal, ev0_neutral,
        "spot at EV=0 is below halation threshold"
    );

    let mut hal_ev3 = base_params.clone();
    hal_ev3.effects.halation.amount = 70;
    hal_ev3.effects.halation.radius = 40;
    let (ev3_hal, hal_warns) = capture_warns(|| {
        exec.render_linear(
            &image,
            &PreviewRequest {
                params: &hal_ev3,
                output: Some(Arc::clone(&output)),
                ..gated_req
            },
        )
        .unwrap()
        .rgba8
    });
    assert!(
        hal_warns.iter().all(|w| !w.contains("node=N16")),
        "wired N16 light effects must not warn: {hal_warns:?}"
    );
    assert_ne!(
        ev3_hal, neutral_frame.rgba8,
        "upstream +3 EV must push spot over halation threshold in N15 L3"
    );

    // 4. Shared GlobalPasses field across preview and tiled export, plus cache miss on crop D_V.
    let preps_before_export = exec.effects_light_prep_count();
    let l2_map = identity(pyramid.dims(2));
    exec.render_preview(
        &pyramid,
        &PreviewRequest {
            params: &hal_ev3,
            map: &l2_map,
            level: 2,
            quality: Quality::Interactive,
            ..gated_req
        },
    )
    .unwrap();
    assert_eq!(exec.effects_light_prep_count(), preps_before_export);
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP N16 light GPU and tiled export parity: no wgpu adapter");
        return;
    };
    let exporter = TileExporter::new(&device, &queue);
    let mut dev_gpu = DevelopGpu::new(device.clone(), queue.clone());
    let export_gpu = Arc::new(Mutex::new(DevelopGpu::new(device, queue)));
    let src = DevelopSource {
        key: 7,
        width: image.w,
        height: image.h,
        rgba: &image.data,
    };

    let export = |params: &DevelopParams, tile, geom: &GeomMap| {
        let mut source = exec
            .tile_source(
                ExportSource::Linear(Arc::clone(&image)),
                params.clone(),
                ctx.clone(),
                "n16-light-export",
                0,
                false,
                cancel.clone(),
            )
            .with_geometry(geom)
            .with_gpu(Arc::clone(&export_gpu));
        let req = ExportRender {
            session: "n16-light-export",
            map: geom,
            output: &output,
            lut: None,
            pre_n17_halo: source.pre_n17_halo(),
            heal_ops: &[],
            post: None,
            tile,
        };
        let mut sink = RecordingSink::default();
        exporter
            .export(&req, &mut source, &mut sink, &cancel, &|_, _| {})
            .unwrap();
        assert_eq!((sink.finished, sink.aborted), (1, 0));
        sink.pixels
    };

    // Export tiles for hal_ev3 must HIT the GlobalPasses entry prepared during preview above!
    let _tiled_hit = export(&hal_ev3, 128, &map);
    assert_eq!(
        exec.effects_light_prep_count(),
        preps_before_export,
        "tiled export must reuse the preview's N16 L3 GlobalPasses field"
    );

    // Changing crop D_V must MISS and rebuild the N16 L3 field.
    let mut cropped = identity(size);
    cropped.crop = CropRect {
        x: 0.125,
        y: 0.125,
        w: 0.5,
        h: 0.5,
        angle_deg: 0.0,
    };
    cropped.out_size = (256, 128);
    let _cropped_preview = exec
        .render_linear(
            &image,
            &PreviewRequest {
                params: &hal_ev3,
                map: &cropped,
                output: Some(Arc::clone(&output)),
                ..gated_req
            },
        )
        .unwrap();
    assert_eq!(
        exec.effects_light_prep_count(),
        preps_before_export + 1,
        "changing crop D_V must invalidate the N16 GlobalPasses cache"
    );

    // 5. Parity across Bloom, Orton, Halation, and all-4-effects: GPU vs CPU, tile vs full,
    //    and preview vs export.
    let cases = [
        ("bloom", 60, GlowMode::Bloom, 0, 0, 0),
        ("orton", 60, GlowMode::Orton, 0, 0, 0),
        ("halation", 0, GlowMode::Bloom, 70, 0, 0),
        ("all_four", 50, GlowMode::Bloom, 60, -30, 40),
    ];
    for (label, glow, mode, halation, vignette, grain) in cases {
        let mut p = base_params.clone();
        p.effects.glow.amount = glow;
        p.effects.glow.radius = 30;
        p.effects.glow.threshold = 70;
        p.effects.glow.mode = mode;
        p.effects.halation.amount = halation;
        p.effects.halation.radius = 40;
        p.effects.vignette.amount = vignette;
        p.effects.grain.amount = grain;
        p.effects.grain.size = 80;

        let req = PreviewRequest {
            params: &p,
            map: &map,
            ctx: &ctx,
            session: "n16-light-parity",
            level: 0,
            quality: Quality::Export,
            pyramid_gen: 0,
            output: Some(Arc::clone(&output)),
            cancel: &cancel,
        };
        let cpu = exec.render_linear(&image, &req).unwrap().rgba8;
        assert_ne!(cpu, neutral_frame.rgba8, "{label} must change pixels");

        let gpu_frame = exec
            .gpu_frame_with_pyramid(&pyramid, &req)
            .unwrap()
            .expect("N16 light effects should use WGSL when fx-light is enabled");
        let gpu_out = dev_gpu.render(&src, &gpu_frame, false).unwrap().rgba8;
        let (max_de, p95_de, _) = delta_e_stats(&gpu_out, 4, &cpu, 4);
        let mean_de = gpu_out
            .as_chunks::<4>()
            .0
            .iter()
            .zip(cpu.as_chunks::<4>().0)
            .map(|(&[r1, g1, b1, _], &[r2, g2, b2, _])| {
                delta_e_2000(srgb_u8_to_lab([r1, g1, b1]), srgb_u8_to_lab([r2, g2, b2]))
            })
            .sum::<f64>()
            / f64::from(size.0 * size.1);
        let tiled = export(&p, 128, &map);
        let full = export(&p, 1024, &map);
        let (tile_max, _, tile_p99) = delta_e_stats(&tiled, 3, &full, 3);
        let prev_exp_ssim = ssim_luma(&gpu_out, 4, &tiled, 3);
        eprintln!(
            "N16 {label}: GPU/CPU ΔE00 mean={mean_de:.4} p95={p95_de:.4} max={max_de:.4}; tile/full p99={tile_p99:.4} max={tile_max:.4}; preview/export SSIM={prev_exp_ssim:.6}"
        );
        assert!(
            mean_de <= 0.1 && p95_de <= 0.5,
            "{label}: GPU vs CPU ΔE00 mean={mean_de} p95={p95_de}"
        );
        assert!(
            tile_p99 <= 0.3,
            "{label}: tile vs full ΔE00 p99={tile_p99} max={tile_max}"
        );
        assert!(
            prev_exp_ssim >= 0.98,
            "{label}: preview vs export SSIM={prev_exp_ssim}"
        );
    }
}

fn synth_hsm_table(dims: [u16; 3], srgb_gamma_v: bool, phase: f32) -> literaw_color::dcp::HsmTable {
    let [hue_divs, sat_divs, val_divs] = dims;
    let mut data =
        Vec::with_capacity(usize::from(hue_divs) * usize::from(sat_divs) * usize::from(val_divs));
    for v in 0..val_divs {
        for h in 0..hue_divs {
            let a = f32::from(h) / f32::from(hue_divs) * std::f32::consts::TAU + phase;
            for s in 0..sat_divs {
                let k = f32::from(s) / f32::from(sat_divs - 1);
                let dv = 0.08 * k * (a.cos() + f32::from(v) / f32::from(val_divs));
                data.push([18.0 * k * a.sin(), 1.0 + 0.25 * k * a.cos(), 1.0 + dv]);
            }
        }
    }
    literaw_color::dcp::HsmTable {
        hue_divs,
        sat_divs,
        val_divs,
        srgb_gamma_v,
        data,
    }
}

fn encode_b64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn sample_dcp_profile(with_tables: bool) -> literaw_core::nodes::color_base::ResolvedProfile {
    use literaw_color::dcp::Dcp;
    use literaw_core::nodes::color_base::ResolvedProfile;

    let dcp = Dcp {
        unique_camera_model: "LiteRAW Synthetic".into(),
        profile_name: "Dual Non-Neutral".into(),
        copyright: None,
        mats: DngMatrices {
            cm: [
                Some([
                    [0.71, -0.10, -0.06],
                    [-0.40, 1.21, 0.21],
                    [-0.07, 0.19, 0.61],
                ]),
                Some([
                    [0.64, -0.05, -0.11],
                    [-0.44, 1.26, 0.19],
                    [-0.10, 0.23, 0.54],
                ]),
            ],
            fm: [
                Some([
                    [0.54, 0.30, 0.1242],
                    [0.24, 0.68, 0.08],
                    [0.03, 0.12, 0.6749],
                ]),
                Some([
                    [0.51, 0.33, 0.1242],
                    [0.22, 0.70, 0.08],
                    [0.02, 0.13, 0.6749],
                ]),
            ],
            illum_cct: [Some(2856.0), Some(6504.0)],
        },
        hsm: if with_tables {
            [
                Some(synth_hsm_table([18, 8, 2], false, 0.2)),
                Some(synth_hsm_table([18, 8, 2], false, 0.9)),
            ]
        } else {
            [None, None]
        },
        look: with_tables.then(|| synth_hsm_table([12, 6, 4], true, 1.1)),
        embed_policy: 2,
        baseline_exposure_offset: 0.35,
        file_hash: *blake3::hash(if with_tables {
            b"dcp-with-tables"
        } else {
            b"dcp-matrix-only"
        })
        .as_bytes(),
    };
    ResolvedProfile::from_dcp(&dcp).unwrap()
}

fn sample_lr_profile(ev_offset: f32) -> literaw_core::nodes::color_base::ResolvedProfile {
    use literaw_color::lrprofile::{LrProfile, Matrices, ProfileSource, Table, TableEncoding};
    use literaw_core::nodes::color_base::ResolvedProfile;

    let hsm_table = synth_hsm_table([12, 4, 2], true, 0.5);
    let raw_bytes: Vec<u8> = hsm_table
        .data
        .iter()
        .flat_map(|e| e.iter().flat_map(|v| v.to_le_bytes()))
        .collect();
    let profile = LrProfile {
        schema_version: 1,
        id: "camera_warm_lr".into(),
        name_key: "edit.profile.name.camera_warm_lr".into(),
        source: ProfileSource::Lrprofile,
        camera_match: Vec::new(),
        matrices: Some(Matrices {
            cm1: Some([
                [0.65, -0.04, -0.08],
                [-0.41, 1.23, 0.20],
                [-0.08, 0.20, 0.58],
            ]),
            cm2: None,
            fm1: None,
            fm2: None,
            illum1_cct: Some(6504.0),
            illum2_cct: None,
        }),
        hsm: Some(Table {
            hue_divs: 12,
            sat_divs: 4,
            val_divs: 2,
            encoding: TableEncoding::SrgbGamma,
            data_b64: encode_b64(&raw_bytes),
        }),
        look: None,
        base_ev_offset: ev_offset,
        license: "LicenseRef-LiteRAW-Project".into(),
        provenance: "Synthetic test fixture for T-P04-22".into(),
    };
    ResolvedProfile::from_lrprofile(&profile).unwrap()
}

// TC-GOLD-COLOR-003, TC-INT-PIPE-010: DCP and LrProfile resolve matrices, white point, HSM/Look,
// intensity 0/100/200 and BaseEv offset identically across CPU reference, GPU preview, tiled
// export (512/1024 tiles), and cache invalidation.
#[test]
fn dcp_and_lrprofile_match_reference_parity_and_cache_invalidation() {
    use literaw_core::nodes::color_base::{ProfileLoader, ProfileResolveError, color_base_px};
    use literaw_core::nodes::wb;

    let dcp_full = sample_dcp_profile(true);
    let dcp_mat_only = sample_dcp_profile(false);
    let lr_v1 = sample_lr_profile(0.40);
    let lr_v2 = sample_lr_profile(-0.25);

    let active_lr = Arc::new(Mutex::new(lr_v1.clone()));
    let dcp_id = "dcp:0123456789abcdef0123456789abcdef";
    let dcp_mat_id = "dcp:fedcba9876543210fedcba9876543210";
    let loader: ProfileLoader = {
        let dcp_full = dcp_full.clone();
        let dcp_mat_only = dcp_mat_only.clone();
        let active_lr = Arc::clone(&active_lr);
        Arc::new(move |id| match id {
            x if x == dcp_id => Ok(dcp_full.clone()),
            x if x == dcp_mat_id => Ok(dcp_mat_only.clone()),
            "camera_warm_lr" => Ok(active_lr.lock().unwrap().clone()),
            other => Err(ProfileResolveError::NotFound(other.to_owned())),
        })
    };

    let node_cache = Arc::new(CancelOnNodeCache {
        inner: MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 256 << 20,
        }),
        trigger: NodeId("NEVER"),
        cancel: CancellationToken::new(),
        inserted: Mutex::new(Vec::new()),
    });
    let color_src = camera_source();
    let exec = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::Raw(Arc::clone(&color_src)),
                long_edge_l0: 128,
                noise_model: None,
                cfa: Some(CfaKind::Bayer),
                lut_loader: None,
            },
            Arc::clone(&node_cache) as Arc<dyn NodeCache>,
        )
        .unwrap()
        .with_profile_loader(loader),
    );

    let img = synthetic_camera_image(64, 48);
    let map = identity((64, 48));
    let ctx = render_ctx("b3:t-p04-22-ref");
    let cancel = CancellationToken::new();
    let no_dither = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .unwrap(),
    );

    let render = |params: &DevelopParams| {
        exec.render_linear(
            &img,
            &PreviewRequest {
                params,
                map: &map,
                ctx: &ctx,
                session: "p04-22",
                level: 0,
                quality: Quality::Export,
                pyramid_gen: 1,
                output: Some(Arc::clone(&no_dither)),
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };

    let reference_rgba =
        |params: &DevelopParams,
         profile: Option<&literaw_core::nodes::color_base::ResolvedProfile>| {
            let mut source = ColorBaseSource::clone(&color_src);
            if let Some(profile) = profile {
                source.model = profile.model.unwrap_or(source.model);
                source.base_ev.dcp_offset = profile.dcp_ev_offset;
                source.base_ev.profile_offset = profile.profile_ev_offset;
            }
            let mut uniforms = source.resolve(params).unwrap();
            let gain = uniforms.exposure_gain;
            uniforms.exposure_gain = 1.0;
            let wb = wb::resolve(&params.wb, source.wb_as_shot, &source.model, None);
            let intensity = f32::from(params.profile.intensity) / 100.0;
            let tables = profile
                .and_then(|p| p.tables.as_deref())
                .filter(|_| intensity != 0.0);
            let mut out = Vec::with_capacity(img.data.len() * 4);
            for (i, px) in img.data.iter().enumerate() {
                let work = color_base_px([px[0], px[1], px[2]], &uniforms);
                let work = tables.map_or(work, |tables| {
                    tables.apply(work, tables.hsm_blend(wb.temp_k), intensity)
                });
                let q = no_dither.quantize(
                    no_dither.encode(work.map(|v| v * gain)),
                    (i as u32) % img.w,
                    (i as u32) / img.w,
                );
                out.extend_from_slice(&[q[0] as u8, q[1] as u8, q[2] as u8, 255]);
            }
            out
        };

    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;
    base_params.wb.mode = WbMode::Custom;
    base_params.wb.temp_k = 4200;
    base_params.wb.tint = 8;

    let neutral = render(&base_params);
    assert_eq!(neutral, reference_rgba(&base_params, None));

    // Intensity 0 is bit-identical to matrix-only DCP (tables skipped, matrices + EV kept).
    let mut p_dcp0 = base_params.clone();
    p_dcp0.profile.id = dcp_id.into();
    p_dcp0.profile.intensity = 0;
    let mut p_mat = base_params.clone();
    p_mat.profile.id = dcp_mat_id.into();
    p_mat.profile.intensity = 100;
    let got_dcp0 = render(&p_dcp0);
    let got_mat = render(&p_mat);
    assert_eq!(
        got_dcp0, got_mat,
        "intensity 0 must be bit-identical to matrix-only DCP"
    );
    assert_eq!(got_dcp0, reference_rgba(&p_dcp0, Some(&dcp_full)));
    assert_ne!(got_dcp0, neutral);

    // Intensity 100 and 200 match exact CPU reference (HSM dual-illuminant + Look + EV offset).
    for intensity in [100, 200] {
        let mut p = base_params.clone();
        p.profile.id = dcp_id.into();
        p.profile.intensity = intensity;
        let got = render(&p);
        let want = reference_rgba(&p, Some(&dcp_full));
        let (max_de, p95_de, _) = delta_e_stats(&got, 4, &want, 4);
        eprintln!("DCP intensity={intensity} vs ref ΔE00 max={max_de:.4} p95={p95_de:.4}");
        assert!(
            max_de <= 0.1,
            "DCP intensity={intensity} vs ref ΔE00 max={max_de:.4} p95={p95_de:.4}"
        );
        assert_ne!(
            got, got_dcp0,
            "tables must change output at intensity={intensity}"
        );
    }

    // LrProfile matches reference, and changing content hash under same ID invalidates cache.
    let mut p_lr = base_params.clone();
    p_lr.profile.id = "camera_warm_lr".into();
    p_lr.profile.intensity = 100;
    node_cache.inserted.lock().unwrap().clear();
    let got_lr1 = render(&p_lr);
    assert_eq!(got_lr1, reference_rgba(&p_lr, Some(&lr_v1)));
    assert!(
        node_cache.inserted.lock().unwrap().contains(&NodeId("N06")),
        "switching to LrProfile must miss N06 cache"
    );
    assert!(
        node_cache.inserted.lock().unwrap().contains(&NodeId("N07")),
        "non-zero base_ev_offset must run N07 even at exposure.ev=0"
    );

    // Re-rendering the exact same profile hits cache (0 new N06 inserts).
    node_cache.inserted.lock().unwrap().clear();
    assert_eq!(render(&p_lr), got_lr1);
    assert!(
        !node_cache.inserted.lock().unwrap().contains(&NodeId("N06")),
        "unchanged profile must hit N06 cache"
    );

    // Changing resolved profile data_hash (same ID) invalidates N06 and N07 cache.
    *active_lr.lock().unwrap() = lr_v2.clone();
    node_cache.inserted.lock().unwrap().clear();
    let got_lr2 = render(&p_lr);
    assert_eq!(got_lr2, reference_rgba(&p_lr, Some(&lr_v2)));
    assert_ne!(got_lr2, got_lr1);
    assert!(
        node_cache.inserted.lock().unwrap().contains(&NodeId("N06")),
        "changed profile content hash must miss N06 cache"
    );

    // Combination with downstream edits (tone + HSL) + GPU preview parity (when adapter exists).
    let mut combo = base_params.clone();
    combo.profile.id = dcp_id.into();
    combo.profile.intensity = 100;
    combo.exposure.ev = 0.2;
    combo.tone.shadows = 25;
    combo.hsl.orange.s = 15;
    let combo_req = PreviewRequest {
        params: &combo,
        map: &map,
        ctx: &ctx,
        session: "p04-22-gpu",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 1,
        output: Some(Arc::clone(&no_dither)),
        cancel: &cancel,
    };
    let cpu_combo = exec.render_linear(&img, &combo_req).unwrap().rgba8;
    let gpu_frame = exec
        .gpu_frame(&combo_req)
        .unwrap()
        .expect("resolved DCP profile must stay on GPU path");
    assert!(gpu_frame.dcp.is_some());
    if let Some((device, queue)) = gpu() {
        let mut dev_gpu = DevelopGpu::new(device.clone(), queue.clone());
        let src = DevelopSource {
            key: 42,
            width: img.w,
            height: img.h,
            rgba: &img.data,
        };
        let rendered = dev_gpu.render(&src, &gpu_frame, false).unwrap();
        let (max_de, p95_de, _) = delta_e_stats(&cpu_combo, 4, &rendered.rgba8, 4);
        let ssim = ssim_luma(&cpu_combo, 4, &rendered.rgba8, 4);
        let mut matrix_combo = combo.clone();
        matrix_combo.profile.intensity = 0;
        let matrix_req = PreviewRequest {
            params: &matrix_combo,
            ..combo_req
        };
        let matrix_frame = exec.gpu_frame(&matrix_req).unwrap().unwrap();
        let matrix_preview = dev_gpu.render(&src, &matrix_frame, false).unwrap();
        let matrix_cpu = exec.render_linear(&img, &matrix_req).unwrap();
        let (matrix_max, matrix_p95, _) =
            delta_e_stats(&matrix_cpu.rgba8, 4, &matrix_preview.rgba8, 4);
        eprintln!("Matrix-only combo CPU vs GPU: ΔE00 p95={matrix_p95:.4} max={matrix_max:.4}");
        eprintln!("DCP+combo CPU vs GPU: ΔE00 p95={p95_de:.4} max={max_de:.4} SSIM={ssim:.5}");
        assert_ne!(matrix_preview.rgba8, rendered.rgba8);
        // This compares full 8-bit renders with tone and HSL (CHG-0095), including
        // quantization at the GPU stage boundaries. The isolated N06 gate is in color_base.rs.
        assert!(p95_de <= 1.0 && ssim >= 0.999);

        // Tiled export 512 vs 1024 across boundaries (1056×64), U8 ΔE00 max ≤ 0.1 & U16 ≤ 1 LSB.
        let wide = Arc::new(synthetic_camera_image(1056, 64));
        let wide_map = identity((1056, 64));
        let wide_exec = Arc::new(
            DevelopExecutor::new(
                DevelopConfig {
                    color: SourceColor::Raw(Arc::clone(&color_src)),
                    long_edge_l0: 1056,
                    noise_model: None,
                    cfa: Some(CfaKind::Bayer),
                    lut_loader: None,
                },
                cache(),
            )
            .unwrap()
            .with_profile_loader(Arc::new({
                let dcp_full = dcp_full.clone();
                move |id| {
                    if id == dcp_id {
                        Ok(dcp_full.clone())
                    } else {
                        Err(ProfileResolveError::NotFound(id.to_owned()))
                    }
                }
            })),
        );
        let exporter = TileExporter::new(&device, &queue);
        let export_gpu = Arc::new(Mutex::new(dev_gpu));
        let mut tile_params = base_params.clone();
        tile_params.profile.id = dcp_id.into();
        tile_params.profile.intensity = 100;
        let run_export = |bits: BitDepth, tile: u32, params: &DevelopParams| -> Vec<u8> {
            let output = OutputTransform::new(
                OutputTarget {
                    kind: TargetKind::Srgb,
                    icc_hash: None,
                    bits,
                    dither: false,
                },
                None,
            )
            .unwrap();
            let mut src = wide_exec
                .tile_source(
                    ExportSource::Linear(Arc::clone(&wide)),
                    params.clone(),
                    render_ctx("b3:t-p04-22-tiles"),
                    "tiles",
                    0,
                    false,
                    cancel.clone(),
                )
                .with_geometry(&wide_map)
                .with_gpu(Arc::clone(&export_gpu));
            let mut sink = RecordingSink::default();
            let req = ExportRender {
                session: "tiles",
                map: &wide_map,
                output: &output,
                lut: None,
                pre_n17_halo: src.pre_n17_halo(),
                heal_ops: &[],
                post: None,
                tile,
            };
            exporter
                .export(&req, &mut src, &mut sink, &cancel, &|_, _| {})
                .unwrap();
            sink.pixels
        };
        let u8_512 = run_export(BitDepth::U8, 512, &tile_params);
        let u8_1024 = run_export(BitDepth::U8, 1024, &tile_params);
        let full_u8 = run_export(BitDepth::U8, 2048, &tile_params);
        let mut matrix_only = tile_params.clone();
        matrix_only.profile.intensity = 0;
        assert!(
            u8_512 != run_export(BitDepth::U8, 512, &matrix_only),
            "DCP tables must affect GPU export"
        );
        let (max_512, _, _) = delta_e_stats(&full_u8, 3, &u8_512, 3);
        let (max_1024, _, _) = delta_e_stats(&full_u8, 3, &u8_1024, 3);
        eprintln!("DCP tiled export vs full U8: 512 max={max_512:.4} 1024 max={max_1024:.4}");
        assert!(max_512 <= 0.1 && max_1024 <= 0.1);
        assert_eq!(u8_512, u8_1024, "U8 512 vs 1024 tile export must match");

        let u16_512 = run_export(BitDepth::U16, 512, &tile_params);
        let u16_1024 = run_export(BitDepth::U16, 1024, &tile_params);
        let max_lsb = u16_512
            .chunks_exact(2)
            .zip(u16_1024.chunks_exact(2))
            .map(|(a, b)| {
                u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]]))
            })
            .max()
            .unwrap_or(0);
        eprintln!("DCP tiled export U16 512 vs 1024 max LSB diff = {max_lsb}");
        assert!(max_lsb <= 1, "16-bit tile diff {max_lsb} > 1 LSB");
    }
}

// TC-GOLD-BLM-002, TC-GOLD-SKIN-041, TC-INT-PIPE-010 (T-R02-15):
// R02 blemish + dark_circle in N15 alongside R01 skin_smooth across the 512 px tile boundary:
// spot toggle & amount-50 midpoint, freckle/protect preservation, dark_circle ΔE00/chroma/P
// thresholds, missing-cheek no-op, DEC-074 order with R01 & upstream EV, tiled vs full export
// (ΔE00 max ≤ 0.1, 16-bit ≤ 1 LSB), and L2 preview vs L0 export parity (ΔE00 p95 ≤ 1.0, SSIM ≥ 0.98).
#[test]
#[allow(clippy::too_many_lines)]
fn n15_r02_blemish_and_dark_circle_cross_tile_order_and_thresholds() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_color::{
        measure::{Mt0, delta_e_2000},
        oklab::OklabWork,
    };
    use literaw_core::{
        graph::develop::FeatureAnalysis,
        mask::{
            coord::{CoordMap, RenderRegion},
            stroke::GuideSource,
        },
        params::mask::MaskError,
    };
    use literaw_retouch::skin::gauss::fine_gaussian;

    const W: u32 = 1152;
    const H: u32 = 256;
    const WF: f32 = 384.0;

    struct Grid;
    impl CoordMap for Grid {
        fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
            let s = 2_f32.powi(i32::from(level));
            [x * s / W as f32, y * s / H as f32]
        }
        fn o_pixel_size(&self) -> [u32; 2] {
            [W, H]
        }
        fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
            Some([f64::from(u) * f64::from(W), f64::from(v) * f64::from(H)])
        }
    }
    impl GuideSource for Grid {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    let mut lm1 = Box::new(
        [Point3N {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; LANDMARK_COUNT],
    );
    let set_patch = |lm: &mut [Point3N; LANDMARK_COUNT], ids: &[u16], x0: f32, x1: f32| {
        let corners = [
            (x0 / W as f32, 134.0 / H as f32),
            (x1 / W as f32, 134.0 / H as f32),
            (x1 / W as f32, 174.0 / H as f32),
            (x0 / W as f32, 174.0 / H as f32),
        ];
        for (idx, &id) in ids.iter().enumerate() {
            let (x, y) = corners[idx.min(corners.len() - 1)];
            lm[usize::from(id)] = Point3N { x, y, z: 0.0 };
        }
    };
    set_patch(&mut lm1, SKIN_PATCH_LEFT, 404.0, 460.0);
    set_patch(&mut lm1, SKIN_PATCH_RIGHT, 564.0, 620.0);

    // Face 2 has landmarks pointing OUTSIDE its FaceSkin so both cheeks are unreliable -> no-op.
    let mut lm2 = Box::new(
        [Point3N {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; LANDMARK_COUNT],
    );
    set_patch(&mut lm2, SKIN_PATCH_LEFT, 16.0, 48.0);
    set_patch(&mut lm2, SKIN_PATCH_RIGHT, 64.0, 96.0);

    let make_face =
        |id: u64, x0: f32, fw: f32, landmarks: Option<Box<[Point3N; LANDMARK_COUNT]>>| Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: x0 / W as f32,
                y: 32.0 / H as f32,
                w: fw / W as f32,
                h: 192.0 / H as f32,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks,
            iod_px: fw / 2.0,
            face_w_px: fw,
            face_h_px: 192.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        };
    let faces = Arc::new(FaceSet {
        faces: vec![
            make_face(1, 320.0, WF, Some(lm1)),
            make_face(2, 800.0, 256.0, Some(lm2)),
        ],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });

    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / W as f32, 0.0, 0.0], [0.0, 1.0 / H as f32, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1_skin = vec![0u8; (W * H) as usize];
    let mut f1_protect = vec![0u8; (W * H) as usize];
    let mut f1_ue_l = vec![0u8; (W * H) as usize];
    let mut f1_ue_r = vec![0u8; (W * H) as usize];
    let mut f2_skin = vec![0u8; (W * H) as usize];
    let mut f2_ue_l = vec![0u8; (W * H) as usize];
    let mut owner = vec![255u8; (W * H) as usize];
    for y in 40..216 {
        for x in 336..688 {
            let i = (y * W + x) as usize;
            f1_skin[i] = 255;
            owner[i] = 0;
        }
        for x in 816..1040 {
            let i = (y * W + x) as usize;
            f2_skin[i] = 255;
            owner[i] = 1;
        }
    }
    // Protect patch overlapping the left edge of spot A (x = 512, r_px ≈ 6.1, disk ≈ 9.8).
    for y in 140..164 {
        for x in 502..508 {
            f1_protect[(y * W + x) as usize] = 255;
        }
    }
    for y in 92..120 {
        for x in 412..460 {
            f1_ue_l[(y * W + x) as usize] = 255;
        }
        for x in 564..612 {
            f1_ue_r[(y * W + x) as usize] = 255;
        }
        for x in 864..912 {
            f2_ue_l[(y * W + x) as usize] = 255;
        }
    }

    let analysis = FeatureAnalysis {
        key: *blake3::hash(b"t-r02-15-blemish-dark-circle").as_bytes(),
        source_size_l0: [W, H],
        coords: Arc::new(Grid),
        guide: Arc::new(Grid),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [11; 32],
            mask_w: W,
            mask_h: H,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (MaskClass::FaceSkin, make_plane(f1_skin)),
                        (MaskClass::Protect, make_plane(f1_protect)),
                        (MaskClass::UnderEyeL, make_plane(f1_ue_l.clone())),
                        (MaskClass::UnderEyeR, make_plane(f1_ue_r.clone())),
                    ]
                    .into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [
                        (MaskClass::FaceSkin, make_plane(f2_skin)),
                        (MaskClass::UnderEyeL, make_plane(f2_ue_l)),
                    ]
                    .into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    };

    // Synthetic portrait: warm skin with gentle P texture, two spots near x = 512,
    // a freckle at (380, 168), and darkened under-eye circles on Face 1 & Face 2.
    let data: Vec<[f32; 4]> = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .map(|(x, y)| {
            let fx = x as f32;
            let fy = y as f32;
            let tex = 0.024 * (fx * 0.85 + fy * 0.65).sin()
                + 0.004 * (fx * 0.06).sin() * (fy * 0.05).cos();
            let mut r = 0.34 + tex;
            let mut g = 0.25 + tex;
            let mut b = 0.19 + tex;
            // Spot A crossing x = 512 (acne: darker + redder).
            let da = (fx - 512.0).hypot(fy - 152.0);
            let a_w = (-0.5 * (da / 3.5).powi(2)).exp();
            r -= 0.04 * a_w;
            g -= 0.11 * a_w;
            b -= 0.09 * a_w;
            // Spot B near x = 486 (dark_spot).
            let db = (fx - 486.0).hypot(fy - 168.0);
            let b_w = (-0.5 * (db / 3.5).powi(2)).exp();
            r -= 0.09 * b_w;
            g -= 0.08 * b_w;
            b -= 0.07 * b_w;
            // Freckle C at (380, 168) — protected by default (selected = false).
            let dc = (fx - 380.0).hypot(fy - 168.0);
            let c_w = (-0.5 * (dc / 2.2).powi(2)).exp();
            r -= 0.07 * c_w;
            g -= 0.06 * c_w;
            b -= 0.05 * c_w;
            // Under-eye dark circles (Face 1 L/R and Face 2 L) with flat interior plateau.
            let ue_drop = |cx: f32, cy: f32| {
                let d = ((fx - cx) / 22.0).hypot((fy - cy) / 12.0);
                if d <= 0.75 {
                    1.0
                } else {
                    (-0.5 * ((d - 0.75) / 0.35).powi(2)).exp()
                }
            };
            let ue = ue_drop(436.0, 106.0)
                .max(ue_drop(588.0, 106.0))
                .max(ue_drop(888.0, 106.0));
            r -= 0.11 * ue;
            g -= 0.085 * ue;
            b -= 0.055 * ue;
            [r.max(0.01), g.max(0.01), b.max(0.01), 0.0]
        })
        .collect();
    let l0 = Arc::new(LinearImage { w: W, h: H, data });
    let mut pyramid = PreviewPyramid::new(W, H);
    pyramid.build_from(0, &l0).unwrap();
    let l0_map = identity((W, H));
    let l1_map = identity(pyramid.dims(1));
    let l2_map = identity(pyramid.dims(2));
    let ctx = render_ctx("b3:t-r02-15-exec");
    let cancel = CancellationToken::new();

    let exec = Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: W,
                noise_model: None,
                cfa: None,
                lut_loader: None,
            },
            cache(),
        )
        .unwrap()
        .with_feature_analysis(analysis)
        .with_face_set(faces),
    );
    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;

    let norm = |x: f32, y: f32| ((x + 0.5) / W as f32, (y + 0.5) / H as f32);
    let (ax, ay) = norm(512.0, 152.0);
    let (asx, asy) = norm(542.0, 152.0);
    let (bx, by) = norm(486.0, 168.0);
    let (bsx, bsy) = norm(456.0, 168.0);
    let (cx, cy) = norm(380.0, 168.0);

    let blemish_layer = |amount: u8, b_selected: bool| {
        json!({
            "id": "r_blem",
            "type": "blemish",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001"},
            "ai": {"task": "face_parts", "classes": ["face_skin", "protect"]},
            "params": {
                "amount": amount,
                "sensitivity": 50,
                "keep_moles": true,
                "keep_freckles": true,
                "spots": [
                    {
                        "id": "000000000001",
                        "x": ax, "y": ay, "r": 0.016,
                        "kind": "acne", "selected": true,
                        "src": {"x": asx, "y": asy}
                    },
                    {
                        "id": "000000000002",
                        "x": bx, "y": by, "r": 0.016,
                        "kind": "dark_spot", "selected": b_selected,
                        "src": {"x": bsx, "y": bsy}
                    },
                    {
                        "id": "000000000003",
                        "x": cx, "y": cy, "r": 0.007,
                        "kind": "freckle_field", "selected": false
                    }
                ]
            }
        })
    };
    let dark_circle_layer = |face_id: &str, amount: u8| {
        json!({
            "id": format!("r_dc_{face_id}"),
            "type": "dark_circle",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": face_id},
            "ai": {"task": "face_parts", "classes": ["under_eye_l", "under_eye_r"]},
            "params": {"amount": amount}
        })
    };

    let no_dither = Arc::new(
        OutputTransform::new(
            OutputTarget {
                kind: TargetKind::Srgb,
                icc_hash: None,
                bits: BitDepth::U8,
                dither: false,
            },
            None,
        )
        .unwrap(),
    );
    let (w1, _h1) = pyramid.dims(1);
    let render_l1 = |params: &DevelopParams| {
        exec.render_preview(
            &pyramid,
            &PreviewRequest {
                params,
                map: &l1_map,
                ctx: &ctx,
                session: "r02-l1",
                level: 1,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: Some(Arc::clone(&no_dither)),
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };
    let render_l2 = |params: &DevelopParams| {
        exec.render_preview(
            &pyramid,
            &PreviewRequest {
                params,
                map: &l2_map,
                ctx: &ctx,
                session: "r02-l2",
                level: 2,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &cancel,
            },
        )
        .unwrap()
        .rgba8
    };

    // 1. Neutral blemish & dark_circle (amount = 0) are bit-identical to baseline.
    let base_l1 = render_l1(&base_params);
    let mut neutral = base_params.clone();
    neutral.retouch.layers.push(blemish_layer(0, true));
    neutral
        .retouch
        .layers
        .push(dark_circle_layer("0000000000000001", 0));
    assert_eq!(render_l1(&neutral), base_l1);

    // 2. Blemish heal (amount 100 & 50), spot toggle, protect mask, and freckle preservation.
    let mut p_blem100 = base_params.clone();
    p_blem100.retouch.layers.push(blemish_layer(100, true));
    let blem100 = render_l1(&p_blem100);
    let px_rgb = |buf: &[u8], x: u32, y: u32| -> [u8; 3] {
        let i = (y * w1 + x) as usize * 4;
        [buf[i], buf[i + 1], buf[i + 2]]
    };
    assert_ne!(
        px_rgb(&blem100, 256, 76),
        px_rgb(&base_l1, 256, 76),
        "blemish spot A at L0 x=512 (L1 x=256) must be healed through DevelopExecutor"
    );
    // Protected pixels (L0 502..508 -> L1 251..254, L0 140..164 -> L1 70..82) and freckle C (190, 84) stay bit-identical.
    for y in 70..82 {
        for x in 251..254 {
            assert_eq!(
                px_rgb(&blem100, x, y),
                px_rgb(&base_l1, x, y),
                "protect mask at L1 ({x},{y}) must not change"
            );
        }
    }
    assert_eq!(
        px_rgb(&blem100, 190, 84),
        px_rgb(&base_l1, 190, 84),
        "unselected freckle_field spot must stay bit-identical"
    );

    // Spot toggle: turning spot B off matches a layer without spot B (ΔE00 max ≤ 0.1).
    let mut p_b_off = base_params.clone();
    p_b_off.retouch.layers.push(blemish_layer(100, false));
    let mut p_no_b = base_params.clone();
    let mut layer_no_b = blemish_layer(100, false);
    layer_no_b["params"]["spots"]
        .as_array_mut()
        .unwrap()
        .retain(|s| s["id"] != "000000000002");
    p_no_b.retouch.layers.push(layer_no_b);
    let (toggle_max, _, _) = delta_e_stats(&render_l1(&p_b_off), 4, &render_l1(&p_no_b), 4);
    assert!(toggle_max <= 0.1, "toggled spot max ΔE00 = {toggle_max}");

    // TC-GOLD-BLM-002: blemish amount 50 is midpoint between amount 0 and 100 in linear working
    // space (ΔE00 ≤ 0.5).
    let mut p_blem50 = base_params.clone();
    p_blem50.retouch.layers.push(blemish_layer(50, true));
    let blem50 = render_l1(&p_blem50);
    let srgb_to_lin = |c: u8| {
        let u = f64::from(c) / 255.0;
        if u <= 0.04045 {
            u / 12.92
        } else {
            ((u + 0.055) / 1.055).powf(2.4)
        }
    };
    let srgb_to_rec2020 = |rgb: [u8; 3]| -> [f32; 3] {
        let [sr, sg, sb] = rgb.map(srgb_to_lin);
        let cx = 0.412_456_4 * sr + 0.357_576_1 * sg + 0.180_437_5 * sb;
        let cy = 0.212_672_9 * sr + 0.715_152_2 * sg + 0.072_175_0 * sb;
        let cz = 0.019_333_9 * sr + 0.119_192_0 * sg + 0.950_304_1 * sb;
        let r20 = 1.716_651_2 * cx - 0.355_670_8 * cy - 0.253_366_3 * cz;
        let g20 = -0.666_684_4 * cx + 1.616_481_2 * cy + 0.015_768_5 * cz;
        let b20 = 0.017_639_9 * cx - 0.042_770_6 * cy + 0.942_103_1 * cz;
        [r20 as f32, g20 as f32, b20 as f32]
    };
    let mt = Mt0::new().unwrap();
    let mid_max = base_l1
        .chunks_exact(4)
        .zip(blem100.chunks_exact(4))
        .zip(blem50.chunks_exact(4))
        .map(|((a, b), m)| {
            let sa = literaw_color::drt::inverse(
                srgb_to_rec2020([a[0], a[1], a[2]]),
                &literaw_color::drt::DRT_V1,
            );
            let sb = literaw_color::drt::inverse(
                srgb_to_rec2020([b[0], b[1], b[2]]),
                &literaw_color::drt::DRT_V1,
            );
            let sm = literaw_color::drt::inverse(
                srgb_to_rec2020([m[0], m[1], m[2]]),
                &literaw_color::drt::DRT_V1,
            );
            let expected = [
                0.5 * (sa[0] + sb[0]),
                0.5 * (sa[1] + sb[1]),
                0.5 * (sa[2] + sb[2]),
            ];
            delta_e_2000(mt.lab(sm, 1.0), mt.lab(expected, 1.0))
        })
        .fold(0.0_f64, f64::max);
    eprintln!("T-R02-15 blemish amount=50 midpoint max ΔE00 = {mid_max:.4}");
    assert!(mid_max <= 0.5, "blemish midpoint max ΔE00 = {mid_max}");

    // 3. TC-GOLD-SKIN-041: dark_circle amount 50 & 100 on Face 1 + missing cheek no-op on Face 2.
    let mut p_dc50 = base_params.clone();
    p_dc50
        .retouch
        .layers
        .push(dark_circle_layer("0000000000000001", 50));
    p_dc50
        .retouch
        .layers
        .push(dark_circle_layer("0000000000000002", 100));
    let mut p_dc100 = base_params.clone();
    p_dc100
        .retouch
        .layers
        .push(dark_circle_layer("0000000000000001", 100));
    p_dc100
        .retouch
        .layers
        .push(dark_circle_layer("0000000000000002", 100));
    let dc50 = render_l1(&p_dc50);
    let dc100 = render_l1(&p_dc100);
    // Face 2 (missing cheek) must stay bit-identical even with dark_circle amount=100.
    for y in 44..62 {
        for x in 430..458 {
            assert_eq!(
                px_rgb(&dc100, x, y),
                px_rgb(&base_l1, x, y),
                "Face 2 without reliable cheek must be a bit-identical no-op"
            );
        }
    }
    // Measure under-eye ΔE00 reduction, chroma preservation, and P texture energy change.
    let oklab = OklabWork::new().unwrap();
    let srgb_lab = |rgb: [u8; 3]| mt.lab(srgb_to_rec2020(rgb), 1.0);
    let mean_lab = |buf: &[u8], xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| {
        let mut sum = [0.0f64; 3];
        let mut n = 0.0;
        for y in ys {
            for x in xs.clone() {
                let lab = srgb_lab(px_rgb(buf, x, y));
                for k in 0..3 {
                    sum[k] += lab[k];
                }
                n += 1.0;
            }
        }
        sum.map(|v| v / n)
    };
    let cheek_lab = mean_lab(&base_l1, 206..228, 69..84);
    let ue_de = |buf: &[u8]| {
        let mut sum = 0.0;
        let mut n = 0.0;
        for y in 49..57 {
            for x in 210..226 {
                sum += delta_e_2000(srgb_lab(px_rgb(buf, x, y)), cheek_lab);
                n += 1.0;
            }
        }
        sum / n
    };
    let delta_base = ue_de(&base_l1);
    let delta_half = ue_de(&dc50);
    let delta_full = ue_de(&dc100);
    let red50 = (delta_base - delta_half) / delta_base;
    let red100 = (delta_base - delta_full) / delta_base;
    let ue100_lab = mean_lab(&dc100, 210..226, 49..57);
    let chroma_ratio = ue100_lab[1].hypot(ue100_lab[2]) / cheek_lab[1].hypot(cheek_lab[2]);
    let p_energy = |buf: &[u8]| {
        let (rw, rh) = (16_u32, 8_u32);
        let l: Vec<f32> = (49..57)
            .flat_map(|y| (210..226).map(move |x| (x, y)))
            .map(|(x, y)| {
                let scene = literaw_color::drt::inverse(
                    srgb_to_rec2020(px_rgb(buf, x, y)),
                    &literaw_color::drt::DRT_V1,
                );
                oklab.from_work(scene.map(f64::from))[0] as f32
            })
            .collect();
        let ones = vec![1.0_f32; (rw * rh) as usize];
        let b0 = fine_gaussian(&l, &ones, rw, rh, 0.006 * (WF * 0.5));
        l.iter()
            .zip(b0)
            .map(|(&lv, bv)| f64::from(lv - bv).powi(2))
            .sum::<f64>()
    };
    let p_change = (p_energy(&dc100) - p_energy(&base_l1)).abs() / p_energy(&base_l1).max(1e-12);
    eprintln!(
        "T-R02-15 dark_circle: de0={delta_base:.3} red50={:.1}% red100={:.1}% chroma_ratio={chroma_ratio:.3} p_change={:.2}%",
        red50 * 100.0,
        red100 * 100.0,
        p_change * 100.0
    );
    assert!(red50 >= 0.25, "dark_circle 50 reduction {red50:.3} < 0.25");
    assert!(
        red100 >= 0.40,
        "dark_circle 100 reduction {red100:.3} < 0.40"
    );
    assert!(
        chroma_ratio >= 0.80,
        "dark_circle chroma ratio {chroma_ratio:.3} < 0.80"
    );
    assert!(
        p_change <= 0.03,
        "dark_circle P energy change {p_change:.4} > 0.03"
    );

    // 4. Combined R02 (blemish + dark_circle) + R01 (skin_smooth) on Face 1 + upstream EV order.
    let make_combo = |blem_amount: u8, dc_amount: u8, ev: f32| {
        let mut p = base_params.clone();
        p.exposure.ev = ev;
        // Deliberately place skin_smooth BEFORE R02 in JSON to prove DEC-074 order is enforced.
        p.retouch.layers.push(json!({
            "id": "r_smooth",
            "type": "skin_smooth",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001"},
            "ai": {"task": "face_parts", "classes": ["face_skin"]},
            "params": {"mode": "highpass", "amount": 55, "texture": 65, "dnb": 25}
        }));
        p.retouch.layers.push(blemish_layer(blem_amount, true));
        p.retouch
            .layers
            .push(dark_circle_layer("0000000000000001", dc_amount));
        p
    };
    let combo = make_combo(100, 60, 0.0);
    let combo_l2 = render_l2(&combo);
    let combo_ev_l2 = render_l2(&make_combo(100, 60, 0.35));
    assert_ne!(
        combo_l2, combo_ev_l2,
        "upstream EV must invalidate N15 R02 cache"
    );
    assert_ne!(
        combo_l2,
        render_l2(&make_combo(40, 20, 0.0)),
        "R02 strength change must update preview"
    );

    // 5. Export tiled (512 & 1024) vs full-frame + 16-bit LSB + L2 preview vs L0 export parity.
    if let Some((device, queue)) = gpu() {
        let exporter = TileExporter::new(&device, &queue);
        let run_export = |bits: BitDepth, tile: u32| {
            let output = OutputTransform::new(
                OutputTarget {
                    kind: TargetKind::Srgb,
                    icc_hash: None,
                    bits,
                    dither: false,
                },
                None,
            )
            .unwrap();
            let mut src = exec
                .tile_source(
                    ExportSource::Linear(Arc::clone(&l0)),
                    combo.clone(),
                    ctx.clone(),
                    "r02-export",
                    0,
                    false,
                    cancel.clone(),
                )
                .with_geometry(&l0_map);
            let mut sink = RecordingSink::default();
            let req = ExportRender {
                session: "r02-export",
                map: &l0_map,
                output: &output,
                lut: None,
                pre_n17_halo: src.pre_n17_halo(),
                heal_ops: &[],
                post: None,
                tile,
            };
            exporter
                .export(&req, &mut src, &mut sink, &cancel, &|_, _| {})
                .unwrap();
            sink.pixels
        };
        let u8_512 = run_export(BitDepth::U8, 512);
        let u8_1024 = run_export(BitDepth::U8, 1024);
        let full_u8 = run_export(BitDepth::U8, 2048);
        let (max_512, _, _) = delta_e_stats(&full_u8, 3, &u8_512, 3);
        let (max_1024, _, _) = delta_e_stats(&full_u8, 3, &u8_1024, 3);
        eprintln!("T-R02-15 tiled export vs full U8: 512 max={max_512:.4} 1024 max={max_1024:.4}");
        assert!(max_512 <= 0.1 && max_1024 <= 0.1);
        assert_eq!(u8_512, u8_1024, "U8 512 vs 1024 tile export must match");

        let u16_512 = run_export(BitDepth::U16, 512);
        let u16_1024 = run_export(BitDepth::U16, 1024);
        let max_lsb = u16_512
            .chunks_exact(2)
            .zip(u16_1024.chunks_exact(2))
            .map(|(a, b)| {
                u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]]))
            })
            .max()
            .unwrap_or(0);
        eprintln!("T-R02-15 tiled export U16 512 vs 1024 max LSB diff = {max_lsb}");
        assert!(max_lsb <= 1, "16-bit tile diff {max_lsb} > 1 LSB");

        // L2 settled preview vs box-shrunk L0 export parity.
        let shrunk = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&srgb_u8_to_linear_image(
            &full_u8, 3, W, H,
        ))));
        let (max_de, p95, p99) = delta_e_stats(&combo_l2, 4, &shrunk, 3);
        let ssim = ssim_luma(&combo_l2, 4, &shrunk, 3);
        eprintln!(
            "T-R02-15 L2 preview vs L0 export: max={max_de:.4} p95={p95:.4} p99={p99:.4} ssim={ssim:.4}"
        );
        assert!(p95 <= 1.0, "L2 vs export ΔE00 p95 = {p95:.4}");
        assert!(ssim >= 0.98, "L2 vs export SSIM = {ssim:.4}");
    }
}
/// T-R03-13 scene: face 1 (`W_f` = 220) straddles the 512 px tile seam with neck and body below
/// it, face 2 (`W_f` = 160) is on the right, and skin-coloured background surrounds both.
mod r03 {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{
                CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, FACE_OVAL,
                SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
            },
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_color::oklab::OklabWork;
    use literaw_core::{
        graph::develop::FeatureAnalysis,
        mask::{
            coord::{CoordMap, RenderRegion},
            stroke::GuideSource,
        },
        params::mask::MaskError,
    };

    use super::*;

    pub const W: u32 = 1152;
    pub const H: u32 = 448;
    /// (centre x, centre y, `W_f`) of each face.
    pub const FACES: [(f32, f32, f32); 2] = [(512.0, 144.0, 220.0), (928.0, 144.0, 160.0)];

    pub struct Grid;
    impl CoordMap for Grid {
        fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
            let s = 2_f32.powi(i32::from(level));
            [x * s / W as f32, y * s / H as f32]
        }
        fn o_pixel_size(&self) -> [u32; 2] {
            [W, H]
        }
        fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
            Some([f64::from(u) * f64::from(W), f64::from(v) * f64::from(H)])
        }
    }
    impl GuideSource for Grid {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    fn face((cx, cy, fw): (f32, f32, f32), id: u64) -> Face {
        let at = |u: f32, v: f32| Point3N {
            x: (cx + u * fw) / W as f32,
            y: (cy + v * fw) / H as f32,
            z: 0.0,
        };
        let mut points = Box::new([at(0.0, 0.0); LANDMARK_COUNT]);
        points[usize::from(CHEEK_LEFT)] = at(0.28, 0.22);
        points[usize::from(CHEEK_RIGHT)] = at(-0.28, 0.22);
        points[usize::from(EYE_CORNER_OUTER_LEFT)] = at(0.16, -0.08);
        points[usize::from(EYE_CORNER_OUTER_RIGHT)] = at(-0.16, -0.08);
        points[152] = at(0.0, 0.50);
        for (patch, [u, v]) in [
            (SKIN_PATCH_LEFT, [0.22, 0.08]),
            (SKIN_PATCH_RIGHT, [-0.22, 0.08]),
            (SKIN_PATCH_FOREHEAD, [0.0, -0.28]),
        ] {
            let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
            for (&idx, [du, dv]) in patch.iter().zip(ring) {
                points[usize::from(idx)] = at(u + du, v + dv);
            }
        }
        for (k, &idx) in FACE_OVAL.iter().enumerate() {
            let theta = std::f32::consts::TAU * k as f32 / FACE_OVAL.len() as f32;
            points[usize::from(idx)] = at(0.48 * theta.cos(), 0.52 * theta.sin());
        }
        Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: (cx - 0.5 * fw) / W as f32,
                y: (cy - 0.55 * fw) / H as f32,
                w: fw / W as f32,
                h: 1.1 * fw / H as f32,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: Some(points),
            iod_px: fw * 0.45,
            face_w_px: fw,
            face_h_px: fw,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        }
    }

    pub fn in_face(i: usize, x: u32, y: u32) -> bool {
        let (cx, cy, fw) = FACES[i];
        let dx = (x as f32 + 0.5 - cx) / (0.48 * fw);
        let dy = (y as f32 + 0.5 - cy) / (0.52 * fw);
        dx * dx + dy * dy <= 1.0
    }

    /// Neck box under a face.
    fn in_neck(i: usize, x: u32, y: u32) -> bool {
        let (cx, cy, fw) = FACES[i];
        !in_face(i, x, y)
            && (x as f32 - cx).abs() <= 0.25 * fw
            && (cy + 0.48 * fw..=cy + 0.95 * fw).contains(&(y as f32))
    }

    /// Body of face 1, including its neck.
    pub fn in_body(x: u32, y: u32) -> bool {
        in_neck(0, x, y) || ((340..700).contains(&x) && y >= 340)
    }

    fn plane(f: impl Fn(u32, u32) -> u8) -> MaskPlane {
        let data: Vec<u8> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y))
            .collect();
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / W as f32, 0.0, 0.0], [0.0, 1.0 / H as f32, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    }

    pub fn analysis(faces: usize, body: bool) -> (FeatureAnalysis, Arc<FaceSet>) {
        let on = |b: bool| u8::from(b) * 255;
        let list: Vec<Face> = (0..faces).map(|i| face(FACES[i], i as u64 + 1)).collect();
        let masks = (0..faces)
            .map(|i| FaceMasks {
                face_id: FaceId(i as u64 + 1),
                planes: [
                    (MaskClass::FaceSkin, plane(|x, y| on(in_face(i, x, y)))),
                    (MaskClass::Neck, plane(|x, y| on(in_neck(i, x, y)))),
                ]
                .into(),
            })
            .collect();
        let mut global = BTreeMap::new();
        if body {
            global.insert(MaskClass::BodySkin, plane(|x, y| on(in_body(x, y))));
        }
        let owner = plane(|x, y| {
            (0..faces)
                .find(|&i| in_face(i, x, y))
                .map_or(255, |i| i as u8)
        });
        let analysis = FeatureAnalysis {
            key: *blake3::hash(&[faces as u8, u8::from(body)]).as_bytes(),
            source_size_l0: [W, H],
            coords: Arc::new(Grid),
            guide: Arc::new(Grid),
            masks: Arc::new(MaskSet {
                capability: Capability::Reduced,
                faceset_hash: [13; 32],
                mask_w: W,
                mask_h: H,
                global,
                faces: masks,
                face_owner: Some(owner),
                models: Vec::new(),
                impl_version: 1,
            }),
            faces: Vec::new(),
        };
        let faces = Arc::new(FaceSet {
            faces: list,
            space: AnalysisSpace {
                width_px_full: W,
                height_px_full: H,
                orientation: 1,
                lens_profile_hash: [0; 32],
            },
            rejected_count: 0,
            models: vec!["fixture@1".into()],
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: 1,
            timings_ms: FaceTimings::default(),
        });
        (analysis, faces)
    }

    /// Skin with chroma blotches, one red patch per face (on the seam for face 1), and a darker,
    /// yellower neck and body.
    pub fn image() -> Arc<LinearImage> {
        let ok = OklabWork::new().unwrap();
        let data = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (fx, fy) = (x as f32, y as f32);
                let da = 0.009 * (fx * 0.07).sin() * (fy * 0.06).cos();
                let db = 0.009 * (fx * 0.055 + fy * 0.045).cos();
                let red: f32 = [(512.0, 176.0), (950.0, 160.0)]
                    .iter()
                    .map(|&(cx, cy)| {
                        0.036 * (-0.5 * ((fx - cx).hypot(fy - cy) / 9.0).powi(2)).exp()
                    })
                    .sum();
                let lab = if in_body(x, y) || in_neck(1, x, y) {
                    [0.64, 0.050 + 0.5 * da, 0.072 + 0.5 * db]
                } else {
                    [
                        0.70 + 0.010 * (fx * 0.02).sin(),
                        0.054 + da + red,
                        0.064 + db,
                    ]
                };
                let [r, g, b] = ok.to_work(lab.map(f64::from)).map(|c| c as f32);
                [r, g, b, 0.0]
            })
            .collect();
        Arc::new(LinearImage { w: W, h: H, data })
    }

    /// One executor over the scene, with the entry points of preview and tiled export.
    pub struct Scene {
        pub exec: Arc<DevelopExecutor>,
        pub l0: Arc<LinearImage>,
        pub pyramid: PreviewPyramid,
        pub faces: Arc<FaceSet>,
        pub base: DevelopParams,
        pub ctx: RenderCtx,
        pub cancel: CancellationToken,
    }

    impl Scene {
        pub fn new(faces: usize, body: bool, max_delta_l: Option<f32>) -> Self {
            let (analysis, faces) = analysis(faces, body);
            let l0 = image();
            let mut pyramid = PreviewPyramid::new(W, H);
            pyramid.build_from(0, &l0).unwrap();
            let mut exec = DevelopExecutor::new(
                DevelopConfig {
                    color: SourceColor::WorkingRgb,
                    long_edge_l0: W,
                    noise_model: None,
                    cfa: None,
                    lut_loader: None,
                },
                cache(),
            )
            .unwrap()
            .with_feature_analysis(analysis)
            .with_face_set(Arc::clone(&faces));
            if let Some(limit) = max_delta_l {
                exec.set_max_delta_l(limit);
            }
            let mut base = DevelopParams::default();
            base.denoise.chroma = 0;
            base.sharpen.amount = 0;
            Self {
                exec: Arc::new(exec),
                l0,
                pyramid,
                faces,
                base,
                ctx: render_ctx("b3:t-r03-13"),
                cancel: CancellationToken::new(),
            }
        }

        pub fn with(&self, layers: &[serde_json::Value]) -> DevelopParams {
            let mut params = self.base.clone();
            params.retouch.layers = layers.to_vec();
            params
        }

        pub fn request<'a>(
            &'a self,
            params: &'a DevelopParams,
            map: &'a GeomMap,
            level: u8,
        ) -> PreviewRequest<'a> {
            PreviewRequest {
                params,
                map,
                ctx: &self.ctx,
                session: "r03",
                level,
                quality: Quality::Settled,
                pyramid_gen: 0,
                output: None,
                cancel: &self.cancel,
            }
        }

        pub fn preview(&self, params: &DevelopParams) -> Vec<u8> {
            let map = identity(self.pyramid.dims(2));
            self.exec
                .render_preview(&self.pyramid, &self.request(params, &map, 2))
                .unwrap()
                .rgba8
        }

        pub fn export(
            &self,
            (device, queue): &(wgpu::Device, wgpu::Queue),
            image: &Arc<LinearImage>,
            params: &DevelopParams,
            bits: BitDepth,
            tile: u32,
        ) -> Vec<u8> {
            let output = OutputTransform::new(
                OutputTarget {
                    kind: TargetKind::Srgb,
                    icc_hash: None,
                    bits,
                    dither: false,
                },
                None,
            )
            .unwrap();
            let map = identity((W, H));
            // Cache keys identify the source by hash, so another image needs another one.
            let mut ctx = self.ctx.clone();
            if !Arc::ptr_eq(image, &self.l0) {
                ctx.source_fast_hash = blake3::hash(bytemuck::cast_slice(&image.data)).to_string();
            }
            let mut src = self
                .exec
                .tile_source(
                    ExportSource::Linear(Arc::clone(image)),
                    params.clone(),
                    ctx,
                    "r03-export",
                    0,
                    false,
                    self.cancel.clone(),
                )
                .with_geometry(&map);
            let mut sink = RecordingSink::default();
            let req = ExportRender {
                session: "r03-export",
                map: &map,
                output: &output,
                lut: None,
                pre_n17_halo: src.pre_n17_halo(),
                heal_ops: &[],
                post: None,
                tile,
            };
            TileExporter::new(device, queue)
                .export(&req, &mut src, &mut sink, &self.cancel, &|_, _| {})
                .unwrap();
            sink.pixels
        }
    }

    pub fn layer(
        kind: &str,
        face: u8,
        opacity: u8,
        params: &serde_json::Value,
    ) -> serde_json::Value {
        json!({
            "id": format!("{kind}-{face}"),
            "type": kind,
            "enabled": true,
            "opacity": opacity,
            "face_ref": {"faceId": format!("{face:016x}")},
            "ai": {"task": "face_parts", "classes": ["face_skin"]},
            "params": params
        })
    }

    pub fn redness(face: u8, opacity: u8) -> serde_json::Value {
        layer("skin_redness", face, opacity, &json!({"amount": 90}))
    }

    pub fn even(face: u8, opacity: u8, body_match: u8) -> serde_json::Value {
        let params = json!({"amount": 80, "body_match": body_match});
        layer("skin_even", face, opacity, &params)
    }

    pub fn tone(face: u8, opacity: u8, apply_to: &str) -> serde_json::Value {
        let params = json!({"preset": "cool_white", "amount": 100, "apply_to": apply_to});
        layer("skin_tone", face, opacity, &params)
    }

    /// Largest 8-bit change inside `inside`, at preview level 2.
    pub fn change(a: &[u8], b: &[u8], inside: impl Fn(u32, u32) -> bool) -> u8 {
        let w = W.div_ceil(4) as usize;
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .enumerate()
            .filter(|(i, _)| inside((i % w * 4 + 2) as u32, (i / w * 4 + 2) as u32))
            .flat_map(|(_, (p, q))| (0..3).map(move |c| p[c].abs_diff(q[c])))
            .max()
            .unwrap()
    }
}

// TC-INT-SKIN-072, TC-INT-PIPE-010 (T-R03-13): redness, even and tone alone and together with R01
// reach preview and tiled export through the executor, in DEC-074 order whatever the document
// order. Export equals the node reference; 512/1024 tiles equal the full frame; L2 matches export.
#[test]
fn n15_r03_layers_match_the_node_reference_in_preview_and_export() {
    use literaw_core::mask::coord::RenderRegion;
    use literaw_core::nodes::retouch::blemish::{BlemishEdit, BlemishNode};
    use literaw_core::nodes::retouch::skin::{
        SkinEdit, SkinInputs, SkinNode, SkinTarget, face_canonical_roi,
    };
    use literaw_core::nodes::retouch::tone::{
        ToneEdit, ToneInputs, ToneNode as SkinToneNode, tone_canonical_roi,
    };
    use literaw_retouch::{
        blemish::BlemishLayerParams, skin::decode_layer as decode_skin,
        tone::decode_layer as decode_tone,
    };
    use r03::{H, W};

    let scene = r03::Scene::new(1, true, None);
    let smooth = r03::layer(
        "skin_smooth",
        1,
        100,
        &json!({"mode": "highpass", "amount": 60, "texture": 50, "dnb": 30}),
    );
    let at = |x: f32, y: f32| ((x + 0.5) / W as f32, (y + 0.5) / H as f32);
    let ((x, y), (src_x, src_y)) = (at(512.0, 176.0), at(556.0, 176.0));
    let blemish = r03::layer(
        "blemish",
        1,
        100,
        &json!({"amount": 100, "spots": [{
            "id": "000000000001", "x": x, "y": y, "r": 0.016, "kind": "acne", "selected": true,
            "src": {"x": src_x, "y": src_y}
        }]}),
    );
    let cases = [
        ("redness", vec![r03::redness(1, 100)]),
        ("even", vec![r03::even(1, 100, 60)]),
        ("tone", vec![r03::tone(1, 100, "all_skin")]),
        (
            "combined",
            vec![
                r03::tone(1, 70, "all_skin"),
                smooth,
                r03::even(1, 80, 60),
                blemish,
                r03::redness(1, 90),
            ],
        ),
    ];

    // The nodes run directly on the pixels N15 receives.
    let map = identity((W, H));
    let (_, _, pre) = scene
        .exec
        .render_pre_n15(
            &scene.l0,
            &scene.pyramid,
            &scene.request(&scene.base, &map, 0),
            0,
        )
        .unwrap();
    let pre: Vec<[f32; 3]> = pre.as_chunks::<3>().0.to_vec();
    let slice = |px: &[[f32; 3]], r: RenderRegion| -> Vec<[f32; 3]> {
        assert_eq!(r.level, 0, "the ROI is measured at L0");
        (r.y..r.y + r.h)
            .flat_map(|y| {
                let start = (y * W + r.x) as usize;
                px[start..start + r.w as usize].iter().copied()
            })
            .collect()
    };
    let full = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    let (analysis, _) = r03::analysis(1, true);
    let face = &scene.faces.faces[0];
    let roi = face_canonical_roi(face, &r03::Grid, [W, H]);
    let tone_roi = tone_canonical_roi(face, Some(&analysis), &r03::Grid, [W, H]);
    assert!(
        tone_roi.y + tone_roi.h >= 353,
        "the neck down to y = 353 is measured"
    );
    let reference = |layers: &[serde_json::Value]| -> Vec<[f32; 3]> {
        let opacity = |raw: &serde_json::Value| raw["opacity"].as_u64().unwrap() as u8;
        let tones: Vec<_> = (layers.iter())
            .filter_map(|raw| Some((decode_tone(raw).ok()??, opacity(raw))))
            .collect();
        let skins: Vec<_> = (layers.iter())
            .filter_map(|raw| Some((decode_skin(raw).ok()?, opacity(raw))))
            .collect();
        let tone_edits: Vec<_> = (tones.iter())
            .map(|(layer, opacity)| ToneEdit {
                layer: Some(layer),
                face: Some(face),
                canonical_roi: tone_roi,
                opacity: *opacity,
                enabled: true,
                automatic: false,
            })
            .collect();
        let skin_edits: Vec<_> = (skins.iter())
            .map(|(layer, opacity)| SkinEdit {
                layer,
                target: SkinTarget::Face(face),
                canonical_roi: roi,
                opacity: *opacity,
                enabled: true,
                automatic: false,
            })
            .collect();
        let node = SkinToneNode::default();
        let skin_node = SkinNode::default();
        let read_n15 = |r| Ok(slice(&pre, r));
        let n15 = SkinInputs {
            frame: [W, H],
            input_key: CacheKey([1; 32]),
            analysis: Some(&analysis),
            coords: &r03::Grid,
            read_rgb: &read_n15,
            cancel: &scene.cancel,
        };
        let spots: Vec<BlemishLayerParams> = (layers.iter())
            .filter(|raw| raw["type"] == "blemish")
            .map(|raw| serde_json::from_value(raw["params"].clone()).unwrap())
            .collect();
        let blemish_edits: Vec<_> = (spots.iter())
            .map(|params| BlemishEdit {
                face,
                params,
                opacity: 100,
                enabled: true,
            })
            .collect();
        let blemish_node = BlemishNode::default();
        let healed = blemish_node
            .prepare_stack(n15, &blemish_edits)
            .unwrap()
            .render(full)
            .unwrap();
        let read_healed = |r| Ok(slice(&healed, r));
        let before = node
            .prepare_pre_smooth(
                ToneInputs {
                    n15_input: Some(n15),
                    ..ToneInputs::from_n15(SkinInputs {
                        input_key: CacheKey([4; 32]),
                        read_rgb: &read_healed,
                        ..n15
                    })
                },
                &tone_edits,
            )
            .unwrap()
            .render(full)
            .unwrap();
        let read_before = |r| Ok(slice(&before, r));
        let smoothed = skin_node
            .prepare(
                SkinInputs {
                    input_key: CacheKey([2; 32]),
                    read_rgb: &read_before,
                    ..n15
                },
                &skin_edits,
            )
            .unwrap()
            .render(full, false)
            .unwrap()
            .pixels;
        let read_smoothed = |r| Ok(slice(&smoothed, r));
        node.prepare_post_smooth(
            ToneInputs {
                n15_input: Some(n15),
                ..ToneInputs::from_n15(SkinInputs {
                    input_key: CacheKey([3; 32]),
                    read_rgb: &read_smoothed,
                    ..n15
                })
            },
            &tone_edits,
        )
        .unwrap()
        .render(full)
        .unwrap()
    };

    let neutral = scene.preview(&scene.base);
    // As in the app, the export has its own executor: a preview without L0 caches upsampled bands.
    let exporter = r03::Scene::new(1, true, None);
    let gpu = gpu();
    for (name, layers) in &cases {
        let params = scene.with(layers);
        let preview = scene.preview(&params);
        assert!(
            r03::change(&preview, &neutral, |x, y| r03::in_face(0, x, y)) >= 3,
            "{name} must change the face"
        );
        assert_eq!(
            r03::change(&preview, &neutral, |x, _| x > 760),
            0,
            "{name} must leave the background alone"
        );
        let mut reversed = layers.clone();
        reversed.reverse();
        assert!(
            scene.preview(&scene.with(&reversed)) == preview,
            "{name}: document order must not matter"
        );

        let expected = reference(layers);
        let Some(gpu) = &gpu else { continue };
        let image = Arc::new(LinearImage {
            w: W,
            h: H,
            data: expected.iter().map(|&[r, g, b]| [r, g, b, 0.0]).collect(),
        });
        let full_u8 = exporter.export(gpu, &exporter.l0, &params, BitDepth::U8, 2048);
        let lsb = |a: &[u8], b: &[u8]| {
            let code = |px: &[u8]| u16::from_le_bytes([px[0], px[1]]);
            (a.chunks_exact(2).zip(b.chunks_exact(2)))
                .map(|(a, b)| code(a).abs_diff(code(b)))
                .max()
                .unwrap()
        };
        let u16_512 = exporter.export(gpu, &exporter.l0, &params, BitDepth::U16, 512);
        let u16_1024 = exporter.export(gpu, &exporter.l0, &params, BitDepth::U16, 1024);
        let ref_u16 = exporter.export(gpu, &image, &scene.base, BitDepth::U16, 1024);
        let reference_lsb = lsb(&u16_1024, &ref_u16);
        let max_lsb = lsb(&u16_512, &u16_1024);
        eprintln!("T-R03-13 {name}: 16-bit vs reference {reference_lsb}, 512 vs 1024 {max_lsb}");
        assert!(
            reference_lsb <= 1,
            "{name}: export vs node reference = {reference_lsb} LSB"
        );
        assert!(max_lsb <= 1, "{name}: 16-bit tile diff {max_lsb}");
        for tile in [512, 1024] {
            let tiled = exporter.export(gpu, &exporter.l0, &params, BitDepth::U8, tile);
            let (max, _, _) = delta_e_stats(&full_u8, 3, &tiled, 3);
            assert!(max <= 0.1, "{name}: {tile} px tiles vs full = {max}");
        }
        let shrunk = linear_to_srgb_rgb8(&downsample2x(&downsample2x(&srgb_u8_to_linear_image(
            &full_u8, 3, W, H,
        ))));
        let (_, p95, _) = delta_e_stats(&preview, 4, &shrunk, 3);
        let ssim = ssim_luma(&preview, 4, &shrunk, 3);
        eprintln!("T-R03-13 {name}: L2 vs export p95={p95:.4} ssim={ssim:.4}");
        assert!(p95 <= 1.0, "{name}: L2 vs export p95 = {p95}");
        assert!(ssim >= 0.98, "{name}: L2 vs export SSIM = {ssim}");
    }

    // An upstream edit reaches the cached statistics.
    let mut brighter = scene.with(&cases[3].1);
    brighter.exposure.ev = 0.35;
    let warm = scene.preview(&brighter);
    assert!(
        warm == r03::Scene::new(1, true, None).preview(&brighter),
        "a warm cache must give the pixels of a cold one"
    );
}

// TC-INT-SKIN-073, TC-INT-PIPE-010 (T-R03-13): faces keep their own opacity, a missing or shared
// body mask falls back to the face, legacy layers are identity, and the context caps skin_tone.
#[test]
fn n15_r03_masks_faces_legacy_and_context_cap() {
    use r03::{FACES, in_body, in_face};

    let two = r03::Scene::new(2, true, None);
    let neutral = two.preview(&two.base);
    let both = |second: u8| {
        two.preview(&two.with(&[
            r03::tone(1, 100, "all_skin"),
            r03::tone(2, second, "all_skin"),
            r03::even(1, 100, 100),
            r03::redness(2, second),
        ]))
    };
    let (strong, weak, off) = (both(100), both(30), both(0));
    let second = |x, y| in_face(1, x, y);
    let (strong_by, weak_by) = (
        r03::change(&strong, &neutral, second),
        r03::change(&weak, &neutral, second),
    );
    assert!(
        weak_by > 0 && strong_by > weak_by,
        "{strong_by} vs {weak_by}"
    );
    assert_eq!(r03::change(&off, &neutral, second), 0);
    for other in [&weak, &off] {
        assert_eq!(
            r03::change(other, &strong, |x, _| (x as f32) < FACES[1].0 - FACES[1].2),
            0,
            "the opacity of face 2 must not reach face 1"
        );
    }
    // The body mask has no owner while there are two faces.
    let body = |x, y| in_body(x, y) && !in_face(0, x, y) && y > 290;
    assert_eq!(r03::change(&strong, &neutral, body), 0);

    let single = r03::Scene::new(1, true, None);
    let no_body = r03::Scene::new(1, false, None);
    let all_skin = [r03::tone(1, 100, "all_skin"), r03::even(1, 100, 100)];
    let face_only = [r03::tone(1, 100, "face_only"), r03::even(1, 100, 0)];
    let with_body = single.preview(&single.with(&all_skin));
    assert!(r03::change(&with_body, &neutral, body) > 0);
    let fallback = no_body.preview(&no_body.with(&all_skin));
    assert_eq!(fallback, no_body.preview(&no_body.with(&face_only)));
    assert_eq!(r03::change(&fallback, &neutral, body), 0);

    // Legacy layers: no face binding, or no params.
    let mut unbound = r03::tone(1, 100, "all_skin");
    unbound.as_object_mut().unwrap().remove("face_ref");
    let mut bare = r03::even(1, 100, 0);
    bare.as_object_mut().unwrap().remove("params");
    let legacy = single.with(&[unbound, bare]);
    assert_eq!(single.preview(&legacy), neutral);
    assert!(!DevelopExecutor::has_unsupported_retouch(&legacy, false));
    let active = single.with(&all_skin);
    assert!(DevelopExecutor::has_unsupported_retouch(&active, false));
    assert!(!DevelopExecutor::has_unsupported_retouch(&active, true));
    let mut invalid = r03::redness(1, 100);
    invalid["params"]["amount"] = json!(101);
    assert!(DevelopExecutor::has_unsupported_retouch(
        &single.with(&[invalid]),
        true
    ));

    // The metrics R06 reads come from the whole stack, and a tighter context lowers both the
    // measured change and the pixels. 2 is the lowest limit R06 accepts; the preset stays under 4.
    let tight = r03::Scene::new(1, true, Some(2.0));
    let params = single.with(&[
        r03::layer(
            "skin_smooth",
            1,
            100,
            &json!({"mode": "highpass", "amount": 20, "texture": 50, "dnb": 0}),
        ),
        r03::tone(1, 100, "all_skin"),
    ]);
    let observe = |scene: &r03::Scene| {
        let map = identity((r03::W, r03::H));
        let request = scene.request(&params, &map, 0);
        let seen = scene
            .exec
            .observe_retouch(&scene.l0, &scene.pyramid, &request, 512.0)
            .unwrap();
        seen.skin.into_iter().next().unwrap()
    };
    let (open, capped) = (observe(&single), observe(&tight));
    eprintln!(
        "T-R03-13 mean dLab: default {:?} A={} | limit 2 {:?} A={}",
        open.mean_dlab, open.tone_amount, capped.mean_dlab, capped.tone_amount
    );
    assert!(open.mean_dlab[0] > 2.0 && open.mean_dlab[0] <= 6.05);
    assert!(capped.mean_dlab[0] <= 2.05);
    assert!(capped.tone_amount < open.tone_amount);
    assert_eq!(open.tone_preset.as_deref(), Some("cool_white"));
    assert_eq!(open.smoothing_pct, 20, "the R01 fields stay filled");
    assert!(open.mode.is_some() && open.face_neck_de.is_some());
    assert_ne!(tight.preview(&params), single.preview(&params));
}
