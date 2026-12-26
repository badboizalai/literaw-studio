//! SPEC-M01 T-M01-08 — GPU vs CPU parity (200 randomized configs), bit-identical determinism,
//! and `NodeCache` mask-atlas cache integration (REQ-M01-03, REQ-M01-19, REQ-M01-20, AC-M01-15).
// TC-INT-MASK-007

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

mod demosaic_util;

use std::sync::{Arc, OnceLock};

use demosaic_util::{block_on, readback};
use literaw_color::oklab::OklabWork;
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::{
    CacheBudget, CacheEntry, CacheKey, CachePayload, MemoryNodeCache, NodeCache, NodeId,
};
use literaw_core::mask::analytic::eval_analytic;
use literaw_core::mask::combine::combine_components;
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::feather::FeatherPlan;
use literaw_core::mask::refine::{JointBilateral, run_chain};
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer, dabs};
use literaw_core::mask::stroke_codec::{QPoint, decode_raster, encode_quantized, encode_raster};
use literaw_core::ops::pyramid::Plane;
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::mask::{
    CombineOp, Component, LocalAdjust, Mask, MaskError, OklabSample, PressureMap, RasterData,
    Refine, Shape, Stroke, UvO,
};
use literaw_gpu::nodes::mask::{
    DabGpu, MaskAtlasCache, MaskAtlasKeyInput, MaskDabGuide, MaskDabsInput, MaskFeatherInput,
    MaskGpuParams, MaskPass, MaskRasterSource,
};
use wgpu::util::DeviceExt;

const TOL: f32 = 1.0 / 1024.0;
const CASES: usize = 200;

fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    // One instance per test process, with wgpu's backend and adapter overrides for the hardware matrix.
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = block_on(wgpu::util::initialize_adapter_from_env_or_default(
            &instance, None,
        ))
        .ok()?;
        let required_features = adapter.features() & wgpu::Features::TEXTURE_FORMAT_16BIT_NORM;
        eprintln!(
            "adapter: {:?}, mask features: {required_features:?}",
            adapter.get_info()
        );
        block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features,
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()
    })
    .clone()
}

/// Deterministic PRNG (splitmix64) for reproducible 200-configuration parity matrix.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / ((1u64 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    fn usize(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }

    fn bool(&mut self) -> bool {
        (self.next_u64() & 1) != 0
    }
}

fn geom(src: (u32, u32), exif: u8, dist: Option<DistortionModel>) -> GeomMap {
    let (w, h) = (f64::from(src.0), f64::from(src.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    let Homography { h: hom, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: src,
        out_size: src,
        out_scale: 1.0,
        lens: dist.map(|d| LensResolved {
            s_auto: s_auto(&d, 1.0, w, h, r_n),
            distortion: d,
            tca: TcaModel::None,
            vignette: None,
            r_norm_px: r_n,
            r_norm_vig_px: r_vig,
            s_dist: 1.0,
            v_vig: 0.0,
        }),
        orient: Orientation::from_exif(exif),
        h: hom,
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

/// Deterministic synthetic neutral guide (Oklab) with sharp color/luma boundary for Auto Mask
/// and JointBilateral parity.
struct SynthGuide {
    src_size: [u32; 2],
    seed: u32,
}

impl literaw_core::mask::stroke::GuideSource for SynthGuide {
    fn oklab(&self, r: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        let step = 1u32 << r.level.min(31);
        let full_w = self.src_size[0].div_ceil(step).max(1);
        let full_h = self.src_size[1].div_ceil(step).max(1);
        let edge_x = full_w / 2;
        Ok((r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w).map(move |x| {
                    let fx = x as f32 / full_w as f32;
                    let fy = y as f32 / full_h as f32;
                    let phase = self.seed as f32 * 0.17;
                    let l = if x < edge_x {
                        0.38 + 0.12 * (fx * 3.1 + phase).sin()
                    } else {
                        0.72 + 0.10 * (fy * 4.3 + phase).cos()
                    };
                    let a = if x < edge_x {
                        0.12 + 0.03 * fy
                    } else {
                        -0.11 + 0.03 * fx
                    };
                    let b = 0.08 * ((fx + fy) * 5.0 + phase).sin();
                    [l.clamp(0.05, 0.95), a, b]
                })
            })
            .collect())
    }
}

#[allow(clippy::many_single_char_names)] // dimensions and RGB channels
fn synthetic_n14(w: u32, h: u32, seed: u32) -> Vec<[f32; 3]> {
    let phase = seed as f32 * 0.31;
    (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                let fx = (x as f32 + 0.5) / w as f32;
                let fy = (y as f32 + 0.5) / h as f32;
                let r = (0.02 + 0.85 * fx + 0.15 * (fy * 6.0 + phase).sin()).clamp(-0.02, 1.4);
                let g = (0.04 + 0.75 * fy + 0.12 * (fx * 5.0 + phase).cos()).clamp(0.0, 1.2);
                let b = (0.03 + 0.70 * (1.0 - fx * fy) + 0.10 * (fx * 7.0 - fy * 4.0).sin())
                    .clamp(-0.01, 1.3);
                [r, g, b]
            })
        })
        .collect()
}

fn upload_rgba32f(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    rgb: &[[f32; 3]],
) -> wgpu::Texture {
    let rgba: Vec<[f32; 4]> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("n14 input"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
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
        bytemuck::cast_slice(&rgba),
    )
}

fn read_r16(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<u16> {
    let used = tex.width() * 2;
    let stride = used.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride) * u64::from(tex.height()),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..)
        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let view = buf.slice(..).get_mapped_range().unwrap();
    view.chunks_exact(stride as usize)
        .flat_map(|row| bytemuck::cast_slice::<u8, u16>(&row[..used as usize]).to_vec())
        .collect()
}

fn sample_guide_l2(guide: &SynthGuide, map: &GeomMap, uv: UvO) -> Option<[f32; 3]> {
    let px = map.o_to_s_l0(uv)?;
    let step = 4u32;
    let w = guide.src_size[0].div_ceil(step);
    let h = guide.src_size[1].div_ceil(step);
    let axis = |p: f64, n: u32| {
        let v = (p / f64::from(step) - 0.5).clamp(0.0, f64::from(n - 1));
        let i = v as u32;
        (i, 2.min(n - i), v.fract() as f32)
    };
    let (x, pw, tx) = axis(px[0], w);
    let (y, ph, ty) = axis(px[1], h);
    let patch = literaw_core::mask::stroke::GuideSource::oklab(
        guide,
        RenderRegion {
            level: 2,
            x,
            y,
            w: pw,
            h: ph,
        },
    )
    .unwrap();
    let tr = (pw - 1) as usize;
    let bl = ((ph - 1) * pw) as usize;
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    Some(std::array::from_fn(|i| {
        let top = lerp(patch[0][i], patch[tr][i], tx);
        let bot = lerp(patch[bl][i], patch[bl + tr][i], tx);
        lerp(top, bot, ty)
    }))
}

fn build_gpu_dabs(strokes: &[Stroke], map: &GeomMap, guide: &SynthGuide) -> Vec<DabGpu> {
    let o = map.o_pixel_size();
    let long = o[0].max(o[1]) as f32;
    let scale = [o[0] as f32 / long, o[1] as f32 / long];
    let mut out = Vec::new();
    for (idx, st) in strokes.iter().enumerate() {
        let list = dabs(st, o).unwrap();
        let flags = u32::from(st.erase) | (u32::from(st.auto_mask) << 1);
        for d in list {
            let c_ref = if st.auto_mask {
                let uv = [d.c[0] / scale[0], d.c[1] / scale[1]];
                let Some(c) = sample_guide_l2(guide, map, uv) else {
                    continue;
                };
                [c[0], c[1], c[2], 0.0]
            } else {
                [0.0; 4]
            };
            out.push(DabGpu {
                c: d.c,
                r_eff: d.r,
                flow_eff: d.flow,
                density: st.density,
                feather: st.feather,
                stroke_idx: idx as u32,
                flags,
                c_ref,
            });
        }
    }
    out
}

fn uv_grid(region: RenderRegion, map: &GeomMap) -> Vec<[f32; 2]> {
    (region.y..region.y + region.h)
        .flat_map(|y| {
            (region.x..region.x + region.w)
                .map(move |x| map.s_to_o(region.level, [x as f32 + 0.5, y as f32 + 0.5]))
        })
        .collect()
}

fn padded_guide(guide: &SynthGuide, region: RenderRegion) -> (Vec<[f32; 3]>, [u32; 2], [u32; 2]) {
    let step = 1u32 << region.level.min(31);
    let full_w = guide.src_size[0].div_ceil(step);
    let full_h = guide.src_size[1].div_ceil(step);
    let px = region.x.saturating_sub(1);
    let py = region.y.saturating_sub(1);
    let pw = (region.x + region.w + 1).min(full_w) - px;
    let ph = (region.y + region.h + 1).min(full_h) - py;
    let data = literaw_core::mask::stroke::GuideSource::oklab(
        guide,
        RenderRegion {
            level: region.level,
            x: px,
            y: py,
            w: pw,
            h: ph,
        },
    )
    .unwrap();
    (data, [pw, ph], [region.x - px, region.y - py])
}

fn params_for_shape(
    shape: &Shape,
    op: CombineOp,
    invert: bool,
    opacity: u8,
    o: [u32; 2],
    level: u8,
) -> MaskGpuParams {
    let op_u32 = match op {
        CombineOp::Add => 0,
        CombineOp::Subtract => 1,
        CombineOp::Intersect => 2,
    };
    let inv = u32::from(invert);
    let opac = f32::from(opacity) / 100.0;
    match shape {
        Shape::Linear { p0, p1 } => MaskGpuParams::linear(*p0, *p1, o, op_u32, inv, opac),
        Shape::Radial {
            c,
            rx,
            ry,
            angle_deg,
            edge,
        } => MaskGpuParams::radial(
            *c,
            [*rx, *ry],
            *angle_deg,
            *edge,
            o,
            level,
            op_u32,
            inv,
            opac,
        ),
        Shape::Luminance { lo, hi, smooth } => {
            MaskGpuParams::luminance(*lo, *hi, *smooth, op_u32, inv, opac)
        }
        Shape::Color {
            samples,
            range,
            smooth,
        } => {
            let arr: Vec<[f32; 3]> = samples.iter().map(|s| [s.l, s.a, s.b]).collect();
            MaskGpuParams::color(&arr, *range, *smooth, op_u32, inv, opac)
        }
        Shape::Brush { .. } | Shape::Ai { .. } => MaskGpuParams::raster_tex(op_u32, inv, opac),
    }
}

fn gen_stroke(rng: &mut Rng) -> Stroke {
    let n_pts = 1 + rng.usize(5);
    let pts: Vec<QPoint> = (0..n_pts)
        .map(|_| QPoint {
            x: (rng.range(0.08, 0.92) * 65535.0) as u16,
            y: (rng.range(0.08, 0.92) * 65535.0) as u16,
            p: (rng.range(0.25, 1.0) * 255.0) as u8,
        })
        .collect();
    let pressure = match rng.usize(4) {
        0 => PressureMap::None,
        1 => PressureMap::Size,
        2 => PressureMap::Flow,
        _ => PressureMap::SizeFlow,
    };
    Stroke {
        r: rng.range(0.04, 0.16),
        feather: if rng.usize(6) == 0 {
            0.0
        } else {
            rng.range(0.05, 1.0)
        },
        flow: rng.range(0.15, 0.95),
        density: rng.range(0.3, 1.0),
        erase: rng.usize(4) == 0,
        auto_mask: rng.bool(),
        pressure,
        pts: encode_quantized(&pts, false).unwrap(),
    }
}

fn gen_shape(rng: &mut Rng, kind: usize) -> Shape {
    match kind {
        0 => {
            let p0 = [rng.range(-0.1, 1.1), rng.range(-0.1, 1.1)];
            let p1 = if rng.usize(25) == 0 {
                p0
            } else {
                [
                    (p0[0] + rng.range(0.15, 0.7) * if rng.bool() { 1.0 } else { -1.0 })
                        .clamp(-0.2, 1.2),
                    (p0[1] + rng.range(0.15, 0.7) * if rng.bool() { 1.0 } else { -1.0 })
                        .clamp(-0.2, 1.2),
                ]
            };
            Shape::Linear { p0, p1 }
        }
        1 => Shape::Radial {
            c: [rng.range(0.1, 0.9), rng.range(0.1, 0.9)],
            rx: rng.range(0.08, 0.6),
            ry: rng.range(0.08, 0.6),
            angle_deg: rng.range(-180.0, 180.0),
            edge: if rng.usize(5) == 0 {
                0.0
            } else {
                rng.range(0.02, 1.0)
            },
        },
        2 => {
            let a = rng.range(0.05, 0.85);
            let b = (a + rng.range(0.05, 0.4)).min(0.98);
            Shape::Luminance {
                lo: a,
                hi: b,
                smooth: rng.range(0.02, 0.8),
            }
        }
        3 => {
            let n = 1 + rng.usize(5);
            let samples = (0..n)
                .map(|_| OklabSample {
                    l: rng.range(0.2, 0.85),
                    a: rng.range(-0.18, 0.18),
                    b: rng.range(-0.18, 0.18),
                })
                .collect();
            Shape::Color {
                samples,
                range: rng.range(0.05, 0.8),
                smooth: rng.range(0.0, 0.8),
            }
        }
        _ => {
            let n_strokes = 1 + rng.usize(3);
            let strokes = (0..n_strokes).map(|_| gen_stroke(rng)).collect();
            let raster = if rng.usize(3) == 0 {
                let (rw, rh) = (24u32, 16u32);
                let px: Vec<u8> = (0..rw * rh)
                    .map(|i| ((i * 37 + (rng.next_u64() as u32 & 31)) & 255) as u8)
                    .collect();
                Some(RasterData {
                    w: rw,
                    h: rh,
                    fmt: "r8".into(),
                    data: encode_raster(rw, rh, &px).unwrap(),
                })
            } else {
                None
            };
            Shape::Brush { strokes, raster }
        }
    }
}

fn eval_shape_cpu(
    shape: &Shape,
    region: RenderRegion,
    map: &GeomMap,
    n14: &[[f32; 3]],
    guide: &SynthGuide,
    work: &OklabWork,
) -> Vec<f32> {
    if let Some(a) = eval_analytic(shape, region, map, n14, work) {
        return a;
    }
    match shape {
        Shape::Brush { strokes, raster } => {
            let r16 = CpuStrokes {
                base: raster.as_ref(),
            }
            .rasterize(strokes, region, map, Some(guide))
            .unwrap();
            r16.into_iter().map(|v| f32::from(v) / 65535.0).collect()
        }
        _ => vec![0.0; (region.w * region.h) as usize],
    }
}

#[allow(clippy::too_many_arguments)] // share the CPU reference's fixture inputs
fn eval_mask_gpu(
    pass: &MaskPass,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mask: &Mask,
    plan: FeatherPlan,
    render_level: u8,
    roi: [u32; 4],
    work_region: RenderRegion,
    map: &GeomMap,
    n14_work: &[[f32; 3]],
    guide: &SynthGuide,
) -> Vec<f32> {
    let o = map.o_pixel_size();
    let uv = uv_grid(work_region, map);
    let n14_tex = upload_rgba32f(device, queue, work_region.w, work_region.h, n14_work);
    let (g_padded, g_size, g_offset) = padded_guide(guide, work_region);
    let g_work = literaw_core::mask::stroke::GuideSource::oklab(guide, work_region).unwrap();

    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());

    let mut eval_layer = |shape: &Shape,
                          op: CombineOp,
                          invert: bool,
                          opacity: u8,
                          prev: Option<&wgpu::Texture>|
     -> wgpu::Texture {
        let params = params_for_shape(shape, op, invert, opacity, o, work_region.level);
        let raster_tex = if let Shape::Brush { strokes, raster } = shape {
            let gpu_dabs = build_gpu_dabs(strokes, map, guide);
            let base_bytes = raster
                .as_ref()
                .map(|r| (decode_raster(r.w, r.h, &r.data).unwrap(), [r.w, r.h]));
            let has_auto = strokes.iter().any(|s| s.auto_mask);
            let tex = pass
                .encode_dabs(
                    device,
                    &mut enc,
                    MaskDabsInput {
                        size: [work_region.w, work_region.h],
                        o_pixel_size: o,
                        level: work_region.level,
                        uv_o: &uv,
                        dabs: &gpu_dabs,
                        base_r8: base_bytes.as_ref().map(|(b, s)| (b.as_slice(), *s)),
                        guide: has_auto.then_some(MaskDabGuide {
                            pixels: &g_padded,
                            size: g_size,
                            offset: g_offset,
                        }),
                    },
                )
                .unwrap();
            Some(tex)
        } else {
            None
        };
        let raster_src = raster_tex.as_ref().map(MaskRasterSource::from_texture);
        pass.encode_analytic(
            device,
            &mut enc,
            [work_region.w, work_region.h],
            o,
            &uv,
            &n14_tex,
            params,
            prev,
            raster_src,
        )
        .unwrap()
    };

    let mut acc = eval_layer(&mask.base, CombineOp::Add, false, 100, None);
    for comp in &mask.components {
        acc = eval_layer(&comp.shape, comp.op, comp.invert, comp.opacity, Some(&acc));
    }

    let jb = JointBilateral::at_level(o[0].max(o[1]), plan.level);
    let smooth_sigma = if mask.refine.smooth > 0.0 {
        JointBilateral::SIGMA_S
            * mask.refine.smooth
            * (o[0].max(o[1]) as f32 / 2f32.powi(i32::from(plan.level)))
    } else {
        0.0
    };
    let _ = jb;

    let final_tex = pass
        .encode_feather(
            device,
            &mut enc,
            MaskFeatherInput {
                alpha: &acc,
                guide: (smooth_sigma >= 0.1).then_some(g_work.as_slice()),
                contrast: mask.refine.contrast,
                smooth_sigma_px: smooth_sigma,
                blur_sigma_px: plan.sigma_px,
                from_level: plan.level,
                to_level: render_level,
                roi_origin: [roi[0], roi[1]],
                roi_size: [roi[2], roi[3]],
                invert: mask.invert,
                opacity: f32::from(mask.opacity) / 100.0,
            },
        )
        .unwrap();

    queue.submit([enc.finish()]);
    readback(device, queue, &final_tex)
}

// TC-INT-MASK-007: 200 randomized configurations (analytic + brush/auto_mask + combine + refine +
// feather + resample) match CPU f32 reference within |Δα| ≤ 1/1024 at every pixel.
#[test]
fn mask_gpu_matches_cpu_across_200_configs() {
    let Some((device, queue)) = gpu() else {
        assert!(
            std::env::var_os("LITERAW_REQUIRE_GPU").is_none(),
            "wgpu adapter required"
        );
        eprintln!("SKIP mask_gpu_matches_cpu_across_200_configs: no wgpu adapter");
        return;
    };
    let pass = MaskPass::new(&device);
    let work = OklabWork::new().unwrap();
    let mut rng = Rng(0x517C_C1B7_2722_0A95);
    let mut global_max = 0.0f32;

    for case in 0..CASES {
        let src = match case % 3 {
            0 => (96u32, 64u32),
            1 => (80, 96),
            _ => (112, 72),
        };
        let exif = if case % 2 == 0 { 1 } else { 6 };
        let dist = match case % 4 {
            0 => None,
            1 => Some(DistortionModel::Poly3 { k1: -0.04 }),
            2 => Some(DistortionModel::Ptlens {
                a: 0.01,
                b: -0.025,
                c: 0.015,
            }),
            _ => Some(DistortionModel::Poly3 { k1: 0.03 }),
        };
        let map = geom(src, exif, dist);
        let o = map.o_pixel_size();
        let guide = SynthGuide {
            src_size: [src.0, src.1],
            seed: case as u32,
        };

        // Ensure all 5 shape kinds are thoroughly covered as base + multi-component mixes.
        let base_kind = case % 5;
        let base = gen_shape(&mut rng, base_kind);
        let n_comp = if case < 20 { 0 } else { 1 + rng.usize(3) };
        let components: Vec<Component> = (0..n_comp)
            .map(|c| {
                let op = match rng.usize(3) {
                    0 => CombineOp::Add,
                    1 => CombineOp::Subtract,
                    _ => CombineOp::Intersect,
                };
                let shape_kind = rng.usize(5);
                Component {
                    cid: format!("c{c}"),
                    op,
                    shape: gen_shape(&mut rng, shape_kind),
                    invert: rng.bool(),
                    opacity: (10 + rng.usize(91)) as u8,
                }
            })
            .collect();

        let feather = match case % 5 {
            0 => 0,
            1 => 25,
            2 => 60,
            3 => 100,
            _ => rng.usize(101) as u8,
        };
        let render_level = (case % 3) as u8;
        let plan = FeatherPlan::new(feather, o[0].max(o[1]), render_level);
        let mask = Mask {
            id: format!("m{case}"),
            name: None,
            name_key: None,
            base,
            components,
            refine: Refine {
                contrast: if rng.bool() { rng.range(0.0, 1.0) } else { 0.0 },
                smooth: if case % 4 == 0 {
                    rng.range(0.1, 1.0)
                } else {
                    0.0
                },
            },
            feather,
            invert: rng.bool(),
            opacity: (15 + rng.usize(86)) as u8,
            enabled: true,
            adjust: LocalAdjust::default(),
        };

        let work_w = src.0.div_ceil(1 << plan.level);
        let work_h = src.1.div_ceil(1 << plan.level);
        let work_region = RenderRegion {
            level: plan.level,
            x: 0,
            y: 0,
            w: work_w,
            h: work_h,
        };
        let out_w = src.0.div_ceil(1 << render_level);
        let out_h = src.1.div_ceil(1 << render_level);
        let roi = if case % 7 == 0 && out_w > 16 && out_h > 16 {
            [4, 3, out_w - 8, out_h - 6]
        } else {
            [0, 0, out_w, out_h]
        };

        let n14_work = synthetic_n14(work_w, work_h, case as u32);

        // CPU reference
        let mut cpu_base = eval_shape_cpu(&mask.base, work_region, &map, &n14_work, &guide, &work);
        let comp_planes: Vec<Vec<f32>> = mask
            .components
            .iter()
            .map(|c| eval_shape_cpu(&c.shape, work_region, &map, &n14_work, &guide, &work))
            .collect();
        let layers: Vec<(&Component, &[f32])> = mask
            .components
            .iter()
            .zip(&comp_planes)
            .map(|(c, p)| (c, p.as_slice()))
            .collect();
        combine_components(&mut cpu_base, &layers);
        let cpu_plane = Plane {
            w: work_w as usize,
            h: work_h as usize,
            data: cpu_base,
        };
        let guide_work =
            literaw_core::mask::stroke::GuideSource::oklab(&guide, work_region).unwrap();
        let jb = JointBilateral::at_level(o[0].max(o[1]), plan.level);
        let cpu_out = run_chain(
            &cpu_plane,
            &guide_work,
            &mask,
            &jb,
            &plan,
            render_level,
            roi.map(|v| v as usize),
        );

        // GPU
        let gpu_out = eval_mask_gpu(
            &pass,
            &device,
            &queue,
            &mask,
            plan,
            render_level,
            roi,
            work_region,
            &map,
            &n14_work,
            &guide,
        );
        let repeated = eval_mask_gpu(
            &pass,
            &device,
            &queue,
            &mask,
            plan,
            render_level,
            roi,
            work_region,
            &map,
            &n14_work,
            &guide,
        );
        assert_eq!(
            bytemuck::cast_slice::<f32, u32>(&gpu_out),
            bytemuck::cast_slice::<f32, u32>(&repeated),
            "case {case}: mask changed bits between runs"
        );

        assert_eq!(gpu_out.len(), cpu_out.data.len());
        let mut case_max = 0.0f32;
        for (i, (&g, &c)) in gpu_out.iter().zip(&cpu_out.data).enumerate() {
            assert!(
                g.is_finite() && (0.0..=1.0).contains(&g),
                "case {case} px {i}: {g}"
            );
            let d = (g - c).abs();
            case_max = case_max.max(d);
            assert!(
                d <= TOL,
                "case {case} (base_kind={base_kind}, feather={feather}, plan={plan:?}, render=L{render_level}) px {i}: gpu={g} cpu={c} diff={d} > {TOL}"
            );
        }
        global_max = global_max.max(case_max);
    }
    eprintln!(
        "TC-INT-MASK-007: {CASES} configs passed, max |Δα| = {global_max:.6} (limit {TOL:.6})"
    );
}

// TC-INT-MASK-007: same inputs run twice on the same adapter produce bit-identical output,
// and R16 brush raster matches CPU `CpuStrokes` within 1/1024 and is bit-identical across runs.
#[test]
fn mask_gpu_is_bit_identical_across_runs() {
    let Some((device, queue)) = gpu() else {
        assert!(
            std::env::var_os("LITERAW_REQUIRE_GPU").is_none(),
            "wgpu adapter required"
        );
        return;
    };
    let pass = MaskPass::new(&device);
    let src = (140u32, 100u32);
    let map = geom(src, 6, Some(DistortionModel::Poly3 { k1: -0.04 }));
    let o = map.o_pixel_size();
    let guide = SynthGuide {
        src_size: [src.0, src.1],
        seed: 42,
    };
    let mut rng = Rng(0xDEAD_BEEF_CAFE_BABE);
    let strokes: Vec<Stroke> = (0..5).map(|_| gen_stroke(&mut rng)).collect();
    let mask = Mask {
        id: "mdet".into(),
        name: None,
        name_key: None,
        base: Shape::Brush {
            strokes: strokes.clone(),
            raster: None,
        },
        components: vec![
            Component {
                cid: "c0".into(),
                op: CombineOp::Intersect,
                shape: gen_shape(&mut rng, 1),
                invert: false,
                opacity: 85,
            },
            Component {
                cid: "c1".into(),
                op: CombineOp::Add,
                shape: gen_shape(&mut rng, 3),
                invert: true,
                opacity: 60,
            },
        ],
        refine: Refine {
            contrast: 0.35,
            smooth: 0.6,
        },
        feather: 45,
        invert: true,
        opacity: 90,
        enabled: true,
        adjust: LocalAdjust::default(),
    };
    let plan = FeatherPlan::new(mask.feather, o[0].max(o[1]), 0);
    let work_region = RenderRegion {
        level: plan.level,
        x: 0,
        y: 0,
        w: src.0.div_ceil(1 << plan.level),
        h: src.1.div_ceil(1 << plan.level),
    };
    let n14 = synthetic_n14(work_region.w, work_region.h, 42);
    let run1 = eval_mask_gpu(
        &pass,
        &device,
        &queue,
        &mask,
        plan,
        0,
        [0, 0, src.0, src.1],
        work_region,
        &map,
        &n14,
        &guide,
    );
    let run2 = eval_mask_gpu(
        &pass,
        &device,
        &queue,
        &mask,
        plan,
        0,
        [0, 0, src.0, src.1],
        work_region,
        &map,
        &n14,
        &guide,
    );
    assert!(
        run1.iter()
            .zip(&run2)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        "mask GPU output must be bit-identical across runs"
    );

    // Direct R16 brush raster determinism & parity against CpuStrokes.
    let full = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: src.0,
        h: src.1,
    };
    let cpu_r16 = CpuStrokes::default()
        .rasterize(&strokes, full, &map, Some(&guide))
        .unwrap();
    let uv = uv_grid(full, &map);
    let gpu_dabs = build_gpu_dabs(&strokes, &map, &guide);
    let (g_pad, g_size, g_off) = padded_guide(&guide, full);
    let run_dabs = || {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let tex = pass
            .encode_dabs(
                &device,
                &mut enc,
                MaskDabsInput {
                    size: [src.0, src.1],
                    o_pixel_size: o,
                    level: 0,
                    uv_o: &uv,
                    dabs: &gpu_dabs,
                    base_r8: None,
                    guide: Some(MaskDabGuide {
                        pixels: &g_pad,
                        size: g_size,
                        offset: g_off,
                    }),
                },
            )
            .unwrap();
        queue.submit([enc.finish()]);
        read_r16(&device, &queue, &tex)
    };
    let d1 = run_dabs();
    let d2 = run_dabs();
    assert_eq!(d1, d2, "R16 brush raster must be bit-identical");
    for (i, (&g, &c)) in d1.iter().zip(&cpu_r16).enumerate() {
        let diff = (f32::from(g) - f32::from(c)).abs() / 65535.0;
        assert!(diff <= TOL, "R16 px {i}: gpu={g} cpu={c} diff={diff}");
    }
}

/// Adapter connecting `MaskAtlasCache` to `literaw_core::graph::MemoryNodeCache`
/// in priority group "mask atlas (A04/N14)" (priority = 2, REQ-M01-19).
struct CoreMaskAtlasCache {
    cache: MemoryNodeCache,
    session: String,
}

impl MaskAtlasCache for CoreMaskAtlasCache {
    fn get(&self, key: &[u8; 32]) -> Option<Arc<wgpu::Texture>> {
        let entry = self.cache.get(&CacheKey(*key))?;
        match &entry.payload {
            CachePayload::Gpu(any) => any.clone().downcast::<wgpu::Texture>().ok(),
            _ => None,
        }
    }

    fn insert(&self, key: [u8; 32], texture: Arc<wgpu::Texture>, bytes: u64, level: u8) {
        let entry = CacheEntry::new(
            CachePayload::Gpu(texture),
            bytes,
            NodeId("N14"),
            level,
            self.session.clone(),
        );
        assert_eq!(entry.priority, 2, "mask atlas (A04/N14) priority must be 2");
        let _ = self.cache.insert(CacheKey(key), entry);
    }
}

// TC-INT-MASK-007 (REQ-M01-19): GPU raster caches in NodeCache ("mask atlas (A04/N14)")
// keyed by blake3(mask_geom_hash || level || tile || guide_ctx).
#[test]
fn mask_atlas_cache_uses_node_cache_priority_group() {
    let Some((device, queue)) = gpu() else {
        assert!(
            std::env::var_os("LITERAW_REQUIRE_GPU").is_none(),
            "wgpu adapter required"
        );
        return;
    };
    let pass = MaskPass::new(&device);
    let cache = CoreMaskAtlasCache {
        cache: MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 64 * 1024 * 1024,
            cpu_bytes: 16 * 1024 * 1024,
        }),
        session: "s1".into(),
    };
    let src = (64u32, 64u32);
    let map = geom(src, 1, None);
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: src.0,
        h: src.1,
    };
    let uv = uv_grid(region, &map);
    let mut rng = Rng(12345);
    let mut st = gen_stroke(&mut rng);
    st.erase = false;
    st.auto_mask = false;
    let guide = SynthGuide {
        src_size: [src.0, src.1],
        seed: 7,
    };
    let gpu_dabs = build_gpu_dabs(std::slice::from_ref(&st), &map, &guide);

    let key_input = MaskAtlasKeyInput {
        mask_geom_hash: [0x11; 32],
        level: 0,
        tile: [0, 0, src.0, src.1],
        guide_ctx: [0x22; 32],
    };
    let n14 = literaw_core::graph::default_registry()
        .get(NodeId("N14"))
        .unwrap();
    let hash_key = |inp: &MaskAtlasKeyInput| {
        let b = inp.to_bytes();
        literaw_core::graph::cache_key(
            n14,
            &inp.mask_geom_hash,
            &[],
            &b,
            literaw_core::graph::Roi {
                x: inp.tile[0],
                y: inp.tile[1],
                w: inp.tile[2],
                h: inp.tile[3],
            },
            inp.level,
            literaw_core::graph::Quality::Settled,
            &literaw_core::graph::RenderCtx {
                source_fast_hash: "fixture".into(),
                decoder_version: "1".into(),
                working_space: "Rec2020",
                display_profile: None,
                adapter: literaw_core::graph::AdapterClass::Gpu,
            },
        )
        .0
    };
    let key = hash_key(&key_input);

    // Distinct key when guide_ctx or level changes.
    let key_other_guide = hash_key(&MaskAtlasKeyInput {
        guide_ctx: [0x33; 32],
        ..key_input
    });
    assert_ne!(key, key_other_guide);

    let brush_input = MaskDabsInput {
        size: [src.0, src.1],
        o_pixel_size: map.o_pixel_size(),
        level: 0,
        uv_o: &uv,
        dabs: &gpu_dabs,
        base_r8: None,
        guide: None,
    };
    let first = pass
        .render_dabs_cached(&device, &queue, brush_input, &cache, key)
        .unwrap();
    // The shared cache must be readable without a submission by the caller.
    let actual = read_r16(&device, &queue, &first);
    let expected = CpuStrokes::default()
        .rasterize(&[st], region, &map, None)
        .unwrap();
    assert!(expected.iter().any(|&alpha| alpha > 0));
    assert!(
        actual
            .iter()
            .zip(&expected)
            .all(|(&gpu, &cpu)| f32::from(gpu.abs_diff(cpu)) / 65535.0 <= TOL),
        "published brush raster must be ready to read"
    );
    assert_eq!(cache.cache.stats().misses, 1);
    assert_eq!(cache.cache.stats().hits, 0);
    assert_eq!(cache.cache.stats().gpu_bytes, u64::from(src.0 * src.1 * 2));

    // Second call with same key hits cache and returns the exact same GPU texture handle.
    let second = pass
        .render_dabs_cached(&device, &queue, brush_input, &cache, key)
        .unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(cache.cache.stats().hits, 1);

    // Cached feather pass (R32Float) also stores in priority 2 and hits on repeat.
    let n14 = upload_rgba32f(
        &device,
        &queue,
        src.0,
        src.1,
        &synthetic_n14(src.0, src.1, 7),
    );
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let alpha = pass
        .encode_analytic(
            &device,
            &mut enc,
            [src.0, src.1],
            map.o_pixel_size(),
            &uv,
            &n14,
            MaskGpuParams::raster_tex(0, 0, 1.0),
            None,
            Some(MaskRasterSource::from_texture(&first)),
        )
        .unwrap();
    queue.submit([enc.finish()]);
    let feather_key = hash_key(&MaskAtlasKeyInput {
        mask_geom_hash: [0x44; 32],
        ..key_input
    });
    let feather_input = MaskFeatherInput {
        alpha: &alpha,
        guide: None,
        contrast: 0.0,
        smooth_sigma_px: 0.0,
        blur_sigma_px: 2.0,
        from_level: 0,
        to_level: 0,
        roi_origin: [0, 0],
        roi_size: [src.0, src.1],
        invert: false,
        opacity: 1.0,
    };
    let f1 = pass
        .render_feather_cached(&device, &queue, feather_input, &cache, feather_key)
        .unwrap();
    assert!(
        readback(&device, &queue, &f1)
            .iter()
            .any(|&alpha| alpha > 0.0)
    );
    let f2 = pass
        .render_feather_cached(&device, &queue, feather_input, &cache, feather_key)
        .unwrap();
    assert!(Arc::ptr_eq(&f1, &f2));
    assert_eq!(cache.cache.stats().hits, 2);
}

// TC-INT-MASK-007: coarse feather bicubic upsample (from > to), box downsample (from < to),
// odd-width R16 brush packing, empty strokes with base_r8, and R8Unorm AI raster input.
#[test]
fn mask_gpu_matches_cpu_on_resample_and_edge_cases() {
    let Some((device, queue)) = gpu() else {
        assert!(
            std::env::var_os("LITERAW_REQUIRE_GPU").is_none(),
            "wgpu adapter required"
        );
        return;
    };
    let pass = MaskPass::new(&device);
    let work = OklabWork::new().unwrap();

    // 1) Coarse feather level k=1 -> bicubic upsample to L0 AND box downsample to L2.
    let src = (513u32, 257u32); // odd dimensions!
    let map = geom(src, 1, None);
    let o = map.o_pixel_size();
    let guide = SynthGuide {
        src_size: [src.0, src.1],
        seed: 99,
    };
    let mask = Mask {
        id: "mcoarse".into(),
        name: None,
        name_key: None,
        base: Shape::Radial {
            c: [0.48, 0.52],
            rx: 0.25,
            ry: 0.18,
            angle_deg: 25.0,
            edge: 0.2,
        },
        components: vec![],
        refine: Refine {
            contrast: 0.25,
            smooth: 0.0,
        },
        feather: 100, // sigma_L0 = 10.26 >= 8.0 => plan.level = 1, sigma_px = 5.13
        invert: false,
        opacity: 85,
        enabled: true,
        adjust: LocalAdjust::default(),
    };
    for render_level in [0u8, 1, 2] {
        let plan = FeatherPlan::new(mask.feather, o[0].max(o[1]), render_level);
        assert_eq!(
            plan.level, 1,
            "expected coarse level 1 for o_long=513, feather=100"
        );
        let work_w = src.0.div_ceil(1 << plan.level);
        let work_h = src.1.div_ceil(1 << plan.level);
        let work_region = RenderRegion {
            level: plan.level,
            x: 0,
            y: 0,
            w: work_w,
            h: work_h,
        };
        let out_w = src.0.div_ceil(1 << render_level);
        let out_h = src.1.div_ceil(1 << render_level);
        let roi = [3, 5, out_w - 6, out_h - 10];
        let n14 = synthetic_n14(work_w, work_h, 99);

        let cpu_base = eval_shape_cpu(&mask.base, work_region, &map, &n14, &guide, &work);
        let cpu_plane = Plane {
            w: work_w as usize,
            h: work_h as usize,
            data: cpu_base,
        };
        let jb = JointBilateral::at_level(o[0].max(o[1]), plan.level);
        let cpu_out = run_chain(
            &cpu_plane,
            &[],
            &mask,
            &jb,
            &plan,
            render_level,
            roi.map(|v| v as usize),
        );
        let gpu_out = eval_mask_gpu(
            &pass,
            &device,
            &queue,
            &mask,
            plan,
            render_level,
            roi,
            work_region,
            &map,
            &n14,
            &guide,
        );
        let mut max_d = 0.0f32;
        for (i, (&g, &c)) in gpu_out.iter().zip(&cpu_out.data).enumerate() {
            let d = (g - c).abs();
            max_d = max_d.max(d);
            assert!(
                d <= TOL,
                "resample L{}->L{} px {i}: gpu={g} cpu={c} diff={d}",
                plan.level,
                render_level
            );
        }
        eprintln!(
            "TC-INT-MASK-007 resample L{}->L{}: max |Δα| = {max_d:.6}",
            plan.level, render_level
        );
    }

    // 2) Odd-width brush with empty strokes + base_r8 (merged raster A₀) + R8Unorm AI raster-tex.
    let small = (67u32, 33u32);
    let smap = geom(small, 1, None);
    let sreg = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: small.0,
        h: small.1,
    };
    let suv = uv_grid(sreg, &smap);
    let base_px: Vec<u8> = (0..17 * 11).map(|i| ((i * 19 + 7) & 255) as u8).collect();
    let rdata = RasterData {
        w: 17,
        h: 11,
        fmt: "r8".into(),
        data: encode_raster(17, 11, &base_px).unwrap(),
    };
    let cpu_r16 = CpuStrokes { base: Some(&rdata) }
        .rasterize(&[], sreg, &smap, None)
        .unwrap();
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let gpu_r16_tex = pass
        .encode_dabs(
            &device,
            &mut enc,
            MaskDabsInput {
                size: [small.0, small.1],
                o_pixel_size: smap.o_pixel_size(),
                level: 0,
                uv_o: &suv,
                dabs: &[],
                base_r8: Some((&base_px, [17, 11])),
                guide: None,
            },
        )
        .unwrap();
    queue.submit([enc.finish()]);
    let gpu_r16 = read_r16(&device, &queue, &gpu_r16_tex);
    for (i, (&g, &c)) in gpu_r16.iter().zip(&cpu_r16).enumerate() {
        let d = (f32::from(g) - f32::from(c)).abs() / 65535.0;
        assert!(d <= TOL, "odd base_r8 px {i}: gpu={g} cpu={c}");
    }

    // R8Unorm texture (as from M04 MaskRefinePass) bound via MaskRasterSource::Float.
    let ai_r8: Vec<u8> = (0..small.0 * small.1)
        .map(|i| ((i * 13 + 3) & 255) as u8)
        .collect();
    let ai_tex = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: Some("ai r8"),
            size: wgpu::Extent3d {
                width: small.0,
                height: small.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &ai_r8,
    );
    let n14_small = upload_rgba32f(
        &device,
        &queue,
        small.0,
        small.1,
        &synthetic_n14(small.0, small.1, 1),
    );
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let out_ai = pass
        .encode_analytic(
            &device,
            &mut enc,
            [small.0, small.1],
            smap.o_pixel_size(),
            &suv,
            &n14_small,
            MaskGpuParams::raster_tex(0, 1, 0.5),
            None,
            Some(MaskRasterSource::from_texture(&ai_tex)),
        )
        .unwrap();
    queue.submit([enc.finish()]);
    let got_ai = readback(&device, &queue, &out_ai);
    for (i, (&g, &b)) in got_ai.iter().zip(&ai_r8).enumerate() {
        let want = (1.0 - f32::from(b) / 255.0) * 0.5;
        assert!((g - want).abs() <= TOL, "ai r8 px {i}: gpu={g} want={want}");
    }
}
