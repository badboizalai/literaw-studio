//! SPEC-P05 T-P05-09: GPU highlight reconstruction `opposed` (`hl_ring`, `hl_pull`, `hl_push`,
//! `hl_apply`) — parity MT-1 vs CPU, tile = full (bit-identical, shared `ĉ`), stress, errors, naga.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16};
use golden_gen::syn_hl::syn_hl;
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::nodes::color_base::F16_MAX;
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{CLIP_FRAC, HighlightStage, finalize_px};
use literaw_core::nodes::exposure::{HL_CONSTS_V1, HlParamsGpu};
use literaw_core::nodes::highlight::HighlightRecon;
use literaw_core::params::HlReconstruct;
use literaw_gpu::nodes::highlight::{Highlight, HighlightError};
use wgpu::util::DeviceExt;

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

fn hl_params(wb_ref: [f32; 3], method: u32, roi_origin: [u32; 2]) -> HlParamsGpu {
    let levels = wb_ref.map(|wb| CLIP_FRAC * wb);
    let l_min = levels[0].min(levels[1]).min(levels[2]);
    HlParamsGpu {
        clip_level: [levels[0], levels[1], levels[2], l_min],
        ring: [
            HL_CONSTS_V1.ring_lo,
            HL_CONSTS_V1.ring_hi,
            HL_CONSTS_V1.blend_lo,
            HL_CONSTS_V1.max_gain,
        ],
        field_size: [0, 0, 4, method],
        roi_origin: [roi_origin[0], roi_origin[1], 0, 0],
    }
}

fn upload_rgba32f(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    rgba: &[[f32; 4]],
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("hl test src"),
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
        bytemuck::cast_slice(rgba),
    )
}

/// Round-trip f32 through binary16 (matching Rgba16Float input/output precision).
fn quantize_f16(val: f32) -> f32 {
    let bits = val.to_bits();
    let sign = (bits >> 16) & 0x8000;
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    let man = bits & 0x007f_ffff;
    let half: u16 = if exp > 15 {
        (sign | 0x7c00) as u16
    } else if exp < -14 {
        let shift = -14 - exp;
        if shift > 10 {
            sign as u16
        } else {
            let sub = (0x0080_0000 | man) >> (13 + shift);
            (sign | sub) as u16
        }
    } else {
        let exp_bits = ((exp + 15) as u32) << 10;
        let round = (man + 0x0000_1000) >> 13;
        (sign | (exp_bits + round)) as u16
    };
    let polarity = if half & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp16 = i32::from((half >> 10) & 0x1f);
    let man16 = f32::from(half & 0x3ff) / 1024.0;
    if exp16 == 0 {
        polarity * man16 * 2.0_f32.powi(-14)
    } else {
        polarity * (1.0 + man16) * 2.0_f32.powi(exp16 - 15)
    }
}

fn assert_mt1_parity(got_rgba: &[f32], want_rgb: &[[f32; 3]], wb_ref: [f32; 3]) {
    assert!(
        got_rgba
            .iter()
            .all(|&v| v.is_finite() && v.abs() <= F16_MAX)
    );
    assert_eq!(got_rgba.len() / 4, want_rgb.len());
    let mt = Mt0::new().unwrap();
    let got_lab: Vec<_> = got_rgba
        .chunks_exact(4)
        .map(|p| mt.mt1([p[0] / wb_ref[0], p[1] / wb_ref[1], p[2] / wb_ref[2]]))
        .collect();
    let want_lab: Vec<_> = want_rgb
        .iter()
        .map(|p| mt.mt1([p[0] / wb_ref[0], p[1] / wb_ref[1], p[2] / wb_ref[2]]))
        .collect();
    let stats = image_stats(&got_lab, &want_lab, None);
    eprintln!("hl opposed MT-1: {stats:?}");
    assert!(
        stats.mean <= 0.1 && stats.p95 <= 0.5 && stats.max <= 1.0,
        "MT-1 parity exceeded limit: {stats:?}"
    );
}

#[test]
fn hl_shaders_validate_in_naga() {
    let cases = [
        (
            "hl_ring",
            concat!(
                include_str!("../shaders/hl/common.wgsl"),
                include_str!("../shaders/hl/hl_ring.wgsl"),
            ),
            &["hl_ring"][..],
        ),
        (
            "hl_pull",
            concat!(
                include_str!("../shaders/hl/common.wgsl"),
                include_str!("../shaders/hl/hl_pull.wgsl"),
            ),
            &["hl_pull"][..],
        ),
        (
            "hl_push",
            concat!(
                include_str!("../shaders/hl/common.wgsl"),
                include_str!("../shaders/hl/hl_push.wgsl"),
            ),
            &["hl_push_f32", "hl_push_f16"][..],
        ),
        (
            "hl_apply",
            concat!(
                include_str!("../shaders/hl/common.wgsl"),
                include_str!("../shaders/hl/hl_apply.wgsl"),
            ),
            &["hl_apply"][..],
        ),
    ];
    for (name, src, entries) in cases {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name} WGSL parse failed: {e}"));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name} WGSL validate failed: {e}"));
        for entry in entries {
            assert!(
                module.entry_points.iter().any(|e| e.name == *entry),
                "{name} missing entry point {entry}"
            );
        }
    }
}

// TC-INT-TONE-004 + TC-GOLD-TONE-002: GPU opposed parity vs CPU on SYN-HL (1/2/3 clipped channels).
#[test]
fn hl_opposed_syn_hl_parity_and_hue() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hl_opposed_syn_hl_parity_and_hue: no wgpu adapter");
        return;
    };
    let node = Highlight::new(&device);
    let oklab = OklabWork::new().unwrap();
    let wb_ref = [1.0_f32; 3];
    let params = hl_params(wb_ref, 2, [0, 0]);
    let mut hue_errors = Vec::new();

    for case in syn_hl(1) {
        let mosaic = NormMosaic {
            data: &case.mosaic,
            width: case.width as u32,
            height: case.height as u32,
            cfa: &RGGB,
            wb_ref,
        };
        let mut cpu_out = case.clipped.clone();
        HighlightRecon.apply(HlReconstruct::Opposed, &mosaic, &mut cpu_out);

        let rgba: Vec<[f32; 4]> = case
            .clipped
            .iter()
            .enumerate()
            .map(|(i, &rgb)| {
                let (x, y) = ((i % case.width) as i32, (i / case.width) as i32);
                let bits = finalize_px(rgb, &mosaic, x - 1, y - 1, 3)[3];
                [
                    quantize_f16(rgb[0]),
                    quantize_f16(rgb[1]),
                    quantize_f16(rgb[2]),
                    bits,
                ]
            })
            .collect();

        let src = upload_rgba32f(
            &device,
            &queue,
            case.width as u32,
            case.height as u32,
            &rgba,
        );
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let field = node.encode_field(&device, &mut enc, &src, &params).unwrap();
        let dst = node
            .encode_tile(&device, &mut enc, &src, &params, Some(&field))
            .unwrap();
        queue.submit([enc.finish()]);
        let got = read_f16(&device, &queue, &dst);

        assert_mt1_parity(&got, &cpu_out, wb_ref);

        for (i, ((px, before), gt)) in got.chunks_exact(4).zip(&rgba).zip(&case.gt).enumerate() {
            let mask = before[3] as u8;
            for c in 0..3 {
                if mask & (1 << c) == 0 {
                    assert_eq!(
                        px[c].to_bits(),
                        before[c].to_bits(),
                        "unclipped channel changed at pixel {i} ch {c}"
                    );
                } else {
                    assert!(
                        px[c] >= before[c] && px[c] <= 8.0 * CLIP_FRAC + 1e-2,
                        "clipped channel out of bounds at pixel {i} ch {c}: {} vs {}",
                        px[c],
                        before[c]
                    );
                }
            }
            if matches!(mask.count_ones(), 1 | 2) {
                let h1 =
                    oklab.lch_from_work([f64::from(px[0]), f64::from(px[1]), f64::from(px[2])])[2];
                let h2 = oklab.lch_from_work(gt.map(f64::from))[2];
                let diff = (h1 - h2).abs().to_degrees();
                hue_errors.push(diff.min(360.0 - diff));
            }
        }
    }

    hue_errors.sort_by(f64::total_cmp);
    let median = f64::midpoint(
        hue_errors[(hue_errors.len() - 1) / 2],
        hue_errors[hue_errors.len() / 2],
    );
    eprintln!(
        "GPU SYN-HL opposed hue median: {median:.4}° ({} pixels)",
        hue_errors.len()
    );
    assert!(median <= 10.0, "GPU hue median {median:.4}° > 10°");
}

// TC-INT-TONE-004 + TC-INT-PIPE-009: odd dimensions, non-unit wb_ref, tile = full (bit-exact
// with shared ĉ field, including tile wholly inside clipped core), plus stress & empty ring.
#[test]
fn hl_opposed_odd_size_wb_ref_and_tile_bit_identical() {
    const W: usize = 131;
    const H: usize = 87;
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hl_opposed_odd_size_wb_ref_and_tile_bit_identical: no wgpu adapter");
        return;
    };
    let wb_ref = [2.0_f32, 1.0, 1.5];
    let levels = wb_ref.map(|wb| CLIP_FRAC * wb);

    // Scene: left unclipped coloured ring, middle 1-ch clip, right 2-ch & 3-ch clip core.
    let mut rgb = Vec::with_capacity(W * H);
    let mut mosaic_data = Vec::with_capacity(W * H);
    for y in 0..H {
        for x in 0..W {
            let fy = y as f32 / (H - 1) as f32;
            let base = if x < 36 {
                [0.55 + 0.25 * fy, 0.45, 0.72 - 0.2 * fy]
            } else if x < 72 {
                // Red clipped (near blend boundary 0.96..1.05 * L_R)
                let ramp = 0.96 + 0.08 * ((x - 36) as f32 / 35.0);
                [ramp * levels[0], 0.55 + 0.1 * fy, 0.85]
            } else if x < 104 {
                // Red and Blue clipped
                [levels[0], 0.70, levels[2]]
            } else {
                // All 3 channels clipped
                [levels[0], levels[1], levels[2]]
            };
            rgb.push(base);
            let c = usize::from(RGGB.color_at(y as u32, x as u32));
            let sensor = if x >= 36 && c == 0 || x >= 72 && c == 2 || x >= 104 && c == 1 {
                wb_ref[c]
            } else {
                base[c].min(0.9 * levels[c])
            };
            mosaic_data.push(sensor);
        }
    }
    let mosaic = NormMosaic {
        data: &mosaic_data,
        width: W as u32,
        height: H as u32,
        cfa: &RGGB,
        wb_ref,
    };
    let mut cpu_out = rgb.clone();
    HighlightRecon.apply(HlReconstruct::Opposed, &mosaic, &mut cpu_out);

    let rgba: Vec<[f32; 4]> = rgb
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let (x, y) = ((i % W) as i32, (i / W) as i32);
            let bits = finalize_px(p, &mosaic, x - 1, y - 1, 3)[3];
            [p[0], p[1], p[2], bits]
        })
        .collect();

    let node = Highlight::new(&device);
    let src = upload_rgba32f(&device, &queue, W as u32, H as u32, &rgba);
    let full_params = hl_params(wb_ref, 2, [0, 0]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let field = node
        .encode_field(&device, &mut enc, &src, &full_params)
        .unwrap();
    let full_dst = node
        .encode_tile(&device, &mut enc, &src, &full_params, Some(&field))
        .unwrap();
    queue.submit([enc.finish()]);
    let full_out = read_f16(&device, &queue, &full_dst);

    assert_mt1_parity(&full_out, &cpu_out, wb_ref);

    // Tile = full (bit-identical) across odd origins, including a tile strictly inside clipped core.
    for (ox, oy, tw, th) in [(17_u32, 11_u32, 35_u32, 23_u32), (81, 13, 37, 29)] {
        let tile_rgba: Vec<[f32; 4]> = (oy..oy + th)
            .flat_map(|y| {
                let start = y as usize * W + ox as usize;
                rgba[start..start + tw as usize].iter().copied()
            })
            .collect();
        let tile_src = upload_rgba32f(&device, &queue, tw, th, &tile_rgba);
        let tile_params = hl_params(wb_ref, 2, [ox, oy]);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let tile_dst = node
            .encode_tile(&device, &mut enc, &tile_src, &tile_params, Some(&field))
            .unwrap();
        queue.submit([enc.finish()]);
        let tile_out = read_f16(&device, &queue, &tile_dst);

        for (ty, row) in (0..th).zip(tile_out.chunks_exact(tw as usize * 4)) {
            let full_row_start = ((oy + ty) as usize * W + ox as usize) * 4;
            for (k, (&a, &b)) in row
                .iter()
                .zip(&full_out[full_row_start..full_row_start + row.len()])
                .enumerate()
            {
                assert_eq!(
                    a.to_bits(),
                    b.to_bits(),
                    "tile ({ox},{oy}) {tw}x{th} mismatch at row {ty} elem {k}: {a} vs {b}"
                );
            }
        }
    }
}

// TC-UNIT-TONE-001 + TC-INT-PIPE-019: empty ring fallback (1,1,1), off passthrough, stress, errors.
#[test]
fn hl_opposed_empty_ring_stress_and_errors() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hl_opposed_empty_ring_stress_and_errors: no wgpu adapter");
        return;
    };
    let node = Highlight::new(&device);
    let wb_ref = [1.0_f32; 3];
    let p_opposed = hl_params(wb_ref, 2, [0, 0]);

    // 4x4 (1x1 field, J = 0) and 37x29 (multi-level pyramid) with no ring samples => ĉ = (1,1,1).
    for (w, h) in [(4_u32, 4_u32), (37, 29)] {
        let rgba = vec![[1.2_f32, 1.0, 1.5, 7.0]; (w * h) as usize];
        let src = upload_rgba32f(&device, &queue, w, h, &rgba);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let field = node
            .encode_field(&device, &mut enc, &src, &p_opposed)
            .unwrap();
        let dst = node
            .encode_tile(&device, &mut enc, &src, &p_opposed, Some(&field))
            .unwrap();
        queue.submit([enc.finish()]);
        let out = read_f16(&device, &queue, &dst);
        for px in out.chunks_exact(4) {
            for c in 0..3 {
                assert!(
                    (px[c] - 1.5).abs() <= 1e-3,
                    "empty ring ({w}x{h}) expected 1.5, got {px:?}"
                );
            }
        }
    }

    // Stress: negative, zero, 2^16, NaN, Inf => 0 NaN/Inf.
    let stress = vec![
        [-0.001, 0.0, 0.0, 7.0],
        [65536.0, 65536.0, 65536.0, 7.0],
        [f32::NAN, 0.1, f32::INFINITY, 3.0],
        [0.5, 0.5, 0.5, 0.0],
    ];
    let stress_src = upload_rgba32f(&device, &queue, 4, 1, &stress);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let field = node
        .encode_field(&device, &mut enc, &stress_src, &p_opposed)
        .unwrap();
    let dst = node
        .encode_tile(&device, &mut enc, &stress_src, &p_opposed, Some(&field))
        .unwrap();
    queue.submit([enc.finish()]);
    let out = read_f16(&device, &queue, &dst);
    assert!(out.iter().all(|v| v.is_finite() && v.abs() <= F16_MAX));

    // Off = passthrough (same texture handle).
    let p_off = hl_params(wb_ref, 0, [0, 0]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let passthrough = node
        .encode_tile(&device, &mut enc, &stress_src, &p_off, None)
        .unwrap();
    assert_eq!(passthrough, stress_src);

    // Error contracts.
    assert!(matches!(
        node.encode_field(&device, &mut enc, &stress_src, &[0_u32; 4]),
        Err(HighlightError::Uniform)
    ));
    assert!(matches!(
        node.encode_tile(&device, &mut enc, &stress_src, &p_opposed, None),
        Err(HighlightError::MissingField)
    ));
    let oob = hl_params(wb_ref, 2, [2, 0]);
    assert!(matches!(
        node.encode_tile(&device, &mut enc, &stress_src, &oob, Some(&field)),
        Err(HighlightError::TileBounds)
    ));
    let bad_method = hl_params(wb_ref, 9, [0, 0]);
    assert!(matches!(
        node.encode_tile(&device, &mut enc, &stress_src, &bad_method, Some(&field)),
        Err(HighlightError::InvalidParams)
    ));
}
