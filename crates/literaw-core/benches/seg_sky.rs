//! TC-PERF-SEG-001 (phần `classic_sky`): từ sRGB8 đến plane R8 trên CPU @2048.
#![allow(clippy::expect_used)] // benchmark

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, SamplingMode, criterion_group, criterion_main};
use literaw_core::analysis::seg::classic_sky;
use tokio_util::sync::CancellationToken;

const WIDTH: u32 = 2048;
const HEIGHT: u32 = 1365;

fn landscape() -> Vec<u8> {
    (0..HEIGHT)
        .flat_map(|y| {
            (0..WIDTH).flat_map(move |x| {
                let ridge = 530 + x.abs_diff(1000) / 9 + x.abs_diff(1450) % 59 / 3;
                let canopy = (1050..1580).contains(&x) && (290..406).contains(&y);
                let trunk = (1390..1450).contains(&x) && y >= 400;
                if y < ridge && !canopy && !trunk {
                    let gradient = u8::try_from(y / 8).expect("sky gradient");
                    [64 + gradient, 126 + gradient, 212 + gradient / 3]
                } else {
                    let noise = u8::try_from((x ^ y).wrapping_mul(2_654_435_761) >> 27)
                        .expect("5-bit noise");
                    [45 + noise, 65 + noise, 32 + noise]
                }
            })
        })
        .collect()
}

fn sky(c: &mut Criterion) {
    let rgb = landscape();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(8)
        .build()
        .expect("rayon pool");
    let cancel = CancellationToken::new();
    let run = || {
        pool.install(|| classic_sky(black_box(&rgb), WIDTH, HEIGHT, &cancel).expect("classic_sky"))
    };
    assert!(run().data.iter().any(|&v| v >= 128));

    c.benchmark_group("seg_sky")
        .sample_size(25)
        .sampling_mode(SamplingMode::Flat)
        .measurement_time(Duration::from_secs(3))
        .bench_function("classic_sky_2048_8t", |b| b.iter(run));
}

criterion_group!(benches, sky);
criterion_main!(benches);
