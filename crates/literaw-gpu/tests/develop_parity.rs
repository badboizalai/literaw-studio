//! SPEC-P11 T-P11-21 (CHG-0085): GPU Develop chain parity against the CPU executor
//! (`TC-INT-PIPE-005`) and mid-flight device-lost fallback (`TC-INT-PIPE-014`).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::default_trait_access,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod demosaic_util;

use std::f64::consts::TAU;
use std::sync::Arc;

use demosaic_util::{block_on, gpu};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, SRGB, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::demosaic::CfaKind;
use literaw_core::nodes::denoise::{DENOISE_IMPL, NoiseModel};
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::params::{
    Crop, DevelopParams, Effects, Grain, HslBand, Parametric, SkinProtectScope, WbMode, Wheel,
};
use literaw_core::pyramid::LinearImage;
use literaw_gpu::adapters::Api;
use literaw_gpu::develop::{DevelopError, DevelopGpu, DevelopHost, DevelopSource, GpuChoice};

const W: u32 = 160;
const H: u32 = 120;
const LONG_EDGE_L0: u32 = 640;

fn camera_source() -> Arc<ColorBaseSource> {
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let model =
        CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm)).unwrap();
    Arc::new(ColorBaseSource {
        model,
        wb_as_shot: Some([1.85, 1.0, 1.45]),
        base_ev: BaseEv::default(),
    })
}

fn synthetic_image(width: u32, height: u32) -> LinearImage {
    let palette = [
        [0.32, 0.18, 0.11], // skin-like
        [0.45, 0.08, 0.12], // red
        [0.08, 0.38, 0.09], // green
        [0.09, 0.14, 0.42], // blue
        [0.24, 0.24, 0.24], // neutral
    ];
    let mut data = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = f64::from(x) / f64::from(width);
            let v = f64::from(y) / f64::from(height);
            let color = palette[((x / 32 + y / 30 * 2) as usize) % palette.len()];
            let detail = 0.08 * (TAU * f64::from(x) / 7.0).sin() * (TAU * f64::from(y) / 9.0).cos();
            let edge = if x > width / 2 { 0.8 } else { -0.8 };
            let gain = (edge + detail + 2.0 * (u - 0.5) + 0.8 * (v - 0.5)).exp2() as f32;
            data.push([color[0] * gain, color[1] * gain, color[2] * gain, 0.0]);
        }
    }
    LinearImage {
        w: width,
        h: height,
        data,
    }
}

fn make_executor_with_noise(
    color: SourceColor,
    noise_model: Option<NoiseModel>,
) -> DevelopExecutor {
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 0,
        cpu_bytes: 64 << 20,
    }));
    DevelopExecutor::new(
        DevelopConfig {
            color,
            long_edge_l0: LONG_EDGE_L0,
            noise_model,
            cfa: Some(CfaKind::Bayer),
            lut_loader: None,
        },
        cache,
    )
    .unwrap()
}

fn make_executor(color: SourceColor) -> DevelopExecutor {
    make_executor_with_noise(color, None)
}

fn render_ctx() -> RenderCtx {
    RenderCtx {
        source_fast_hash: "develop-parity".into(),
        decoder_version: "test".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    }
}

fn srgb8_to_lab(rgba: &[u8]) -> Vec<[f64; 3]> {
    let to_xyz = SRGB.rgb_to_xyz().unwrap();
    let white = [
        D65_XY.x / D65_XY.y,
        1.0,
        (1.0 - D65_XY.x - D65_XY.y) / D65_XY.y,
    ];
    rgba.chunks_exact(4)
        .map(|px| {
            let lin = [px[0], px[1], px[2]].map(|c| Transfer::Srgb.decode(f64::from(c) / 255.0));
            xyz_to_lab(mat_vec(&to_xyz, lin), white)
        })
        .collect()
}

fn de2000_p95(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    let mut des: Vec<f64> = a
        .iter()
        .zip(b)
        .map(|(&la, &lb)| delta_e_2000(la, lb))
        .collect();
    des.sort_by(f64::total_cmp);
    des[((des.len() - 1) as f64 * 0.95).round() as usize]
}

fn ssim_l(a: &[[f64; 3]], b: &[[f64; 3]], w: usize) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let h = a.len() / w;
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in (0..=h - 8).step_by(4) {
        for x0 in (0..=w - 8).step_by(4) {
            let px = |img: &[[f64; 3]], i: usize| img[(y0 + i / 8) * w + x0 + i % 8][0] / 100.0;
            let mean = |img| (0..64).map(|i| px(img, i)).sum::<f64>() / 64.0;
            let (ma, mb) = (mean(a), mean(b));
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for i in 0..64 {
                let (da, db) = (px(a, i) - ma, px(b, i) - mb);
                va += da * da / 63.0;
                vb += db * db / 63.0;
                cov += da * db / 63.0;
            }
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

fn fresh_gpu() -> Option<DevelopGpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("develop-parity"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .ok()?;
    Some(DevelopGpu::new(device, queue))
}

fn parity_cases() -> Vec<(&'static str, DevelopParams, u8, Quality)> {
    let mut wb_exp = DevelopParams::default();
    wb_exp.wb.mode = WbMode::Custom;
    wb_exp.wb.temp_k = 5200;
    wb_exp.wb.tint = 15;
    wb_exp.exposure.ev = 0.75;

    let mut tone = DevelopParams::default();
    tone.tone.highlights = -45;
    tone.tone.shadows = 40;
    tone.tone.whites = 20;
    tone.tone.blacks = -15;
    tone.tone.contrast = 25;

    let mut curve = DevelopParams::default();
    curve.curve.parametric = Parametric {
        highlights: 15,
        lights: 10,
        darks: -12,
        shadows: -8,
        ..Parametric::default()
    };

    let mut presence = DevelopParams::default();
    presence.presence.texture = 40;
    presence.presence.clarity = 35;
    presence.presence.skin_protect = true;

    let mut sharpen = DevelopParams::default();
    sharpen.sharpen.amount = 65;
    sharpen.sharpen.radius = 2.0;
    sharpen.sharpen.detail = 40;
    sharpen.sharpen.mask = 30;

    let mut hsl_grade = DevelopParams {
        vibrance: 30,
        saturation: -10,
        ..DevelopParams::default()
    };
    hsl_grade.hsl.orange = HslBand {
        h: 10,
        s: -15,
        l: 8,
    };
    hsl_grade.hsl.blue = HslBand {
        h: -20,
        s: 25,
        l: -10,
    };
    hsl_grade.grading.shadows = Wheel {
        h: 210,
        s: 30,
        l: -10,
    };
    hsl_grade.grading.highlights = Wheel { h: 40, s: 25, l: 8 };
    hsl_grade.look.skin_protect = 50;
    hsl_grade.look.skin_protect_scope = SkinProtectScope::ColorStack;

    let mut geom = DevelopParams::default();
    geom.geometry.crop = Crop {
        x: 0.1,
        y: 0.1,
        w: 0.75,
        h: 0.8,
        angle: 7.5,
        ..Crop::default()
    };

    let mut full = DevelopParams::default();
    full.wb.mode = WbMode::Custom;
    full.wb.temp_k = 6000;
    full.wb.tint = -10;
    full.exposure.ev = 0.5;
    full.tone.highlights = -35;
    full.tone.shadows = 30;
    full.tone.contrast = 18;
    full.curve.parametric.lights = 12;
    full.curve.parametric.darks = -10;
    full.presence.texture = 30;
    full.presence.clarity = 25;
    full.sharpen.amount = 50;
    full.sharpen.radius = 2.0;
    full.vibrance = 25;
    full.hsl.red = HslBand { h: 8, s: 15, l: 0 };
    full.grading.mids = Wheel { h: 35, s: 20, l: 5 };
    full.look.skin_protect = 40;
    full.look.skin_protect_scope = SkinProtectScope::ColorStack;
    full.geometry.crop = Crop {
        x: 0.05,
        y: 0.05,
        w: 0.85,
        h: 0.85,
        angle: -4.0,
        ..Crop::default()
    };

    vec![
        ("default", DevelopParams::default(), 1, Quality::Settled),
        ("wb+exposure", wb_exp, 1, Quality::Settled),
        ("tone", tone, 1, Quality::Settled),
        ("curve", curve, 1, Quality::Settled),
        ("presence", presence, 1, Quality::Settled),
        ("sharpen", sharpen, 1, Quality::Settled),
        ("hsl+grading+skin", hsl_grade, 1, Quality::Settled),
        ("geom-interactive", geom.clone(), 6, Quality::Interactive),
        ("geom-settled", geom, 6, Quality::Settled),
        ("full-stack", full, 1, Quality::Settled),
    ]
}

// TC-INT-PIPE-005: GPU develop chain matches CPU reference (ΔE2000 p95 ≤ 0.5, SSIM ≥ 0.995)
// across all wired WGSL stages in a single submit + readback.
#[test]
fn gpu_develop_chain_matches_cpu_reference() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP develop_parity: no wgpu adapter");
        return;
    };
    let mut dev_gpu = DevelopGpu::new(device.clone(), queue.clone());
    let img = synthetic_image(W, H);
    let exec = make_executor(SourceColor::Raw(camera_source()));
    let ctx = render_ctx();
    let cancel = Default::default();
    let src = DevelopSource {
        key: 1,
        width: img.w,
        height: img.h,
        rgba: &img.data,
    };

    for (name, params, exif, quality) in parity_cases() {
        let source = SourceFrame {
            size: (img.w, img.h),
            exif,
            focal_35mm: None,
        };
        let map = GeomMap::of_image(&params.geometry, &source, None);
        let req = PreviewRequest {
            params: &params,
            map: &map,
            ctx: &ctx,
            session: "parity",
            level: 1,
            quality,
            pyramid_gen: 0,
            output: None,
            cancel: &cancel,
        };
        let cpu = exec.render_linear(&img, &req).unwrap();
        let frame = exec
            .gpu_frame(&req)
            .unwrap()
            .unwrap_or_else(|| panic!("{name}: expected GPU frame"));
        let gpu_out = dev_gpu.render(&src, &frame, name == "full-stack").unwrap();

        assert_eq!(
            (frame.out_size[0], frame.out_size[1]),
            (cpu.width, cpu.height),
            "{name}: output dimensions"
        );
        assert_eq!(gpu_out.rgba8.len(), cpu.rgba8.len(), "{name}: byte len");
        assert_eq!(
            gpu_out.out_of_bounds, cpu.out_of_bounds,
            "{name}: out_of_bounds flag"
        );

        let ref_lab = srgb8_to_lab(&cpu.rgba8);
        let out_lab = srgb8_to_lab(&gpu_out.rgba8);
        let p95 = de2000_p95(&ref_lab, &out_lab);
        let ssim = ssim_l(&ref_lab, &out_lab, cpu.width as usize);
        eprintln!("develop_parity[{name}]: ΔE00 p95={p95:.4}, SSIM={ssim:.6}");
        assert!(p95 <= 0.5, "{name}: ΔE2000 p95 {p95:.4} > 0.5");
        assert!(ssim >= 0.995, "{name}: SSIM {ssim:.6} < 0.995");

        if name == "full-stack" {
            let taps = gpu_out.taps.expect("taps requested");
            assert_eq!(taps.base.len(), (W * H * 3) as usize);
            assert_eq!(taps.tone.len(), (W * H * 3) as usize);
            assert!(taps.base.iter().all(|v| v.is_finite()));
            assert!(taps.tone.iter().all(|v| v.is_finite()));
        }
    }
}

// TC-INT-PIPE-005: active nodes without a WGSL path in the preview chain fall back to CPU (`None`).
#[test]
fn unsupported_nodes_request_cpu_fallback() {
    let img = synthetic_image(32, 24);
    let exec = make_executor(SourceColor::Raw(camera_source()));
    let rgb_exec = make_executor(SourceColor::WorkingRgb);
    let ctx = render_ctx();
    let cancel = Default::default();
    let source = SourceFrame {
        size: (img.w, img.h),
        exif: 1,
        focal_35mm: None,
    };

    let check_fallback = |label: &str, executor: &DevelopExecutor, params: &DevelopParams| {
        let map = GeomMap::of_image(&params.geometry, &source, None);
        let req = PreviewRequest {
            params,
            map: &map,
            ctx: &ctx,
            session: "fallback",
            level: 2,
            quality: Quality::Settled,
            pyramid_gen: 0,
            output: None,
            cancel: &cancel,
        };
        assert!(
            executor.gpu_frame(&req).unwrap().is_none(),
            "{label}: must fall back to CPU"
        );
    };

    check_fallback("WorkingRgb", &rgb_exec, &DevelopParams::default());

    let mut dehaze = DevelopParams::default();
    dehaze.presence.dehaze = 25;
    check_fallback("dehaze", &exec, &dehaze);

    let denoise_exec = make_executor_with_noise(
        SourceColor::Raw(camera_source()),
        Some(NoiseModel {
            a: [1e-4; 3],
            b: [1e-6; 3],
            wb: [1.85, 1.0, 1.45],
            valid_bins: [8; 3],
            fallback: false,
            impl_version: DENOISE_IMPL.into(),
        }),
    );
    let mut denoise = DevelopParams::default();
    denoise.denoise.luma = 20;
    check_fallback("denoise", &denoise_exec, &denoise);

    let mut auto_wb = DevelopParams::default();
    auto_wb.wb.mode = WbMode::Auto;
    check_fallback("auto_wb", &exec, &auto_wb);

    let mut profile = DevelopParams::default();
    profile.profile.id = "custom_dcp".into();
    check_fallback("custom_profile", &exec, &profile);

    let mut look = DevelopParams::default();
    look.look.lut_id = Some("kodak".into());
    look.look.amount = 80;
    check_fallback("look_lut", &exec, &look);

    let mut masks = DevelopParams::default();
    masks.masks.push(Default::default());
    check_fallback("masks", &exec, &masks);

    let mut retouch = DevelopParams::default();
    retouch.retouch.layers.push(Default::default());
    check_fallback("retouch", &exec, &retouch);

    let effects = DevelopParams {
        effects: Effects {
            grain: Grain {
                amount: 20,
                ..Grain::default()
            },
            ..Effects::default()
        },
        ..DevelopParams::default()
    };
    check_fallback("effects", &exec, &effects);
}

// TC-INT-PIPE-014: losing the GPU mid-flight returns an error without panicking, discards the
// device on the host, and falling back to CPU still produces the frame.
#[test]
fn device_loss_mid_flight_falls_back_to_cpu_frame() {
    let Some(dev_gpu) = fresh_gpu() else {
        eprintln!("SKIP device_loss_mid_flight: no wgpu adapter");
        return;
    };
    let choice = GpuChoice {
        adapter: "test".into(),
        backend: Api::Vulkan,
    };
    let host = DevelopHost::with_ready(choice.clone(), dev_gpu);
    let img = synthetic_image(64, 48);
    let exec = make_executor(SourceColor::Raw(camera_source()));
    let ctx = render_ctx();
    let cancel = Default::default();
    let mut params = DevelopParams::default();
    params.exposure.ev = 0.5;
    let source = SourceFrame {
        size: (img.w, img.h),
        exif: 1,
        focal_35mm: None,
    };
    let map = GeomMap::of_image(&params.geometry, &source, None);
    let req = PreviewRequest {
        params: &params,
        map: &map,
        ctx: &ctx,
        session: "loss",
        level: 2,
        quality: Quality::Settled,
        pyramid_gen: 0,
        output: None,
        cancel: &cancel,
    };
    let frame = exec.gpu_frame(&req).unwrap().unwrap();
    let src = DevelopSource {
        key: 7,
        width: img.w,
        height: img.h,
        rgba: &img.data,
    };

    let shared = host.get(&choice).expect("ready gpu");
    let before = shared.lock().unwrap().render(&src, &frame, false).unwrap();
    assert_eq!(before.rgba8.len(), (64 * 48 * 4) as usize);

    // Simulate device loss mid-flight.
    shared.lock().unwrap().device().destroy();
    let err = shared.lock().unwrap().render(&src, &frame, false);
    assert!(
        matches!(err, Err(DevelopError::Lost | DevelopError::Failed(_))),
        "expected GPU error after destroy, got {}",
        err.err().map_or_else(|| "Ok".into(), |e| e.to_string())
    );
    host.discard(&shared);

    // Caller falls back to CPU and still delivers a matching frame.
    let cpu = exec.render_linear(&img, &req).unwrap();
    assert_eq!(cpu.rgba8.len(), before.rgba8.len());
    let p95 = de2000_p95(&srgb8_to_lab(&cpu.rgba8), &srgb8_to_lab(&before.rgba8));
    assert!(p95 <= 0.5, "CPU fallback frame ΔE00 p95 {p95:.4} > 0.5");

    // First failure drops the device and allows a retry rather than disabling GPU immediately.
    let Some(dev) = fresh_gpu() else { return };
    let h = DevelopHost::with_ready(choice.clone(), dev);
    let g = h.get(&choice).unwrap();
    h.discard(&g);
    assert!(!h.is_off(), "first failure allows retry");
}
