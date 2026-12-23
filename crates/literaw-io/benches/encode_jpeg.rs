//! TC-PERF-EXP-003: 24 MP JPEG q92 fed in bands, up to the compressed buffer (no disk write).
//! Budget ≤ 250 ms.
#![allow(clippy::cast_possible_truncation, clippy::expect_used)]

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::{Encoder, RowInfo, RowSink};
use literaw_io::export::metadata::EncodedMetadata;
use literaw_io::export::parse;

const W: usize = 6000;
const H: usize = 4000;
const BAND: usize = 512;

fn bench(c: &mut Criterion) {
    // Gradient plus noise so the entropy coder does real work (same as the T-P12-01 spike).
    let mut seed = 1u32;
    let pixels: Vec<u8> = (0..W * H * 3)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / 3 % W) * 224 / W) as u8 + (seed >> 27) as u8
        })
        .collect();
    let settings = parse(
        &serde_json::json!({
            "format": { "kind": "jpeg", "quality": 92 },
            "colorSpace": "srgb",
            "destination": { "kind": "sameAsSource" },
        }),
        false,
    )
    .expect("settings");
    let dir = std::env::temp_dir();
    let name = format!("literaw-bench-{}.jpg", std::process::id());
    let mut enc = JpegEncoder::new_temp(&dir, &name, &settings, &[], &EncodedMetadata::default())
        .expect("temp file");
    let info = RowInfo {
        width: W as u32,
        height: H as u32,
        channels: 3,
        bits: 8,
    };

    let mut group = c.benchmark_group("encode_jpeg");
    group.sample_size(10);
    group.bench_function("24mp_q92", |b| {
        b.iter(|| {
            enc.begin(info).expect("begin");
            for (i, band) in pixels.chunks(W * 3 * BAND).enumerate() {
                let rows = (band.len() / (W * 3)) as u32;
                enc.push_band((i * BAND) as u32, rows, band).expect("band");
            }
            enc.finish().expect("finish");
        });
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
