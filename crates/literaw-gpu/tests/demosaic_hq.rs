//! SPEC-P03 T-P03-16: HQ-Bayer WGSL (`demosaic/hq_menon.wgsl` + `falsecolor.wgsl`) khớp CPU `hq_cpu`.
//! shortcut: G2 (RAW thật) chưa có trong testdata → parity chạy trên SYN-CHART; thêm G2 khi có.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{ALGO, BLACK, WB, WHITE, XTRANS, full, gpu, params, raw, readback, tint};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::nodes::demosaic::hq::{HALO_HQ, hq_cpu};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan};
use literaw_gpu::nodes::demosaic::{DemosaicGpuError, Hq, Normalize};

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

fn cpu_hq(raw: &RawMosaic<'_>) -> Vec<[f32; 3]> {
    let data = normalize_cpu(raw, full(raw.width)).expect("n01 cpu");
    hq_cpu(&NormMosaic {
        data: &data,
        width: raw.width,
        height: raw.height,
        cfa: raw.cfa,
        wb_ref: raw.wb_ref,
    })
    .expect("hq cpu")
}

/// N01 + HQ trên GPU cho `roi`, chia tile `tile` px (0 = một tile), ghép vùng lõi.
fn gpu_hq(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    raw: &RawMosaic<'_>,
    roi: Roi,
    (tile, halo): (u32, u32),
) -> Vec<[f32; 3]> {
    let (n01, hq) = (Normalize::new(device), Hq::new(device));
    let mosaic = n01
        .upload(device, queue, raw.mosaic, (raw.width, raw.height))
        .expect("upload");
    let mut image = vec![[f32::NAN; 3]; (roi.w * roi.h) as usize];
    for t in &TilePlan::new(raw.width, raw.height, roi, tile, halo, raw.cfa).tiles {
        let p = params(raw, t);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let norm = n01.encode(device, &mut enc, &mosaic, &p).expect("n01");
        let out = hq.encode(device, &mut enc, &norm, &p, &ALGO).expect("hq");
        queue.submit([enc.finish()]);
        let px = readback(device, queue, &out);
        for (y, x) in (0..t.core.h).flat_map(|y| (0..t.core.w).map(move |x| (y, x))) {
            let at = (((y + halo) * out.width() + x + halo) * 4) as usize;
            let to = (t.core.y - roi.y + y) * roi.w + t.core.x - roi.x + x;
            image[to as usize] = [px[at], px[at + 1], px[at + 2]];
        }
    }
    image
}

fn bits(image: &[[f32; 3]]) -> &[u32] {
    bytemuck::cast_slice(image)
}

// TC-INT-PIPE-001 (HQ, AC-P03-05): GPU vs CPU qua MT-1, 4 pha Bayer:
// mean ≤ 0.3, p95 ≤ 0.5, p99 ≤ 1.0 — mọi pixel, không nới adapter.
#[test]
fn hq_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hq_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let mt = Mt0::new().expect("Mt0");
    let n = 192u32;
    let size = n as usize;
    let mut noise = golden_gen::charts::flat_gray(size, 0.18);
    golden_gen::charts::add_noise(&mut noise, 3200, 7);
    let star = golden_gen::charts::siemens_star(size, 16);
    let charts = [
        ("siemens_star", star.clone()),
        ("siemens_star_tint", tint(star, n)),
        ("zone_plate", golden_gen::charts::zone_plate(size)),
        ("slanted_edge", golden_gen::charts::slanted_edge(size, 5.0)),
        ("noise_iso3200", noise),
    ];
    for (name, rgb) in &charts {
        for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let cfa = RGGB.shifted(dy, dx);
            let mosaic = demosaic_util::to_mosaic(rgb, n, &cfa);
            let raw = raw(&mosaic, n, &cfa);
            let lab = |v: &[[f32; 3]]| v.iter().map(|p| mt.mt1(*p)).collect::<Vec<_>>();
            let got = gpu_hq((&device, &queue), &raw, full(n), (0, HALO_HQ));
            let want = cpu_hq(&raw);
            assert!(got.iter().flatten().all(|v| v.is_finite()), "{name}: NaN");
            let s = image_stats(&lab(&got), &lab(&want), None);
            let diff = |(a, b): (&f32, &f32)| (a - b).abs();
            let pairs = got.as_flattened().iter().zip(want.as_flattened());
            let max_abs = pairs.map(diff).fold(0.0, f32::max);
            eprintln!(
                "TC-INT-PIPE-001 HQ {name} pha ({dy}, {dx}): mean {:.4} p95 {:.4} p99 {:.4} max {:.4}, |Δ| max {max_abs:.2e}",
                s.mean, s.p95, s.p99, s.max
            );
            assert!(
                s.mean <= 0.3 && s.p95 <= 0.5 && s.p99 <= 1.0,
                "{name}: {s:?}"
            );
        }
    }
}

// TC-UNIT-DEMOS-003 (HQ GPU, AC-P03-07): ảnh 61MP (9504×6336), vùng ở góc trên-trái và dưới-phải:
// ghép tile 768² và 1024² + halo 16 bit-identical với một tile duy nhất (ΔE00 = 0).
#[test]
fn hq_tile_core_bit_identical_61mp() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hq_tile_core_bit_identical_61mp: không có adapter wgpu");
        return;
    };
    let gpu = (&device, &queue);
    let (width, height) = (9504u32, 6336u32);
    // Nhiễu trắng: mọi pixel trong bán kính phụ thuộc đều có thể đổi đầu ra.
    let mosaic: Vec<u16> = (0..width * height)
        .map(|i| {
            let h = i.wrapping_mul(0x9E37_79B1);
            let h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA77);
            1024 + ((h ^ (h >> 13)) % 15360) as u16
        })
        .collect();
    let raw = RawMosaic {
        mosaic: &mosaic,
        width,
        height,
        cfa: &RGGB,
        black_per_cfa: &BLACK[..4],
        white: WHITE,
        wb_ref: WB,
    };
    let (w, h) = (1300, 1100);
    for (x, y) in [(0, 0), (width - w, height - h)] {
        let roi = Roi { x, y, w, h };
        let whole = gpu_hq(gpu, &raw, roi, (0, HALO_HQ));
        assert!(whole.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
        let diff = |tile, halo| {
            let tiled = gpu_hq(gpu, &raw, roi, (tile, halo));
            let pairs = bits(&whole).chunks(3).zip(bits(&tiled).chunks(3));
            pairs.filter(|(a, b)| a != b).count()
        };
        for tile in [768, 1024] {
            assert_eq!(
                diff(tile, HALO_HQ),
                0,
                "roi ({x}, {y}) tile {tile}: px lệch"
            );
        }
        // Đối chứng: bán kính phụ thuộc là 10 px nên halo 9 phải lộ seam.
        assert!(
            diff(768, 9) > 0,
            "roi ({x}, {y}): test không bắt được halo thiếu"
        );
    }
}

// TC-INT-PIPE-019, TC-INT-PIPE-012 (HQ GPU, AC-P03-06): toàn 0, toàn bão hoà, checkerboard và sọc
// 1 px cực đại → 0 NaN/Inf, không âm; hai lần chạy cùng adapter bit-identical.
#[test]
fn hq_gpu_extremes_finite_and_deterministic() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hq_gpu_extremes_finite_and_deterministic: không có adapter wgpu");
        return;
    };
    let n = 64u32;
    let image = |on: fn(u32, u32) -> bool| -> Vec<u16> {
        let px = |i| if on(i % n, i / n) { u16::MAX } else { 0 };
        (0..n * n).map(px).collect()
    };
    for mosaic in [
        image(|_, _| false),
        image(|_, _| true),
        image(|x, y| (x + y) % 2 == 0),
        image(|x, y| (x + y) % 2 == 1),
        image(|x, _| x % 2 == 0),
        // Sọc chéo thưa: median chênh màu cho R/B âm trước khi kẹp.
        image(|x, y| (x + 2 * y) % 5 == 0),
    ] {
        let raw = raw(&mosaic, n, &RGGB);
        let [a, b] = [(); 2].map(|()| gpu_hq((&device, &queue), &raw, full(n), (0, HALO_HQ)));
        assert!(
            a.iter().flatten().all(|v| v.is_finite() && *v >= 0.0),
            "NaN/Inf/âm"
        );
        assert_eq!(bits(&a), bits(&b));
    }
}

// Mọi pass chỉ ghi storage write-only và hợp lệ với `Capabilities::empty()` (chạy cả khi không có GPU).
#[test]
fn hq_wgsl_needs_no_optional_capability() {
    let src = concat!(
        include_str!("../shaders/demosaic/common.wgsl"),
        include_str!("../shaders/demosaic/hq_menon.wgsl"),
    );
    let module = naga::front::wgsl::parse_str(src).expect("parse");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("validate");
    assert_eq!(module.entry_points.len(), 6);
    for (_, ty) in module.types.iter() {
        if let naga::TypeInner::Image {
            class: naga::ImageClass::Storage { access, .. },
            ..
        } = ty.inner
        {
            assert_eq!(access, naga::StorageAccess::STORE);
        }
    }
}

#[test]
fn hq_rejects_bad_input() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP hq_rejects_bad_input: không có adapter wgpu");
        return;
    };
    let mosaic = vec![2000u16; 576];
    let raw_bayer = raw(&mosaic, 24, &RGGB);
    let tile = TilePlan::new(24, 24, full(24), 0, HALO_HQ, &RGGB).tiles[0];
    let good = params(&raw_bayer, &tile);
    let n01 = Normalize::new(&device);
    let tex = n01
        .upload(&device, &queue, &mosaic, (24, 24))
        .expect("upload");
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let m = n01.encode(&device, &mut enc, &tex, &good).expect("n01");
    let hq = Hq::new(&device);
    let mut size = good;
    size.tile_size[0] += 1;
    let xtrans = params(&raw(&mosaic, 24, &XTRANS), &tile);
    // Hai R, không có B: `hq_cpu` cũng từ chối.
    let no_blue = params(&raw(&mosaic, 24, &Cfa::Bayer([[0, 1], [1, 0]])), &tile);
    for p in [size, xtrans, no_blue] {
        assert!(matches!(
            hq.encode(&device, &mut enc, &m, &p, &ALGO),
            Err(DemosaicGpuError::Params)
        ));
    }
    assert!(matches!(
        hq.encode(&device, &mut enc, &m, &good, &[0u32; 4]),
        Err(DemosaicGpuError::Params)
    ));
}
