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
    /// Tệp có ghi tên lens trong EXIF/maker note (chốt tay theo CHG-0061, không suy từ parser).
    has_name: bool,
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
            "group,camera,lens,lens_source,db_lens,pair_in_db,has_name,g2,license,url,sha256" // cột cố định
        )
    );
    lines
        .map(|line| {
            assert!(!line.contains('"'), "không hỗ trợ ô có dấu nháy: {line}");
            let c: Vec<&str> = line.split(',').collect();
            assert_eq!(c.len(), 11, "{line}");
            assert!(matches!(c[5], "yes" | "no"), "pair_in_db lạ: {line}");
            assert!(matches!(c[6], "yes" | "no"), "has_name lạ: {line}");
            Row {
                group: c[0],
                camera: c[1],
                lens: c[2],
                db_lens: c[4],
                pair_in_db: c[5] == "yes",
                has_name: c[6] == "yes",
                license: c[8],
                url: c[9],
                sha256: c[10],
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
    // [in_db, named, code_only, correct, wrong, total]
    let mut groups: BTreeMap<&str, [usize; 6]> = BTreeMap::new();
    let mut guessed_no_db = Vec::new();
    let mut guessed_code_only = Vec::new();
    for r in &rows {
        let expected = format!("lf:{}", r.db_lens);
        assert!(
            r.db_lens.is_empty() || db.profiles().iter().any(|p| p.id == expected),
            "nhãn không có trong DB: {expected}"
        );
        let [in_db, named, code_only, correct, wrong, total] = groups.entry(r.group).or_default();
        *in_db += usize::from(r.pair_in_db);
        *named += usize::from(r.pair_in_db && r.has_name);
        *code_only += usize::from(r.pair_in_db && !r.has_name);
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
        let query = ExifLensQuery::from(&meta);
        let got = db.find(&query).map(|m| m.profile_id);
        let right = got.as_ref() == Some(&expected);
        *total += 1;
        *correct += usize::from(r.pair_in_db && r.has_name && right);
        *wrong += usize::from(got.is_some() && !right);
        if r.db_lens.is_empty() && got.is_some() {
            guessed_no_db.push(r.lens);
        }
        if !r.has_name && got.is_some() {
            guessed_code_only.push(r.lens);
        }
        if (r.pair_in_db && r.has_name) != right {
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

    report_and_assert(&groups, &guessed_no_db, &guessed_code_only);
}

fn report_and_assert(
    groups: &BTreeMap<&str, [usize; 6]>,
    guessed_no_db: &[&str],
    guessed_code_only: &[&str],
) {
    let mut sum = [0; 6];
    for (group, n) in groups {
        println!(
            "{group}: có tên {}/{}, chỉ có mã số {}, toàn bộ {}/{}, sai {}/{}",
            n[3], n[1], n[2], n[3], n[0], n[4], n[5]
        );
        for (s, v) in sum.iter_mut().zip(n) {
            *s += v;
        }
    }
    let [in_db, named, code_only, correct, wrong, total] = sum;
    let tenths = |a: usize, b: usize| (a * 1000 + b / 2) / b;
    assert!(total >= 100, "chỉ đọc được {total} RAW");
    assert!(named > 0, "không có tệp có tên trong DB");
    let named_p = tenths(correct, named);
    let all_p = tenths(correct, in_db);
    println!(
        "tổng: có tên {correct}/{named} ({}.{} %), chỉ có mã số {code_only}, toàn bộ {correct}/{in_db} ({}.{} %), sai {wrong}/{total}",
        named_p / 10,
        named_p % 10,
        all_p / 10,
        all_p % 10,
    );
    // AC-P10-02 (CHG-0061): đúng ≥ 80 % trên cặp có trong DB và có tên lens, sai ≤ 2 % trên cả bộ
    assert!(
        correct * 100 >= named * 80,
        "đúng có tên {correct}/{named} < 80 % (toàn bộ {correct}/{in_db})"
    );
    assert!(wrong * 100 <= total * 2, "sai {wrong}/{total} > 2 %");
    assert!(
        guessed_no_db.is_empty(),
        "DB không có lens mà vẫn khớp: {guessed_no_db:?}"
    );
    assert!(
        guessed_code_only.is_empty(),
        "tệp chỉ có mã số mà vẫn khớp: {guessed_code_only:?}"
    );
}
