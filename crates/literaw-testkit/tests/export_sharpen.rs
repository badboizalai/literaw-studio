//! SPEC-P12 T-P12-10 — Golden tests for N17 export resize (TC-GOLD-EXP-002) and N19 output
//! sharpening (TC-GOLD-EXP-003).
//! Covers AC-P12-10 (REQ-P12-12, REQ-P12-13) and AC-P12-11 (REQ-P12-14).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::type_complexity,
    clippy::unwrap_used
)]

use std::f64::consts::PI;
use std::future::Future;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

use literaw_color::cat::bradford_xy;
use literaw_color::icc::TargetKind;
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::export::{
    ExportRender, PyrError, RowInfo, RowSink, SinkErr, TileExporter, TilePost, TileSource,
};
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::nodes::output_sharpen::{
    ExportResample, OutputSharpenAmount, OutputSharpenConfig, OutputSharpenFor,
    OutputSharpenResolved, OutputSharpenTilePost, SkinMask, apply_export_resize,
};
use literaw_core::pyramid::LinearImage;
use literaw_core::tiles::ExportTile;
use literaw_gpu::nodes::demosaic::wgpu::{self, util::DeviceExt};
use literaw_io::export::settings::{ResizeMode, ResizeSpec};
use literaw_io::export::size::output_size;
use tokio_util::sync::CancellationToken;

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        std::thread::yield_now();
    }
}

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    static ADAPTER: OnceLock<Option<wgpu::Adapter>> = OnceLock::new();
    let adapter = ADAPTER
        .get_or_init(|| {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
        })
        .as_ref()?;
    let device = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }));
    Some(device.unwrap())
}

fn identity_map(src_size: (u32, u32)) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size,
        out_size: src_size,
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

fn srgb_lab() -> impl Fn([f64; 3]) -> [f64; 3] {
    let to_xyz = mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &SRGB.rgb_to_xyz().unwrap(),
    );
    let white = D50_XY.to_xyz().unwrap();
    move |enc| {
        let lin = enc.map(|v| Transfer::Srgb.decode(v));
        xyz_to_lab(mat_vec(&to_xyz, lin), white)
    }
}

struct RgbSource(LinearImage);

impl TileSource for RgbSource {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        let roi = tile.source_roi;
        let mut region: Vec<[f32; 4]> = Vec::with_capacity((roi.w * roi.h) as usize);
        for y in roi.y..roi.y + roi.h {
            let at = (y * self.0.w + roi.x) as usize;
            region.extend_from_slice(&self.0.data[at..at + roi.w as usize]);
        }
        Ok(device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("golden src"),
                size: wgpu::Extent3d {
                    width: roi.w,
                    height: roi.h,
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
            bytemuck::cast_slice(&region),
        ))
    }
}

#[derive(Default)]
struct CollectSink {
    pixels: Vec<u8>,
}

impl RowSink for CollectSink {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.pixels.extend_from_slice(rows);
        Ok(())
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

/// Interior AC energy (variance around `mean`) excluding `margin` border pixels.
fn interior_ac_energy(img: &[f64], w: usize, h: usize, margin: usize, mean: f64) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    for y in margin..h - margin {
        for x in margin..w - margin {
            let d = img[y * w + x] - mean;
            sum += d * d;
            count += 1;
        }
    }
    sum / count as f64
}

// TC-GOLD-EXP-002 (AC-P12-10, REQ-P12-12, REQ-P12-13):
// 3× downscale of a high-frequency stripe grid (horizontal, vertical, diagonal above output
// Nyquist f_nyq = 1/6 cy/src-px) through N17 linear Lanczos-3 keeps alias energy ≤ 2% vs
// input AC energy and matches the f64 Lanczos-3 reference.
#[test]
fn tc_gold_exp_002_downscale_3x_stripe_grid_alias_under_2_percent() {
    let (sw, sh) = (384u32, 384u32);
    let spec = ResizeSpec {
        mode: ResizeMode::LongEdge { px: 128 },
        allow_upscale: false,
        dpi: 300,
    };
    let (ow, oh) = output_size(sw, sh, &spec);
    assert_eq!((ow, oh), (128, 128));

    let base_map = identity_map((sw, sh));
    let (map, resample) = apply_export_resize(&base_map, (ow, oh));
    assert_eq!(resample, ExportResample::Lanczos3);

    // 3 super-Nyquist stripe frequencies (> 1/6 cy/src-px): horizontal 0.27, vertical 0.31, diagonal (0.24, 0.24).
    let mean = 0.35_f64;
    let amp = 0.20_f64;
    let patterns: [(&str, Box<dyn Fn(f64, f64) -> f64>); 3] = [
        ("horiz_0.27", Box::new(|x, _| (2.0 * PI * 0.27 * x).sin())),
        ("vert_0.31", Box::new(|_, y| (2.0 * PI * 0.31 * y).sin())),
        (
            "diag_0.24",
            Box::new(|x, y| (2.0 * PI * (0.24 * x + 0.24 * y)).sin()),
        ),
    ];

    let gpu_ctx = gpu();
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

    for (name, pat) in &patterns {
        let mut data = Vec::with_capacity((sw * sh) as usize);
        let mut src_vals = Vec::with_capacity((sw * sh) as usize);
        for y in 0..sh {
            for x in 0..sw {
                let v = mean + amp * pat(f64::from(x) + 0.5, f64::from(y) + 0.5);
                src_vals.push(v);
                data.push([v as f32, v as f32, v as f32, 1.0]);
            }
        }
        let img = LinearImage { w: sw, h: sh, data };
        let in_energy = interior_ac_energy(&src_vals, sw as usize, sh as usize, 16, mean);

        // Sanity: bilinear aliases strongly (> 2%) on super-Nyquist stripes.
        let bil = warp_cpu(&map, &img, WarpFilter::Bilinear);
        let bil_l: Vec<f64> = bil.image.data.iter().map(|p| f64::from(p[1])).collect();
        let bil_ratio = interior_ac_energy(&bil_l, ow as usize, oh as usize, 12, mean) / in_energy;
        assert!(
            bil_ratio > 0.05,
            "{name}: test pattern too weak for bilinear ({bil_ratio:.4})"
        );

        // CPU f64 Lanczos-3 reference must suppress alias energy ≤ 2%.
        let ref_lanczos = warp_cpu(&map, &img, WarpFilter::Lanczos3);
        let ref_l: Vec<f64> = ref_lanczos
            .image
            .data
            .iter()
            .map(|p| f64::from(p[1]))
            .collect();
        let ref_ratio = interior_ac_energy(&ref_l, ow as usize, oh as usize, 12, mean) / in_energy;
        eprintln!("TC-GOLD-EXP-002 {name}: bilinear={bil_ratio:.4}, cpu_lanczos={ref_ratio:.5}");
        assert!(
            ref_ratio <= 0.02,
            "{name}: CPU Lanczos-3 alias energy {ref_ratio:.4} > 2%"
        );

        // GPU TileExporter (N17 Lanczos-3 -> N18) alias energy and parity vs CPU f64 Lanczos-3.
        if let Some((device, queue)) = &gpu_ctx {
            let exporter = TileExporter::new(device, queue);
            let mut src = RgbSource(img);
            let mut sink = CollectSink::default();
            let req = ExportRender {
                session: "tc-gold-exp-002",
                map: &map,
                output: &output,
                lut: None,
                pre_n17_halo: 0,
                heal_ops: &[],
                post: None,
                tile: 128,
            };
            let never = CancellationToken::new();
            exporter
                .export(&req, &mut src, &mut sink, &never, &|_, _| {})
                .unwrap();

            // Decode GPU sRGB 16-bit back to display-linear and compare against CPU N18(Lanczos-3).
            let gpu_enc: Vec<f64> = sink
                .pixels
                .chunks_exact(6)
                .map(|c| f64::from(u16::from_le_bytes([c[2], c[3]])) / 65535.0)
                .collect();
            let ref_enc: Vec<f64> = ref_lanczos
                .image
                .data
                .iter()
                .map(|p| f64::from(output.encode([p[0], p[1], p[2]])[1]))
                .collect();
            let flat_enc = f64::from(output.encode([mean as f32; 3])[1]);
            let gpu_lin: Vec<f64> = gpu_enc.iter().map(|&v| Transfer::Srgb.decode(v)).collect();
            let flat_lin = Transfer::Srgb.decode(flat_enc);
            let gpu_alias_ratio =
                interior_ac_energy(&gpu_lin, ow as usize, oh as usize, 12, flat_lin) / in_energy;
            let diff_energy: f64 = (12..oh as usize - 12)
                .flat_map(|y| (12..ow as usize - 12).map(move |x| y * ow as usize + x))
                .map(|i| (gpu_enc[i] - ref_enc[i]).powi(2))
                .sum::<f64>()
                / ((ow as usize - 24) * (oh as usize - 24)) as f64;
            let rel_diff = diff_energy / in_energy;
            eprintln!(
                "TC-GOLD-EXP-002 GPU {name}: alias={gpu_alias_ratio:.5}, diff_vs_f64={rel_diff:.6}"
            );
            assert!(
                gpu_alias_ratio <= 0.02,
                "{name}: GPU alias energy {gpu_alias_ratio:.4} > 2%"
            );
            assert!(
                rel_diff <= 0.02,
                "{name}: GPU vs CPU f64 Lanczos residual {rel_diff:.4} > 2%"
            );
        }
    }
}

/// Slanted edge (angle = atan(1/8), Gaussian PSF blur σ = 1.0 px) in sRGB encoded space [lo, hi].
fn slanted_edge_image(w: u32, h: u32, lo: f64, hi: f64, blur_sigma: f64) -> Vec<[f32; 3]> {
    let slope = 1.0_f64 / 8.0;
    let inv_norm = 1.0 / (1.0 + slope * slope).sqrt();
    let cx = f64::from(w) * 0.5;
    let cy = f64::from(h) * 0.5;
    (0..w * h)
        .map(|i| {
            let x = f64::from(i % w) + 0.5;
            let y = f64::from(i / w) + 0.5;
            let dist = ((x - cx) - slope * (y - cy)) * inv_norm;
            // Error-function edge profile: 0.5 * (1 + erf(dist / (sqrt(2) * sigma))).
            let t = 0.5 * (1.0 + erf_approx(dist / (std::f64::consts::SQRT_2 * blur_sigma)));
            let v = (lo + (hi - lo) * t) as f32;
            [v; 3]
        })
        .collect()
}

/// Abramowitz & Stegun 7.1.26 erf approximation (max error < 1.5e-7).
fn erf_approx(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    sign * (1.0 - poly * (-ax * ax).exp())
}

/// ISO 12233-style 4× oversampled slanted-edge MTF50 (cycles/pixel) on channel G.
fn measure_mtf50(img: &[[f32; 3]], w: u32, h: u32) -> f64 {
    let slope = 1.0_f64 / 8.0;
    let inv_norm = 1.0 / (1.0 + slope * slope).sqrt();
    let cx = f64::from(w) * 0.5;
    let cy = f64::from(h) * 0.5;
    let bins_per_px = 4usize;
    let half_span = 16usize; // ±16 px around edge -> 128 bins
    let n_bins = 2 * half_span * bins_per_px;
    let mut sum = vec![0.0_f64; n_bins];
    let mut cnt = vec![0usize; n_bins];

    let margin = 10u32;
    for y in margin..h - margin {
        for x in margin..w - margin {
            let dist = ((f64::from(x) + 0.5 - cx) - slope * (f64::from(y) + 0.5 - cy)) * inv_norm;
            let bin_f = (dist + half_span as f64) * bins_per_px as f64;
            if bin_f >= 0.0 && (bin_f as usize) < n_bins {
                let b = bin_f as usize;
                sum[b] += f64::from(img[(y * w + x) as usize][1]);
                cnt[b] += 1;
            }
        }
    }
    let esf: Vec<f64> = (0..n_bins)
        .map(|i| {
            if cnt[i] > 0 {
                sum[i] / cnt[i] as f64
            } else if i > 0 && cnt[i - 1] > 0 {
                sum[i - 1] / cnt[i - 1] as f64
            } else {
                0.0
            }
        })
        .collect();
    // Differentiate ESF -> LSF with Hann window.
    let m = n_bins - 1;
    let mut lsf = Vec::with_capacity(m);
    for i in 0..m {
        let win = 0.5 * (1.0 - (2.0 * PI * i as f64 / m as f64).cos());
        lsf.push((esf[i + 1] - esf[i]) * win);
    }
    let dc: f64 = lsf.iter().sum::<f64>().abs().max(1e-12);
    // Evaluate MTF(f) for spatial frequency f in [0, 0.5] cycles/px (bin spacing = 1/4 px).
    let steps = 500usize;
    let mut prev_f = 0.0_f64;
    let mut prev_m = 1.0_f64;
    for k in 1..=steps {
        let f = 0.5 * k as f64 / steps as f64;
        let omega = 2.0 * PI * f / bins_per_px as f64;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (n, &v) in lsf.iter().enumerate() {
            let ang = omega * n as f64;
            re += v * ang.cos();
            im -= v * ang.sin();
        }
        let mtf = re.hypot(im) / dc;
        if mtf <= 0.5 {
            let frac = (prev_m - 0.5) / (prev_m - mtf).max(1e-12);
            return prev_f + frac * (f - prev_f);
        }
        prev_f = f;
        prev_m = mtf;
    }
    0.5
}

// TC-GOLD-EXP-003 (AC-P12-11, REQ-P12-14):
// Across all 3 media (Screen, Matte, Glossy) × 3 levels (Low, Standard, High):
// 1. High-contrast black/white edge overshoot ΔL* ≤ 3.
// 2. Slanted-edge MTF50 strictly increases: None < Low < Standard < High.
// 3. Portrait with M04 skin mask: skin region sharpening increase ≤ 30% of non-skin region.
// 4. `none` is bit-identical to pipeline without N19.
// 5. GPU vs CPU ΔE00 p95 ≤ 0.5 (DoD).
#[test]
fn tc_gold_exp_003_sharpen_overshoot_mtf50_skin_protect_and_none() {
    let lab = srgb_lab();
    let (w, h) = (128u32, 128u32);

    // 1. High-contrast edge (black/white AND unclipped 0.05->0.90) + 2. Slanted edge MTF50.
    let hard_bw: Vec<[f32; 3]> = (0..w * h)
        .map(|i| if (i % w) < w / 2 { [0.0; 3] } else { [1.0; 3] })
        .collect();
    let unclipped_edge: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            if (i % w) < w / 2 {
                [0.05; 3]
            } else {
                [0.90; 3]
            }
        })
        .collect();
    let slanted = slanted_edge_image(w, h, 0.15, 0.85, 1.0);
    let base_mtf50 = measure_mtf50(&slanted, w, h);

    // `none` bit-identical check on slanted edge.
    let mut none_out = slanted.clone();
    let none_res = OutputSharpenResolved::resolve(
        OutputSharpenConfig {
            for_: OutputSharpenFor::None,
            amount: OutputSharpenAmount::High,
            skin_protect: true,
            dpi: 300,
        },
        TargetKind::Srgb,
    );
    assert!(none_res.is_none());
    OutputSharpenResolved::apply_cpu_f32(none_res.as_ref(), &mut none_out, w, h, None);
    for (a, b) in slanted.iter().zip(&none_out) {
        assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
    }

    // Synthetic portrait: left half = non-skin background, right half = M04 skin mask (w_skin = 1.0).
    // Both halves have identical sinusoidal + step detail in skin-like midtones so sharpening delta is directly comparable.
    let portrait: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let lx = f64::from(x % (w / 2));
            let ly = f64::from(y);
            let d = 0.08 * (2.0 * PI * lx / 4.5).sin() * (2.0 * PI * ly / 5.5).cos();
            [(0.72 + d) as f32, (0.54 + d) as f32, (0.44 + d) as f32]
        })
        .collect();
    let skin_weights: Vec<f32> = (0..w * h)
        .map(|i| if (i % w) >= w / 2 { 1.0 } else { 0.0 })
        .collect();
    let skin_mask = SkinMask::from_weights(w, h, skin_weights).unwrap();

    let l_lo = lab([0.05; 3])[0];
    let l_hi = lab([0.90; 3])[0];

    for media in [
        OutputSharpenFor::Screen,
        OutputSharpenFor::Matte,
        OutputSharpenFor::Glossy,
    ] {
        let mut prev_mtf = base_mtf50;
        for amount in [
            OutputSharpenAmount::Low,
            OutputSharpenAmount::Standard,
            OutputSharpenAmount::High,
        ] {
            let res = OutputSharpenResolved::resolve(
                OutputSharpenConfig {
                    for_: media,
                    amount,
                    skin_protect: true,
                    dpi: 300,
                },
                TargetKind::Srgb,
            )
            .unwrap();

            // Check overshoot on hard B/W edge (0.0 -> 1.0)
            let mut bw_out = hard_bw.clone();
            OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut bw_out, w, h, None);
            assert!(bw_out.iter().flatten().all(|v| (0.0..=1.0).contains(v)));

            // Check overshoot on unclipped edge (0.05 -> 0.90) where ΔL* halo is fully visible.
            let mut edge_out = unclipped_edge.clone();
            OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut edge_out, w, h, None);
            let row = &edge_out[(h as usize / 2) * w as usize..(h as usize / 2 + 1) * w as usize];
            let over_hi = row[w as usize / 2..]
                .iter()
                .map(|p| lab(p.map(f64::from))[0] - l_hi)
                .fold(0.0_f64, f64::max);
            let under_lo = row[..w as usize / 2]
                .iter()
                .map(|p| l_lo - lab(p.map(f64::from))[0])
                .fold(0.0_f64, f64::max);
            assert!(
                over_hi <= 3.0 && under_lo <= 3.0,
                "{media:?}/{amount:?}: overshoot over={over_hi:.3}, under={under_lo:.3} ΔL*"
            );

            // Check monotonic MTF50: None < Low < Standard < High.
            let mut sl_out = slanted.clone();
            OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut sl_out, w, h, None);
            let mtf = measure_mtf50(&sl_out, w, h);
            eprintln!(
                "TC-GOLD-EXP-003 {media:?}/{amount:?}: MTF50={mtf:.5} (prev={prev_mtf:.5}), over={over_hi:.3} ΔL*"
            );
            assert!(
                mtf > prev_mtf,
                "{media:?}/{amount:?}: MTF50 {mtf:.5} did not exceed {prev_mtf:.5}"
            );
            prev_mtf = mtf;

            // Check skin region sharpening increase ≤ 30% of non-skin region.
            let mut port_out = portrait.clone();
            OutputSharpenResolved::apply_cpu_f32(Some(&res), &mut port_out, w, h, Some(&skin_mask));
            let region_rms = |x0: u32, x1: u32| -> f64 {
                let mut s = 0.0;
                let mut n = 0usize;
                for y in 8..h - 8 {
                    for x in x0..x1 {
                        let idx = (y * w + x) as usize;
                        let dl = lab(port_out[idx].map(f64::from))[0]
                            - lab(portrait[idx].map(f64::from))[0];
                        s += dl * dl;
                        n += 1;
                    }
                }
                (s / n as f64).sqrt()
            };
            let nonskin = region_rms(8, w / 2 - 8);
            let skin = region_rms(w / 2 + 8, w - 8);
            eprintln!(
                "TC-GOLD-EXP-003 {media:?}/{amount:?}: skin_rms={skin:.4}, nonskin_rms={nonskin:.4}, ratio={:.5}",
                skin / nonskin
            );
            assert!(
                nonskin > 0.1,
                "{media:?}/{amount:?}: nonskin delta too small ({nonskin})"
            );
            assert!(
                // 1e-3: N19 scales Oklab L by exactly 0.3; CIE L* is not quite linear in it.
                skin <= nonskin * (0.30 + 1e-3),
                "{media:?}/{amount:?}: skin increase {skin:.4} > 30% of nonskin {nonskin:.4}"
            );
        }
    }

    // GPU end-to-end via TileExporter: `none` bit-identical and GPU vs CPU ΔE00 p95 ≤ 0.5.
    if let Some((device, queue)) = gpu() {
        let exporter = TileExporter::new(&device, &queue);
        let map = identity_map((w, h));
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
        let linear_portrait = LinearImage {
            w,
            h,
            data: portrait
                .iter()
                .map(|p| [p[0] * 0.5, p[1] * 0.5, p[2] * 0.5, 1.0])
                .collect(),
        };
        let never = CancellationToken::new();
        let run_gpu = |post: Option<&dyn TilePost>| -> Vec<[u16; 3]> {
            let mut src = RgbSource(linear_portrait.clone());
            let mut sink = CollectSink::default();
            let req = ExportRender {
                session: "tc-gold-exp-003",
                map: &map,
                output: &output,
                lut: None,
                pre_n17_halo: 0,
                heal_ops: &[],
                post,
                tile: 128,
            };
            exporter
                .export(&req, &mut src, &mut sink, &never, &|_, _| {})
                .unwrap();
            sink.pixels
                .chunks_exact(6)
                .map(|c| {
                    [
                        u16::from_le_bytes([c[0], c[1]]),
                        u16::from_le_bytes([c[2], c[3]]),
                        u16::from_le_bytes([c[4], c[5]]),
                    ]
                })
                .collect()
        };

        let base_gpu = run_gpu(None);
        let none_post = OutputSharpenTilePost::new(
            &device,
            &queue,
            OutputSharpenConfig {
                for_: OutputSharpenFor::None,
                amount: OutputSharpenAmount::Standard,
                skin_protect: true,
                dpi: 300,
            },
            TargetKind::Srgb,
            [w, h],
            None,
        );
        assert_eq!(base_gpu, run_gpu(Some(&none_post)));

        let cfg = OutputSharpenConfig {
            for_: OutputSharpenFor::Glossy,
            amount: OutputSharpenAmount::High,
            skin_protect: true,
            dpi: 300,
        };
        let res = OutputSharpenResolved::resolve(cfg, TargetKind::Srgb).unwrap();
        let mut cpu_after = base_gpu.clone();
        OutputSharpenResolved::apply_cpu_u16(Some(&res), &mut cpu_after, w, h, Some(&skin_mask));

        let active_post = OutputSharpenTilePost::new(
            &device,
            &queue,
            cfg,
            TargetKind::Srgb,
            [w, h],
            Some(&skin_mask),
        );
        let gpu_after = run_gpu(Some(&active_post));
        let mut des: Vec<f64> = cpu_after
            .iter()
            .zip(&gpu_after)
            .map(|(a, b)| {
                delta_e_2000(
                    lab(a.map(|v| f64::from(v) / 65535.0)),
                    lab(b.map(|v| f64::from(v) / 65535.0)),
                )
            })
            .collect();
        des.sort_by(f64::total_cmp);
        let p95 = des[((des.len() as f64) * 0.95).ceil() as usize - 1];
        eprintln!("TC-GOLD-EXP-003 TileExporter GPU vs CPU ΔE00 p95={p95:.5}");
        assert!(p95 <= 0.5, "GPU vs CPU ΔE00 p95={p95} > 0.5");
    }
}
