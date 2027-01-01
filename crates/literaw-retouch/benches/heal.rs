//! SPEC-M06 §5 / T-M06-15 — Heal / Clone / Classic Remove performance harness.
//!
//! Covers TC-PERF-HEAL-001 through TC-PERF-HEAL-005 on CPU and (when an adapter
//! is present) GPU. Run in release mode on the target machine (BLK-007):
//!
//! ```text
//! cargo test --release -p literaw-retouch --bench heal -- --ignored --nocapture
//! ```
//!
//! Set `LITERAW_HEAL_TIER=tier_a|tier_b|tier_c|cpu` to assert the §5 p95 budgets
//! on the corresponding hardware tier.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::default_trait_access,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::hint::black_box;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::params::DevelopParams;
use literaw_core::pyramid::LinearImage;
use literaw_gpu::develop::{DevelopFrame, DevelopGpu, DevelopSource};
use literaw_gpu::heal::{HealMode as GpuHealMode, HealPatch, HealRoi};
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};
use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, CpuHealEngine, HealEngine, PoissonParams, RoiAlpha,
    RoiImage, SourcePickParams, clone, poisson, source_pick,
};
use serde_json::{Value, json};

/// Canonical 24 MP frame (L0) and L2 preview dimensions from SPEC-M06 §5.
const L0_W: u32 = 6_000;
const L0_H: u32 = 4_000;
const PREVIEW_W: u32 = L0_W / 4; // 1500
const PREVIEW_H: u32 = L0_H / 4; // 1000
const OP_ID: &str = "01JGB2Q9Z6M8T4V7X1C3E5H9KN";

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    TierA,
    TierB,
    TierC,
    Cpu,
}

fn enforced_tier() -> Option<Tier> {
    match std::env::var("LITERAW_HEAL_TIER")
        .ok()?
        .to_ascii_lowercase()
        .as_str()
    {
        "tier_a" | "a" => Some(Tier::TierA),
        "tier_b" | "b" => Some(Tier::TierB),
        "tier_c" | "c" => Some(Tier::TierC),
        "cpu" => Some(Tier::Cpu),
        _ => panic!("LITERAW_HEAL_TIER must be tier_a, tier_b, tier_c or cpu"),
    }
}

fn requires_gpu() -> bool {
    matches!(
        enforced_tier(),
        Some(Tier::TierA | Tier::TierB | Tier::TierC)
    )
}

fn check_budget(tc: &str, label: &str, tier: Tier, p95_ms: f64, budget_ms: f64) {
    if enforced_tier() == Some(tier) {
        assert!(
            p95_ms <= budget_ms,
            "{tc} ({label}) p95 {p95_ms:.2} ms exceeded {tier:?} budget {budget_ms:.2} ms"
        );
    }
}

fn p95(samples: &mut [f64]) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    let n = samples.len();
    let median = if n.is_multiple_of(2) {
        f64::midpoint(samples[n / 2 - 1], samples[n / 2])
    } else {
        samples[n / 2]
    };
    let idx = (n * 95).div_ceil(100).saturating_sub(1);
    (median, samples[idx])
}

fn measure_ms(warmups: usize, samples: usize, mut f: impl FnMut()) -> (f64, f64) {
    for _ in 0..warmups {
        f();
    }
    let mut ms: Vec<f64> = (0..samples)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    p95(&mut ms)
}

fn block_on<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

fn shared_gpu() -> Option<(wgpu::Device, wgpu::Queue, String)> {
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue, String)>> = OnceLock::new();
    let gpu = GPU.get_or_init(|| {
        let (adapter, summary) = acquire_adapter(&SelftestConfig::default()).ok()?;
        let desc = wgpu::DeviceDescriptor {
            label: Some("heal-bench"),
            required_limits: adapter.limits(),
            ..Default::default()
        };
        let (device, queue) = block_on(adapter.request_device(&desc)).ok()?;
        let label = format!(
            "{} ({:?}, {:?})",
            summary.adapter_name, summary.tier, summary.backend
        );
        Some((device, queue, label))
    });
    assert!(
        gpu.is_some() || !requires_gpu(),
        "no GPU adapter available for the selected tier"
    );
    gpu.clone()
}

fn make_textured_rgb(w: u32, h: u32) -> RoiImage {
    let mut px = Vec::with_capacity(3 * w as usize * h as usize);
    let mut noise = 0x9E37_79B9_u32;
    for y in 0..h {
        for x in 0..w {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = f32::from((noise >> 16) as u16) / 65_536.0 - 0.5;
            let (fx, fy) = (x as f32, y as f32);
            let v = 0.42 + 0.10 * (fx * 0.27).sin() * (fy * 0.31).cos() + 0.04 * grain;
            px.extend([v, v * 0.85, v * 1.15]);
        }
    }
    RoiImage { w, h, px }
}

fn make_spot_roi(radius: u16) -> (RoiImage, RoiAlpha, Vec<[f32; 4]>, [f32; 2]) {
    let side = 2 * radius + 3;
    let w = 2 * side;
    let pixels = usize::from(w) * usize::from(side);
    let mut img = RoiImage {
        w: u32::from(w),
        h: u32::from(side),
        px: Vec::with_capacity(3 * pixels),
    };
    let mut alpha = RoiAlpha {
        w: u32::from(w),
        h: u32::from(side),
        a: Vec::with_capacity(pixels),
    };
    let mut rgba = Vec::with_capacity(pixels);
    let center = f32::from(radius + 1);
    let radius_f = f32::from(radius);
    for y in 0..side {
        for x in 0..w {
            let dx = f32::from(x % side) - center;
            let dy = f32::from(y) - center;
            let r = dx.hypot(dy) / radius_f;
            let a = if x < side {
                ((1.0 - r) * 5.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            alpha.a.push(a);
            let base = 0.42 + 0.10 * (dx * 0.27).sin() * (dy * 0.31).cos();
            let v = if x < side {
                base + a * 0.20
            } else {
                base - 0.13
            };
            img.px.extend([v, v * 0.8, v * 1.2]);
            rgba.push([v, v * 0.8, v * 1.2, 1.0]);
        }
    }
    (img, alpha, rgba, [f32::from(side), 0.0])
}

fn make_hole_roi(hole: u32) -> (RoiImage, RoiAlpha) {
    let margin = (2 * hole).max(64);
    let side = hole + 2 * margin;
    let img = make_textured_rgb(side, side);
    let inside = margin..margin + hole;
    let mut a = Vec::with_capacity(side as usize * side as usize);
    for y in 0..side {
        for x in 0..side {
            a.push(f32::from(u8::from(
                inside.contains(&x) && inside.contains(&y),
            )));
        }
    }
    (
        img,
        RoiAlpha {
            w: side,
            h: side,
            a,
        },
    )
}

fn make_develop_frame(w: u32, h: u32) -> DevelopFrame {
    let model = CameraColorModel::new(
        MatrixSource::LibRawCamXyz,
        DngMatrices::from_libraw([
            [0.6722, -0.0635, -0.0963],
            [-0.4287, 1.2460, 0.2028],
            [-0.0908, 0.2162, 0.5668],
        ]),
    )
    .unwrap();
    let exec = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::Raw(Arc::new(ColorBaseSource {
                model,
                wb_as_shot: Some([1.85, 1.0, 1.45]),
                base_ev: Default::default(),
            })),
            long_edge_l0: w.max(h),
            noise_model: None,
            cfa: None,
            lut_loader: None,
        },
        Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 1 << 20,
        })),
    )
    .unwrap();
    let params = DevelopParams::default();
    let map = GeomMap::of_image(
        &params.geometry,
        &SourceFrame {
            size: (w, h),
            exif: 1,
            focal_35mm: None,
        },
        None,
    );
    exec.gpu_frame(&PreviewRequest {
        params: &params,
        map: &map,
        ctx: &RenderCtx {
            source_fast_hash: "heal-bench".into(),
            decoder_version: "bench".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        },
        session: "heal-bench",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &Default::default(),
    })
    .unwrap()
    .unwrap()
}

fn spot_op_json(index: u32, cx: f64, cy: f64, dx: f64, dy: f64, r: f64) -> Value {
    // Valid Crockford base32 ULID, unique per index.
    let id = format!("01JGB2Q9Z6M8T4V7X1C3E5{index:04}");
    json!({
        "id": id,
        "mode": "clone",
        "shape": { "kind": "spot", "c": [cx, cy], "r": r },
        "feather": 35.0,
        "opacity": 1.0,
        "enabled": true,
        "source": { "offset": [dx, dy], "picked": "manual" }
    })
}

fn peak_rss_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: f64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
}

// TC-PERF-HEAL-001 — Spot heal r<=50px L0 (source pick + Poisson at L2 preview) and
// handle drag r<=100px L0 -> preview frame (24 MP, L2 = 1500x1000).
#[test]
#[ignore = "measure SPEC-M06 §5 latency in a release build"]
fn tc_perf_heal_001_spot_and_handle_drag() {
    // 1. Spot heal r = 50 px L0 -> r = 12.5 px at L2 preview (1500x1000).
    let preview_rgb = make_textured_rgb(PREVIEW_W, PREVIEW_H);
    let pick_params = SourcePickParams {
        op_id: OP_ID,
        center_px: [PREVIEW_W as f32 * 0.5, PREVIEW_H as f32 * 0.5],
        radius_px: 12.5,
        forbidden: None,
    };
    let (spot_img, spot_alpha, spot_rgba, spot_offset) = make_spot_roi(13);

    let (pick_med, pick_p95) = measure_ms(3, 30, || {
        let off =
            source_pick::pick_source(black_box(&preview_rgb), black_box(&pick_params), &Running)
                .unwrap();
        let (out, _) = poisson::heal(
            black_box(&spot_img),
            black_box(&spot_alpha),
            black_box(spot_offset),
            &PoissonParams::default(),
            &Running,
        )
        .unwrap();
        black_box((off, out));
    });
    println!(
        "TC-PERF-HEAL-001 [CPU] Spot heal r=50px L0 (L2 pick+Poisson): median={pick_med:.2} ms, p95={pick_p95:.2} ms (budget CPU<=150 ms)"
    );
    check_budget("TC-PERF-HEAL-001", "spot-cpu", Tier::Cpu, pick_p95, 150.0);

    // 2. Handle drag r = 100 px L0 -> r = 25 px at L2 preview (clone + heal).
    let (drag_img, drag_alpha, drag_rgba, drag_offset) = make_spot_roi(25);
    let (drag_clone_med, drag_clone_p95) = measure_ms(3, 30, || {
        let out = clone::clone(
            black_box(&drag_img),
            black_box(&drag_alpha),
            black_box(drag_offset),
        )
        .unwrap();
        black_box(out);
    });
    let (drag_heal_med, drag_heal_p95) = measure_ms(3, 30, || {
        let (out, _) = poisson::heal(
            black_box(&drag_img),
            black_box(&drag_alpha),
            black_box(drag_offset),
            &PoissonParams::default(),
            &Running,
        )
        .unwrap();
        black_box(out);
    });
    println!(
        "TC-PERF-HEAL-001 [CPU] Drag ROI r=100px L0 (L2 r=25px): clone p95={drag_clone_p95:.2} ms (med={drag_clone_med:.2}), heal p95={drag_heal_p95:.2} ms (med={drag_heal_med:.2})"
    );

    if let Some((device, queue, adapter_name)) = shared_gpu() {
        let mut gpu = DevelopGpu::new(device, queue);
        let spot_roi = HealRoi {
            width: spot_img.w,
            height: spot_img.h,
            rgba: &spot_rgba,
            alpha: &spot_alpha.a,
            offset: spot_offset,
            mode: GpuHealMode::Poisson,
        };
        let (g_spot_med, g_spot_p95) = measure_ms(3, 30, || {
            let off = source_pick::pick_source(
                black_box(&preview_rgb),
                black_box(&pick_params),
                &Running,
            )
            .unwrap();
            let out = gpu.heal_roi(black_box(&spot_roi)).unwrap();
            black_box((off, out));
        });
        println!(
            "TC-PERF-HEAL-001 [GPU {adapter_name}] Spot heal r=50px L0 (L2 pick+GPU Poisson): median={g_spot_med:.2} ms, p95={g_spot_p95:.2} ms (Tier A<=10, B<=40, C<=80 ms)"
        );
        check_budget(
            "TC-PERF-HEAL-001",
            "spot-gpu",
            Tier::TierA,
            g_spot_p95,
            10.0,
        );
        check_budget(
            "TC-PERF-HEAL-001",
            "spot-gpu",
            Tier::TierB,
            g_spot_p95,
            40.0,
        );
        check_budget(
            "TC-PERF-HEAL-001",
            "spot-gpu",
            Tier::TierC,
            g_spot_p95,
            80.0,
        );

        let preview_rgba: Vec<[f32; 4]> = preview_rgb
            .px
            .chunks_exact(3)
            .map(|p| [p[0], p[1], p[2], 1.0])
            .collect();
        let src = DevelopSource {
            key: 101,
            width: PREVIEW_W,
            height: PREVIEW_H,
            rgba: &preview_rgba,
        };
        let frame = make_develop_frame(PREVIEW_W, PREVIEW_H);
        // Upload the source texture once before timing handle drags.
        black_box(gpu.render(&src, &frame, false).unwrap());

        for (mode_name, mode) in [
            ("clone", GpuHealMode::Clone),
            ("heal", GpuHealMode::Poisson),
        ] {
            let drag_roi = HealRoi {
                width: drag_img.w,
                height: drag_img.h,
                rgba: &drag_rgba,
                alpha: &drag_alpha.a,
                offset: drag_offset,
                mode,
            };
            let (g_drag_med, g_drag_p95) = measure_ms(3, 30, || {
                let patch = gpu.heal_roi(black_box(&drag_roi)).unwrap();
                let rendered = gpu
                    .render_with_heal_patches(
                        &src,
                        &frame,
                        false,
                        &[HealPatch {
                            origin: [PREVIEW_W / 2, PREVIEW_H / 2],
                            size: [drag_img.w, drag_img.h],
                            rgba: &patch,
                        }],
                    )
                    .unwrap();
                black_box(rendered);
            });
            println!(
                "TC-PERF-HEAL-001 [GPU {adapter_name}] Handle drag {mode_name} r=100px L0 -> 1500x1000 frame: median={g_drag_med:.2} ms, p95={g_drag_p95:.2} ms (Tier A<=16, B<=33, C<=60 ms)"
            );
            check_budget("TC-PERF-HEAL-001", mode_name, Tier::TierA, g_drag_p95, 16.0);
            check_budget("TC-PERF-HEAL-001", mode_name, Tier::TierB, g_drag_p95, 33.0);
            check_budget("TC-PERF-HEAL-001", mode_name, Tier::TierC, g_drag_p95, 60.0);
        }
    } else {
        println!("TC-PERF-HEAL-001 [GPU] SKIP: no GPU adapter");
    }
}

// TC-PERF-HEAL-002 — L0 heal patch r = 500 px (Poisson ROI ~1000x1000).
#[test]
#[ignore = "measure SPEC-M06 §5 latency in a release build"]
fn tc_perf_heal_002_l0_large_poisson() {
    let (img, alpha, rgba, offset) = make_spot_roi(500);
    let (cpu_med, cpu_p95) = measure_ms(1, 10, || {
        let (out, _) = poisson::heal(
            black_box(&img),
            black_box(&alpha),
            black_box(offset),
            &PoissonParams::default(),
            &Running,
        )
        .unwrap();
        black_box(out);
    });
    println!(
        "TC-PERF-HEAL-002 [CPU] L0 heal r=500px (ROI {}x{}): median={cpu_med:.2} ms, p95={cpu_p95:.2} ms (budget CPU<=1000 ms)",
        img.w, img.h
    );
    check_budget("TC-PERF-HEAL-002", "l0-cpu", Tier::Cpu, cpu_p95, 1_000.0);

    if let Some((device, queue, adapter_name)) = shared_gpu() {
        let gpu = DevelopGpu::new(device, queue);
        let roi = HealRoi {
            width: img.w,
            height: img.h,
            rgba: &rgba,
            alpha: &alpha.a,
            offset,
            mode: GpuHealMode::Poisson,
        };
        match gpu.heal_roi(&roi) {
            Ok(_) => {
                let (gpu_med, gpu_p95) = measure_ms(1, 10, || {
                    let out = gpu.heal_roi(black_box(&roi)).unwrap();
                    black_box(out);
                });
                println!(
                    "TC-PERF-HEAL-002 [GPU {adapter_name}] L0 heal r=500px (ROI {}x{}): median={gpu_med:.2} ms, p95={gpu_p95:.2} ms (Tier A<=50, B<=150, C<=400 ms)",
                    img.w, img.h
                );
                check_budget("TC-PERF-HEAL-002", "l0-gpu", Tier::TierA, gpu_p95, 50.0);
                check_budget("TC-PERF-HEAL-002", "l0-gpu", Tier::TierB, gpu_p95, 150.0);
                check_budget("TC-PERF-HEAL-002", "l0-gpu", Tier::TierC, gpu_p95, 400.0);
            }
            Err(err) => {
                println!("TC-PERF-HEAL-002 [GPU {adapter_name}] L0 heal r=500px returned {err:?}");
                assert!(!requires_gpu(), "TC-PERF-HEAL-002 GPU failed: {err:?}");
            }
        }
    } else {
        println!("TC-PERF-HEAL-002 [GPU] SKIP: no GPU adapter");
    }
}

// TC-PERF-HEAL-003 — Classic Remove L0 (200x200 and 1000x1000), including noise_match.
#[test]
#[ignore = "measure SPEC-M06 §5 latency in a release build"]
fn tc_perf_heal_003_classic_remove_l0() {
    let engine = CpuHealEngine;
    for (hole, runs, budget_ms) in [(200u32, 10usize, 1_500.0), (1_000, 3, 8_000.0)] {
        let (img, alpha) = make_hole_roi(hole);
        let (med, p95_val) = measure_ms(1, runs, || {
            let out = engine
                .remove_classic(
                    black_box(&img),
                    black_box(&alpha),
                    OP_ID,
                    &ClassicInpaintParams::default(),
                    &Running,
                )
                .unwrap();
            black_box(out);
        });
        let rss = peak_rss_mb()
            .map(|mb| format!(", VmHWM={mb:.1} MB"))
            .unwrap_or_default();
        println!(
            "TC-PERF-HEAL-003 [CPU, {} threads] Classic Remove {hole}x{hole} (ROI {}x{}, +noise_match): median={med:.1} ms, p95={p95_val:.1} ms (budget CPU<={budget_ms:.0} ms){rss}",
            rayon::current_num_threads(),
            img.w,
            img.h
        );
        check_budget(
            "TC-PERF-HEAL-003",
            &format!("remove-{hole}"),
            Tier::Cpu,
            p95_val,
            budget_ms,
        );
    }
}

// TC-PERF-HEAL-004 — Provisional Remove result at preview level (300x300 L0 -> 75x75 at L2).
#[test]
#[ignore = "measure SPEC-M06 §5 latency in a release build"]
fn tc_perf_heal_004_remove_provisional_preview() {
    let engine = CpuHealEngine;
    // AC-M06-09: 300x300 px L0 remove stroke -> 75x75 px at L2 preview (24 MP).
    let (img, alpha) = make_hole_roi(75);
    let (med, p95_val) = measure_ms(2, 15, || {
        let out = engine
            .remove_classic(
                black_box(&img),
                black_box(&alpha),
                OP_ID,
                &ClassicInpaintParams::default(),
                &Running,
            )
            .unwrap();
        black_box(out);
    });
    println!(
        "TC-PERF-HEAL-004 [CPU, {} threads] Provisional Remove 300x300 L0 (L2 75x75, ROI {}x{}): median={med:.2} ms, p95={p95_val:.2} ms (Tier A<=60, B<=150, C<=300, CPU<=400 ms)",
        rayon::current_num_threads(),
        img.w,
        img.h
    );
    check_budget(
        "TC-PERF-HEAL-004",
        "provisional-cpu",
        Tier::Cpu,
        p95_val,
        400.0,
    );
    check_budget(
        "TC-PERF-HEAL-004",
        "provisional-a",
        Tier::TierA,
        p95_val,
        60.0,
    );
    check_budget(
        "TC-PERF-HEAL-004",
        "provisional-b",
        Tier::TierB,
        p95_val,
        150.0,
    );
    check_budget(
        "TC-PERF-HEAL-004",
        "provisional-c",
        Tier::TierC,
        p95_val,
        300.0,
    );
}

// Compare each patched render with its adjacent baseline before computing p95.
fn measure_composite<E>(
    mut render: impl FnMut(bool) -> Result<(), E>,
) -> Result<[(f64, f64); 3], E> {
    const WARMUPS: usize = 3;
    const SAMPLES: usize = 20;
    let mut baseline = [0.0; SAMPLES];
    let mut patched = [0.0; SAMPLES];
    let mut overhead = [0.0; SAMPLES];
    for i in 0..(WARMUPS + SAMPLES) {
        let mut times = [0.0; 2];
        for with_patches in [i % 2 == 1, i % 2 == 0] {
            let start = Instant::now();
            render(with_patches)?;
            times[usize::from(with_patches)] = start.elapsed().as_secs_f64() * 1e3;
        }
        if i >= WARMUPS {
            let j = i - WARMUPS;
            baseline[j] = times[0];
            patched[j] = times[1];
            overhead[j] = times[1] - times[0];
        }
    }
    Ok([p95(&mut baseline), p95(&mut patched), p95(&mut overhead)])
}

// TC-PERF-HEAL-005 — Export: composite 100 cached patches onto a 1024x1024 tile.
#[test]
#[ignore = "measure SPEC-M06 §5 latency in a release build"]
fn tc_perf_heal_005_composite_100_cached_patches() {
    const TILE: u32 = 1_024;
    const PATCH_COUNT: usize = 100;

    // 1. CPU path through real DevelopExecutor + warmed HealPatchCache (L0).
    let tile_rgb = make_textured_rgb(TILE, TILE);
    let tile_linear = LinearImage {
        w: TILE,
        h: TILE,
        data: tile_rgb
            .px
            .chunks_exact(3)
            .map(|p| [p[0], p[1], p[2], 1.0])
            .collect(),
    };
    let exec = DevelopExecutor::new(
        DevelopConfig {
            color: SourceColor::WorkingRgb,
            long_edge_l0: TILE,
            noise_model: None,
            cfa: None,
            lut_loader: None,
        },
        // Disable cached node output so each sample runs N04R compositing.
        // The executor's separate HealPatchCache retains the resolved patches.
        Arc::new(MemoryNodeCache::new(CacheBudget {
            cpu_bytes: 0,
            gpu_bytes: 0,
        })),
    )
    .unwrap();

    let mut base_params = DevelopParams::default();
    base_params.denoise.chroma = 0;
    base_params.sharpen.amount = 0;
    let mut heal_params = base_params.clone();
    for i in 0..PATCH_COUNT {
        let gx = (i % 10) as f64;
        let gy = (i / 10) as f64;
        let cx = 0.08 + gx * 0.085;
        let cy = 0.08 + gy * 0.085;
        let dx = if gx < 5.0 { 0.03 } else { -0.03 };
        heal_params
            .heal
            .ops
            .push(spot_op_json(i as u32, cx, cy, dx, 0.02, 0.015));
    }

    let map = GeomMap::of_image(
        &base_params.geometry,
        &SourceFrame {
            size: (TILE, TILE),
            exif: 1,
            focal_35mm: None,
        },
        None,
    );
    let ctx = RenderCtx {
        source_fast_hash: "heal-bench-tile".into(),
        decoder_version: "bench".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let cancel = Default::default();
    let base_req = PreviewRequest {
        params: &base_params,
        map: &map,
        ctx: &ctx,
        session: "heal-bench-tile",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &cancel,
    };
    let heal_req = PreviewRequest {
        params: &heal_params,
        map: &map,
        ctx: &ctx,
        session: "heal-bench-tile",
        level: 0,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &cancel,
    };

    // Warm the L0 HealPatchCache with all 100 patches once.
    black_box(exec.render_linear(&tile_linear, &heal_req).unwrap());

    let [
        (base_med, base_p95),
        (warm_med, warm_p95),
        (_, cpu_delta_p95),
    ] = measure_composite(|with_patches| {
        let req = if with_patches { &heal_req } else { &base_req };
        exec.render_linear(&tile_linear, req).map(|out| {
            black_box(out);
        })
    })
    .unwrap();
    println!(
        "TC-PERF-HEAL-005 [CPU N04R] 100 cached patches on {TILE}x{TILE} tile: baseline p95={base_p95:.2} ms (med={base_med:.2}), with 100 cached patches p95={warm_p95:.2} ms (med={warm_med:.2}), paired delta p95={cpu_delta_p95:.2} ms/tile (budget CPU<=40 ms/tile)"
    );
    check_budget(
        "TC-PERF-HEAL-005",
        "tile-cpu",
        Tier::Cpu,
        cpu_delta_p95,
        40.0,
    );

    // 2. GPU path: 100 HealPatches composited onto a 1024x1024 tile.
    if let Some((device, queue, adapter_name)) = shared_gpu() {
        let mut gpu = DevelopGpu::new(device, queue);
        let frame = make_develop_frame(TILE, TILE);
        let src = DevelopSource {
            key: 202,
            width: TILE,
            height: TILE,
            rgba: &tile_linear.data,
        };
        let patch_side = 32u32;
        let patch_data = vec![[0.5_f32, 0.45, 0.55, 1.0]; (patch_side * patch_side) as usize];
        let patches: Vec<HealPatch<'_>> = (0..PATCH_COUNT)
            .map(|i| {
                let gx = (i % 10) as u32;
                let gy = (i / 10) as u32;
                HealPatch {
                    origin: [16 + gx * 96, 16 + gy * 96],
                    size: [patch_side, patch_side],
                    rgba: &patch_data,
                }
            })
            .collect();

        let samples = measure_composite(|with_patches| {
            let patches = if with_patches {
                patches.as_slice()
            } else {
                &[]
            };
            gpu.render_with_heal_patches(&src, &frame, false, patches)
                .map(|out| {
                    black_box(out);
                })
        });
        match samples {
            Ok(
                [
                    (g_base_med, g_base_p95),
                    (g_patch_med, g_patch_p95),
                    (_, gpu_delta_p95),
                ],
            ) => {
                println!(
                    "TC-PERF-HEAL-005 [GPU {adapter_name}] 100 patches on {TILE}x{TILE} tile: baseline p95={g_base_p95:.2} ms (med={g_base_med:.2}), with 100 patches p95={g_patch_p95:.2} ms (med={g_patch_med:.2}), paired delta p95={gpu_delta_p95:.2} ms/tile (Tier A<=2, B<=5, C<=10 ms/tile)"
                );
                check_budget(
                    "TC-PERF-HEAL-005",
                    "tile-gpu",
                    Tier::TierA,
                    gpu_delta_p95,
                    2.0,
                );
                check_budget(
                    "TC-PERF-HEAL-005",
                    "tile-gpu",
                    Tier::TierB,
                    gpu_delta_p95,
                    5.0,
                );
                check_budget(
                    "TC-PERF-HEAL-005",
                    "tile-gpu",
                    Tier::TierC,
                    gpu_delta_p95,
                    10.0,
                );
            }
            Err(err) => {
                println!(
                    "TC-PERF-HEAL-005 [GPU {adapter_name}] 100 patches on {TILE}x{TILE} tile failed: {err:?}"
                );
                assert!(!requires_gpu(), "TC-PERF-HEAL-005 GPU failed: {err:?}");
            }
        }
    } else {
        println!("TC-PERF-HEAL-005 [GPU] SKIP: no GPU adapter");
    }
}

/// Fast fixture smoke check for `cargo test -p literaw-retouch --bench heal`.
#[test]
fn heal_bench_smoke() {
    // TC-PERF-HEAL-001 / TC-PERF-HEAL-002 fixture sanity
    let (img, alpha, _, offset) = make_spot_roi(8);
    let cloned = clone::clone(&img, &alpha, offset).unwrap();
    assert_eq!(cloned.px.len(), img.px.len());
    let (healed, _) =
        poisson::heal(&img, &alpha, offset, &PoissonParams::default(), &Running).unwrap();
    assert_eq!(healed.px.len(), img.px.len());

    let preview = make_textured_rgb(160, 120);
    let picked = source_pick::pick_source(
        &preview,
        &SourcePickParams {
            op_id: OP_ID,
            center_px: [80.0, 60.0],
            radius_px: 8.0,
            forbidden: None,
        },
        &Running,
    )
    .unwrap();
    assert!(picked.iter().all(|v| v.is_finite()));

    // TC-PERF-HEAL-003 / TC-PERF-HEAL-004 fixture sanity
    let (hole_img, hole_alpha) = make_hole_roi(12);
    let removed = CpuHealEngine
        .remove_classic(
            &hole_img,
            &hole_alpha,
            OP_ID,
            &ClassicInpaintParams::default(),
            &Running,
        )
        .unwrap();
    assert_eq!(removed.px.len(), hole_img.px.len());

    // TC-PERF-HEAL-005 fixture sanity
    let op = spot_op_json(0, 0.2, 0.2, 0.1, 0.05, 0.05);
    assert_eq!(op["mode"], "clone");
}
