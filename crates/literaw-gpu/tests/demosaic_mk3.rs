//! SPEC-P03 T-P03-13: Markesteijn-3 WGSL phần 1 (`mk_green_dirs`, `mk_green_refine` ×2, `mk_rb_dirs`)
//! — parity trung gian của buffer giả thuyết 8 hướng với CPU (max abs ≤ 1e-4).
//! `Markesteijn` chưa có đường M3 (đạo hàm/chọn hướng là T-P03-14) nên test tự dựng pass từ WGSL.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

mod demosaic_util;

use demosaic_util::{ALGO, XTRANS, full, gpu, params, raw, readback, tint, to_mosaic};
use literaw_core::nodes::demosaic::AlgoParams;
use literaw_core::nodes::demosaic::markesteijn::{
    DIRS, HALO_M3, MAX_DIRS, XtransTables, markesteijn3_cpu, xtrans_tables,
};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::TilePlan;
use literaw_gpu::nodes::demosaic::{Markesteijn, Normalize};
use wgpu::util::DeviceExt;

const MAX_ABS: f32 = 1e-4;
const M3: AlgoParams = AlgoParams { n_dirs: 8, ..ALGO };
const MK_WGSL: &str = concat!(
    include_str!("../shaders/demosaic/common.wgsl"),
    include_str!("../shaders/demosaic/markesteijn.wgsl"),
);

/// Giả thuyết của một hướng trên vùng lõi: green sau lượt 1, 2, 3 và RGB cuối.
struct Hypothesis {
    green: [Vec<f32>; 3],
    rgb: Vec<[f32; 3]>,
}

/// Bước 1–4 plan §3.4 cho hướng `dir`. literaw-core không lộ buffer trung gian nên viết lại ở đây;
/// `assert_matches_core` neo kết quả vào `markesteijn3_cpu`.
fn reference(m: &NormMosaic<'_>, t: &XtransTables, dir: usize) -> Hypothesis {
    let pad = HALO_M3 as i32;
    let (n, pn) = (m.width as i32, m.width as i32 + 2 * pad);
    let idx = |x: i32, y: i32| (y.clamp(0, pn - 1) * pn + x.clamp(0, pn - 1)) as usize;
    let color = |x: i32, y: i32| {
        usize::from(m.cfa.color_at(
            (y - pad).rem_euclid(6) as u32,
            (x - pad).rem_euclid(6) as u32,
        ))
    };
    let taps = |x: i32, y: i32, d: usize| {
        t.dir_taps(
            (y - pad).rem_euclid(6) as usize,
            (x - pad).rem_euclid(6) as usize,
            d,
        )
    };
    let coords = || (0..pn * pn).map(|i| (i % pn, i / pn));
    let mos: Vec<f32> = coords().map(|(x, y)| m.sample(x - pad, y - pad)).collect();
    let clamp_green = |x: i32, y: i32, g: f32| {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for (ox, oy) in (0..9).map(|i| (i % 3 - 1, i / 3 - 1)) {
            if (ox, oy) != (0, 0) && color(x + ox, y + oy) == 1 {
                let v = mos[idx(x + ox, y + oy)];
                (lo, hi) = (lo.min(v), hi.max(v));
            }
        }
        g.clamp(lo, hi)
    };
    let (ux, uy) = DIRS[dir % DIRS.len()];
    let rb = |green: &[f32]| -> Vec<[f32; 3]> {
        coords()
            .map(|(x, y)| {
                let (i, c) = (idx(x, y), color(x, y));
                let (mut sum, mut wsum) = ([0.0f32; 3], [0.0f32; 3]);
                for (ox, oy) in (0..25).map(|k| (k % 5 - 2, k / 5 - 2)) {
                    let cq = color(x + ox, y + oy);
                    if cq == 1 || cq == c {
                        continue;
                    }
                    let along = (ox * ux + oy * uy).pow(2) as f32 / (ux * ux + uy * uy) as f32;
                    let w = 1.0 / (along + 4.0 * ((ox * ox + oy * oy) as f32 - along));
                    let q = idx(x + ox, y + oy);
                    sum[cq] += w * (mos[q] - green[q]);
                    wsum[cq] += w;
                }
                let mut out: [f32; 3] = std::array::from_fn(|k| green[i] + sum[k] / wsum[k]);
                out[1] = green[i];
                out[c] = mos[i];
                out
            })
            .collect()
    };
    let hypothesis = |f: &dyn Fn(i32, i32) -> f32| -> Vec<f32> {
        coords()
            .map(|(x, y)| match color(x, y) {
                1 => mos[idx(x, y)],
                _ => clamp_green(x, y, f(x, y)),
            })
            .collect()
    };
    let refine = |prev: &[[f32; 3]]| {
        hypothesis(&|x, y| {
            let c = color(x, y);
            let diff = |k: usize| {
                let tap = taps(x, y, dir % DIRS.len())[k];
                let q = idx(x + tap.dx, y + tap.dy);
                tap.w * (mos[q] - prev[q][c])
            };
            mos[idx(x, y)] + (diff(0) + diff(1))
        })
    };
    let g1 = hypothesis(&|x, y| {
        taps(x, y, dir)
            .iter()
            .map(|k| k.w * mos[idx(x + k.dx, y + k.dy)])
            .sum()
    });
    let g2 = refine(&rb(&g1));
    let g3 = refine(&rb(&g2));
    let rgb = rb(&g3);
    let core = |i: i32| idx(i % n + pad, i / n + pad);
    Hypothesis {
        green: [g1, g2, g3].map(|g| (0..n * n).map(|i| g[core(i)]).collect()),
        rgb: (0..n * n).map(|i| rgb[core(i)]).collect(),
    }
}

/// Median §3.5 giữ nguyên green, nên green đầu ra M3 phải là trung bình một tập con 8 giả thuyết.
fn assert_matches_core(m: &NormMosaic<'_>, hyp: &[Hypothesis]) {
    let out = markesteijn3_cpu(m).expect("m3 cpu");
    for (i, px) in out.iter().enumerate() {
        let is_subset_mean = (1u32..256).any(|set| {
            let picked = (0..MAX_DIRS).filter(|d| set >> d & 1 == 1);
            let sum: f32 = picked.map(|d| hyp[d].rgb[i][1]).sum();
            (sum / set.count_ones() as f32 - px[1]).abs() <= 2e-6
        });
        assert!(is_subset_mean, "px {i}: green lệch markesteijn3_cpu");
    }
}

/// N01 + 8 giả thuyết M3 trên GPU: green sau lượt 1, 2, 3 (1 kênh) và RGB cuối (4 kênh), theo layer.
fn gpu_hypotheses(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    raw: &RawMosaic<'_>,
    t: &XtransTables,
) -> ([Vec<f32>; 3], Vec<f32>) {
    let (n, n01) = (raw.width, Normalize::new(device));
    let tables = Markesteijn::new(device)
        .upload_tables(device, [t.n_dirs, 0, 0, 0], &t.taps)
        .expect("upload tables");
    let mosaic = n01
        .upload(device, queue, raw.mosaic, (n, n))
        .expect("upload");
    let tile = TilePlan::new(n, n, full(n), 0, HALO_M3, raw.cfa).tiles[0];
    let p = params(raw, &tile);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let norm = n01.encode(device, &mut enc, &mosaic, &p).expect("n01");

    // `dirs` lưu rgba16float: riêng làm tròn f16 đã tới 2.4e-4 ở [0.5, 1), nên đo phép tính của
    // kernel bằng chính mã đó với đích ghi f32.
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(MK_WGSL.replace("rgba16float", "rgba32float").into()),
    });
    let layers = |format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                depth_or_array_layers: MAX_DIRS as u32,
                ..norm.size()
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let green = [(); 3].map(|()| layers(wgpu::TextureFormat::R32Float));
    let dirs = layers(wgpu::TextureFormat::Rgba32Float);
    let uniform = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::UNIFORM,
        })
    };
    let (u, a) = (
        uniform(bytemuck::bytes_of(&p)),
        uniform(bytemuck::bytes_of(&M3)),
    );
    let mut run = |entry: &str, buffers: &[(u32, &wgpu::Buffer)], tex: &[(u32, &wgpu::Texture)]| {
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let views: Vec<_> = tex
            .iter()
            .map(|(b, t)| (*b, t.create_view(&wgpu::TextureViewDescriptor::default())))
            .collect();
        let entries: Vec<_> = buffers
            .iter()
            .map(|(b, buf)| (*b, buf.as_entire_binding()))
            .chain(
                views
                    .iter()
                    .map(|(b, v)| (*b, wgpu::BindingResource::TextureView(v))),
            )
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(entry),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(norm.width().div_ceil(16), norm.height().div_ceil(16), 1);
    };
    let [g1, g2, g3] = &green;
    let all = [(0, &u), (1, &a), (3, &tables)];
    run("mk_green_dirs", &all, &[(2, &norm), (4, g1)]);
    run("mk_green_refine", &all, &[(2, &norm), (4, g1), (9, g2)]);
    run("mk_green_refine", &all, &[(2, &norm), (4, g2), (9, g3)]);
    run("mk_rb_dirs", &all[..2], &[(2, &norm), (4, g3), (5, &dirs)]);
    queue.submit([enc.finish()]);
    (
        green.map(|g| readback(device, queue, &g)),
        readback(device, queue, &dirs),
    )
}

// TC-INT-PIPE-002 (M3, parity trung gian — T-P03-13): 8 giả thuyết GPU vs CPU trên SYN-CHART 256²,
// sau từng lượt green và RGB cuối, mọi pixel lõi, max abs ≤ 1e-4.
#[test]
fn m3_hypotheses_match_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_hypotheses_match_cpu: không có adapter wgpu");
        return;
    };
    let n = 256u32;
    let size = n as usize;
    let mut noise = golden_gen::charts::flat_gray(size, 0.18);
    golden_gen::charts::add_noise(&mut noise, 3200, 7);
    let charts = [
        (
            "siemens_star_tint",
            0,
            tint(golden_gen::charts::siemens_star(size, 16), n),
        ),
        ("zone_plate", 3, golden_gen::charts::zone_plate(size)),
        (
            "slanted_edge",
            0,
            golden_gen::charts::slanted_edge(size, 5.0),
        ),
        ("noise_iso3200", 3, noise),
    ];
    for (name, phase, rgb) in &charts {
        let cfa = XTRANS.shifted(0, *phase);
        let Cfa::XTrans(pattern) = &cfa else {
            panic!("cần X-Trans");
        };
        let t = xtrans_tables(pattern, 3).expect("tables");
        let mosaic = to_mosaic(rgb, n, &cfa);
        let raw = raw(&mosaic, n, &cfa);
        let data = normalize_cpu(&raw, full(n)).expect("n01 cpu");
        let m = NormMosaic {
            data: &data,
            width: n,
            height: n,
            cfa: &cfa,
            wb_ref: raw.wb_ref,
        };
        let cpu: Vec<Hypothesis> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..MAX_DIRS)
                .map(|d| {
                    s.spawn({
                        let (m, t) = (&m, &t);
                        move || reference(m, t, d)
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().expect("cpu")).collect()
        });
        assert_matches_core(&m, &cpu);

        let (green, dirs) = gpu_hypotheses(&device, &queue, &raw, &t);
        // [lượt 1, lượt 2, lượt 3, RGB cuối]
        let mut worst = [0.0f32; 4];
        let pn = size + 2 * HALO_M3 as usize;
        for (d, want) in cpu.iter().enumerate() {
            for i in 0..size * size {
                let halo = HALO_M3 as usize;
                let at = (d * pn + i / size + halo) * pn + i % size + halo;
                for k in 0..3 {
                    let diffs = [
                        (k, green[k][at] - want.green[k][i]),
                        (3, dirs[at * 4 + k] - want.rgb[i][k]),
                    ];
                    for (slot, diff) in diffs {
                        assert!(diff.is_finite(), "{name} d{d} px {i}: NaN/Inf");
                        worst[slot] = worst[slot].max(diff.abs());
                    }
                }
            }
        }
        eprintln!("TC-INT-PIPE-002 M3 giả thuyết {name} pha {phase}: max abs {worst:?}");
        assert!(worst.iter().all(|&v| v <= MAX_ABS), "{name}: {worst:?}");
    }
}
