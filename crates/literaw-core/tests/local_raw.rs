//! Công cụ dev: đo pipeline trên RAF X-Trans thật nằm ngoài repo, chỉ in số.
//!
//! `LITERAW_LOCAL_RAW=<csv> cargo test --release -p literaw-core --test local_raw -- --ignored --nocapture`
//!
//! CSV có header `path,camera,lens,iso,focal,…`. `LITERAW_LENSFUN_DB=<thư mục xml>` (tùy chọn) thêm DB
//! lens ngoài `resources/lensfun-db/`. Riêng tư: không in đường dẫn, tên tệp, GPS hay ngày chụp; ảnh
//! chỉ được đọc, không ghi ra đâu.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_lines
)]

#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use demosaic_util::{ALGO, gpu, params as uniforms, readback};
use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::drt::DRT_V1;
use literaw_color::measure::{DeStats, Mt0, image_stats};
use literaw_core::nodes::color_base::{ColorBaseParamsGpu, ColorBaseSource, color_base_px};
use literaw_core::nodes::demosaic::markesteijn::{
    HALO_M1, HALO_M3, markesteijn1_cpu, markesteijn3_cpu, xtrans_tables,
};
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_tile_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan};
use literaw_core::nodes::demosaic::{AlgoParams, DemosaicAlgo};
use literaw_core::nodes::denoise::atrous::to_opp;
use literaw_core::nodes::denoise::noise_model::estimate_noise;
use literaw_core::nodes::denoise::{DenoiseResolved, NoiseModel};
use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::optics::ExifLensQuery;
use literaw_core::optics::db::LensDb;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_gpu::nodes::demosaic::{Markesteijn, Normalize};
use literaw_raw::{DecodeLimits, DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

/// Tile M1/M3 của `DemosaicNode`.
const TILE: u32 = 512;
/// Vùng so GPU/CPU: 2 MP như AC-P03-05.
const PARITY: (u32, u32) = (2048, 1024);
/// Vùng so preview/export.
const PREVIEW: (u32, u32) = (1536, 1024);
/// Mảng phẳng `PATCH²`, chừa `MARGIN` (> halo 126 của N04N) mỗi cạnh khi khử nhiễu.
const PATCH: usize = 64;
const MARGIN: usize = 128;
const PATCHES: usize = 8;
/// Mọi phép đo N04N chạy trên ảnh Markesteijn-3.
const M3: Option<DemosaicAlgo> = Some(DemosaicAlgo::Markesteijn3);
const FLAT_MAX: f64 = 0.03;
/// `k_C` = 5·chroma/100: mặc định RAW, mức của AC-P09-03, tối đa.
const CHROMA: [i16; 3] = [25, 50, 100];

type Px = [f32; 3];

struct Entry {
    path: PathBuf,
    lens: String,
    iso: u32,
    focal: f64,
}

/// Lỗi chỉ nêu số dòng: nội dung CSV là dữ liệu riêng.
fn read_csv(path: &Path) -> Vec<Entry> {
    let text = std::fs::read_to_string(path).expect("không đọc được CSV");
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().expect("CSV rỗng");
    let sep = if header.contains('\t') { '\t' } else { ',' };
    let split = |l: &str| -> Vec<String> {
        l.split(sep)
            .map(|f| f.trim().trim_matches('"').to_owned())
            .collect()
    };
    let names = split(header);
    let col = |n: &str| names.iter().position(|h| h == n).expect("thiếu cột");
    let (p, l, i, f) = (col("path"), col("lens"), col("iso"), col("focal"));
    let number = |s: &str| -> Option<f64> {
        let end = s
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(s.len());
        s[..end].parse().ok()
    };
    lines
        .enumerate()
        .map(|(n, line)| {
            let v = split(line);
            assert_eq!(v.len(), names.len(), "dòng {n}: sai số cột");
            Entry {
                path: PathBuf::from(&v[p]),
                lens: v[l].clone(),
                iso: number(&v[i]).unwrap_or_else(|| panic!("dòng {n}: iso")) as u32,
                focal: number(&v[f]).unwrap_or_else(|| panic!("dòng {n}: focal")),
            }
        })
        .collect()
}

struct Image {
    px: Vec<Px>,
    w: usize,
    h: usize,
}

impl Image {
    fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Self {
        let px = (y..y + h)
            .flat_map(|r| &self.px[r * self.w + x..][..w])
            .copied()
            .collect();
        Self { px, w, h }
    }
}

fn centered(raw: &RawMosaic<'_>, (w, h): (u32, u32)) -> Roi {
    Roi {
        x: (raw.width - w) / 2,
        y: (raw.height - h) / 2,
        w,
        h,
    }
}

/// Ghép lõi các tile thành ảnh camera-native (gỡ `wb_ref` như finalize của N04).
fn assemble(raw: &RawMosaic<'_>, roi: Roi, tiles: &[(Roi, Vec<Px>)]) -> Image {
    let (w, h) = (roi.w as usize, roi.h as usize);
    let mut px = vec![[f32::NAN; 3]; w * h];
    for (core, data) in tiles {
        for (y, row) in data.chunks_exact(core.w as usize).enumerate() {
            let at = ((core.y - roi.y) as usize + y) * w + (core.x - roi.x) as usize;
            for (dst, v) in px[at..].iter_mut().zip(row) {
                *dst = std::array::from_fn(|c| v[c] / raw.wb_ref[c]);
            }
        }
    }
    Image { px, w, h }
}

fn plan(raw: &RawMosaic<'_>, roi: Roi, passes: u8) -> (TilePlan, u32) {
    // M1 dùng halo + 1 như `DemosaicNode::run_cpu`.
    let halo = if passes == 1 { HALO_M1 + 1 } else { HALO_M3 };
    let plan = TilePlan::new(raw.width, raw.height, roi, TILE, halo, raw.cfa);
    (plan, halo)
}

/// N01 + M1/M3 trên pool rayon; cùng kernel, tile và halo với `DemosaicNode`. Trả (ảnh, ms).
fn demosaic_cpu(raw: &RawMosaic<'_>, roi: Roi, passes: u8) -> (Image, f64) {
    let (plan, halo) = plan(raw, roi, passes);
    let start = Instant::now();
    let tiles: Vec<_> = plan
        .tiles
        .par_iter()
        .map(|t| {
            let data = normalize_tile_cpu(raw, t).expect("n01 cpu");
            let [w, h] = t.padded_extent();
            let [ox, oy] = t.tile_origin();
            let cfa = raw
                .cfa
                .shifted(oy.rem_euclid(6) as u32, ox.rem_euclid(6) as u32);
            let m = NormMosaic {
                data: &data,
                width: w,
                height: h,
                cfa: &cfa,
                wb_ref: raw.wb_ref,
            };
            let run = if passes == 1 {
                markesteijn1_cpu
            } else {
                markesteijn3_cpu
            };
            let out = Image {
                px: run(&m).expect("markesteijn cpu"),
                w: w as usize,
                h: h as usize,
            };
            let halo = halo as usize;
            let core = out.crop(halo, halo, t.core.w as usize, t.core.h as usize);
            (t.core, core.px)
        })
        .collect();
    let ms = start.elapsed().as_secs_f64() * 1e3;
    (assemble(raw, roi, &tiles), ms)
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    n01: Normalize,
    mk: Markesteijn,
}

impl Gpu {
    fn new() -> Option<Self> {
        let (device, queue) = gpu()?;
        let (n01, mk) = (Normalize::new(&device), Markesteijn::new(&device));
        Some(Self {
            device,
            queue,
            n01,
            mk,
        })
    }

    /// Đường sản phẩm N01 + `encode_m1`/`encode_m3`. ms = encode → submit → xong, không tính
    /// upload và readback.
    fn demosaic(&self, raw: &RawMosaic<'_>, roi: Roi, passes: u8) -> (Image, f64) {
        let device = &self.device;
        let Cfa::XTrans(pattern) = raw.cfa else {
            panic!("cần X-Trans");
        };
        let t = xtrans_tables(pattern, passes).expect("tables");
        let (py, px) = t.halfsize_phase;
        let tables = self
            .mk
            .upload_tables(device, [t.n_dirs, py.into(), px.into(), 0], &t.taps)
            .expect("upload tables");
        let mosaic = self
            .n01
            .upload(device, &self.queue, raw.mosaic, (raw.width, raw.height))
            .expect("upload");
        self.queue.submit([]);
        let wait = || {
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
        };
        wait();
        let algo = AlgoParams {
            n_dirs: t.n_dirs,
            ..ALGO
        };
        let (plan, halo) = plan(raw, roi, passes);
        let start = Instant::now();
        let textures: Vec<_> = plan
            .tiles
            .iter()
            .map(|t| {
                let p = uniforms(raw, t);
                let mut enc =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let norm = self.n01.encode(device, &mut enc, &mosaic, &p).expect("n01");
                let out = if passes == 1 {
                    self.mk
                        .encode_m1(device, &mut enc, &norm, &p, &algo, &tables)
                } else {
                    self.mk
                        .encode_m3(device, &mut enc, &norm, &p, &algo, &tables)
                };
                self.queue.submit([enc.finish()]);
                (t.core, out.expect("markesteijn gpu"))
            })
            .collect();
        wait();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let tiles: Vec<_> = textures
            .iter()
            .map(|(core, tex)| {
                let px = readback(device, &self.queue, tex)
                    .chunks_exact(4)
                    .map(|p| [p[0], p[1], p[2]])
                    .collect();
                let out = Image {
                    px,
                    w: tex.width() as usize,
                    h: tex.height() as usize,
                };
                let halo = halo as usize;
                let core_px = out.crop(halo, halo, core.w as usize, core.h as usize).px;
                (*core, core_px)
            })
            .collect();
        (assemble(raw, roi, &tiles), ms)
    }
}

/// Số giá trị kênh `[NaN, Inf, âm]`.
fn bad(img: &Image) -> [u64; 3] {
    img.px
        .par_iter()
        .map(|p| {
            let n = |f: fn(&f32) -> bool| p.iter().filter(|v| f(v)).count() as u64;
            [n(|v| v.is_nan()), n(|v| v.is_infinite()), n(|v| *v < 0.0)]
        })
        .reduce(|| [0; 3], |a, b| std::array::from_fn(|i| a[i] + b[i]))
}

/// std sau khi bỏ mặt phẳng nghiêng (gradient chậm của cảnh không phải nhiễu); mẫu `(x, y, v)`.
fn noise_std(s: &[(f64, f64, f64)]) -> f64 {
    let n = s.len() as f64;
    let mean = |f: fn(&(f64, f64, f64)) -> f64| s.iter().map(f).sum::<f64>() / n;
    let (mx, my, mv) = (mean(|p| p.0), mean(|p| p.1), mean(|p| p.2));
    let slope = |d: &dyn Fn(&(f64, f64, f64)) -> f64| {
        s.iter().map(|p| d(p) * (p.2 - mv)).sum::<f64>()
            / s.iter().map(|p| d(p).powi(2)).sum::<f64>()
    };
    let (sx, sy) = (slope(&|p| p.0 - mx), slope(&|p| p.1 - my));
    let ss: f64 = s
        .iter()
        .map(|p| (p.2 - mv - sx * (p.0 - mx) - sy * (p.1 - my)).powi(2))
        .sum();
    (ss / n).sqrt()
}

/// Gốc của các mảng phẳng nhất: std của trung bình ô 8×8 so với trung bình mảng ≤ `FLAT_MAX`.
fn flat_patches(img: &Image) -> Vec<(usize, usize)> {
    let step = PATCH;
    let origins: Vec<(usize, usize)> = (MARGIN..img.h - PATCH - MARGIN)
        .step_by(step)
        .flat_map(|y| {
            (MARGIN..img.w - PATCH - MARGIN)
                .step_by(step)
                .map(move |x| (x, y))
        })
        .collect();
    let mut found: Vec<(f64, (usize, usize))> = origins
        .into_par_iter()
        .filter_map(|(x, y)| {
            let mut cells = [[0.0f64; 64]; 3];
            for (i, p) in img.crop(x, y, PATCH, PATCH).px.iter().enumerate() {
                let cell = i / PATCH / 8 * 8 + i % PATCH / 8;
                for c in 0..3 {
                    cells[c][cell] += f64::from(p[c]) / 64.0;
                }
            }
            let mut worst = 0.0f64;
            for ch in &cells {
                let mean = ch.iter().sum::<f64>() / 64.0;
                if !(0.01..0.8).contains(&mean) {
                    return None;
                }
                let var = ch.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 64.0;
                worst = worst.max(var.sqrt() / mean);
            }
            (worst <= FLAT_MAX).then_some((worst, (x, y)))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().take(PATCHES).map(|f| f.1).collect()
}

fn sigma(m: &NoiseModel, c: usize, mu: f64) -> f64 {
    (f64::from(m.a[c]) * mu + f64::from(m.b[c])).sqrt()
}

#[derive(Default)]
struct Flat {
    /// Kênh G: σ mô hình / std đo trên mosaic; std sau M3 / std đo trên mosaic.
    model: Vec<f64>,
    demosaic: Vec<f64>,
    /// std C₁, C₂ còn lại theo `CHROMA`.
    chroma: [Vec<f64>; 3],
}

/// `origin`: gốc của `m3` trên cảm biến.
fn measure_flat(
    raw: &RawMosaic<'_>,
    m3: &Image,
    (ox, oy): (usize, usize),
    model: &NoiseModel,
) -> Flat {
    let mut out = Flat::default();
    for (x0, y0) in flat_patches(m3) {
        let core = m3.crop(x0, y0, PATCH, PATCH);
        let sample = |img: &Image, f: &dyn Fn(Px) -> f32| -> f64 {
            let s: Vec<_> = (img.px.iter().enumerate())
                .map(|(i, p)| ((i % img.w) as f64, (i / img.w) as f64, f64::from(f(*p))))
                .collect();
            noise_std(&s)
        };
        let green: Vec<_> = (0..PATCH * PATCH)
            .map(|i| (ox + x0 + i % PATCH, oy + y0 + i / PATCH))
            .filter(|&(x, y)| raw.cfa.color_at(y as u32, x as u32) == 1)
            .map(|(x, y)| {
                let black = f64::from(raw.black_per_cfa[y % 6 * 6 + x % 6]);
                let v = f64::from(raw.mosaic[y * raw.width as usize + x]);
                let v = (v - black) / (f64::from(raw.white) - black);
                (x as f64, y as f64, v)
            })
            .collect();
        let mu = green.iter().map(|g| g.2).sum::<f64>() / green.len() as f64;
        let sensor = noise_std(&green);
        out.model.push(sigma(model, 1, mu) / sensor);
        out.demosaic.push(sample(&core, &|p| p[1]) / sensor);

        let side = PATCH + 2 * MARGIN;
        let around = m3.crop(x0 - MARGIN, y0 - MARGIN, side, side);
        for (k, chroma) in CHROMA.into_iter().enumerate() {
            let mut p = DevelopParams::defaults_for(SourceKind::Raw).denoise;
            (p.luma, p.chroma) = (50, chroma);
            let mut px = around.px.clone();
            DenoiseResolved::from_params(&p, 0, model.clone(), M3).apply_cpu(
                &mut px,
                side as u32,
                side as u32,
            );
            let after = Image {
                px,
                w: side,
                h: side,
            }
            .crop(MARGIN, MARGIN, PATCH, PATCH);
            for c in 1..3 {
                let std = |img| sample(img, &|p| to_opp(p, model.wb)[c]);
                out.chroma[k].push(std(&after) / std(&core));
            }
        }
    }
    out
}

/// N04N → N05/N06 → N10D ở mức `level` (như `tests/detail_preview.rs`, thêm ma trận màu thật).
fn render(
    src: &Image,
    p: &DevelopParams,
    model: &NoiseModel,
    u: &ColorBaseParamsGpu,
    level: u32,
) -> Image {
    let mut px = src.px.clone();
    DenoiseResolved::from_params(&p.denoise, level, model.clone(), M3).apply_cpu(
        &mut px,
        src.w as u32,
        src.h as u32,
    );
    for v in &mut px {
        *v = color_base_px(*v, u);
    }
    let int = |v: i16| u32::try_from(v).unwrap_or(0);
    let s = &p.sharpen;
    if let Some(s) =
        SharpenResolved::from_params(int(s.amount), s.radius, int(s.detail), int(s.mask), level)
    {
        s.apply_cpu_with(
            &mut px,
            src.w,
            src.h,
            |x| perceptual_luma(&DRT_V1, x),
            |v| perceptual_luma_inv(&DRT_V1, v),
        );
    }
    Image { px, ..*src }
}

/// Box 2×2 tuyến tính lặp `level` lần (CHG-0043).
fn downscale(src: &Image, level: u32) -> Image {
    let mut img = src.crop(0, 0, src.w, src.h);
    for _ in 0..level {
        let (w, h) = (img.w / 2, img.h / 2);
        let px = (0..w * h)
            .map(|i| {
                let at = 2 * (i / w) * img.w + 2 * (i % w);
                let q = [at, at + 1, at + img.w, at + img.w + 1];
                std::array::from_fn(|c| q.iter().map(|&k| img.px[k][c]).sum::<f32>() / 4.0)
            })
            .collect();
        img = Image { px, w, h };
    }
    img
}

/// SSIM theo docs/08-qa/04 §3, cùng công thức với `tests/detail_preview.rs`, chạy song song theo hàng.
fn ssim(a: &Image, b: &Image) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    assert_eq!((a.w, a.h), (b.w, b.h));
    let lstar = |img: &Image| -> Vec<f64> {
        img.px
            .iter()
            .map(|p| {
                let y = 0.2627 * p[0] + 0.6780 * p[1] + 0.0593 * p[2];
                (116.0 * f64::from(y).max(0.008_856).cbrt() - 16.0) / 100.0
            })
            .collect()
    };
    let (la, lb) = (lstar(a), lstar(b));
    let mut k: Vec<f64> = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect();
    let total: f64 = k.iter().sum();
    for v in &mut k {
        *v /= total;
    }
    let (rows, cols) = (a.h - 10, a.w - 10);
    let sum: f64 = (0..rows)
        .into_par_iter()
        .map(|y0| {
            let mut sum = 0.0;
            for x0 in 0..cols {
                let mut m = [0.0; 5];
                for i in 0..121 {
                    let at = (y0 + i / 11) * a.w + x0 + i % 11;
                    let (g, p, q) = (k[i / 11] * k[i % 11], la[at], lb[at]);
                    for (m, v) in m.iter_mut().zip([p, q, p * p, q * q, p * q]) {
                        *m += g * v;
                    }
                }
                let [ma, mb, aa, bb, ab] = m;
                let (va, vb, cov) = (aa - ma * ma, bb - mb * mb, ab - ma * mb);
                sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                    / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            }
            sum
        })
        .sum();
    sum / (rows * cols) as f64
}

/// Tham số TC-INT-DET-001, tách riêng từng node để tìm nguyên nhân, và mặc định RAW.
fn preview_variants() -> [(&'static str, DevelopParams); 4] {
    let default = DevelopParams::defaults_for(SourceKind::Raw);
    let mut tc = default.clone();
    (tc.denoise.luma, tc.denoise.chroma) = (60, 60);
    (tc.sharpen.amount, tc.sharpen.radius) = (80, 1.5);
    (tc.sharpen.mask, tc.sharpen.detail) = (40, 100);
    let (mut denoise, mut sharpen) = (tc.clone(), tc.clone());
    denoise.sharpen.amount = 0;
    (sharpen.denoise.luma, sharpen.denoise.chroma) = (0, 0);
    [
        ("TC", tc),
        ("TC chỉ N04N", denoise),
        ("TC chỉ N10D", sharpen),
        ("mặc định RAW", default),
    ]
}

/// `[L1, L2]` của từng biến thể.
fn preview_ssim(src: &Image, model: &NoiseModel, u: &ColorBaseParamsGpu) -> Vec<[f64; 2]> {
    let small = [1, 2].map(|l| downscale(src, l));
    preview_variants()
        .par_iter()
        .map(|(_, p)| {
            let export = render(src, p, model, u, 0);
            [1, 2].map(|l| {
                let preview = render(&small[l as usize - 1], p, model, u, l);
                ssim(&downscale(&export, l), &preview)
            })
        })
        .collect()
}

struct Row {
    lens: String,
    iso: u32,
    decode_ms: f64,
    /// `[lens, iso, focal]` khớp CSV.
    meta: [bool; 3],
    dynamic_range: Option<u16>,
    matched: String,
    /// `[M1, M3]`.
    cpu_ms: [f64; 2],
    cpu_bad: [[u64; 3]; 2],
    gpu_ms: Vec<f64>,
    gpu_bad: Vec<[u64; 3]>,
    parity: Vec<DeStats>,
    model: NoiseModel,
    flat: Flat,
    ssim: Vec<[f64; 2]>,
}

fn measure(e: &Entry, db: &LensDb, gpu: Option<&Gpu>, mt: &Mt0) -> Result<Row, String> {
    let cancel = CancellationToken::new();
    let start = Instant::now();
    let src =
        RawSource::open(&e.path, &DecodeLimits::default(), &cancel).map_err(|e| e.to_string())?;
    let img = LibRawDecoder
        .decode(&src, &DecodeOptions::default(), &cancel)
        .map_err(|e| e.to_string())?;
    let decode_ms = start.elapsed().as_secs_f64() * 1e3;
    if img.partial {
        return Err("partial".into());
    }
    let literaw_raw::Cfa::XTrans(pattern) = img.cfa else {
        return Err("không phải X-Trans".into());
    };

    let meta = img.meta.as_ref().ok_or("thiếu metadata")?;
    let lens_model = meta.lens.as_ref().and_then(|l| l.model.clone());
    let focal = meta.exposure.focal_mm.map(f64::from);
    let query = ExifLensQuery {
        cam_maker: meta.make.clone(),
        cam_model: meta.model.clone(),
        lens_model: lens_model.clone(),
        focal_mm: focal,
        focal35_mm: meta.exposure.focal_35mm.map(f64::from),
        aperture: meta.exposure.f_number.map(f64::from),
        distance_m: None,
    };
    let matched = db.find(&query).map_or("không có profile".into(), |m| {
        format!("{} ({:?} {:.2})", m.display_name, m.reason, m.score)
    });

    let cfa = Cfa::XTrans(pattern);
    let color = &img.color;
    let raw = RawMosaic {
        mosaic: &img.mosaic,
        width: img.width,
        height: img.height,
        cfa: &cfa,
        black_per_cfa: &color.black_per_cfa,
        white: color.white,
        wb_ref: color.wb_as_shot,
    };
    let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    Ok(Row {
        lens: e.lens.clone(),
        decode_ms,
        meta: [
            same(lens_model.as_deref().unwrap_or(""), &e.lens),
            meta.exposure.iso == Some(e.iso),
            focal.is_some_and(|f| (f - e.focal).abs() < 0.1),
        ],
        dynamic_range: meta.fuji.as_ref().and_then(|f| f.dynamic_range),
        matched,
        ..analyse(
            &raw,
            color.cam_xyz.map(|r| r.map(f64::from)),
            e.iso,
            gpu,
            mt,
        )?
    })
}

/// Phần đo không cần tệp RAW; các trường của tệp trong `Row` để trống.
fn analyse(
    raw: &RawMosaic<'_>,
    cam_xyz: [[f64; 3]; 3],
    iso: u32,
    gpu: Option<&Gpu>,
    mt: &Mt0,
) -> Result<Row, String> {
    let base = ColorBaseSource {
        model: CameraColorModel::new(
            MatrixSource::LibRawCamXyz,
            DngMatrices::from_libraw(cam_xyz),
        )
        .map_err(|e| e.to_string())?,
        wb_as_shot: Some(raw.wb_ref),
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
    }
    .resolve(&DevelopParams::defaults_for(SourceKind::Raw))
    .map_err(|e| e.to_string())?;

    let (m1, m1_ms) = demosaic_cpu(raw, centered(raw, (raw.width, raw.height)), 1);
    // Plan P09 §2.4 bước 1: mô hình nhiễu lấy crop trung tâm 50 % × 50 %; M3 chỉ cần vùng này.
    let mid = centered(raw, (raw.width / 2, raw.height / 2));
    let (m3, m3_ms) = demosaic_cpu(raw, mid, 3);
    let roi = centered(raw, PARITY);
    let at = |img: &Image, r: Roi, (x, y): (u32, u32)| {
        img.crop(
            (r.x - x) as usize,
            (r.y - y) as usize,
            r.w as usize,
            r.h as usize,
        )
    };
    let lab = |img: &Image| -> Vec<_> {
        (img.px.par_iter())
            .map(|&p| mt.mt1(color_base_px(p, &base)))
            .collect()
    };
    let (mut gpu_ms, mut gpu_bad, mut parity) = (vec![], vec![], vec![]);
    if let Some(gpu) = gpu {
        for (passes, cpu, origin) in [(1, &m1, (0, 0)), (3, &m3, (mid.x, mid.y))] {
            let (got, ms) = gpu.demosaic(raw, roi, passes);
            gpu_ms.push(ms);
            gpu_bad.push(bad(&got));
            parity.push(image_stats(&lab(&got), &lab(&at(cpu, roi, origin)), None));
        }
    }

    let model = estimate_noise(&m3.px, mid.w, mid.h, 1.0, raw.wb_ref);
    let flat = measure_flat(raw, &m3, (mid.x as usize, mid.y as usize), &model);
    let ssim = if iso > 1600 {
        preview_ssim(
            &at(&m3, centered(raw, PREVIEW), (mid.x, mid.y)),
            &model,
            &base,
        )
    } else {
        Vec::new()
    };
    Ok(Row {
        lens: String::new(),
        iso,
        decode_ms: 0.0,
        meta: [false; 3],
        dynamic_range: None,
        matched: String::new(),
        cpu_ms: [m1_ms, m3_ms],
        cpu_bad: [bad(&m1), bad(&m3)],
        gpu_ms,
        gpu_bad,
        parity,
        model,
        flat,
        ssim,
    })
}

fn median(v: impl IntoIterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = v.into_iter().collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// Một dòng tóm tắt cho nhóm: trung vị, trừ số đếm (tổng) và parity/chroma/SSIM (kèm giá trị xấu nhất).
fn summary(key: &str, rows: &[&Row]) {
    let med = |f: &dyn Fn(&Row) -> f64| median(rows.iter().map(|r| f(r)));
    let worst = |v: Vec<f64>| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let meta: Vec<usize> = (0..3)
        .map(|i| rows.iter().filter(|r| r.meta[i]).count())
        .collect();
    println!(
        "{key} | n {} | decode {:.0} ms | meta khớp lens/iso/focal {meta:?} | CPU M1 cả khung {:.0} ms, M3 ¼ khung {:.0} ms",
        rows.len(),
        med(&|r| r.decode_ms),
        med(&|r| r.cpu_ms[0]),
        med(&|r| r.cpu_ms[1]),
    );
    for (i, name) in ["M1", "M3"].into_iter().enumerate() {
        let total = |f: &dyn Fn(&Row) -> u64| rows.iter().map(|r| f(r)).sum::<u64>();
        print!(
            "  {name}: CPU NaN {} Inf {} âm {}",
            total(&|r| r.cpu_bad[i][0]),
            total(&|r| r.cpu_bad[i][1]),
            total(&|r| r.cpu_bad[i][2]),
        );
        if rows.iter().all(|r| r.parity.len() == 2) {
            print!(
                " | GPU 2 MP {:.0} ms NaN {} Inf {} âm {} | ΔE00 mean {:.4} p95 {:.4} p99 {:.4}, xấu nhất {:.4}/{:.4}/{:.4}",
                med(&|r| r.gpu_ms[i]),
                total(&|r| r.gpu_bad[i][0]),
                total(&|r| r.gpu_bad[i][1]),
                total(&|r| r.gpu_bad[i][2]),
                med(&|r| r.parity[i].mean),
                med(&|r| r.parity[i].p95),
                med(&|r| r.parity[i].p99),
                worst(rows.iter().map(|r| r.parity[i].mean).collect()),
                worst(rows.iter().map(|r| r.parity[i].p95).collect()),
                worst(rows.iter().map(|r| r.parity[i].p99).collect()),
            );
        }
        println!();
    }
    let all = |f: &dyn Fn(&Row) -> &Vec<f64>| -> Vec<f64> {
        rows.iter().flat_map(|r| f(r).clone()).collect()
    };
    println!(
        "  nhiễu: a_G {:.2e} b_G {:.2e} σ_G(0,1) {:.5} | fallback {} | mảng phẳng {} | σ mô hình/mosaic {:.2} | sau M3/mosaic {:.2}",
        med(&|r| r.model.a[1].into()),
        med(&|r| r.model.b[1].into()),
        med(&|r| sigma(&r.model, 1, 0.1)),
        rows.iter().filter(|r| r.model.fallback).count(),
        all(&|r| &r.flat.model).len(),
        median(all(&|r| &r.flat.model)),
        median(all(&|r| &r.flat.demosaic)),
    );
    for (k, chroma) in CHROMA.into_iter().enumerate() {
        let v = all(&|r| &r.flat.chroma[k]);
        let ok = v.iter().filter(|v| **v <= 0.1).count();
        println!(
            "  chroma {chroma}: std còn {:.3}, xấu nhất {:.3}, ≤ 0,1: {ok}/{}",
            median(v.clone()),
            worst(v.clone()),
            v.len()
        );
    }
    let high: Vec<_> = rows.iter().filter(|r| !r.ssim.is_empty()).collect();
    if !high.is_empty() {
        for (k, (name, _)) in preview_variants().iter().enumerate() {
            let stat = |l: usize| {
                let v: Vec<f64> = high.iter().map(|r| r.ssim[k][l]).collect();
                let min = v.iter().copied().fold(f64::INFINITY, f64::min);
                let ok = v.iter().filter(|v| **v >= 0.98).count();
                format!(
                    "{:.4} (min {min:.4}, ≥ 0,98: {ok}/{})",
                    median(v.clone()),
                    v.len()
                )
            };
            println!("  SSIM {name}: L1 {} | L2 {}", stat(0), stat(1));
        }
    }
}

#[test]
#[ignore = "cần ảnh riêng ngoài repo: LITERAW_LOCAL_RAW=<csv>, chạy bản release"]
fn local_raw_report() {
    let csv = std::env::var_os("LITERAW_LOCAL_RAW").expect("đặt LITERAW_LOCAL_RAW=<csv>");
    let entries = read_csv(Path::new(&csv));
    let repo_db = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/lensfun-db");
    let dirs: Vec<PathBuf> = std::iter::once(repo_db)
        .chain(std::env::var_os("LITERAW_LENSFUN_DB").map(PathBuf::from))
        .collect();
    let (db, db_errors) = LensDb::load(&dirs);
    println!(
        "DB lens: {} profile, {} tệp hỏng",
        db.profiles().len(),
        db_errors.len()
    );
    let (gpu, mt) = (Gpu::new(), Mt0::new().expect("Mt0"));

    let (mut rows, mut failed) = (Vec::new(), Vec::new());
    for (n, e) in entries.iter().enumerate() {
        match measure(e, &db, gpu.as_ref(), &mt) {
            Ok(r) => {
                println!(
                    "#{n} ISO {} DR {:?} | {:.0} ms | meta {:?} | CPU {:.0?} ms âm {}/{} | GPU {:.0?} ms p99 {:.3?} | a_G {:.2e} b_G {:.2e} bins {:?} | mảng {} | SSIM {:.4?}",
                    r.iso,
                    r.dynamic_range,
                    r.decode_ms,
                    r.meta,
                    r.cpu_ms,
                    r.cpu_bad[0][2],
                    r.cpu_bad[1][2],
                    r.gpu_ms,
                    r.parity.iter().map(|p| p.p99).collect::<Vec<_>>(),
                    r.model.a[1],
                    r.model.b[1],
                    r.model.valid_bins,
                    r.flat.model.len(),
                    r.ssim,
                );
                rows.push(r);
            }
            Err(err) => {
                println!("#{n} ISO {}: LỖI {err}", e.iso);
                failed.push(n);
            }
        }
    }

    let mut lenses: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let (mut by_lens, mut by_iso) = (BTreeMap::new(), BTreeMap::new());
    for r in &rows {
        *lenses.entry((&r.lens, &r.matched)).or_default() += 1;
        by_lens.entry(&r.lens).or_insert_with(Vec::new).push(r);
        by_iso.entry(r.iso).or_insert_with(Vec::new).push(r);
    }
    println!("\n== Khớp lens");
    for ((lens, matched), n) in lenses {
        println!("{lens} → {matched} × {n}");
    }
    println!("\n== Theo lens");
    for (lens, rows) in by_lens {
        summary(lens, &rows);
    }
    println!("\n== Theo ISO");
    for (iso, rows) in by_iso {
        summary(&format!("ISO {iso}"), &rows);
    }
    println!("\n== Tất cả");
    summary("tất cả", &rows.iter().collect::<Vec<_>>());

    assert!(failed.is_empty(), "không giải mã được: {failed:?}");
    let non_finite = rows
        .iter()
        .flat_map(|r| r.cpu_bad.iter().chain(&r.gpu_bad))
        .any(|b| b[0] + b[1] > 0);
    assert!(!non_finite, "NaN/Inf sau demosaic");
}

/// Kiểm công cụ không cần ảnh riêng: mosaic X-Trans cỡ X-T5, ô xám trung tính 512 px, nhiễu
/// Poisson-Gauss ISO 6400 của `tools/dev/syn_noise.py`.
#[test]
#[ignore = "ảnh 40 MP: chạy bản release"]
fn synthetic_self_check() {
    use demosaic_util::{BLACK, WB, WHITE, XTRANS};
    const A: f64 = 3e-3;
    const B: f64 = 1.6e-5;
    let (w, h) = (7728u32, 5152u32);
    let uniform = |i: u32, salt: u64| {
        // splitmix64
        let z = (u64::from(i) * 2 + salt + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (((z ^ (z >> 31)) >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    let gauss =
        |i| (-2.0 * uniform(i, 0).ln()).sqrt() * (std::f64::consts::TAU * uniform(i, 1)).cos();
    let mosaic: Vec<u16> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let level = 0.05 + 0.06 * f64::from((x / 512 + y / 512) % 10);
            let mu = level / f64::from(WB[usize::from(XTRANS.color_at(y, x))]);
            let v = mu + (A * mu + B).sqrt() * gauss(i);
            (v * f64::from(WHITE - BLACK[0]) + f64::from(BLACK[0])).round() as u16
        })
        .collect();
    let raw = RawMosaic {
        mosaic: &mosaic,
        width: w,
        height: h,
        cfa: &XTRANS,
        black_per_cfa: &BLACK,
        white: WHITE,
        wb_ref: WB,
    };

    let plane: Vec<_> = (0..4096u32)
        .map(|i| {
            let (x, y) = (f64::from(i % 64), f64::from(i / 64));
            (x, y, 0.2 + 1e-3 * x - 2e-3 * y + 0.01 * gauss(i))
        })
        .collect();
    let std = noise_std(&plane);
    assert!((std / 0.01 - 1.0).abs() < 0.05, "noise_std {std}");

    // Ma trận camera của `tests/color_base.rs`.
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let (full, ms) = demosaic_cpu(&raw, centered(&raw, (w, h)), 3);
    println!("M3 CPU cả khung {ms:.0} ms, NaN/Inf/âm {:?}", bad(&full));
    drop(full);
    let start = Instant::now();
    let (gpu, mt) = (Gpu::new(), Mt0::new().expect("Mt0"));
    let row = analyse(&raw, cm, 6400, gpu.as_ref(), &mt).expect("analyse");
    summary("tổng hợp", &[&row]);
    println!(
        "bins {:?}, tổng {:.1} s",
        row.model.valid_bins,
        start.elapsed().as_secs_f64()
    );
    assert_eq!(row.flat.model.len(), PATCHES);
    assert!(
        row.cpu_bad
            .iter()
            .chain(&row.gpu_bad)
            .all(|b| b[0] + b[1] == 0)
    );
}
