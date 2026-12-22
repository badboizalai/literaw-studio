//! SPEC-P03 T-P03-11: Markesteijn-1 WGSL (`demosaic/markesteijn.wgsl` + `falsecolor.wgsl`)
//! khớp CPU `markesteijn1_cpu`.
//! shortcut: G2 (RAF thật) chưa có trong testdata → parity chạy trên SYN-CHART; thêm G2 khi có.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

mod demosaic_util;

use demosaic_util::{XTRANS, gpu, params, readback};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::nodes::demosaic::AlgoParams;
use literaw_core::nodes::demosaic::markesteijn::{HALO_M1, markesteijn1_cpu, xtrans_tables};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan};
use literaw_gpu::nodes::demosaic::{DemosaicGpuError, Markesteijn, Normalize};

const BLACK: [f32; 36] = [1024.0; 36];
const WHITE: f32 = 16383.0;
const WB: [f32; 3] = [1.9, 1.0, 1.6];
/// Hằng số contract `demosaic_uniforms.wgsl`, M1.
const ALGO: AlgoParams = AlgoParams {
    eps: 1e-5,
    clip_frac: 0.995,
    green_clamp: 0.25,
    decide_tau: 0.1,
    homog_k: 8.0,
    select_frac: 0.875,
    n_dirs: 4,
    pass_index: 0,
};

fn raw<'a>(mosaic: &'a [u16], n: u32, cfa: &'a Cfa) -> RawMosaic<'a> {
    RawMosaic {
        mosaic,
        width: n,
        height: n,
        cfa,
        black_per_cfa: &BLACK,
        white: WHITE,
        wb_ref: WB,
    }
}

/// Re-mosaic ảnh RGB (đã cân bằng trắng) thành mức cảm biến u16.
fn to_mosaic(rgb: &[[f32; 3]], n: u32, cfa: &Cfa) -> Vec<u16> {
    (0..n * n)
        .map(|i| {
            let c = usize::from(cfa.color_at(i / n, i % n));
            (rgb[i as usize][c] / WB[c] * (WHITE - BLACK[0]) + BLACK[0]).round() as u16
        })
        .collect()
}

fn full(n: u32) -> Roi {
    Roi {
        x: 0,
        y: 0,
        w: n,
        h: n,
    }
}

fn cpu_m1(raw: &RawMosaic<'_>) -> Vec<[f32; 3]> {
    let data = normalize_cpu(raw, full(raw.width)).expect("n01 cpu");
    markesteijn1_cpu(&NormMosaic {
        data: &data,
        width: raw.width,
        height: raw.height,
        cfa: raw.cfa,
        wb_ref: raw.wb_ref,
    })
    .expect("m1 cpu")
}

/// N01 + M1 trên GPU, cả ảnh trong một tile có halo; trả vùng lõi.
fn gpu_m1(device: &wgpu::Device, queue: &wgpu::Queue, raw: &RawMosaic<'_>) -> Vec<[f32; 3]> {
    let Cfa::XTrans(cfa) = raw.cfa else {
        panic!("cần X-Trans");
    };
    let (n01, mk) = (Normalize::new(device), Markesteijn::new(device));
    let table = xtrans_tables(cfa, 1).expect("tables");
    let (py, px) = table.halfsize_phase;
    let tables = mk
        .upload_tables(device, [table.n_dirs, py.into(), px.into(), 0], &table.taps)
        .expect("upload tables");
    let n = raw.width;
    let mosaic = n01
        .upload(device, queue, raw.mosaic, (n, n))
        .expect("upload");
    let tile = TilePlan::new(n, n, full(n), 0, HALO_M1, raw.cfa).tiles[0];
    let p = params(raw, &tile);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let norm = n01.encode(device, &mut enc, &mosaic, &p).expect("n01");
    let rgb = mk
        .encode_m1(device, &mut enc, &norm, &p, &ALGO, &tables)
        .expect("m1");
    queue.submit([enc.finish()]);
    let px = readback(device, queue, &rgb);
    (0..n * n)
        .map(|i| {
            let (x, y) = (i % n + HALO_M1, i / n + HALO_M1);
            let at = ((y * rgb.width() + x) * 4) as usize;
            [px[at], px[at + 1], px[at + 2]]
        })
        .collect()
}

/// Chart màu hoá (chroma theo vị trí) để parity không chỉ đo trên ảnh xám.
fn tint(mut img: Vec<[f32; 3]>, n: u32) -> Vec<[f32; 3]> {
    for (i, p) in img.iter_mut().enumerate() {
        let x = (i as u32 % n) as f32 / n as f32;
        let y = (i as u32 / n) as f32 / n as f32;
        *p = [p[0] * (0.4 + 0.6 * x), p[1] * 0.8, p[2] * (1.0 - 0.7 * y)];
    }
    img
}

// TC-INT-PIPE-002 (M1, AC-P03-05): GPU vs CPU qua MT-1, X-Trans pha 0/3:
// mean ≤ 0.5, p95 ≤ 0.5, p99 ≤ 1.5 — không loại mask cạnh, không nới adapter (chặt hơn spec).
#[test]
fn m1_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m1_gpu_matches_cpu: không có adapter wgpu");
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
        for phase in [0, 3] {
            // Dịch (0, 3) đổi chỗ R/B; dịch (3, 3) cho lại đúng pattern cũ.
            let cfa = XTRANS.shifted(0, phase);
            let mosaic = to_mosaic(rgb, n, &cfa);
            let raw = raw(&mosaic, n, &cfa);
            let lab = |v: Vec<[f32; 3]>| v.into_iter().map(|p| mt.mt1(p)).collect::<Vec<_>>();
            let s = image_stats(
                &lab(gpu_m1(&device, &queue, &raw)),
                &lab(cpu_m1(&raw)),
                None,
            );
            eprintln!(
                "TC-INT-PIPE-002 M1 {name} pha {phase}: mean {:.4} p95 {:.4} p99 {:.4} max {:.4}",
                s.mean, s.p95, s.p99, s.max
            );
            assert!(
                s.mean <= 0.5 && s.p95 <= 0.5 && s.p99 <= 1.5,
                "{name}: {s:?}"
            );
        }
    }
}

// TC-INT-PIPE-019 (M1 GPU, AC-P03-06): toàn 0, toàn bão hoà, checkerboard 1 px cực đại → 0 NaN/Inf;
// hai lần chạy cùng adapter bit-identical.
#[test]
fn m1_gpu_extremes_finite_and_deterministic() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m1_gpu_extremes_finite_and_deterministic: không có adapter wgpu");
        return;
    };
    let n = 64u32;
    let checker = |i: u32| {
        if (i % n + i / n).is_multiple_of(2) {
            0
        } else {
            u16::MAX
        }
    };
    for mosaic in [
        vec![0; (n * n) as usize],
        vec![u16::MAX; (n * n) as usize],
        (0..n * n).map(checker).collect(),
    ] {
        let raw = raw(&mosaic, n, &XTRANS);
        let a = gpu_m1(&device, &queue, &raw);
        assert!(a.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
        let b = gpu_m1(&device, &queue, &raw);
        assert_eq!(
            bytemuck::cast_slice::<_, u32>(&a),
            bytemuck::cast_slice::<_, u32>(&b)
        );
    }
}

// Mọi pass chỉ ghi storage write-only và hợp lệ với `Capabilities::empty()`, tức không cần
// adapter hỗ trợ `rgba16float` read_write (chạy cả khi không có GPU).
#[test]
fn mk_wgsl_needs_no_optional_capability() {
    let src = concat!(
        include_str!("../shaders/demosaic/common.wgsl"),
        include_str!("../shaders/demosaic/markesteijn.wgsl"),
    );
    let module = naga::front::wgsl::parse_str(src).expect("parse");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("validate");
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
fn m1_rejects_bad_input() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m1_rejects_bad_input: không có adapter wgpu");
        return;
    };
    let mk = Markesteijn::new(&device);
    assert!(matches!(
        mk.upload_tables(&device, [4, 0, 0, 0], &[[0u32; 4]; 3]),
        Err(DemosaicGpuError::Tables)
    ));
    let mosaic = vec![2000u16; 576];
    let raw = raw(&mosaic, 24, &XTRANS);
    let tile = TilePlan::new(24, 24, full(24), 0, HALO_M1, &XTRANS).tiles[0];
    let good = params(&raw, &tile);
    let n01 = Normalize::new(&device);
    let tex = n01
        .upload(&device, &queue, &mosaic, (24, 24))
        .expect("upload");
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let m = n01.encode(&device, &mut enc, &tex, &good).expect("n01");
    let Cfa::XTrans(cfa) = &XTRANS else {
        panic!("XTRANS");
    };
    let t = xtrans_tables(cfa, 1).expect("tables");
    let tables = mk
        .upload_tables(&device, [4, 0, 0, 0], &t.taps)
        .expect("upload tables");
    let (mut bayer, mut size, mut m3) = (good, good, ALGO);
    bayer.cfa_period = 2;
    size.tile_size[0] += 1;
    m3.n_dirs = 8;
    for (p, a) in [(bayer, ALGO), (size, ALGO), (good, m3)] {
        assert!(matches!(
            mk.encode_m1(&device, &mut enc, &m, &p, &a, &tables),
            Err(DemosaicGpuError::Params)
        ));
    }
}
