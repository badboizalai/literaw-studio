//! SPEC-P10 TC-PERF-GEO-001 (REQ-P10-19, AC-P10-12): nạp DB lensfun ≤ 300 ms (lười, nền),
//! tìm profile ≤ 5 ms sau khi DB đã nạp. Ngân sách SPEC-P10 §5, đo bằng criterion.
//! Nạp đo cả DB đi kèm app (`resources/lensfun-db/`) lẫn XML tổng hợp ~400 lens.
#![allow(clippy::expect_used, clippy::cast_precision_loss)] // bench only

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::Path;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::optics::ExifLensQuery;
use literaw_core::optics::db::LensDb;

const LENS_COUNT: usize = 400;

/// DB tổng hợp: một camera (crop 1.5) và `LENS_COUNT` lens cùng mount, mỗi lens có calibration.
fn synthetic_db() -> String {
    let mut x = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<lensdatabase version="2">
  <mount><name>Acme X</name></mount>
  <camera><maker>Acme</maker><model>Acme One</model><mount>Acme X</mount><cropfactor>1.5</cropfactor></camera>
"#,
    );
    for i in 0..LENS_COUNT {
        let f0 = 16 + (i % 50) * 2;
        let _ = writeln!(
            x,
            "<lens><maker>Acme</maker><model>Zoom {i} {f0}-{}mm f/2.8</model>\
             <mount>Acme X</mount><cropfactor>1.5</cropfactor><calibration>\
             <distortion model=\"ptlens\" focal=\"{f0}\" a=\"0.01\" b=\"-0.02\" c=\"0.003\"/>\
             <vignetting model=\"pa\" focal=\"{f0}\" aperture=\"2.8\" distance=\"10\" k1=\"-0.5\" k2=\"0.1\" k3=\"-0.02\"/>\
             </calibration></lens>",
            f0 + 54,
        );
    }
    x.push_str("</lensdatabase>\n");
    x
}

fn bench_db(c: &mut Criterion) {
    let xml = synthetic_db();
    c.bench_function("optics_db_parse_400_lenses", |b| {
        b.iter(|| black_box(LensDb::parse(black_box(xml.as_bytes())).expect("parse")));
    });
}

fn bench_load_shipped(c: &mut Criterion) {
    let dirs = [Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/lensfun-db")];
    c.bench_function("optics_db_load_shipped", |b| {
        b.iter(|| {
            let (db, errors) = LensDb::load(black_box(&dirs));
            assert!(errors.is_empty() && !db.profiles().is_empty());
            db
        });
    });
}

fn bench_find(c: &mut Criterion) {
    let db = LensDb::parse(synthetic_db().as_bytes()).expect("parse");
    let query = ExifLensQuery {
        cam_maker: "Acme".into(),
        cam_model: "Acme One".into(),
        lens_model: Some("Zoom 200 40-94mm f/2.8".into()),
        focal_mm: Some(50.0),
        focal35_mm: None,
        aperture: Some(2.8),
        distance_m: None,
    };
    c.bench_function("optics_db_find_profile", |b| {
        b.iter(|| black_box(db.find(black_box(&query))));
    });
}

criterion_group!(benches, bench_db, bench_load_shipped, bench_find);
criterion_main!(benches);
