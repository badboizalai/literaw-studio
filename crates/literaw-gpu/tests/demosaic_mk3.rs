//! SPEC-P03 T-P03-13/-14: Markesteijn-3 WGSL khớp CPU `markesteijn3_cpu` — parity trung gian của
//! 8 giả thuyết (max abs ≤ 1e-4), parity ảnh ra qua MT-1, tile lõi bit-identical.
//! Harness tự dựng pass M3 từ WGSL làm mốc; `Markesteijn::encode_m3` (T-P03-09b) phải khớp nó.
//! shortcut: G2 và RAF 40MP thật chưa có trong testdata → chạy trên SYN-CHART / mosaic tổng hợp
//! 7728×5152; thêm RAW thật khi có.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

mod demosaic_util;

use demosaic_util::{
    ALGO, BLACK, WB, WHITE, XTRANS, full, gpu, params, raw, readback, tint, to_mosaic,
};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::nodes::demosaic::AlgoParams;
use literaw_core::nodes::demosaic::markesteijn::{
    DIRS, HALO_M3, MAX_DIRS, XtransTables, markesteijn3_cpu, xtrans_tables,
};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan, TileRect};
use literaw_gpu::nodes::demosaic::{Markesteijn, Normalize};
use wgpu::util::DeviceExt;

const MAX_ABS: f32 = 1e-4;
const M3: AlgoParams = AlgoParams { n_dirs: 8, ..ALGO };
const MK_WGSL: &str = concat!(
    include_str!("../shaders/demosaic/common.wgsl"),
    include_str!("../shaders/demosaic/markesteijn.wgsl"),
);
const FC_WGSL: &str = concat!(
    include_str!("../shaders/demosaic/common.wgsl"),
    include_str!("../shaders/demosaic/falsecolor.wgsl"),
);
/// Số hướng mỗi lô ở bước green, để giảm VRAM tạm/tile 512² (ngân sách spec §5).
const BATCH: u32 = 2;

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

/// Pipeline M3 dựng thẳng từ WGSL; các bước green/RB có một bản cho mỗi lô hướng.
struct Mk3 {
    n01: Normalize,
    green_dirs: Vec<wgpu::ComputePipeline>,
    green_refine: Vec<wgpu::ComputePipeline>,
    rb_dirs: Vec<wgpu::ComputePipeline>,
    deriv: wgpu::ComputePipeline,
    homog: wgpu::ComputePipeline,
    select: wgpu::ComputePipeline,
    median: wgpu::ComputePipeline,
    batch: u32,
    dirs_format: wgpu::TextureFormat,
}

/// Green sau lượt 1, 2, 3 (của lô cuối), RGB 8 hướng và ảnh ra, đều gồm halo.
struct Mk3Out {
    green: [wgpu::Texture; 3],
    dirs: wgpu::Texture,
    out: wgpu::Texture,
}

impl Mk3 {
    /// Như sản phẩm: `dirs` là `rgba16float`, bước green chạy theo lô `batch` hướng.
    fn new(device: &wgpu::Device, batch: u32) -> Self {
        Self::with_dirs(device, batch, wgpu::TextureFormat::Rgba16Float)
    }

    fn with_dirs(device: &wgpu::Device, batch: u32, dirs_format: wgpu::TextureFormat) -> Self {
        let module = |src: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(src.into()),
            })
        };
        let mk = module(match dirs_format {
            wgpu::TextureFormat::Rgba32Float => MK_WGSL.replace("rgba16float", "rgba32float"),
            _ => MK_WGSL.to_owned(),
        });
        let pipeline = |module: &wgpu::ShaderModule, entry: &str, constants: &[(&str, f64)]| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants,
                    ..Default::default()
                },
                cache: None,
            })
        };
        let batches = |entry: &str| {
            (0..M3.n_dirs)
                .step_by(batch as usize)
                .map(|d0| pipeline(&mk, entry, &[("dir_base", f64::from(d0))]))
                .collect()
        };
        Self {
            n01: Normalize::new(device),
            green_dirs: batches("mk_green_dirs"),
            green_refine: batches("mk_green_refine"),
            rb_dirs: batches("mk_rb_dirs"),
            deriv: pipeline(&mk, "mk_deriv", &[]),
            homog: pipeline(&mk, "mk_homog", &[]),
            select: pipeline(&mk, "mk_select", &[]),
            median: pipeline(&module(FC_WGSL.to_owned()), "median_chroma", &[]),
            batch,
            dirs_format,
        }
    }

    /// N01 + M3 cho một tile.
    fn run(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        raw: &RawMosaic<'_>,
        mosaic: &wgpu::Texture,
        tables: &wgpu::Buffer,
        tile: &TileRect,
    ) -> Mk3Out {
        use wgpu::TextureFormat as F;
        let p = params(raw, tile);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let norm = self.n01.encode(device, &mut enc, mosaic, &p).expect("n01");
        let tex = |format, layers| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    depth_or_array_layers: layers,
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
        let green = [(); 3].map(|()| tex(F::R32Float, self.batch));
        let dirs = tex(self.dirs_format, M3.n_dirs);
        let (flags, homog) = (tex(F::R32Uint, 1), tex(F::R32Uint, 1));
        let (rgb, out) = (tex(F::Rgba32Float, 1), tex(F::Rgba32Float, 1));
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
        let mut run = |pipeline: &wgpu::ComputePipeline,
                       wg: u32,
                       buffers: &[(u32, &wgpu::Buffer)],
                       tex: &[(u32, &wgpu::Texture)]| {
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
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(norm.width().div_ceil(wg), norm.height().div_ceil(wg), 1);
        };
        let [g1, g2, g3] = &green;
        let all = [(0, &u), (1, &a), (3, tables)];
        for ((first, refine), rb) in self
            .green_dirs
            .iter()
            .zip(&self.green_refine)
            .zip(&self.rb_dirs)
        {
            run(first, 16, &all, &[(2, &norm), (4, g1)]);
            run(refine, 16, &all, &[(2, &norm), (4, g1), (9, g2)]);
            run(refine, 16, &all, &[(2, &norm), (4, g2), (9, g3)]);
            run(rb, 16, &all[..2], &[(2, &norm), (4, g3), (5, &dirs)]);
        }
        run(&self.deriv, 16, &all[..2], &[(5, &dirs), (6, &flags)]);
        run(&self.homog, 16, &all[..1], &[(6, &flags), (7, &homog)]);
        run(
            &self.select,
            16,
            &all[..2],
            &[(5, &dirs), (7, &homog), (8, &rgb)],
        );
        run(&self.median, 8, &all[..1], &[(2, &rgb), (3, &out)]);
        queue.submit([enc.finish()]);
        Mk3Out { green, dirs, out }
    }

    /// M3 trên `roi`, chia tile `tile` px (0 = một tile), ghép vùng lõi.
    fn render(
        &self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        raw: &RawMosaic<'_>,
        roi: Roi,
        tile: u32,
    ) -> Vec<[f32; 3]> {
        let (device, queue) = gpu;
        let Cfa::XTrans(cfa) = raw.cfa else {
            panic!("cần X-Trans");
        };
        let tables = upload_tables(device, &xtrans_tables(cfa, 3).expect("tables"));
        let mosaic = self
            .n01
            .upload(device, queue, raw.mosaic, (raw.width, raw.height))
            .expect("upload");
        let mut image = vec![[f32::NAN; 3]; (roi.w * roi.h) as usize];
        for t in &TilePlan::new(raw.width, raw.height, roi, tile, HALO_M3, raw.cfa).tiles {
            let out = self.run(gpu, raw, &mosaic, &tables, t).out;
            let px = readback(device, queue, &out);
            for (y, x) in (0..t.core.h).flat_map(|y| (0..t.core.w).map(move |x| (y, x))) {
                let at = (((y + HALO_M3) * out.width() + x + HALO_M3) * 4) as usize;
                let to = (t.core.y - roi.y + y) * roi.w + t.core.x - roi.x + x;
                image[to as usize] = [px[at], px[at + 1], px[at + 2]];
            }
        }
        image
    }
}

fn upload_tables(device: &wgpu::Device, t: &XtransTables) -> wgpu::Buffer {
    let (py, px) = t.halfsize_phase;
    Markesteijn::new(device)
        .upload_tables(device, [t.n_dirs, py.into(), px.into(), 0], &t.taps)
        .expect("upload tables")
}

fn cpu_m3(raw: &RawMosaic<'_>) -> Vec<[f32; 3]> {
    let data = normalize_cpu(raw, full(raw.width)).expect("n01 cpu");
    markesteijn3_cpu(&NormMosaic {
        data: &data,
        width: raw.width,
        height: raw.height,
        cfa: raw.cfa,
        wb_ref: raw.wb_ref,
    })
    .expect("m3 cpu")
}

fn bits(image: &[[f32; 3]]) -> &[u32] {
    bytemuck::cast_slice(image)
}

// TC-INT-PIPE-002 (M3, AC-P03-05): GPU vs CPU qua MT-1, X-Trans pha 0/3:
// mean ≤ 0.5, p95 ≤ 0.5, p99 ≤ 1.5 — không loại mask cạnh, không nới adapter (chặt hơn spec).
#[test]
fn m3_gpu_matches_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let (mt, mk) = (Mt0::new().expect("Mt0"), Mk3::new(&device, BATCH));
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
    let cases: Vec<_> = charts
        .iter()
        .flat_map(|(name, rgb)| [0, 3].map(|phase| (name, phase, rgb)))
        .map(|(name, phase, rgb)| {
            let cfa = XTRANS.shifted(0, phase);
            let mosaic = to_mosaic(rgb, n, &cfa);
            (name, phase, cfa, mosaic)
        })
        .collect();
    // CPU ref đơn luồng: mỗi ca một luồng.
    let cpu: Vec<_> = std::thread::scope(|s| {
        let jobs: Vec<_> = cases
            .iter()
            .map(|(_, _, cfa, mosaic)| s.spawn(move || cpu_m3(&raw(mosaic, n, cfa))))
            .collect();
        jobs.into_iter().map(|j| j.join().expect("cpu")).collect()
    });
    let lab = |v: &[[f32; 3]]| v.iter().map(|&p| mt.mt1(p)).collect::<Vec<_>>();
    for ((name, phase, cfa, mosaic), want) in cases.iter().zip(&cpu) {
        let got = mk.render((&device, &queue), &raw(mosaic, n, cfa), full(n), 0);
        assert!(got.iter().flatten().all(|v| v.is_finite()), "{name}: NaN");
        let s = image_stats(&lab(&got), &lab(want), None);
        eprintln!(
            "TC-INT-PIPE-002 M3 {name} pha {phase}: mean {:.4} p95 {:.4} p99 {:.4} max {:.4}",
            s.mean, s.p95, s.p99, s.max
        );
        assert!(
            s.mean <= 0.5 && s.p95 <= 0.5 && s.p99 <= 1.5,
            "{name}: {s:?}"
        );
    }
}

// Bước green theo lô 2 hướng cho đúng kết quả của 8 hướng cùng lúc.
#[test]
fn m3_direction_batches_are_bit_identical() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_direction_batches_are_bit_identical: không có adapter wgpu");
        return;
    };
    let n = 96u32;
    let star = tint(golden_gen::charts::siemens_star(n as usize, 16), n);
    let mosaic = to_mosaic(&star, n, &XTRANS);
    let raw = raw(&mosaic, n, &XTRANS);
    let [batched, whole] = [BATCH, M3.n_dirs]
        .map(|batch| Mk3::new(&device, batch).render((&device, &queue), &raw, full(n), 0));
    assert_eq!(bits(&batched), bits(&whole));
}

// TC-INT-PIPE-002 (M3, T-P03-09b): nhánh sản phẩm `Markesteijn::encode_m3` bit-identical với chuỗi
// pass dựng từ WGSL của harness trên cùng một tile X-Trans pha 0 (lô 2 hướng).
#[test]
fn m3_product_path_bit_identical_to_harness() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_product_path_bit_identical_to_harness: không có adapter wgpu");
        return;
    };
    let n = 96u32;
    let star = tint(golden_gen::charts::siemens_star(n as usize, 16), n);
    let mosaic = to_mosaic(&star, n, &XTRANS);
    let raw = raw(&mosaic, n, &XTRANS);
    let Cfa::XTrans(cfa) = raw.cfa else {
        panic!("cần X-Trans");
    };
    let mk = Mk3::new(&device, BATCH);
    let tables = upload_tables(&device, &xtrans_tables(cfa, 3).expect("tables"));
    let src = mk
        .n01
        .upload(&device, &queue, raw.mosaic, (raw.width, raw.height))
        .expect("upload");
    let tile = &TilePlan::new(raw.width, raw.height, full(n), 0, HALO_M3, raw.cfa).tiles[0];
    let want = mk.run((&device, &queue), &raw, &src, &tables, tile).out;

    let p = params(&raw, tile);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let norm = mk.n01.encode(&device, &mut enc, &src, &p).expect("n01");
    let got = Markesteijn::new(&device)
        .encode_m3(&device, &mut enc, &norm, &p, &M3, &tables)
        .expect("encode_m3");
    queue.submit([enc.finish()]);
    let (got, want) = (
        readback(&device, &queue, &got),
        readback(&device, &queue, &want),
    );
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&got), bits(&want));
}

// TC-UNIT-DEMOS-003 (M3 GPU), TC-INT-PIPE-009 (AC-P03-07): ảnh 40MP (7728×5152), vùng ở góc
// trên-trái và dưới-phải: ghép tile 512² + halo 24 bit-identical với một tile duy nhất (ΔE00 = 0).
#[test]
fn m3_tile_core_bit_identical_40mp() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_tile_core_bit_identical_40mp: không có adapter wgpu");
        return;
    };
    let mk = Mk3::new(&device, BATCH);
    let (width, height) = (7728u32, 5152u32);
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
        cfa: &XTRANS,
        black_per_cfa: &BLACK,
        white: WHITE,
        wb_ref: WB,
    };
    let (w, h) = (700, 600);
    for (x, y) in [(0, 0), (width - w, height - h)] {
        let roi = Roi { x, y, w, h };
        let whole = mk.render((&device, &queue), &raw, roi, 0);
        let tiled = mk.render((&device, &queue), &raw, roi, 512);
        assert!(whole.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
        let pairs = whole.iter().zip(&tiled);
        let diff = pairs
            .filter(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits))
            .count();
        assert_eq!(diff, 0, "roi ({x}, {y}): số px lệch");
    }
}

// TC-INT-PIPE-019 (M3 GPU, AC-P03-06): toàn 0, toàn bão hoà, checkerboard 1 px cực đại → 0 NaN/Inf;
// hai lần chạy cùng adapter bit-identical.
#[test]
fn m3_gpu_extremes_finite_and_deterministic() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_gpu_extremes_finite_and_deterministic: không có adapter wgpu");
        return;
    };
    let (mk, n) = (Mk3::new(&device, BATCH), 64u32);
    let checker = |i: u32| u16::MAX * ((i % n + i / n) % 2) as u16;
    for mosaic in [
        vec![0; (n * n) as usize],
        vec![u16::MAX; (n * n) as usize],
        (0..n * n).map(checker).collect(),
    ] {
        let raw = raw(&mosaic, n, &XTRANS);
        let [a, b] = [(); 2].map(|()| mk.render((&device, &queue), &raw, full(n), 0));
        assert!(a.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
        assert_eq!(bits(&a), bits(&b));
    }
}

// TC-INT-PIPE-002 (M3, parity trung gian — T-P03-13): 8 giả thuyết GPU vs CPU trên SYN-CHART 256²,
// sau từng lượt green và RGB cuối, mọi pixel lõi, max abs ≤ 1e-4.
#[test]
fn m3_hypotheses_match_cpu() {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP m3_hypotheses_match_cpu: không có adapter wgpu");
        return;
    };
    // `dirs` lưu rgba16float: riêng làm tròn f16 đã tới 2.4e-4 ở [0.5, 1), nên đo phép tính của
    // kernel bằng chính mã đó với đích ghi f32.
    let mk = Mk3::with_dirs(&device, M3.n_dirs, wgpu::TextureFormat::Rgba32Float);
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

        let tex = mk
            .n01
            .upload(&device, &queue, &mosaic, (n, n))
            .expect("upload");
        let tile = TilePlan::new(n, n, full(n), 0, HALO_M3, &cfa).tiles[0];
        let tables = upload_tables(&device, &t);
        let hyp = mk.run((&device, &queue), &raw, &tex, &tables, &tile);
        let green = hyp.green.map(|g| readback(&device, &queue, &g));
        let dirs = readback(&device, &queue, &hyp.dirs);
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

// TC-INT-PIPE-002 (M3, DX12 FXC): pipeline `Markesteijn` (gồm `mk_green_refine`) biên dịch và
// chạy thành công trên DX12 khi dùng FXC (không cần `dxcompiler.dll` trên PATH).
#[test]
fn m3_compiles_and_runs_on_dx12_fxc() {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    let instance = wgpu::Instance::new(desc);
    let Ok(adapter) =
        demosaic_util::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("SKIP m3_compiles_and_runs_on_dx12_fxc: không có adapter DX12");
        return;
    };
    let (device, queue) =
        demosaic_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .expect("dx12 fxc device");
    let n = 64u32;
    let star = tint(golden_gen::charts::siemens_star(n as usize, 16), n);
    let mosaic = to_mosaic(&star, n, &XTRANS);
    let raw = raw(&mosaic, n, &XTRANS);
    let Cfa::XTrans(cfa) = raw.cfa else {
        panic!("cần X-Trans");
    };
    let n01 = Normalize::new(&device);
    let mk = Markesteijn::new(&device);
    let t = xtrans_tables(cfa, 3).expect("tables");
    let (py, px) = t.halfsize_phase;
    let tables = mk
        .upload_tables(&device, [t.n_dirs, py.into(), px.into(), 0], &t.taps)
        .expect("upload tables");
    let src = n01
        .upload(&device, &queue, raw.mosaic, (n, n))
        .expect("upload");
    let tile = &TilePlan::new(n, n, full(n), 0, HALO_M3, raw.cfa).tiles[0];
    let p = params(&raw, tile);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let norm = n01.encode(&device, &mut enc, &src, &p).expect("n01");
    let got = mk
        .encode_m3(&device, &mut enc, &norm, &p, &M3, &tables)
        .expect("encode_m3");
    queue.submit([enc.finish()]);
    let px = readback(&device, &queue, &got);
    assert!(px.iter().all(|v| v.is_finite()), "NaN/Inf on DX12 FXC");
}
