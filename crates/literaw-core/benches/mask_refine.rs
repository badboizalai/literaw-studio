//! TC-PERF-PARSE-001 (phần tinh biên): joint bilateral mọi lớp ở mask res 4096×2731, pool 8 luồng.
//! Ngân sách CPU ≤ 900 ms (SPEC-M04 §5).
#![allow(clippy::expect_used, clippy::cast_precision_loss)] // bench only

use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use literaw_core::mask::refine::joint_bilateral_quarter;

const THREADS: usize = 8;
const W: u32 = 4096;
const H: u32 = 2731;
/// face_skin, body_skin, clothes, others ở `r` lớn nhất; hair ở `r` lớn nhất của tóc (plan §2.6).
const RADII: [f32; 5] = [32.0, 32.0, 32.0, 32.0, 24.0];

fn mask_refine(c: &mut Criterion) {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(THREADS)
        .build()
        .expect("rayon pool");
    let xy = || (0..H).flat_map(|y| (0..W).map(move |x| (x as f32, y as f32)));
    let guide: Vec<[f32; 3]> = xy()
        .map(|(x, y)| {
            let s = (x * 0.013).sin() * (y * 0.017).cos();
            [0.6 + 0.2 * s, 0.04 * s, 0.05 - 0.03 * s]
        })
        .collect();
    // xấu nhất: dốc mềm khắp khung, không khối nào phẳng
    let ramps: Vec<Vec<f32>> = (0..RADII.len())
        .map(|i| {
            let f = 0.002 * (i + 1) as f32;
            xy().map(|(x, y)| 0.5 + 0.5 * ((x + 0.5 * y) * f).sin())
                .collect()
        })
        .collect();
    // chân dung: elip (tâm, bán trục) theo lớp, biên mềm ~64 px như xác suất 256² phóng lên 4096
    let shapes: [[f32; 4]; 5] = [
        [2048.0, 1100.0, 500.0, 680.0],
        [2048.0, 1900.0, 420.0, 400.0],
        [2048.0, 2700.0, 1500.0, 700.0],
        [600.0, 2300.0, 300.0, 300.0],
        [2048.0, 900.0, 720.0, 800.0],
    ];
    let portrait: Vec<Vec<f32>> = shapes
        .iter()
        .map(|&[cx, cy, rx, ry]| {
            xy().map(|(x, y)| {
                let d = (1.0 - ((x - cx) / rx).hypot((y - cy) / ry)) * rx.min(ry);
                (0.5 + d / 64.0).clamp(0.0, 1.0)
            })
            .collect()
        })
        .collect();
    let mut group = c.benchmark_group("mask_refine");
    group.sample_size(20);
    for (name, planes) in [("worst", ramps), ("portrait", portrait)] {
        group.bench_function(format!("quarter_5planes_4096_8t/{name}"), |b| {
            b.iter_batched_ref(
                || planes.clone(),
                |planes| {
                    let mut p: Vec<(&mut [f32], f32)> = planes
                        .iter_mut()
                        .map(Vec::as_mut_slice)
                        .zip(RADII)
                        .collect();
                    pool.install(|| joint_bilateral_quarter(&mut p, black_box(&guide), W, H));
                },
                BatchSize::PerIteration,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, mask_refine);
criterion_main!(benches);
