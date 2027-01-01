//! `report`: bảng Markdown. `grid <thư-mục>`: ảnh lưới ô vuông sau warp (PNG).
use std::{hint::black_box, io::BufWriter, path::Path, time::Instant};

use r05_mls::{
    eval::{Config, FACE_W_PX, LOCKED, Row, cases, measure, outside},
    face::{CAPS, Face, faces},
    warp::{Field, Map, Method},
};

/// 17 trường hợp đầu của `cases()` là slider đơn.
const SINGLES: usize = 17;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["report"] => report(),
        ["grid", dir] => grids(Path::new(dir))?,
        _ => return Err("dùng: r05-mls report | grid <thư-mục>".into()),
    }
    Ok(())
}

fn quantile(mut v: Vec<f64>, q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// Kết quả theo [trường hợp][mặt]; mỗi luồng hai mặt.
fn run(faces: &[Face], c: Config) -> Vec<Vec<Row>> {
    let cases = cases();
    let by_face: Vec<Vec<Row>> = std::thread::scope(|s| {
        let parts: Vec<_> = faces
            .chunks(2)
            .map(|part| {
                let cases = &cases;
                s.spawn(move || {
                    let face = |f| cases.iter().map(|(_, t)| measure(f, t, c)).collect();
                    part.iter().map(face).collect::<Vec<Vec<Row>>>()
                })
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|h| h.join().expect("worker"))
            .collect()
    });
    (0..cases.len())
        .map(|k| by_face.iter().map(|f| f[k].clone()).collect())
        .collect()
}

fn summary(name: &str, faces: &[Face], rows: &[Vec<Row>]) {
    let pick = |rows: &[Vec<Row>], near: bool| -> Vec<Row> {
        let turned = |i: usize| faces[i].yaw.abs() > 15.0;
        rows.iter()
            .flat_map(|r| r.iter().enumerate().filter(|(i, _)| turned(*i) != near))
            .map(|(_, r)| r.clone())
            .collect()
    };
    for (part, all) in [
        ("đơn, yaw ≤ 15°", pick(&rows[..SINGLES], true)),
        ("đơn, yaw 15–30°", pick(&rows[..SINGLES], false)),
        ("tổ hợp", rows[SINGLES..].concat()),
    ] {
        let q = |p: f64, f: &dyn Fn(&Row) -> f64| quantile(all.iter().map(f).collect(), p);
        println!(
            "| {name} | {part} | {:.1} | {:.1} / {:.1} | {:.1} / {:.1} | {:.2}…{:.2} | {:.2}…{:.2} | {} / {} / {} | {:.2} | {:.1} / {:.1} | {:.1} / {:.1} | {:.4} | {:.1} / {:.1} |",
            q(0.5, &|r| r.energy),
            q(0.95, &|r| r.ripple),
            q(1.0, &|r| r.ripple),
            q(0.95, &|r| r.residual),
            q(1.0, &|r| r.residual),
            q(0.0, &|r| r.det_nodes[0]),
            q(1.0, &|r| r.det_nodes[1]),
            q(0.0, &|r| r.det_fine[0]),
            q(1.0, &|r| r.det_fine[1]),
            all.iter().filter(|r| outside(r.det_nodes)).count(),
            all.iter().filter(|r| outside(r.det_fine)).count(),
            all.len(),
            q(0.0, &|r| r.lambda),
            q(0.95, &|r| r.interp),
            q(1.0, &|r| r.interp),
            q(0.95, &|r| r.round_trip[0]),
            q(1.0, &|r| r.round_trip[1]),
            q(1.0, &|r| if outside(r.det_fine) { 0.0 } else { r.newton }),
            q(0.95, &|r| r.landmark_gap),
            q(1.0, &|r| r.landmark_gap),
        );
    }
}

/// Giải lưới + lọc B-spline (và hệ TPS), một luồng; [p50, p95] ms.
fn time(faces: &[Face], c: Config) -> [f64; 2] {
    let mut ms = Vec::new();
    for (_, t) in cases() {
        for f in faces {
            let ctl = f.controls(&t);
            let start = Instant::now();
            let b = Map::inverse(c.method, c.root_eps * c.root_eps, &ctl);
            black_box(Field::solve(&b, f.h, c.n));
            ms.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    [0.5, 0.95].map(|q| quantile(ms.clone(), q))
}

fn report() {
    let faces = faces();
    println!(
        "{} mặt × {} trường hợp; {} điểm điều khiển; px ở face_w = {FACE_W_PX}\n",
        faces.len(),
        cases().len(),
        faces[0].controls(&[0.0; 9]).len()
    );
    println!(
        "| Cấu hình | Ca | Năng lượng p50 | Gợn neo p95/max | Sai nội suy điểm p95/max | det nút | det giữa nút | Vi phạm: nút / giữa nút / tổng | λ_fold min | Sai lưới p95/max | f∘b MLS thuận: r ≤ 0,75 p95 / elip max | f∘b Newton max (ca không vi phạm) | f thuận − vị trí thật p95/max |"
    );
    println!("|{}", "---|".repeat(13));
    let method = |method| Config { method, ..LOCKED };
    let show = |name: &str, faces: &[Face], c: Config| {
        let rows = run(faces, c);
        summary(name, faces, &rows);
        rows
    };
    let tps = |root_eps| Config {
        root_eps,
        ..method(Method::Tps)
    };
    let square = method(Method::SimilarityW2);
    let locked = show("Similarity 65² √ε 0,002 (khóa)", &faces, LOCKED);
    let columns = [
        ("Rigid 65²", method(Method::Rigid)),
        ("TPS 65²", tps(0.0)),
        ("TPS 65² làm trơn 1e-4", tps(0.01)),
        ("Similarity w² 65²", square),
    ]
    .map(|(name, c)| (name, show(name, &faces, c)));
    for n in [33, 129] {
        show(&format!("Similarity {n}²"), &faces, Config { n, ..LOCKED });
        let c = Config { n, ..tps(0.01) };
        show(&format!("TPS {n}² làm trơn 1e-4"), &faces, c);
    }
    for root_eps in [0.001, 0.004, 0.008] {
        let c = Config { root_eps, ..LOCKED };
        show(&format!("Similarity √ε {root_eps}"), &faces, c);
    }
    let rescaled: Vec<Face> = r05_mls::face::faces()
        .into_iter()
        .map(Face::rescaled)
        .collect();
    let fixed = [
        ("Similarity 65², hệ số mới", LOCKED),
        ("Similarity w² 65², hệ số mới", square),
        ("TPS 65² làm trơn 1e-4, hệ số mới", tps(0.01)),
        ("TPS 65², hệ số mới", tps(0.0)),
    ]
    .map(|(name, c)| (name, show(name, &rescaled, c)));

    parts_table(
        [
            ("Mô hình d", column(&locked, |r| &r.parts_ideal)),
            ("Similarity: f thuận", column(&locked, |r| &r.parts_forward)),
            ("Similarity", column(&locked, |r| &r.parts_actual)),
        ]
        .into_iter()
        .chain(
            columns
                .iter()
                .map(|(n, rows)| (*n, column(rows, |r| &r.parts_actual))),
        ),
    );
    parts_table(
        fixed
            .iter()
            .map(|(n, rows)| (*n, column(rows, |r| &r.parts_actual))),
    );

    println!("\n| Giải lưới một luồng | p50 ms | p95 ms |\n|---|---|---|");
    for (name, c) in [
        ("Similarity", LOCKED),
        ("Rigid", method(Method::Rigid)),
        ("Similarity w²", square),
        ("TPS", tps(0.01)),
    ] {
        for n in [33, 65, 129] {
            let [a, b] = time(&faces, Config { n, ..c });
            println!("| {name} {n}² | {a:.2} | {b:.2} |");
        }
    }
    let ctl = faces[1].controls(&[1.0; 9]);
    let field = Field::solve(&Map::inverse(Method::Tps, 1e-4, &ctl), faces[1].h, 65);
    let ms = (0..200)
        .map(|_| {
            let start = Instant::now();
            for &p in &faces[1].pts {
                black_box(field.invert(black_box(p)));
            }
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    println!("| Newton 478 landmark | | {:.3} |", quantile(ms, 0.95));
}

/// % đổi của slider tương ứng, theo [slider đơn][mặt].
fn column(rows: &[Vec<Row>], pick: impl Fn(&Row) -> &[f64; 9]) -> Vec<Vec<f64>> {
    let part = |t: [f64; 9]| t.iter().position(|&x| x != 0.0).unwrap_or(0);
    cases()
        .iter()
        .take(SINGLES)
        .zip(rows)
        .map(|((_, t), r)| r.iter().map(|r| 100.0 * pick(r)[part(*t)]).collect())
        .collect()
}

fn parts_table<'a>(columns: impl Iterator<Item = (&'a str, Vec<Vec<f64>>)>) {
    let columns: Vec<_> = columns.collect();
    let names: Vec<_> = columns.iter().map(|c| c.0).collect();
    println!("\n% đổi bộ phận, trung vị 30 mặt [min; max]");
    println!("| Slider | Trần | {} |", names.join(" | "));
    println!("|{}", "---|".repeat(names.len() + 2));
    for (i, (name, _)) in cases().iter().take(SINGLES).enumerate() {
        print!("| {name} | {:.0} |", 100.0 * CAPS[i / 2]);
        for (_, v) in &columns {
            let q = |p| quantile(v[i].clone(), p);
            print!(" {:.1} [{:.1}; {:.1}] |", q(0.5), q(0.0), q(1.0));
        }
        println!();
    }
}

/// Bàn cờ 0,05·W lấy mẫu tại `b(v)`; chấm đỏ = điểm điều khiển đích.
fn grids(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    const W: usize = 700;
    std::fs::create_dir_all(dir)?;
    let face = &faces()[0];
    for (i, (name, t)) in cases().iter().enumerate() {
        for (m, eps) in [
            (Method::Similarity, 4e-6),
            (Method::Rigid, 4e-6),
            (Method::SimilarityW2, 4e-6),
            (Method::Tps, 1e-4),
        ] {
            let ctl = face.controls(t);
            let field = Field::solve(&Map::inverse(m, eps, &ctl), face.h, 65);
            let scale = 2.0 * field.half[0] / W as f64;
            let h = (2.0 * field.half[1] / scale) as usize;
            let mut img = Vec::with_capacity(W * h * 3);
            for y in 0..h {
                for x in 0..W {
                    let v = [
                        x as f64 * scale - field.half[0],
                        y as f64 * scale - field.half[1],
                    ];
                    let u = field.sample(v)[0];
                    let cell = [v[0] + u[0], v[1] + u[1]].map(|c| (c / 0.05).floor() as i64);
                    let g = if (cell[0] + cell[1]) % 2 == 0 {
                        225
                    } else {
                        90
                    };
                    img.extend([g; 3]);
                }
            }
            for c in &ctl {
                let x = ((c.q[0] + field.half[0]) / scale) as usize;
                let y = ((c.q[1] + field.half[1]) / scale) as usize;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    if x + dx < W && y + dy < h {
                        let o = ((y + dy) * W + x + dx) * 3;
                        img[o..o + 3].copy_from_slice(&[230, 0, 0]);
                    }
                }
            }
            let path = dir.join(format!("{i:02}-{m:?}.png"));
            println!("{} : {name}", path.display());
            let file = BufWriter::new(std::fs::File::create(path)?);
            let mut enc = png::Encoder::new(file, W as u32, h as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.write_header()?.write_image_data(&img)?;
        }
    }
    Ok(())
}
