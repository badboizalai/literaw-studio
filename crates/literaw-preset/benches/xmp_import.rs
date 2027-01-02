//! TC-PERF-XMP-001: single-file parse + map at the 64 KiB boundary.

use std::hint::black_box;
use std::time::{Duration, Instant};

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_preset::xmp::import_xmp;

fn bench(c: &mut Criterion) {
    let mut xmp = String::from(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description crs:WhiteBalance="Custom" crs:Temperature="5200" crs:Exposure2012="0.35" crs:Clarity2012="45" crs:LensProfileEnable="True" crs:Sharpness="50" crs:GrainSize="25">"#,
    );
    let tail = "</rdf:Description></rdf:RDF>";
    let entry = "<crs:Unknown>unmapped input</crs:Unknown>";
    while xmp.len() + entry.len() + tail.len() <= 64 * 1024 {
        xmp.push_str(entry);
    }
    xmp.extend(std::iter::repeat_n(' ', 64 * 1024 - xmp.len() - tail.len()));
    xmp.push_str(tail);
    let run = || import_xmp(black_box(xmp.as_bytes()), "bench.xmp");
    assert!(run().is_ok_and(|result| result.preset.is_some()));
    c.bench_function("xmp_import_64_kib", |b| b.iter(&run));

    // Criterion's interval estimates the mean. Record per-file timings for the p95 budget.
    let mut samples: Vec<Duration> = (0..1000)
        .map(|_| {
            let start = Instant::now();
            let result = black_box(run());
            let elapsed = start.elapsed();
            assert!(result.is_ok());
            elapsed
        })
        .collect();
    samples.sort_unstable();
    eprintln!(
        "xmp_import_64_kib: p95 = {:?} (1000 single-file samples)",
        samples[949]
    );

    // Core of the batch job: read + parse + map. Saving presets lives in literaw-app.
    let dir = std::env::temp_dir().join(format!("literaw-xmp-bench-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let paths: Vec<_> = (0..100).map(|i| dir.join(format!("{i}.xmp"))).collect();
    assert!(paths.iter().all(|path| std::fs::write(path, &xmp).is_ok()));
    let start = Instant::now();
    for path in &paths {
        let imported = std::fs::read(path)
            .ok()
            .and_then(|bytes| import_xmp(black_box(&bytes), "bench.xmp").ok());
        assert!(black_box(imported).is_some_and(|result| result.preset.is_some()));
    }
    let elapsed = start.elapsed();
    let _ = std::fs::remove_dir_all(&dir);
    eprintln!("xmp_import_batch_100: {elapsed:?} (100 files of 64 KiB, one thread)");
    assert!(
        elapsed <= Duration::from_secs(3),
        "batch budget (AC-L02-12)"
    );
}

criterion_group!(benches, bench);
criterion_main!(benches);
