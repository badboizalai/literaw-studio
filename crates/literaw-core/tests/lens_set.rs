//! SPEC-P10 AC-P10-02: khớp lens trên RAW thật (LENS-SET, `testdata/optics/lens_set.csv`).
//! Nhãn lens lấy từ bản exiv2 do raw.pixls.us công bố, `db_lens` tra tay trong XML; không qua `LibRaw`/matcher.
//!
//! Tải tệp: `python3 tools/fetch-testdata/lens_set.py`, rồi
//! `cargo test -p literaw-core --test lens_set -- --include-ignored --nocapture`.

#![allow(clippy::expect_used, clippy::print_stdout)] // test: in báo cáo tỉ lệ

use literaw_core::optics::ExifLensQuery;
use literaw_core::optics::db::LensDb;
use literaw_raw::source::{DecodeLimits, RawSource};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

const LENS_SET: &str = include_str!("../../../testdata/optics/lens_set.csv");
const DB_DIR: &str = "lensfun-db-v0.3.4";

struct Row<'a> {
    group: &'a str,
    camera: &'a str,
    lens: &'a str,
    /// `hãng/tên` trong DB; rỗng ⇒ DB không có lens này.
    db_lens: &'a str,
    /// Cả máy lẫn lens có trong DB và crop hiệu chuẩn dùng được (REQ-P10-02).
    pair_in_db: bool,
    license: &'a str,
    url: &'a str,
    sha256: &'a str,
}

impl Row<'_> {
    fn path(&self, dir: &Path) -> PathBuf {
        let ext = self.url.rsplit('.').next().unwrap_or_default();
        dir.join(format!("{}.{}", self.sha256, ext.to_uppercase()))
    }
}

fn rows() -> Vec<Row<'static>> {
    let mut lines = LENS_SET.lines();
    assert_eq!(
        lines.next(),
        Some(
            "group,camera,lens,lens_source,db_lens,pair_in_db,g2,license,url,sha256" // cột cố định
        )
    );
    lines
        .map(|line| {
            assert!(!line.contains('"'), "không hỗ trợ ô có dấu nháy: {line}");
            let c: Vec<&str> = line.split(',').collect();
            assert_eq!(c.len(), 10, "{line}");
            Row {
                group: c[0],
                camera: c[1],
                lens: c[2],
                db_lens: c[4],
                pair_in_db: c[5] == "yes",
                license: c[7],
                url: c[8],
                sha256: c[9],
            }
        })
        .collect()
}

#[test]
fn lens_set_covers_seven_groups_with_cc0_files() {
    let rows = rows();
    assert!(rows.len() >= 100, "{}", rows.len());
    let groups: BTreeSet<&str> = rows.iter().map(|r| r.group).collect();
    let dec_022 = [
        "canon",
        "dng",
        "fuji",
        "nikon",
        "olympus",
        "panasonic",
        "sony",
    ];
    assert!(groups.iter().eq(dec_022.iter()), "{groups:?}");
    for r in &rows {
        assert_eq!(r.license, "CC0-1.0", "{}", r.url);
        assert!(!r.pair_in_db || !r.db_lens.is_empty(), "{}", r.url);
    }
}

// TC-INT-OPT-001
#[test]
#[ignore = "needs ~2.5 GB of CC0 RAW files: run tools/fetch-testdata/lens_set.py first (nightly CI)"]
fn auto_match_rates_on_real_raw() {
    let dir = std::env::var_os("LITERAW_LENS_SET").map_or_else(
        || {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            PathBuf::from(home.expect("HOME")).join("literaw-samples/pixls")
        },
        PathBuf::from,
    );
    let rows = rows();
    let missing = rows.iter().filter(|r| !r.path(&dir).is_file()).count();
    assert_eq!(
        missing,
        0,
        "thiếu {missing}/{} RAW trong {}: chạy tools/fetch-testdata/lens_set.py",
        rows.len(),
        dir.display()
    );
    let (db, errors) = LensDb::load(&[dir.join(DB_DIR)]);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!db.profiles().is_empty(), "thiếu {DB_DIR}");

    let limits = DecodeLimits::default();
    let mut groups: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    let mut guessed = Vec::new();
    for r in &rows {
        let expected = format!("lf:{}", r.db_lens);
        assert!(
            r.db_lens.is_empty() || db.profiles().iter().any(|p| p.id == expected),
            "nhãn không có trong DB: {expected}"
        );
        let [in_db, correct, wrong, total] = groups.entry(r.group).or_default();
        *in_db += usize::from(r.pair_in_db);
        let meta = RawSource::open(&r.path(&dir), &limits, &CancellationToken::new())
            .and_then(|src| literaw_raw::meta::metadata(&src, &limits, false));
        // tệp LibRaw không mở được: tính là không khớp, và không làm loãng mẫu số của tỉ lệ sai
        let meta = match meta {
            Ok(m) => m,
            Err(e) => {
                println!(
                    "{} | {} | {} | không đọc được: {e}",
                    r.group, r.camera, r.lens
                );
                continue;
            }
        };
        let query = ExifLensQuery {
            cam_maker: meta.make,
            cam_model: meta.model,
            lens_model: meta.lens.and_then(|l| l.model),
            focal_mm: meta.exposure.focal_mm.map(f64::from),
            focal35_mm: meta.exposure.focal_35mm.map(f64::from),
            aperture: meta.exposure.f_number.map(f64::from),
            distance_m: None,
        };
        let got = db.find(&query).map(|m| m.profile_id);
        let right = got.as_ref() == Some(&expected);
        *total += 1;
        *correct += usize::from(r.pair_in_db && right);
        *wrong += usize::from(got.is_some() && !right);
        if r.db_lens.is_empty() && got.is_some() {
            guessed.push(r.lens);
        }
        if r.pair_in_db != right {
            println!(
                "{} | {} | {} | EXIF {:?} {:?} {:?} @{:?} | {} | {got:?}",
                r.group,
                r.camera,
                r.lens,
                query.cam_maker,
                query.cam_model,
                query.lens_model,
                query.focal_mm,
                if r.pair_in_db {
                    r.db_lens
                } else {
                    "(không có cặp)"
                },
            );
        }
    }

    let mut sum = [0; 4];
    for (group, n) in &groups {
        println!("{group}: đúng {}/{}, sai {}/{}", n[1], n[0], n[2], n[3]);
        for (s, v) in sum.iter_mut().zip(n) {
            *s += v;
        }
    }
    let [in_db, correct, wrong, total] = sum;
    println!("tổng: đúng {correct}/{in_db}, sai {wrong}/{total}");
    assert!(total >= 100, "chỉ đọc được {total} RAW");
    // AC-P10-02: đúng ≥ 80 % trên cặp có trong DB, sai ≤ 2 % trên cả bộ
    assert!(correct * 100 >= in_db * 80, "đúng {correct}/{in_db} < 80 %");
    assert!(wrong * 100 <= total * 2, "sai {wrong}/{total} > 2 %");
    assert!(
        guessed.is_empty(),
        "DB không có lens mà vẫn khớp: {guessed:?}"
    );
}
