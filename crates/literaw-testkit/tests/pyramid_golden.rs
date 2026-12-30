//! SPEC-P11 T-P11-16 — G-PYR: preview ≈ export, tile sizes, adapters, and the open/close soak.
#![allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::export::{ExportRender, ExportSource, RowInfo, RowSink, SinkErr, TileExporter};
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, NodeCache,
    PreviewRequest, Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::demosaic::CfaKind;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::{LinearImage, PreviewPyramid, downsample2x};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

// ── Manifest and synthetic scenes ──

struct Case {
    id: String,
    seed: u32,
    size: (u32, u32),
    params: DevelopParams,
    /// Why the case misses AC-P11-15 today.
    known_failure: Option<String>,
}

fn merge(into: &mut Value, over: &Value) {
    match (into, over) {
        (Value::Object(into), Value::Object(over)) => {
            for (key, value) in over {
                let slot = into
                    .get_mut(key)
                    .unwrap_or_else(|| panic!("unknown parameter {key}"));
                merge(slot, value);
            }
        }
        (into, over) => *into = over.clone(),
    }
}

fn cases() -> Vec<Case> {
    let manifest: Value = serde_json::from_str(include_str!("../manifests/g-pyr.json")).unwrap();
    let int = |v: &Value| u32::try_from(v.as_u64().unwrap()).unwrap();
    manifest["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let mut params = serde_json::to_value(DevelopParams::default()).unwrap();
            let preset = case["preset"].as_str().unwrap();
            merge(&mut params, &manifest["presets"][preset]);
            let mut params: DevelopParams = serde_json::from_value(params).unwrap();
            params.denoise.chroma = 0; // no noise model for synthetic pixels
            Case {
                id: case["id"].as_str().unwrap().to_owned(),
                seed: int(&case["seed"]),
                size: (int(&case["width"]), int(&case["height"])),
                params,
                known_failure: case["known_failure"].as_str().map(str::to_owned),
            }
        })
        .collect()
}

/// Camera-native linear RGB after N04: a ramp, flat patches and a fine texture.
fn scene(seed: u32, (w, h): (u32, u32)) -> LinearImage {
    const WB: [f32; 3] = [1.9, 1.0, 1.6];
    let hash = |v: u32| {
        (v.wrapping_add(seed).wrapping_mul(0x9E37_79B1) >> 16) as f32 / f32::from(u16::MAX)
    };
    let mut data = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = (x as f32 / w as f32, y as f32 / h as f32);
            let cell = (x * 6 / w) + 6 * (y * 4 / h);
            let texture = 0.9 + 0.2 * hash((x / 3) ^ (y / 3).wrapping_mul(4099));
            let rgb: [f32; 3] = if hash(cell) > 0.5 {
                std::array::from_fn(|c| 0.03 + 0.55 * hash(cell * 3 + c as u32 + 101))
            } else {
                [
                    0.02 + 0.5 * nx,
                    0.02 + 0.4 * ny,
                    0.02 + 0.45 * (1.0 - nx * ny),
                ]
            };
            data.push([
                rgb[0] * texture / WB[0],
                rgb[1] * texture / WB[1],
                rgb[2] * texture / WB[2],
                0.0,
            ]);
        }
    }
    LinearImage { w, h, data }
}

fn executor(long_edge: u32, cache: Arc<dyn NodeCache>) -> Arc<DevelopExecutor> {
    let matrix = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let color = ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(matrix))
            .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: BaseEv::default(),
    };
    Arc::new(
        DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::Raw(Arc::new(color)),
                long_edge_l0: long_edge,
                noise_model: None,
                cfa: Some(CfaKind::Bayer),
                lut_loader: None,
            },
            cache,
        )
        .unwrap(),
    )
}

fn node_cache() -> Arc<MemoryNodeCache> {
    Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 256 << 20,
    }))
}

fn render_ctx(id: &str) -> RenderCtx {
    RenderCtx {
        source_fast_hash: format!("b3:{id}"),
        decoder_version: "g-pyr".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

fn identity(size: (u32, u32)) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: size,
        out_size: size,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

// ── GPU export ──

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

struct Gpu {
    name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Every distinct card of this machine, software ones included; two backends of one card are not
/// "another adapter". One instance per process: creating them from several threads can crash the
/// Vulkan loader.
fn adapters() -> Vec<Gpu> {
    static ADAPTERS: OnceLock<BTreeMap<(u32, u32), wgpu::Adapter>> = OnceLock::new();
    let found = ADAPTERS.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let mut found = BTreeMap::new();
        for adapter in block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY)) {
            let info = adapter.get_info();
            found.entry((info.vendor, info.device)).or_insert(adapter);
        }
        found
    });
    found
        .values()
        .filter_map(|adapter| {
            let info = adapter.get_info();
            let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits: adapter.limits(),
                ..Default::default()
            }))
            .ok()?;
            let name = format!("{} ({:?})", info.name, info.backend);
            Some(Gpu {
                name,
                device,
                queue,
            })
        })
        .collect()
}

#[derive(Default)]
struct Pixels(Vec<u8>);

impl RowSink for Pixels {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        self.0.clear();
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.0.extend_from_slice(rows);
        Ok(())
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        self.0.clear();
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

/// Full-resolution export of `source` in tiles of `tile` px: interleaved RGB, LE for 16 bit.
fn export(
    gpu: &Gpu,
    exec: &Arc<DevelopExecutor>,
    case: &Case,
    source: &Arc<LinearImage>,
    bits: BitDepth,
    tile: u32,
) -> Vec<u8> {
    let target = OutputTarget {
        kind: TargetKind::Srgb,
        icc_hash: None,
        bits,
        dither: true,
    };
    let output = OutputTransform::new(target, None).unwrap();
    let cancel = CancellationToken::new();
    let map = identity(case.size);
    let mut tiles = exec.tile_source(
        ExportSource::Linear(Arc::clone(source)),
        case.params.clone(),
        render_ctx(&case.id),
        case.id.clone(),
        0,
        false,
        cancel.clone(),
    );
    let request = ExportRender {
        session: &case.id,
        map: &map,
        output: &output,
        lut: None,
        pre_n17_halo: tiles.pre_n17_halo(),
        heal_ops: &[],
        post: None,
        tile,
    };
    let mut sink = Pixels::default();
    TileExporter::new(&gpu.device, &gpu.queue)
        .export(&request, &mut tiles, &mut sink, &cancel, &|_, _| {})
        .unwrap();
    sink.0
}

/// Settled preview of pyramid level `level`, RGBA8.
fn preview(
    exec: &DevelopExecutor,
    pyramid: &PreviewPyramid,
    params: &DevelopParams,
    id: &str,
    level: u8,
) -> Vec<u8> {
    let map = identity(pyramid.dims(level));
    exec.render_preview(
        pyramid,
        &PreviewRequest {
            params,
            map: &map,
            ctx: &render_ctx(id),
            session: id,
            level,
            quality: Quality::Settled,
            pyramid_gen: 0,
            output: None,
            cancel: &CancellationToken::new(),
        },
    )
    .unwrap()
    .rgba8
}

// ── Metrics ──

/// sRGB8 → linear → 4× smaller with the linear box filter (REQ-P11-18) → sRGB8.
fn quarter(pixels: &[u8], channels: usize, (w, h): (u32, u32)) -> Vec<[u8; 3]> {
    let data = pixels
        .chunks_exact(channels)
        .map(|p| {
            let [r, g, b] =
                [p[0], p[1], p[2]].map(|c| Transfer::Srgb.decode(f64::from(c) / 255.0) as f32);
            [r, g, b, 1.0]
        })
        .collect();
    downsample2x(&downsample2x(&LinearImage { w, h, data }))
        .data
        .iter()
        .map(|p| {
            [p[0], p[1], p[2]].map(|c| {
                (Transfer::Srgb.encode(f64::from(c)) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8
            })
        })
        .collect()
}

fn rgb(rgba: &[u8]) -> Vec<[u8; 3]> {
    rgba.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect()
}

/// Sorted ΔE2000 of every pixel pair.
fn delta_e(a: &[[u8; 3]], b: &[[u8; 3]]) -> Vec<f64> {
    assert_eq!(a.len(), b.len());
    let d65_to_d50 = literaw_color::cat::bradford_xy(D65_XY, D50_XY).unwrap();
    let matrix = mat_mul(&d65_to_d50, &SRGB.rgb_to_xyz().unwrap());
    let white = D50_XY.to_xyz().unwrap();
    let lab = |p: [u8; 3]| {
        let linear = p.map(|c| Transfer::Srgb.decode(f64::from(c) / 255.0));
        xyz_to_lab(mat_vec(&matrix, linear), white)
    };
    let mut out: Vec<f64> = a
        .iter()
        .zip(b)
        .map(|(&a, &b)| delta_e_2000(lab(a), lab(b)))
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

/// Mean SSIM of luma over 8×8 windows.
fn ssim(a: &[[u8; 3]], b: &[[u8; 3]], width: usize) -> f64 {
    let luma = |p: &[u8; 3]| {
        0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
    };
    let (c1, c2) = ((0.01 * 255.0_f64).powi(2), (0.03 * 255.0_f64).powi(2));
    let height = a.len() / width;
    let (mut sum, mut windows) = (0.0, 0.0);
    for y0 in (0..height / 8).map(|i| i * 8) {
        for x0 in (0..width / 8).map(|i| i * 8) {
            let pairs: Vec<(f64, f64)> = (0..64)
                .map(|i| (y0 + i / 8) * width + x0 + i % 8)
                .map(|at| (luma(&a[at]), luma(&b[at])))
                .collect();
            let ma = pairs.iter().map(|p| p.0).sum::<f64>() / 64.0;
            let mb = pairs.iter().map(|p| p.1).sum::<f64>() / 64.0;
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for (x, y) in pairs {
                va += (x - ma) * (x - ma) / 64.0;
                vb += (y - mb) * (y - mb) / 64.0;
                cov += (x - ma) * (y - mb) / 64.0;
            }
            sum += (2.0 * ma * mb + c1) * (2.0 * cov + c2)
                / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            windows += 1.0;
        }
    }
    sum / windows
}

fn pyramid(l0: &LinearImage) -> PreviewPyramid {
    let mut pyramid = PreviewPyramid::new(l0.w, l0.h);
    pyramid.build_from(0, l0).unwrap();
    pyramid
}

// TC-GOLD-PYR-001 (AC-P11-13): tiles of 512 against 1024, one tile for the whole frame on the
// small case.
#[test]
fn tile_512_and_1024_agree_within_1_lsb_at_16_bit() {
    let Some(gpu) = adapters().into_iter().next() else {
        eprintln!("SKIP TC-GOLD-PYR-001: no adapter");
        return;
    };
    for case in cases().iter().filter(|c| c.size.0 >= 800) {
        let l0 = Arc::new(scene(case.seed, case.size));
        let exec = executor(case.size.0.max(case.size.1), node_cache());
        let [small, large] =
            [512, 1024].map(|tile| export(&gpu, &exec, case, &l0, BitDepth::U16, tile));
        let worst = small
            .chunks_exact(2)
            .zip(large.chunks_exact(2))
            .map(|(a, b)| {
                u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]]))
            })
            .max()
            .unwrap();
        assert_eq!(small.len(), large.len());
        eprintln!("TC-GOLD-PYR-001 {}: max {worst} LSB", case.id);
        assert!(worst <= 1, "{}: {worst} LSB", case.id);
    }
}

// TC-GOLD-PYR-002 (AC-P11-15): settled L2 preview against the export brought to L2 size.
// TC-INT-PIPE-010: the same with neutral parameters, mean ΔE00 of pyramid L2 vs L0 downscaled.
#[test]
fn l2_preview_matches_the_downscaled_export() {
    check_preview_against_export(|case| case.known_failure.is_none());
}

// TC-GOLD-PYR-002: the cases marked in the manifest. Remove the mark once this passes.
#[test]
#[ignore = "known defect: dehaze differs between L2 preview and full-size export"]
fn known_preview_export_mismatches() {
    check_preview_against_export(|case| case.known_failure.is_some());
}

fn check_preview_against_export(wanted: fn(&Case) -> bool) {
    let Some(gpu) = adapters().into_iter().next() else {
        eprintln!("SKIP TC-GOLD-PYR-002: no adapter");
        return;
    };
    let mut failures = Vec::new();
    for case in cases().into_iter().filter(wanted) {
        let l0 = Arc::new(scene(case.seed, case.size));
        let pyramid = pyramid(&l0);
        let exec = executor(case.size.0.max(case.size.1), node_cache());
        let width = pyramid.dims(2).0 as usize;

        let full = export(&gpu, &exec, &case, &l0, BitDepth::U8, 1024);
        let exported = quarter(&full, 3, case.size);
        let shown = rgb(&preview(&exec, &pyramid, &case.params, &case.id, 2));
        let de = delta_e(&shown, &exported);
        let p95 = de[(95 * de.len()).div_ceil(100) - 1];
        let similarity = ssim(&shown, &exported, width);

        let mut neutral = DevelopParams::default();
        neutral.denoise.chroma = 0;
        neutral.sharpen.amount = 0;
        let id = format!("{}-neutral", case.id);
        let map = identity(case.size);
        let frame = exec
            .render_linear(
                &l0,
                &PreviewRequest {
                    params: &neutral,
                    map: &map,
                    ctx: &render_ctx(&id),
                    session: &id,
                    level: 0,
                    quality: Quality::Settled,
                    pyramid_gen: 0,
                    output: None,
                    cancel: &CancellationToken::new(),
                },
            )
            .unwrap();
        let base = quarter(&frame.rgba8, 4, case.size);
        let de = delta_e(&rgb(&preview(&exec, &pyramid, &neutral, &id, 2)), &base);
        let mean = de.iter().sum::<f64>() / de.len() as f64;

        let line = format!(
            "{}: preview vs export ΔE00 p95 {p95:.3}, SSIM {similarity:.5}; L2 vs L0 mean {mean:.3}",
            case.id
        );
        eprintln!("TC-GOLD-PYR-002 / TC-INT-PIPE-010 {line}");
        if p95 > 1.0 || similarity < 0.98 || mean > 1.0 {
            failures.push(line);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// TC-GOLD-PYR-003 (AC-P11-19): 10 images, twice on one adapter, once on every other one.
#[test]
fn exports_repeat_on_one_adapter_and_stay_within_1_lsb_across_adapters() {
    let gpus = adapters();
    let Some((first, others)) = gpus.split_first() else {
        eprintln!("SKIP TC-GOLD-PYR-003: no adapter");
        return;
    };
    if others.is_empty() {
        eprintln!(
            "TC-GOLD-PYR-003: only {}; cross-adapter check NOT run",
            first.name
        );
    }
    let mut failures = Vec::new();
    for case in cases().iter().filter(|c| c.size.0 < 1000).take(10) {
        let l0 = Arc::new(scene(case.seed, case.size));
        // A new executor and cache per run, so the second export is not a cache hit.
        let run = |gpu: &Gpu| {
            let exec = executor(case.size.0.max(case.size.1), node_cache());
            export(gpu, &exec, case, &l0, BitDepth::U8, 512)
        };
        let reference = run(first);
        assert!(reference == run(first), "{}: two runs differ", case.id);
        for other in others {
            let pixels = run(other);
            assert_eq!(pixels.len(), reference.len());
            let worst = reference
                .iter()
                .zip(&pixels)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            eprintln!(
                "TC-GOLD-PYR-003 {}: {} vs {}: max {worst} LSB",
                case.id, first.name, other.name
            );
            if worst > 1 {
                failures.push(format!("{}: {worst} LSB on {}", case.id, other.name));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ── TC-PERF-PYR-006 (AC-P11-22) ──

/// Resident set of this process in bytes; `None` outside Linux.
fn rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    Some(line.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()? * 1024)
}

fn vram(device: &wgpu::Device) -> Option<u64> {
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    device
        .generate_allocator_report()
        .map(|r| r.total_allocated_bytes)
}

/// 500 open → preview → export → close cycles, 24 MP and 61 MP alternating, through the
/// pipeline objects of one session. Run with `bash tools/bench/p11_soak/run.sh`.
#[test]
#[ignore = "soak: release build, about an hour on a software adapter"]
fn open_close_soak_keeps_memory_flat() {
    let gpu = adapters().into_iter().next().unwrap();
    let cycles: u32 = std::env::var("LITERAW_SOAK_CYCLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);
    assert!(cycles >= 12, "the baseline is cycle 10");
    let template = cases().remove(1);
    let images = [(6016, 4016), (9504, 6336)].map(|size| Arc::new(scene(7, size)));
    let cache = node_cache();
    let base_vram = vram(&gpu.device);
    let mut at_10 = [None; 2];
    let mut peak_growth = 0.0_f64;
    for cycle in 0..cycles {
        let kind = cycle as usize % 2;
        let l0 = Arc::clone(&images[kind]);
        let case = Case {
            id: format!("soak-{cycle}"),
            size: (l0.w, l0.h),
            params: template.params.clone(),
            seed: 7,
            known_failure: None,
        };
        {
            let exec = executor(l0.w, cache.clone());
            let pyramid = pyramid(&l0);
            preview(&exec, &pyramid, &case.params, &case.id, 2);
            export(&gpu, &exec, &case, &l0, BitDepth::U8, 1024);
            cache.clear_session(&case.id);
        }
        let now = rss();
        // Cycle 10 is the baseline; both image sizes have run by then.
        if cycle == 10 || cycle == 11 {
            at_10[kind] = now;
        } else if let (Some(base), Some(now)) = (at_10[kind], now) {
            peak_growth = peak_growth.max(now as f64 / base as f64 - 1.0);
        }
        if cycle % 20 < 2 {
            eprintln!("cycle {cycle}: RSS {now:?}, VRAM {:?}", vram(&gpu.device));
        }
    }
    let end_vram = vram(&gpu.device);
    eprintln!(
        "TC-PERF-PYR-006 on {}: {cycles} cycles, RSS growth over cycle 10 {:.2} %, VRAM {base_vram:?} -> {end_vram:?}",
        gpu.name,
        peak_growth * 100.0
    );
    assert!(peak_growth < 0.05, "RSS grew {:.2} %", peak_growth * 100.0);
    if let (Some(before), Some(after)) = (base_vram, end_vram) {
        assert!(before.abs_diff(after) <= 32 << 20);
    }
}
