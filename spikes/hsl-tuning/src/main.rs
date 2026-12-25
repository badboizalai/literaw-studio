//! `report [thư-mục-PNG]` in bảng đo hằng số HSL/Grading trên 31 preset VN/CN;
//! `blind <thư-mục-PNG> <thư-mục-ra> <seed>` tạo gói chấm mù A/B/C cho Trend Curator + Imaging.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use hsl_tuning::{
    PresetRecipe, Res, apply_stack, grading_banding_max_dl, grading_min_log_slope, hsl_apply_with,
    hue_min_slope, hue_shift_with, presets, shuffle3,
};
use literaw_color::cat::bradford_xy;
use literaw_color::drt::{self, DRT_V1};
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::{D50_XY, D65_XY, Mat3, REC2020, SRGB, mat_inv, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::nodes::grading::GradingResolved;
use literaw_core::nodes::grading::masks::{GRADING_CONSTS, GradingConsts, zone_masks};
use literaw_core::nodes::hsl::HslResolved;
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS, HslConsts, chroma_gate};
use literaw_core::params::{Grading, Hsl};
use literaw_testkit::skin_shift::{is_dec037_skin, skin_shift_lab};

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["report"] => report(&chart()?),
        ["report", dir] => {
            let mut px = Vec::new();
            for path in pngs(Path::new(dir))? {
                let img = Image::read(&path)?;
                let step = (img.px.len() / 20_000).max(1);
                px.extend(img.px.into_iter().step_by(step));
            }
            report(&px)
        }
        ["blind", input, out, seed] => blind(Path::new(input), Path::new(out), seed.parse()?),
        _ => Err("dùng: report [dir] | blind <dir> <out> <seed>".into()),
    }
}

fn srgb_to_work() -> Res<Mat3> {
    Ok(mat_mul(&REC2020.xyz_to_rgb()?, &SRGB.rgb_to_xyz()?))
}

fn hsv_to_rec2020(srgb_to_r2020: &Mat3, h_deg: f64, s: f64, v: f64) -> [f32; 3] {
    let rgb = [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h_deg.rem_euclid(360.0) / 60.0) % 6.0;
        let f = 1.0 - k.min(4.0 - k).clamp(0.0, 1.0);
        Transfer::Srgb.decode(v * (1.0 - s * (1.0 - f)))
    });
    mat_vec(srgb_to_r2020, rgb).map(|c| c as f32)
}

fn lab_d50_to_scene_rec2020(
    d50_to_r2020: &Mat3,
    white_d50: [f64; 3],
    l: f64,
    c: f64,
    h_ab: f64,
) -> [f32; 3] {
    let (s, co) = h_ab.to_radians().sin_cos();
    let fy = (l + 16.0) / 116.0;
    let f = [fy + c * co / 500.0, fy, fy - c * s / 200.0];
    let xyz = std::array::from_fn(|i| f[i].powi(3) * white_d50[i]);
    let display = mat_vec(d50_to_r2020, xyz).map(|v| v as f32);
    drt::inverse(display, &DRT_V1)
}

/// Chart tổng hợp 256 pixel: 64 xám, 128 vòng sắc/bão hòa, 45 da DEC-037(1), 19 xám cận trung tính/HDR.
fn chart() -> Res<Vec<[f32; 3]>> {
    let srgb_to_r2020 = srgb_to_work()?;
    let d50_to_r2020 = mat_inv(&mat_mul(
        &bradford_xy(D65_XY, D50_XY)?,
        &REC2020.rgb_to_xyz()?,
    ))?;
    let white_d50 = D50_XY.to_xyz()?;

    let mut px = Vec::with_capacity(256);
    for i in 0..64u32 {
        let v = (i as f32 / 63.0).powf(2.2);
        px.push([v, v, v]);
    }
    for v in [0.25, 0.5, 0.75, 1.0] {
        for i in 0..16u32 {
            px.push(hsv_to_rec2020(&srgb_to_r2020, f64::from(i) * 22.5, 0.85, v));
        }
    }
    for s in [0.15, 0.35, 0.65, 1.0] {
        for i in 0..16u32 {
            px.push(hsv_to_rec2020(&srgb_to_r2020, f64::from(i) * 22.5, s, 0.65));
        }
    }
    for l in [54.0, 64.0, 74.0] {
        for c in [19.0, 23.0, 27.0] {
            for h in [42.5, 45.0, 48.0, 51.0, 54.5] {
                px.push(lab_d50_to_scene_rec2020(&d50_to_r2020, white_d50, l, c, h));
            }
        }
    }
    for i in 0..19u32 {
        let e = (-6.0 + 9.0 * (i as f32 / 18.0)).exp2();
        px.push([e, e, e]);
    }
    Ok(px)
}

#[allow(clippy::too_many_lines)] // các bảng đo in tuần tự cho báo cáo spike S-P07-1
fn report(px: &[[f32; 3]]) -> Res<()> {
    let work = OklabWork::new()?;
    let centers = BandCenters::compute();
    let mt = Mt0::new()?;
    let all = presets()?;
    let neutral_lab: Vec<[f64; 3]> = px.iter().map(|&x| mt.mt1(x)).collect();
    let skin_count = neutral_lab.iter().filter(|&&l| is_dec037_skin(l)).count();
    let active_hsl: Vec<&PresetRecipe> = all.iter().filter(|p| p.has_hsl).collect();
    let active_grading: Vec<&PresetRecipe> = all.iter().filter(|p| p.has_grading).collect();

    println!(
        "{} pixel ({} pixel da DEC-037), {} preset ({} có HSL, {} có Grading)\n",
        px.len(),
        skin_count,
        all.len(),
        active_hsl.len(),
        active_grading.len(),
    );

    // 1. HSL hue_frac
    println!("## 1. HSL `hue_frac` (v1: 0,30)\n");
    println!(
        "| hue_frac | Cam +100 (°) | đạo hàm nhỏ nhất (≥ 0,05) | TB ΔE00 (preset có H≠0) | max ΔE00 | da DEC-037: max ΔH (°) / ΔE00 p95 |"
    );
    println!("|---|---|---|---|---|---|");
    let hue_presets: Vec<&PresetRecipe> = active_hsl
        .iter()
        .copied()
        .filter(|p| {
            HslResolved::from_params(&p.hsl, 0, 0)
                .h
                .iter()
                .any(|&v| v != 0.0)
        })
        .collect();
    for hue_frac in [0.20, 0.25, 0.30, 0.35, 0.40] {
        let hk = HslConsts {
            hue_frac,
            ..HSL_CONSTS
        };
        let orange_100 = hue_shift_with(
            &centers,
            &[0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            centers.c[1],
            &hk,
        );
        let min_slope = hue_min_slope(&centers, hue_frac);
        let (mut sum_mean, mut worst_max, mut max_dh, mut max_skin_p95) =
            (0.0, 0.0_f64, 0.0_f32, 0.0_f32);
        for p in &hue_presets {
            let r = HslResolved::from_params(&p.hsl, 0, 0);
            let out_lab: Vec<[f64; 3]> = px
                .iter()
                .map(|&x| {
                    mt.mt1(
                        hsl_apply_with(&work, &centers, &r, &hk, x.map(f64::from))
                            .map(|v| v as f32),
                    )
                })
                .collect();
            let s = image_stats(&out_lab, &neutral_lab, None);
            sum_mean += s.mean;
            worst_max = worst_max.max(s.max);
            let sk = skin_shift_lab(&neutral_lab, &out_lab, None)?;
            max_dh = max_dh.max(sk.d_hue_deg);
            max_skin_p95 = max_skin_p95.max(sk.de00_p95);
        }
        let n = hue_presets.len().max(1) as f64;
        println!(
            "| {hue_frac:.2} | +{orange_100:.1}° | {min_slope:.3} | {:.2} | {worst_max:.2} | {max_dh:.2}° / {max_skin_p95:.2} |",
            sum_mean / n,
        );
    }

    // 2. HSL lum_ev
    println!("\n## 2. HSL `lum_ev` (v1: 1,00 EV)\n");
    println!(
        "| lum_ev | Cam L+15: ΔL* TB trên da | TB ΔE00 (preset có L≠0) | max ΔE00 | da DEC-037: max ΔE00 p95 |"
    );
    println!("|---|---|---|---|---|");
    let lum_presets: Vec<&PresetRecipe> = active_hsl
        .iter()
        .copied()
        .filter(|p| {
            HslResolved::from_params(&p.hsl, 0, 0)
                .l
                .iter()
                .any(|&v| v != 0.0)
        })
        .collect();
    let orange_l15 = {
        let mut h = Hsl::default();
        h.orange.l = 15;
        HslResolved::from_params(&h, 0, 0)
    };
    for lum_ev in [0.50, 0.75, 1.00, 1.25, 1.50] {
        let hk = HslConsts {
            lum_ev,
            ..HSL_CONSTS
        };
        let (mut dl_sum, mut dl_n) = (0.0, 0_usize);
        for (&x, &base_l) in px.iter().zip(&neutral_lab) {
            if is_dec037_skin(base_l) {
                let y = hsl_apply_with(&work, &centers, &orange_l15, &hk, x.map(f64::from))
                    .map(|v| v as f32);
                dl_sum += mt.mt1(y)[0] - base_l[0];
                dl_n += 1;
            }
        }
        let (mut sum_mean, mut worst_max, mut max_skin_p95) = (0.0, 0.0_f64, 0.0_f32);
        for p in &lum_presets {
            let r = HslResolved::from_params(&p.hsl, 0, 0);
            let out_lab: Vec<[f64; 3]> = px
                .iter()
                .map(|&x| {
                    mt.mt1(
                        hsl_apply_with(&work, &centers, &r, &hk, x.map(f64::from))
                            .map(|v| v as f32),
                    )
                })
                .collect();
            let s = image_stats(&out_lab, &neutral_lab, None);
            sum_mean += s.mean;
            worst_max = worst_max.max(s.max);
            let sk = skin_shift_lab(&neutral_lab, &out_lab, None)?;
            max_skin_p95 = max_skin_p95.max(sk.de00_p95);
        }
        let n = lum_presets.len().max(1) as f64;
        println!(
            "| {lum_ev:.2} | +{:.2} | {:.2} | {worst_max:.2} | {max_skin_p95:.2} |",
            dl_sum / dl_n.max(1) as f64,
            sum_mean / n,
        );
    }

    // 3. HSL chroma gate
    println!("\n## 3. HSL `gate_lo / gate_hi` (v1: 0,01 / 0,04)\n");
    println!(
        "| gate_lo / gate_hi | gate(C=0,015) | gate nhỏ nhất trên da DEC-037 | ΔE00 cận trung tính (C=0,015, H+100) |"
    );
    println!("|---|---|---|---|");
    let near_grey = work.to_work([0.65, 0.015, 0.0]);
    let near_grey_lab = mt.mt1(near_grey.map(|v| v as f32));
    let max_hue = HslResolved {
        h: [100.0; 8],
        s: [0.0; 8],
        l: [0.0; 8],
        vibrance: 0.0,
        saturation: 0.0,
    };
    for (gate_lo, gate_hi) in [(0.005, 0.02), (0.01, 0.04), (0.02, 0.06)] {
        let hk = HslConsts {
            gate_lo,
            gate_hi,
            ..HSL_CONSTS
        };
        let min_skin_gate = px
            .iter()
            .zip(&neutral_lab)
            .filter(|&(_, l)| is_dec037_skin(*l))
            .map(|(&x, _)| {
                let lab = work.from_work(x.map(f64::from));
                chroma_gate(&hk, lab[1].hypot(lab[2]))
            })
            .fold(f64::INFINITY, f64::min);
        let shifted = hsl_apply_with(&work, &centers, &max_hue, &hk, near_grey).map(|v| v as f32);
        let de = image_stats(&[mt.mt1(shifted)], &[near_grey_lab], None).max;
        println!(
            "| {gate_lo:.3} / {gate_hi:.2} | {:.3} | {min_skin_gate:.3} | {de:.2} |",
            chroma_gate(&hk, 0.015),
        );
    }

    // 4. Grading kappa
    println!("\n## 4. Color Grading `kappa` (v1: 0,15)\n");
    println!(
        "| kappa | C*ab xám tối (Shadows S=10) | C*ab xám sáng (Highlights S=12) | TB ΔE00 (20 preset grading) | max ΔE00 | da DEC-037: max ΔE00 p95 |"
    );
    println!("|---|---|---|---|---|---|");
    let sample_g = {
        let mut g = Grading::default();
        g.shadows.h = 30;
        g.shadows.s = 10;
        g.highlights.h = 50;
        g.highlights.s = 12;
        GradingResolved::from_params(&g)
    };
    let dark_grey = [0.02_f64; 3];
    let bright_grey = [0.65_f64; 3];
    for kappa in [0.10, 0.12, 0.15, 0.18, 0.22] {
        let gk = GradingConsts {
            kappa,
            ..GRADING_CONSTS
        };
        let c_dark = {
            let lab = mt.mt1(sample_g.apply(&work, &gk, dark_grey).map(|v| v as f32));
            lab[1].hypot(lab[2])
        };
        let c_bright = {
            let lab = mt.mt1(sample_g.apply(&work, &gk, bright_grey).map(|v| v as f32));
            lab[1].hypot(lab[2])
        };
        let (mut sum_mean, mut worst_max, mut max_skin_p95) = (0.0, 0.0_f64, 0.0_f32);
        for p in &active_grading {
            let r = GradingResolved::from_params(&p.grading);
            let out_lab: Vec<[f64; 3]> = px
                .iter()
                .map(|&x| mt.mt1(r.apply(&work, &gk, x.map(f64::from)).map(|v| v as f32)))
                .collect();
            let s = image_stats(&out_lab, &neutral_lab, None);
            sum_mean += s.mean;
            worst_max = worst_max.max(s.max);
            let sk = skin_shift_lab(&neutral_lab, &out_lab, None)?;
            max_skin_p95 = max_skin_p95.max(sk.de00_p95);
        }
        let n = active_grading.len().max(1) as f64;
        println!(
            "| {kappa:.2} | {c_dark:.2} | {c_bright:.2} | {:.2} | {worst_max:.2} | {max_skin_p95:.2} |",
            sum_mean / n,
        );
    }

    // 5. Grading lum_ev x tau_min (monotonicity + banding + zone separation)
    println!(
        "\n## 5. Color Grading `tau_min` × `lum_ev` (v1.1 / CHG-0048: tau_min = 0,22, lum_ev = 0,50)\n"
    );
    println!(
        "| tau_min | lum_ev | m_s(0,10) / m_h(0,90) @B=50 | độ dốc log-log nhỏ nhất (≥ 0,25) | banding max ΔL* @B=0 (≤ 0,50) | Đạt cổng |"
    );
    println!("|---|---|---|---|---|---|");
    for tau_min in [0.10, 0.15, 0.22, 0.28] {
        for lum_ev in [0.35, 0.50, 0.65] {
            let gk = GradingConsts {
                tau_min,
                lum_ev,
                ..GRADING_CONSTS
            };
            let ms = zone_masks(0.10, 50, 0, &gk)[0];
            let mh = zone_masks(0.90, 50, 0, &gk)[2];
            let slope = grading_min_log_slope(&gk, &work);
            let band = grading_banding_max_dl(&gk, &work, &mt);
            let pass = if slope >= 0.25 && band <= 0.50 {
                "Đạt"
            } else {
                "Không"
            };
            println!(
                "| {tau_min:.2} | {lum_ev:.2} | {ms:.2} / {mh:.2} | {slope:.3} | {band:.3} | {pass} |"
            );
        }
    }

    // 6. Per-preset summary under baseline v1.0 / v1.1
    println!("\n## 6. Tổng hợp 31 preset VN/CN ở hằng số baseline (`hsl-v1.0` + `cg-v1.1`)\n");
    println!(
        "| Preset | Tên | HSL | Grading | ΔE00 mean / p95 / max | Da DEC-037: ΔH (°) / ΔC* / ΔE00 p95 |"
    );
    println!("|---|---|---|---|---|---|");
    for p in &all {
        let hr = HslResolved::from_params(&p.hsl, 0, 0);
        let gr = GradingResolved::from_params(&p.grading);
        let out_lab: Vec<[f64; 3]> = px
            .iter()
            .map(|&x| {
                mt.mt1(apply_stack(
                    &work,
                    &centers,
                    &hr,
                    &HSL_CONSTS,
                    &gr,
                    &GRADING_CONSTS,
                    x,
                ))
            })
            .collect();
        let s = image_stats(&out_lab, &neutral_lab, None);
        let sk = skin_shift_lab(&neutral_lab, &out_lab, None)?;
        println!(
            "| `{}` | {} | {} | {} | {:.2} / {:.2} / {:.2} | {:.2}° / {:.2} / {:.2} |",
            p.id,
            p.name,
            if p.has_hsl { "có" } else { "—" },
            if p.has_grading { "có" } else { "—" },
            s.mean,
            s.p95,
            s.max,
            sk.d_hue_deg,
            sk.d_chroma,
            sk.de00_p95,
        );
    }
    Ok(())
}

fn pngs(dir: &Path) -> Res<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    v.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")));
    v.sort();
    if v.is_empty() {
        return Err(format!("không có PNG trong {}", dir.display()).into());
    }
    Ok(v)
}

struct Image {
    w: u32,
    h: u32,
    px: Vec<[f32; 3]>,
}

struct StackRun<'a> {
    work: &'a OklabWork,
    centers: &'a BandCenters,
    hsl: &'a HslResolved,
    hk: &'a HslConsts,
    grading: &'a GradingResolved,
    gk: &'a GradingConsts,
}

impl Image {
    fn read(path: &Path) -> Res<Self> {
        let mut dec = png::Decoder::new(BufReader::new(File::open(path)?));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info()?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or("PNG quá lớn")?];
        let info = reader.next_frame(&mut buf)?;
        let n = info.color_type.samples();
        if n < 3 {
            return Err(format!("{}: cần PNG màu RGB", path.display()).into());
        }
        let m = srgb_to_work()?;
        let px = buf[..info.buffer_size()]
            .chunks_exact(n)
            .map(|p| {
                let y = [p[0], p[1], p[2]].map(|v| Transfer::Srgb.decode(f64::from(v) / 255.0));
                drt::inverse(mat_vec(&m, y).map(|v| v as f32), &DRT_V1)
            })
            .collect();
        Ok(Self {
            w: info.width,
            h: info.height,
            px,
        })
    }

    fn write(&self, path: &Path, run: &StackRun<'_>) -> Res<()> {
        let m = mat_mul(&SRGB.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?);
        let data: Vec<u8> = self
            .px
            .iter()
            .flat_map(|&x| {
                let y = drt::forward(
                    apply_stack(
                        run.work,
                        run.centers,
                        run.hsl,
                        run.hk,
                        run.grading,
                        run.gk,
                        x,
                    ),
                    &DRT_V1,
                )
                .map(f64::from);
                mat_vec(&m, y)
                    .map(|v| (Transfer::Srgb.encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8)
            })
            .collect();
        let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), self.w, self.h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
        enc.write_header()?.write_image_data(&data)?;
        Ok(())
    }
}

type Variant = (String, HslConsts, GradingConsts, Option<(i16, i16, i16)>);

fn blind_questions() -> [(&'static str, [Variant; 3]); 5] {
    let hue_var = |v| {
        (
            format!("hue_frac={v:.2}"),
            HslConsts {
                hue_frac: v,
                ..HSL_CONSTS
            },
            GRADING_CONSTS,
            None,
        )
    };
    let hsl_lum_var = |v| {
        (
            format!("hsl_lum_ev={v:.2}"),
            HslConsts {
                lum_ev: v,
                ..HSL_CONSTS
            },
            GRADING_CONSTS,
            None,
        )
    };
    let kappa_var = |v| {
        (
            format!("kappa={v:.2}"),
            HSL_CONSTS,
            GradingConsts {
                kappa: v,
                ..GRADING_CONSTS
            },
            None,
        )
    };
    let cg_lum_var = |v| {
        (
            format!("cg_lum_ev={v:.2}"),
            HSL_CONSTS,
            GradingConsts {
                lum_ev: v,
                ..GRADING_CONSTS
            },
            Some((40_i16, -40_i16, 50_i16)),
        )
    };
    let tau_var = |v| {
        (
            format!("tau_min={v:.2}"),
            HSL_CONSTS,
            GradingConsts {
                tau_min: v,
                ..GRADING_CONSTS
            },
            Some((0_i16, 0_i16, 0_i16)),
        )
    };

    [
        ("hue_frac", [hue_var(0.25), hue_var(0.30), hue_var(0.35)]),
        (
            "hsl_lum_ev",
            [hsl_lum_var(0.75), hsl_lum_var(1.00), hsl_lum_var(1.25)],
        ),
        ("kappa", [kappa_var(0.12), kappa_var(0.15), kappa_var(0.18)]),
        (
            "cg_lum_ev",
            [cg_lum_var(0.35), cg_lum_var(0.50), cg_lum_var(0.65)],
        ),
        ("tau_min", [tau_var(0.15), tau_var(0.22), tau_var(0.28)]),
    ]
}

/// Mỗi ảnh × 5 trục câu hỏi × 3 biến thể A/B/C. `key.csv` giữ kín tới khi chấm xong.
fn blind(input: &Path, out: &Path, seed: u64) -> Res<()> {
    fs::create_dir(out)?; // không ghi đè gói đã phát
    let work = OklabWork::new()?;
    let centers = BandCenters::compute();
    let all = presets()?;
    let active: Vec<&PresetRecipe> = all.iter().filter(|p| p.has_hsl && p.has_grading).collect();
    if active.is_empty() {
        return Err("không có preset HSL+Grading hoạt động".into());
    }

    let questions = blind_questions();
    let mut key = String::from("file,source,preset,variant\n");
    let mut sheet = String::from("grader,trial,best(A/B/C),unacceptable(A/B/C...),note\n");
    let mut trial = 0_u64;
    for (i, path) in pngs(input)?.iter().enumerate() {
        let img = Image::read(path)?;
        let source = path.file_name().unwrap_or_default().to_string_lossy();
        let preset = active[i % active.len()];
        let hr = HslResolved::from_params(&preset.hsl, 0, 0);
        for (question, variants) in &questions {
            let id = format!("{i:02}-{question}");
            for (letter, idx) in ["A", "B", "C"].iter().zip(shuffle3(seed, trial)) {
                let (name, hk, gk, overlay) = &variants[idx];
                let mut g = preset.grading.clone();
                if let Some((ls, lh, blend)) = *overlay {
                    g.shadows.l = ls;
                    g.highlights.l = lh;
                    g.blending = blend;
                }
                let gr = GradingResolved::from_params(&g);
                let file = format!("{id}-{letter}.png");
                img.write(
                    &out.join(&file),
                    &StackRun {
                        work: &work,
                        centers: &centers,
                        hsl: &hr,
                        hk,
                        grading: &gr,
                        gk,
                    },
                )?;
                writeln!(key, "{file},\"{source}\",{},{name}", preset.id)?;
            }
            for grader in 1..=3 {
                writeln!(sheet, "{grader},{id},,,")?;
            }
            trial += 1;
        }
    }
    fs::write(out.join("key.csv"), key)?;
    fs::write(out.join("scores.csv"), sheet)?;
    println!(
        "{trial} lượt trong {}; giữ kín key.csv tới khi chấm xong",
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ảnh qua stack trung tính giữ nguyên (±1 mức) và gói chấm mù đủ 15 ảnh, không ghi đè.
    #[test]
    fn blind_pack_end_to_end() {
        let dir = std::env::temp_dir().join(format!("hsl-tuning-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let src = dir.join("a.png");
        let work = OklabWork::new().expect("oklab");
        let centers = BandCenters::compute();
        let img = Image {
            w: 16,
            h: 1,
            px: (0..16).map(|i| [0.02 * i as f32; 3]).collect(),
        };
        let neutral_h = HslResolved::from_params(&Hsl::default(), 0, 0);
        let neutral_g = GradingResolved::from_params(&Grading::default());
        img.write(
            &src,
            &StackRun {
                work: &work,
                centers: &centers,
                hsl: &neutral_h,
                hk: &HSL_CONSTS,
                grading: &neutral_g,
                gk: &GRADING_CONSTS,
            },
        )
        .expect("write");
        let back = Image::read(&src).expect("read");
        assert_eq!((back.w, back.h), (16, 1));
        for (a, b) in img.px.iter().zip(&back.px) {
            let srgb = |x: [f32; 3]| drt::forward(x, &DRT_V1)[0];
            assert!((srgb(*a) - srgb(*b)).abs() <= 1.0 / 255.0 + 1e-3);
        }

        let out = dir.join("pack");
        blind(&dir, &out, 1).expect("blind");
        assert_eq!(pngs(&out).expect("pngs").len(), 15);
        let lines = |f: &str| fs::read_to_string(out.join(f)).expect(f).lines().count();
        assert_eq!((lines("key.csv"), lines("scores.csv")), (16, 16));
        assert!(blind(&dir, &out, 1).is_err());
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
