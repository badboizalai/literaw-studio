//! `report [thư-mục-PNG]` in bảng đo; `blind <thư-mục-PNG> <thư-mục-ra> <seed>` tạo gói chấm mù.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use curve_tuning::{Order, Res, apply, bake, consts, eval, preset_curves, shuffle3, with_overlay};
use literaw_color::drt::{self, DRT_V1};
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::primaries::{Mat3, REC2020, SRGB, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveConsts, CurveResolved};
use serde_json::{Value, json};

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["report"] => report(&chart()),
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

/// 97 mức xám −8…+4 EV quanh xám 18 % và 64 mảng màu (16 hue × 4 mức sáng), scene-linear Rec.2020.
fn chart() -> Vec<[f32; 3]> {
    let grey = (0..=96).map(|i| [0.1845 * (i as f32 / 8.0 - 8.0).exp2(); 3]);
    let colour = (0..64u16).map(|i| {
        let h = f32::from(i % 16) / 16.0 * std::f32::consts::TAU;
        let level = [0.05, 0.18, 0.5, 1.0][usize::from(i / 16)];
        [0.0, 1.0, 2.0].map(|c| level * (1.0 + 0.8 * (h - c * std::f32::consts::TAU / 3.0).cos()))
    });
    grey.chain(colour).collect()
}

fn slope_min(f: impl Fn(f64) -> f64) -> f64 {
    (0..4096)
        .map(|i| (f(f64::from(i + 1) / 4096.0) - f(f64::from(i) / 4096.0)) * 4096.0)
        .fold(f64::MAX, f64::min)
}

#[allow(clippy::too_many_lines)] // ba bảng in tuần tự
fn report(px: &[[f32; 3]]) -> Res<()> {
    let mt = Mt0::new()?;
    let presets = preset_curves()?;
    let resolve = |base: &Value, overlay: &Value, k: &CurveConsts| -> Res<CurveResolved> {
        Ok(CurveResolved::from_params(&with_overlay(base, overlay)?, k))
    };
    let lab = |r: &CurveResolved, o: Order| {
        let lut = bake(r, o);
        px.iter()
            .map(|&x| mt.mt1(apply(&lut, x)))
            .collect::<Vec<_>>()
    };
    let none = json!({});
    let neutral = lab(&resolve(&none, &none, &CURVE_CONSTS)?, Order::Adopted);
    println!("{} pixel, {} preset có curve\n", px.len(), presets.len());

    println!("## λ (biên độ parametric)\n");
    println!(
        "| λ | Shadows +100 tại q = 0,125 (mức 8 bit) | độ dốc nhỏ nhất, 81 tổ hợp −100/0/+100 | ΔE00 mean / max, Shadows +100 | ΔE00 mean / max, Highlights −100 |"
    );
    println!("|---|---|---|---|---|");
    for lambda in [0.10, 0.15, 0.20, 0.22, 0.24] {
        let k = consts(lambda, CURVE_CONSTS.fade_k);
        let param = |s: i32, d: i32, l: i32, h: i32| json!({"parametric": {"shadows": s, "darks": d, "lights": l, "highlights": h}});
        let mut slope = f64::MAX;
        for i in 0..81 {
            let a = |div: i32| (i / div % 3 - 1) * 100;
            let r = resolve(&none, &param(a(1), a(3), a(9), a(27)), &k)?;
            slope = slope.min(slope_min(|q| r.parametric.eval(q)));
        }
        let sh = resolve(&none, &param(100, 0, 0, 0), &k)?;
        let s = image_stats(&lab(&sh, Order::Adopted), &neutral, None);
        let hi = resolve(&none, &param(0, 0, 0, -100), &k)?;
        let h = image_stats(&lab(&hi, Order::Adopted), &neutral, None);
        println!(
            "| {lambda:.2} | +{:.1} | {slope:.3} | {:.2} / {:.2} | {:.2} / {:.2} |",
            (sh.parametric.eval(0.125) - 0.125) * 255.0,
            s.mean,
            s.max,
            h.mean,
            h.max,
        );
    }

    let top = presets
        .iter()
        .filter_map(|(_, c)| c["rgb"][0][1].as_f64())
        .fold(0.0, f64::max);
    println!("\n## b = fade_k · lift/100\n");
    println!("Điểm đen cao nhất trong preset: {:.0}/255.\n", top * 255.0);
    println!(
        "| fade_k | điểm đen ở lift 100 (mức 8 bit) | L* điểm đen | xám 18 % dịch (mức 8 bit) | lift cần để đạt điểm đen cao nhất của preset | ΔE00 mean / max, lift 100 |"
    );
    println!("|---|---|---|---|---|---|");
    for fade_k in [0.10, 0.15, 0.20, 0.25, 0.30] {
        let k = consts(CURVE_CONSTS.lambda, fade_k);
        let r = resolve(&none, &json!({"lift_blacks": 100}), &k)?;
        let s = image_stats(&lab(&r, Order::Adopted), &neutral, None);
        println!(
            "| {fade_k:.2} | {:.1} | {:.1} | +{:.1} | {:.0} | {:.2} / {:.2} |",
            r.eval_channel(0, 0.0) * 255.0,
            mt.mt1(apply(&bake(&r, Order::Adopted), [0.0; 3]))[0],
            (r.eval_channel(0, 0.4667) - 0.4667) * 255.0,
            top / fade_k * 100.0,
            s.mean,
            s.max,
        );
    }

    println!("\n## Thứ tự hợp thành (so với C∘F∘G∘P; λ, fade_k chuẩn v1)\n");
    println!(
        "| Cộng thêm vào curve preset | Thứ tự | ΔE00 mean (TB preset) | p95 (preset xấu nhất) | max | C*ab điểm đen (TB) | số preset không giảm |"
    );
    println!("|---|---|---|---|---|---|---|");
    let anchored = json!([[0.0, 0.0], [0.25, 0.32], [1.0, 1.0]]);
    for (name, overlay) in [
        ("không (chỉ preset)", none.clone()),
        ("lift 50", json!({"lift_blacks": 50})),
        (
            "B nâng đen (0; 0,1)",
            json!({"b": [[0.0, 0.1], [1.0, 1.0]]}),
        ),
        (
            "lift 50 + B nâng đen (0; 0,1)",
            json!({"lift_blacks": 50, "b": [[0.0, 0.1], [1.0, 1.0]]}),
        ),
        (
            "lift 50 + B neo (0; 0), (0,25; 0,32)",
            json!({"lift_blacks": 50, "b": anchored}),
        ),
        (
            "Shadows +60, Highlights −60",
            json!({"parametric": {"shadows": 60, "highlights": -60}}),
        ),
    ] {
        for order in Order::ALL {
            let (mut mean, mut p95, mut max, mut chroma, mut mono) = (0.0, 0.0f64, 0.0f64, 0.0, 0);
            for (_, base) in &presets {
                let r = resolve(base, &overlay, &CURVE_CONSTS)?;
                let s = image_stats(&lab(&r, order), &lab(&r, Order::Adopted), None);
                mean += s.mean;
                p95 = p95.max(s.p95);
                max = max.max(s.max);
                let black = mt.mt1(apply(&bake(&r, order), [0.0; 3]));
                chroma += black[1].hypot(black[2]);
                mono += u32::from((0..3).all(|c| slope_min(|q| eval(&r, order, c, q)) >= -1e-9));
            }
            let n = presets.len() as f64;
            println!(
                "| {name} | {} | {:.2} | {p95:.2} | {max:.2} | {:.1} | {mono}/{n} |",
                order.name(),
                mean / n,
                chroma / n,
            );
        }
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

/// Ảnh đưa ngược về scene-linear Rec.2020 bằng DRT⁻¹.
struct Image {
    w: u32,
    h: u32,
    px: Vec<[f32; 3]>,
}

fn srgb_to_work() -> Res<Mat3> {
    Ok(mat_mul(&REC2020.xyz_to_rgb()?, &SRGB.rgb_to_xyz()?))
}

impl Image {
    /// PNG sRGB màu; 16 bit được hạ xuống 8 bit.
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

    fn write(&self, path: &Path, lut: &[f32]) -> Res<()> {
        let m = mat_mul(&SRGB.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?);
        let data: Vec<u8> = self
            .px
            .iter()
            .flat_map(|&x| {
                let y = drt::forward(apply(lut, x), &DRT_V1).map(f64::from);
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

/// Mỗi ảnh × 3 câu hỏi × 3 biến thể A/B/C. `key.csv` giữ kín tới khi chấm xong.
fn blind(input: &Path, out: &Path, seed: u64) -> Res<()> {
    fs::create_dir(out)?; // không ghi đè gói đã phát
    let presets = preset_curves()?;
    let lambda = |v| {
        (
            format!("lambda={v}"),
            consts(v, CURVE_CONSTS.fade_k),
            Order::Adopted,
        )
    };
    let fade = |v| {
        (
            format!("fade_k={v}"),
            consts(CURVE_CONSTS.lambda, v),
            Order::Adopted,
        )
    };
    let order = |o: Order| (o.name().to_owned(), CURVE_CONSTS, o);
    let questions = [
        (
            "lambda",
            json!({"parametric": {"shadows": 60, "highlights": -60}}),
            [lambda(0.15), lambda(0.20), lambda(0.24)],
        ),
        (
            "fade",
            json!({"lift_blacks": 60}),
            [fade(0.15), fade(0.20), fade(0.25)],
        ),
        (
            "order",
            json!({"lift_blacks": 50, "b": [[0.0, 0.0], [0.25, 0.32], [1.0, 1.0]]}),
            [Order::Adopted, Order::FadeLast, Order::ChannelFirst].map(order),
        ),
    ];
    let mut key = String::from("file,source,preset,variant\n");
    let mut sheet = String::from("grader,trial,best(A/B/C),unacceptable(A/B/C...),note\n");
    let mut trial = 0;
    for (i, path) in pngs(input)?.iter().enumerate() {
        let img = Image::read(path)?;
        let source = path.file_name().unwrap_or_default().to_string_lossy();
        let (preset, base) = &presets[i % presets.len()];
        for (question, overlay, variants) in &questions {
            let id = format!("{i:02}-{question}");
            for (letter, v) in ["A", "B", "C"].iter().zip(shuffle3(seed, trial)) {
                let (name, k, o) = &variants[v];
                let r = CurveResolved::from_params(&with_overlay(base, overlay)?, k);
                let file = format!("{id}-{letter}.png");
                img.write(&out.join(&file), &bake(&r, *o))?;
                writeln!(key, "{file},\"{source}\",{preset},{name}")?;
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

    // Ảnh qua curve trung tính giữ nguyên (±1 mức) và gói chấm mù đủ file, không ghi đè.
    #[test]
    fn blind_pack_end_to_end() {
        let dir = std::env::temp_dir().join(format!("curve-tuning-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let src = dir.join("a.png");
        let img = Image {
            w: 16,
            h: 1,
            px: (0..16).map(|i| [0.02 * i as f32; 3]).collect(),
        };
        let neutral = CurveResolved::from_params(
            &with_overlay(&json!({}), &json!({})).expect("curve"),
            &CURVE_CONSTS,
        );
        img.write(&src, &bake(&neutral, Order::Adopted))
            .expect("write");
        let back = Image::read(&src).expect("read");
        assert_eq!((back.w, back.h), (16, 1));
        for (a, b) in img.px.iter().zip(&back.px) {
            let q = |x: [f32; 3]| literaw_color::curvespace::encode(&DRT_V1, x).0;
            for (a, b) in q(*a).iter().zip(q(*b)) {
                assert!((a - b).abs() <= 1.0 / 255.0, "{a} {b}");
            }
        }

        let out = dir.join("pack");
        blind(&dir, &out, 1).expect("blind");
        assert_eq!(pngs(&out).expect("pngs").len(), 9);
        let lines = |f: &str| fs::read_to_string(out.join(f)).expect(f).lines().count();
        assert_eq!((lines("key.csv"), lines("scores.csv")), (10, 10));
        assert!(blind(&dir, &out, 1).is_err());
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
