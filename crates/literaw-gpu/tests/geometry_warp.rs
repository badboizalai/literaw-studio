//! SPEC-P10 T-P10-12: N17 `geom/warp.wgsl` khớp CPU `warp_cpu` (MT-1) và tile theo `source_bbox`
//! trùng từng bit với toàn khung.
//! shortcut: G2/G4 và RAW 61MP thật chưa có trong testdata → chạy trên SYN-GRID/chart/nhiễu tổng
//! hợp (tọa độ 9504×6336); thêm RAW thật khi có.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

mod demosaic_util;

use demosaic_util::{gpu, readback, tint};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomConsts, GeomMap, Orientation, WarpParamsGpu};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;
use literaw_core::pyramid::cpu_ref::LinearImage;
use literaw_gpu::nodes::geometry::{Warp, WarpGpuError};

type Gpu = (wgpu::Device, wgpu::Queue);
const FILTERS: [WarpFilter; 2] = [WarpFilter::Bilinear, WarpFilter::Lanczos3];
const FULL_CROP: CropRect = CropRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
    angle_deg: 0.0,
};
const PTLENS: DistortionModel = DistortionModel::Ptlens {
    a: 0.01,
    b: -0.03,
    c: 0.005,
};
const TCA_POLY: TcaModel = TcaModel::Poly3 {
    r: [0.0002, -0.0001, 1.0006],
    b: [-0.0002, 0.0001, 0.9993],
};

fn identity(src_size: (u32, u32)) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size,
        out_size: src_size,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: FULL_CROP,
    }
}

fn lens(size: (u32, u32), distortion: DistortionModel, tca: TcaModel) -> LensResolved {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    }
}

/// Lens + hướng EXIF + phối cảnh + xoay + crop, đầu ra theo `scale`.
fn combined(size: (u32, u32), exif: u8, scale: f64) -> GeomMap {
    let mut m = identity(size);
    m.orient = Orientation::from_exif(exif);
    let o_size = if m.orient.swaps_axes() {
        (size.1, size.0)
    } else {
        size
    };
    m.lens = Some(lens(size, PTLENS, TCA_POLY));
    let p = Perspective {
        v: 15,
        h: -10,
        rotate: 0.0,
        scale: 100,
    };
    Homography {
        h: m.h,
        h_inv: m.h_inv,
    } = perspective_homography(&p, o_size, None, true);
    m.crop = CropRect {
        x: 0.1,
        y: 0.1,
        w: 0.8,
        h: 0.8,
        angle_deg: 4.0,
    };
    let px = |n: u32| (f64::from(n) * 0.8 * scale) as u32;
    (m.out_size, m.out_scale) = ((px(o_size.0), px(o_size.1)), scale);
    m
}

/// `GeomMap` → uniform. `h_inv` đổi sang gốc tâm O (`T_c⁻¹·H⁻¹·T_c`, tính f64) như contract.
fn params(m: &GeomMap, filter: WarpFilter) -> WarpParamsGpu {
    let (sw, sh) = (f64::from(m.src_size.0), f64::from(m.src_size.1));
    let (wo, ho) = if m.orient.swaps_axes() {
        (sh, sw)
    } else {
        (sw, sh)
    };
    let (cx, cy) = (wo / 2.0, ho / 2.0);
    let mut h = m.h_inv;
    for r in &mut h {
        r[2] += r[0] * cx + r[1] * cy;
    }
    let last = h[2];
    for (r, c) in h.iter_mut().zip([cx, cy]) {
        for (a, b) in r.iter_mut().zip(last) {
            *a -= c * b;
        }
    }
    let f = |v: [f64; 4]| v.map(|x| x as f32);
    let o = m.orient.m.map(|r| r.map(f32::from));
    let c = &m.crop;
    let (sin, cos) = c.angle_deg.to_radians().sin_cos();
    let mut p: WarpParamsGpu = bytemuck::Zeroable::zeroed();
    p.crop_center = [
        ((c.x + c.w / 2.0) * wo) as f32,
        ((c.y + c.h / 2.0) * ho) as f32,
    ];
    p.crop_half = [(c.w * wo / 2.0) as f32, (c.h * ho / 2.0) as f32];
    p.out_size = [m.out_size.0 as f32, m.out_size.1 as f32];
    (p.cos_t, p.sin_t) = (cos as f32, sin as f32);
    p.h_inv = std::array::from_fn(|j| f([h[0][j], h[1][j], h[2][j], 0.0]));
    p.orient_inv = [o[0][0], o[1][0], o[0][1], o[1][1]];
    p.o_center = [cx as f32, cy as f32];
    p.c_center = [(sw / 2.0) as f32, (sh / 2.0) as f32];
    (p.r_norm, p.s_auto) = (1.0, 1.0);
    if let Some(l) = &m.lens {
        (p.r_norm, p.s_auto) = (l.r_norm_px as f32, l.s_auto as f32);
        p.dist_s = l.s_dist as f32;
        (p.dist_model, p.dist_coef) = match l.distortion {
            DistortionModel::None => (0, [0.0; 4]),
            DistortionModel::Ptlens { a, b, c } => (1, f([a, b, c, 0.0])),
            DistortionModel::Poly3 { k1 } => (2, f([k1, 0.0, 0.0, 0.0])),
            DistortionModel::Poly5 { k1, k2 } => (3, f([k1, k2, 0.0, 0.0])),
        };
        (p.tca_model, p.tca_r, p.tca_b) = match l.tca {
            TcaModel::None => (0, [0.0; 4], [0.0; 4]),
            TcaModel::Linear { k_r, k_b } => (1, f([k_r, 0.0, 0.0, 0.0]), f([k_b, 0.0, 0.0, 0.0])),
            TcaModel::Poly3 { r, b } => (2, f([r[0], r[1], r[2], 0.0]), f([b[0], b[1], b[2], 0.0])),
        };
    }
    p.filter_mode = u32::from(filter == WarpFilter::Lanczos3);
    p.support = GeomConsts::LANCZOS_MAX_RADIUS_PX;
    p.src_w_h = m.src_size.0 | (m.src_size.1 << 16);
    p
}

fn upload((device, queue): &Gpu, img: &LinearImage) -> wgpu::Texture {
    use wgpu::util::DeviceExt;
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: img.w,
                height: img.h,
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
        bytemuck::cast_slice(&img.data),
    )
}

/// Một tile ra `[x, y, w, h]` với vùng nguồn `src` đặt tại `src_origin`; trả (ảnh, cờ ngoài nguồn).
fn render(
    gpu: &Gpu,
    warp: &Warp,
    p: &WarpParamsGpu,
    src: &LinearImage,
    src_origin: [u32; 2],
    out_rect: [u32; 4],
) -> (Vec<[f32; 4]>, bool) {
    let (device, queue) = gpu;
    let src = upload(gpu, src);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let out = warp
        .encode(device, &mut enc, &src, p, src_origin, out_rect)
        .expect("encode");
    let flag = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    enc.copy_buffer_to_buffer(&out.out_of_bounds, 0, &flag, 0, 4);
    queue.submit([enc.finish()]);
    flag.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let data = readback(device, queue, &out.texture);
    let flag = flag.slice(..).get_mapped_range().expect("mapped")[..] != [0; 4];
    (bytemuck::cast_slice(&data).to_vec(), flag)
}

/// Nhiễu trắng tất định theo tọa độ S: mọi pixel nguồn đọc sai đều đổi đầu ra.
fn noise(x: u32, y: u32) -> [f32; 4] {
    let h = (x ^ y.wrapping_mul(0x9E37_79B1)).wrapping_mul(0x85EB_CA77);
    let h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE35);
    let c = |s: u32| ((h >> s) & 0xFF) as f32 / 255.0;
    [c(0), c(8), c(16), 1.0]
}

fn region([x, y, w, h]: [u32; 4], f: impl Fn(u32, u32) -> [f32; 4]) -> LinearImage {
    let data = (y..y + h)
        .flat_map(|j| (x..x + w).map(move |i| (i, j)))
        .map(|(i, j)| f(i, j))
        .collect();
    LinearImage { w, h, data }
}

/// Render `roi` theo tile cạnh `tile`, mỗi tile chỉ nạp `source_bbox` của nó.
fn render_tiled(
    gpu: &Gpu,
    warp: &Warp,
    m: &GeomMap,
    p: &WarpParamsGpu,
    roi: [u32; 4],
    tile: u32,
) -> Vec<[f32; 4]> {
    let [x0, y0, w, h] = roi;
    let mut image = vec![[f32::NAN; 4]; (w * h) as usize];
    for (ty, tx) in (0..h)
        .step_by(tile as usize)
        .flat_map(|y| (0..w).step_by(tile as usize).map(move |x| (y, x)))
    {
        let (tw, th) = (tile.min(w - tx), tile.min(h - ty));
        let out_rect = [x0 + tx, y0 + ty, tw, th];
        let bbox = m.source_bbox(out_rect, 0).map(|v| v as u32);
        let (px, _) = render(
            gpu,
            warp,
            p,
            &region(bbox, noise),
            [bbox[0], bbox[1]],
            out_rect,
        );
        for (row, y) in px.chunks_exact(tw as usize).zip(ty..) {
            let at = (y * w + tx) as usize;
            image[at..at + tw as usize].copy_from_slice(row);
        }
    }
    image
}

fn bits(v: &[[f32; 4]]) -> &[u32] {
    bytemuck::cast_slice(v)
}

/// 15 cấu hình `GeomMap` cho parity.
fn parity_maps(size: (u32, u32)) -> Vec<(String, GeomMap)> {
    let with_lens = |distortion, tca| {
        let mut m = identity(size);
        m.lens = Some(lens(size, distortion, tca));
        m
    };
    let tca = TcaModel::Linear {
        k_r: 1.002,
        k_b: 0.998,
    };
    let poly5 = DistortionModel::Poly5 {
        k1: 0.03,
        k2: -0.01,
    };
    let (mut rotated, mut horizon) = (identity(size), identity(size));
    rotated.crop.angle_deg = 30.0;
    // 320×240: w = 1 + 0,01·x quanh tâm ⇒ w ≤ 1e-3 ở rìa trái.
    horizon.h_inv = [[2.6, 0.0, -256.0], [1.2, 1.0, -192.0], [0.01, 0.0, -0.6]];
    let mut maps = vec![
        (
            "poly3 + TCA linear".to_owned(),
            with_lens(DistortionModel::Poly3 { k1: -0.04 }, tca),
        ),
        ("poly5".to_owned(), with_lens(poly5, TcaModel::None)),
        ("ngoài nguồn".to_owned(), rotated),
        ("vượt chân trời".to_owned(), horizon),
    ];
    maps.extend((1..=8).map(|o| (format!("tổng hợp EXIF {o}"), combined(size, o, 1.0))));
    // ×0,2: bán kính Lanczos chạm trần 12 px.
    maps.extend([0.5, 0.2, 2.0].map(|s| (format!("tổng hợp ×{s}"), combined(size, 1, s))));
    maps
}

// TC-INT-GEO-001 (AC-P10-11): GPU vs CPU qua MT-1 — mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0 (không nới
// theo adapter); cờ `out_of_bounds` trùng CPU; hai lần chạy bit-identical.
#[test]
fn tc_int_geo_001_bilinear_gpu_matches_cpu() {
    check_parity(WarpFilter::Bilinear);
}

// TC-INT-GEO-001
#[test]
fn tc_int_geo_001_lanczos3_gpu_matches_cpu() {
    check_parity(WarpFilter::Lanczos3);
}

fn check_parity(filter: WarpFilter) {
    let Some(gpu) = gpu() else {
        eprintln!("SKIP tc_int_geo_001 {filter:?}: không có adapter wgpu");
        return;
    };
    let (mt, warp) = (Mt0::new().expect("Mt0"), Warp::new(&gpu.0));
    let size = (320u32, 240u32);
    let n = size.0 as usize;
    let star = tint(golden_gen::charts::siemens_star(n, 16), size.0);
    let grid = |x: u32, y: u32| {
        let on = x % 16 < 2 || y % 16 < 2;
        if on {
            [0.9, 0.8, 0.7, 1.0]
        } else {
            [0.05, 0.1, 0.08, 1.0]
        }
    };
    let whole = [0, 0, size.0, size.1];
    let charts = [
        ("SYN-GRID", region(whole, grid)),
        (
            "siemens",
            region(whole, |x, y| {
                let [r, g, b] = star[(y * size.0 + x) as usize];
                [r, g, b, 1.0]
            }),
        ),
        ("nhiễu trắng", region(whole, noise)),
    ];
    let lab = |v: &[[f32; 4]]| -> Vec<_> { v.iter().map(|p| mt.mt1([p[0], p[1], p[2]])).collect() };
    for (name, m) in &parity_maps(size) {
        let p = params(m, filter);
        for (chart, src) in &charts {
            let id = format!("{name} / {filter:?} / {chart}");
            let out = [0, 0, m.out_size.0, m.out_size.1];
            let (got, flag) = render(&gpu, &warp, &p, src, [0, 0], out);
            let want = warp_cpu(m, src, filter);
            assert!(got.iter().flatten().all(|v| v.is_finite()), "{id}: NaN");
            assert_eq!(flag, want.out_of_bounds, "{id}: cờ ngoài nguồn");
            let s = image_stats(&lab(&got), &lab(&want.image.data), None);
            eprintln!(
                "TC-INT-GEO-001 {id}: mean {:.5} p95 {:.5} max {:.5}",
                s.mean, s.p95, s.max
            );
            assert!(s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0, "{id}: {s:?}");
            let (again, _) = render(&gpu, &warp, &p, src, [0, 0], out);
            assert_eq!(bits(&got), bits(&again), "{id}: không tất định");
        }
    }
}

// TC-INT-PIPE-009 (AC-P10-11): tile + `source_bbox` vs toàn khung (nguồn đầy đủ) — bit-identical,
// tức ΔE00 = 0 ≤ 0,1.
#[test]
fn tc_int_pipe_009_tiles_match_full_frame() {
    let Some(gpu) = gpu() else {
        eprintln!("SKIP tc_int_pipe_009_tiles_match_full_frame: không có adapter wgpu");
        return;
    };
    let warp = Warp::new(&gpu.0);
    let size = (900u32, 600u32);
    let src = region([0, 0, size.0, size.1], noise);
    for (scale, filter) in [1.0, 0.3].into_iter().flat_map(|s| FILTERS.map(|f| (s, f))) {
        let m = combined(size, 1, scale);
        let p = params(&m, filter);
        let roi = [0, 0, m.out_size.0, m.out_size.1];
        let (full, _) = render(&gpu, &warp, &p, &src, [0, 0], roi);
        let tiled = render_tiled(&gpu, &warp, &m, &p, roi, 128);
        assert_eq!(bits(&full), bits(&tiled), "×{scale} {filter:?}");
    }
}

// TC-INT-PIPE-009 (AC-P10-11): tọa độ ảnh 61MP (9504×6336), vùng ở góc trên-trái và dưới-phải:
// ghép tile 512² bit-identical với một tile duy nhất; tọa độ nguồn f32 lệch `GeomMap` (f64) < 0,01 px
// (ảnh dốc: giá trị bilinear = tọa độ; `warp_cpu` cần cả ảnh 61MP nên không dùng ở đây).
#[test]
fn tc_int_pipe_009_tiles_match_at_61mp() {
    let Some(gpu) = gpu() else {
        eprintln!("SKIP tc_int_pipe_009_tiles_match_at_61mp: không có adapter wgpu");
        return;
    };
    let warp = Warp::new(&gpu.0);
    let m = combined((9504, 6336), 1, 1.0);
    let (w, h) = (700, 600);
    for filter in FILTERS {
        let p = params(&m, filter);
        for (x, y) in [(0, 0), (m.out_size.0 - w, m.out_size.1 - h)] {
            let whole = render_tiled(&gpu, &warp, &m, &p, [x, y, w, h], w);
            let tiled = render_tiled(&gpu, &warp, &m, &p, [x, y, w, h], 512);
            assert!(whole.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
            assert_eq!(bits(&whole), bits(&tiled), "{filter:?} roi ({x}, {y})");
        }
    }

    let p = params(&m, WarpFilter::Bilinear);
    for (x, y) in [(0, 0), (m.out_size.0 - w, m.out_size.1 - h)] {
        let rect = [x, y, w, h];
        let bbox = m.source_bbox(rect, 0).map(|v| v as u32);
        let ramp = |i: u32, j: u32| [(i - bbox[0]) as f32, (j - bbox[1]) as f32, 0.0, 1.0];
        let origin = [bbox[0], bbox[1]];
        let (got, _) = render(&gpu, &warp, &p, &region(bbox, ramp), origin, rect);
        let clamp = |q: f64, n: u32| q.clamp(0.5, f64::from(n) - 0.5);
        let (mut worst, mut count) = (0.0f64, 0u32);
        for (i, px) in (0..).zip(&got) {
            let v = [f64::from(x + i % w) + 0.5, f64::from(y + i / w) + 0.5];
            // Góc dưới-phải của cấu hình này lấn ra ngoài nguồn.
            let Some([r, g, _]) = m.view_to_source_rgb(v) else {
                continue;
            };
            let ex = f64::from(px[0]) + f64::from(bbox[0]) + 0.5 - clamp(r[0], m.src_size.0);
            let ey = f64::from(px[1]) + f64::from(bbox[1]) + 0.5 - clamp(g[1], m.src_size.1);
            (worst, count) = (worst.max(ex.abs()).max(ey.abs()), count + 1);
        }
        eprintln!(
            "TC-INT-PIPE-009 61MP roi ({x}, {y}): lệch tọa độ max {worst:.5} px / {count} điểm"
        );
        assert!(
            count > w * h / 2 && worst < 0.01,
            "lệch {worst} px / {count} điểm"
        );
    }
}

#[test]
fn warp_rejects_bad_inputs() {
    let Some(gpu) = gpu() else {
        eprintln!("SKIP warp_rejects_bad_inputs: không có adapter wgpu");
        return;
    };
    let warp = Warp::new(&gpu.0);
    let m = identity((16, 16));
    let p = params(&m, WarpFilter::Bilinear);
    let src = upload(&gpu, &region([0, 0, 16, 16], noise));
    let mut enc = gpu
        .0
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut run = |origin, rect| warp.encode(&gpu.0, &mut enc, &src, &p, origin, rect).err();
    assert!(run([0, 0], [0, 0, 16, 16]).is_none());
    assert!(matches!(
        run([1, 0], [0, 0, 16, 16]),
        Some(WarpGpuError::SourceTile { .. })
    ));
    assert!(matches!(
        run([0, 0], [0, 0, 0, 16]),
        Some(WarpGpuError::Dimension { .. })
    ));
    let bad = warp.encode(&gpu.0, &mut enc, &src, &[0u32; 4], [0, 0], [0, 0, 16, 16]);
    assert!(matches!(bad, Err(WarpGpuError::ParamsSize(16))));
}
