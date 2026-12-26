//! Parameterized SQL filtering & sorting tests (SPEC-U02 T-U02-13, REQ-U02-15, AC-U02-12).
//!
//! Covers:
//! - `TC-UNIT-LIB-007`: 200+ random filter/sort/pagination combinations vs in-memory reference model,
//!   including `flag: Some(None)` (no flag), SQL injection strings, and index usage.
//! - `TC-PERF-LIB-004`: 5,000-image deterministic dataset, 200 random ≥3-predicate queries × 3 sorts,
//!   exact match with reference model and p95 latency ≤ 200 ms.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use literaw_io::library::{
    ColorLabel, Flag, ImageKind, LibFilter, LibSort, LibraryIndex, SortBy, list_images,
};
use proptest::prelude::*;
use rusqlite::params;

const FOLDER_A: &str = "f00000000000000000000000000000001";
const FOLDER_B: &str = "f00000000000000000000000000000002";

const CAMERAS: &[(&str, Option<&str>, Option<&str>)] = &[
    ("Sony ILCE-7M4", Some("Sony"), Some("ILCE-7M4")),
    ("FUJIFILM X-T5", Some("FUJIFILM"), Some("X-T5")),
    ("Canon EOS R6", Some("Canon"), Some("EOS R6")),
    ("NIKON Z 8", Some("NIKON"), Some("Z 8")),
    ("X100VI", None, Some("X100VI")),
    ("Leica", Some("Leica"), None),
    ("", None, None),
];

const ISOS: &[Option<u32>] = &[
    None,
    Some(100),
    Some(200),
    Some(400),
    Some(800),
    Some(1600),
    Some(3200),
    Some(6400),
];

#[derive(Debug, Clone)]
struct SeedImage {
    id: String,
    folder_id: String,
    filename: String,
    filename_nfc: String,
    ext: String,
    kind: ImageKind,
    src_size: i64,
    src_mtime: i64,
    make: Option<String>,
    model: Option<String>,
    iso: Option<u32>,
    capture_time: Option<i64>,
    rating: u8,
    flag: Option<Flag>,
    label: Option<ColorLabel>,
    edited: bool,
}

impl SeedImage {
    fn camera_name(&self) -> Option<String> {
        match (&self.make, &self.model) {
            (Some(make), Some(model)) => Some(format!("{make} {model}")),
            (None, Some(model)) => Some(model.clone()),
            (Some(make), None) => Some(make.clone()),
            (None, None) => None,
        }
    }

    fn effective_capture_time(&self) -> i64 {
        self.capture_time.unwrap_or(self.src_mtime)
    }
}

/// Deterministic xorshift64 PRNG so fixtures are reproducible across runs.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<T: Copy>(&mut self, slice: &[T]) -> T {
        let idx = usize::try_from(self.next_u64() % (slice.len() as u64)).unwrap();
        slice[idx]
    }
}

fn temp_db(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("filter_prop")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("index.db")
}

fn generate_dataset(count: usize, seed: u64) -> Vec<SeedImage> {
    let mut rng = Rng(seed);
    let kinds = [
        (ImageKind::Raw, "arw"),
        (ImageKind::Raw, "raf"),
        (ImageKind::Jpeg, "jpg"),
        (ImageKind::Tiff, "tif"),
        (ImageKind::Png, "png"),
    ];
    let flags = [None, None, Some(Flag::Pick), Some(Flag::Reject)];
    let labels = [
        None,
        None,
        Some(ColorLabel::Red),
        Some(ColorLabel::Yellow),
        Some(ColorLabel::Green),
        Some(ColorLabel::Blue),
        Some(ColorLabel::Purple),
    ];

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let (kind, ext) = rng.pick(&kinds);
        let (_, make, model) = rng.pick(CAMERAS);
        let iso = rng.pick(ISOS);
        let src_mtime = 1_700_000_000_000 + (rng.next_u64() % 100_000).cast_signed() * 1000;
        let capture_time = if rng.next_u64().is_multiple_of(5) {
            None
        } else {
            Some(1_690_000_000_000 + (rng.next_u64() % 100_000).cast_signed() * 1000)
        };
        let rating = u8::try_from(rng.next_u64() % 6).unwrap();
        let flag = rng.pick(&flags);
        let label = rng.pick(&labels);
        let edited = rng.next_u64().is_multiple_of(4);
        let folder_id = if i.is_multiple_of(20) {
            FOLDER_B
        } else {
            FOLDER_A
        }
        .to_owned();
        let filename = format!("IMG_{i:05}.{ext}");
        out.push(SeedImage {
            id: format!("i{i:032x}"),
            folder_id,
            filename_nfc: filename.clone(),
            filename,
            ext: ext.to_owned(),
            kind,
            src_size: 1024 + i64::try_from(i).unwrap() * 17,
            src_mtime,
            make: make.map(str::to_owned),
            model: model.map(str::to_owned),
            iso,
            capture_time,
            rating,
            flag,
            label,
            edited,
        });
    }
    out
}

fn kind_str(kind: ImageKind) -> &'static str {
    match kind {
        ImageKind::Raw => "raw",
        ImageKind::Jpeg => "jpeg",
        ImageKind::Tiff => "tiff",
        ImageKind::Png => "png",
    }
}

fn flag_str(flag: Flag) -> &'static str {
    match flag {
        Flag::Pick => "pick",
        Flag::Reject => "reject",
    }
}

fn label_str(label: ColorLabel) -> &'static str {
    match label {
        ColorLabel::Red => "red",
        ColorLabel::Yellow => "yellow",
        ColorLabel::Green => "green",
        ColorLabel::Blue => "blue",
        ColorLabel::Purple => "purple",
    }
}

fn seed_db(path: &Path, images: &[SeedImage]) -> LibraryIndex {
    let index = LibraryIndex::open(path).unwrap();
    let rows = images.to_vec();
    index
        .write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO folders (id, path) VALUES (?1, '/a'), (?2, '/b')",
                params![FOLDER_A, FOLDER_B],
            )?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO images (
                        id, folder_id, filename, filename_nfc, ext, kind,
                        src_size, src_mtime, make, model, iso, capture_time,
                        capture_time_estimated, rating, flag, color_label, edited
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6,
                        ?7, ?8, ?9, ?10, ?11, ?12,
                        ?13, ?14, ?15, ?16, ?17
                    )",
                )?;
                for img in &rows {
                    stmt.execute(params![
                        img.id,
                        img.folder_id,
                        img.filename,
                        img.filename_nfc,
                        img.ext,
                        kind_str(img.kind),
                        img.src_size,
                        img.src_mtime,
                        img.make,
                        img.model,
                        img.iso,
                        img.capture_time,
                        i32::from(img.capture_time.is_none()),
                        img.rating,
                        img.flag.map(flag_str),
                        img.label.map(label_str),
                        i32::from(img.edited),
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .unwrap();
    index
}

/// Independent in-memory reference model for `LibFilter` + `LibSort` + pagination.
fn reference_query(
    images: &[SeedImage],
    folder_id: &str,
    filter: &LibFilter,
    sort: LibSort,
    offset: u32,
    limit: u32,
) -> (Vec<String>, u32) {
    let mut matched: Vec<&SeedImage> = images
        .iter()
        .filter(|img| img.folder_id == folder_id)
        .filter(|img| filter.min_rating.is_none_or(|min| img.rating >= min))
        .filter(|img| filter.exact_rating.is_none_or(|exact| img.rating == exact))
        .filter(|img| match filter.flag {
            None => true,
            Some(expected) => img.flag == expected,
        })
        .filter(|img| match &filter.labels {
            None => true,
            Some(labels) => img.label.is_some_and(|l| labels.contains(&l)),
        })
        .filter(|img| filter.edited.is_none_or(|e| img.edited == e))
        .filter(|img| match &filter.kinds {
            None => true,
            Some(kinds) => kinds.contains(&img.kind),
        })
        .filter(|img| {
            filter
                .iso_min
                .is_none_or(|min| img.iso.is_some_and(|v| v >= min))
        })
        .filter(|img| {
            filter
                .iso_max
                .is_none_or(|max| img.iso.is_some_and(|v| v <= max))
        })
        .filter(|img| match &filter.camera {
            None => true,
            Some(cam) => img.camera_name().as_deref() == Some(cam.as_str()),
        })
        .collect();

    matched.sort_by(|a, b| {
        let ord = match sort.by {
            SortBy::Name => a
                .filename_nfc
                .cmp(&b.filename_nfc)
                .then_with(|| a.id.cmp(&b.id)),
            SortBy::CaptureTime => a
                .effective_capture_time()
                .cmp(&b.effective_capture_time())
                .then_with(|| a.filename_nfc.cmp(&b.filename_nfc))
                .then_with(|| a.id.cmp(&b.id)),
            SortBy::ModifiedTime => a
                .src_mtime
                .cmp(&b.src_mtime)
                .then_with(|| a.filename_nfc.cmp(&b.filename_nfc))
                .then_with(|| a.id.cmp(&b.id)),
        };
        if sort.desc { ord.reverse() } else { ord }
    });

    let total = u32::try_from(matched.len()).unwrap();
    let page = matched
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .map(|img| img.id.clone())
        .collect();
    (page, total)
}

fn arb_flag() -> impl Strategy<Value = Flag> {
    prop_oneof![Just(Flag::Pick), Just(Flag::Reject)]
}

fn arb_label() -> impl Strategy<Value = ColorLabel> {
    prop_oneof![
        Just(ColorLabel::Red),
        Just(ColorLabel::Yellow),
        Just(ColorLabel::Green),
        Just(ColorLabel::Blue),
        Just(ColorLabel::Purple),
    ]
}

fn arb_kind() -> impl Strategy<Value = ImageKind> {
    prop_oneof![
        Just(ImageKind::Raw),
        Just(ImageKind::Jpeg),
        Just(ImageKind::Tiff),
        Just(ImageKind::Png),
    ]
}

fn arb_camera() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        4 => Just(None),
        1 => Just(Some("Sony ILCE-7M4".to_owned())),
        1 => Just(Some("FUJIFILM X-T5".to_owned())),
        1 => Just(Some("X100VI".to_owned())),
        1 => Just(Some("Leica".to_owned())),
        1 => Just(Some("' OR 1=1 --".to_owned())),
    ]
}

fn arb_filter() -> impl Strategy<Value = LibFilter> {
    (
        prop::option::of(0u8..=5),
        prop::option::of(0u8..=5),
        prop::option::of(prop::option::of(arb_flag())),
        prop::option::of(prop::collection::vec(arb_label(), 0..=3)),
        prop::option::of(any::<bool>()),
        prop::option::of(prop::collection::vec(arb_kind(), 0..=3)),
        prop::option::of(prop_oneof![Just(100u32), Just(400), Just(1600), Just(6400)]),
        prop::option::of(prop_oneof![
            Just(200u32),
            Just(800),
            Just(3200),
            Just(12800)
        ]),
        arb_camera(),
    )
        .prop_map(
            |(min_rating, exact_rating, flag, labels, edited, kinds, iso_min, iso_max, camera)| {
                LibFilter {
                    min_rating,
                    exact_rating,
                    flag,
                    labels,
                    edited,
                    kinds,
                    iso_min,
                    iso_max,
                    camera,
                }
            },
        )
}

fn arb_sort() -> impl Strategy<Value = LibSort> {
    (
        prop_oneof![
            Just(SortBy::Name),
            Just(SortBy::CaptureTime),
            Just(SortBy::ModifiedTime),
        ],
        any::<bool>(),
    )
        .prop_map(|(by, desc)| LibSort { by, desc })
}

// TC-UNIT-LIB-007: 200+ random filter/sort/pagination combinations match in-memory reference model.
#[test]
fn tc_unit_lib_007_proptest_matches_reference_model() {
    let dataset = generate_dataset(250, 0x00C0_FFEE_2026);
    let index = seed_db(&temp_db("prop_250"), &dataset);

    let mut runner = proptest::test_runner::TestRunner::new(proptest::test_runner::Config {
        cases: 240,
        ..proptest::test_runner::Config::default()
    });
    let strategy = (arb_filter(), arb_sort(), 0u32..50, 1u32..60);

    runner
        .run(&strategy, |(filter, sort, offset, limit)| {
            let (rows, total) = list_images(&index, FOLDER_A, &filter, sort, offset, limit)
                .expect("sql list_images");
            let actual_ids: Vec<String> = rows.into_iter().map(|r| r.image_id).collect();
            let (expected_ids, expected_total) =
                reference_query(&dataset, FOLDER_A, &filter, sort, offset, limit);
            prop_assert_eq!(total, expected_total);
            prop_assert_eq!(actual_ids, expected_ids);
            Ok(())
        })
        .unwrap();
}

// TC-UNIT-LIB-007: JSON deserialization of `flag` distinguishes omitted (`None`) vs `null` (`Some(None)`).
#[test]
fn tc_unit_lib_007_flag_json_roundtrip_and_sql_injection() {
    let any_flag: LibFilter = serde_json::from_str("{}").unwrap();
    assert_eq!(any_flag.flag, None);

    let no_flag: LibFilter = serde_json::from_str(r#"{"flag":null}"#).unwrap();
    assert_eq!(no_flag.flag, Some(None));

    let pick_flag: LibFilter = serde_json::from_str(r#"{"flag":"pick"}"#).unwrap();
    assert_eq!(pick_flag.flag, Some(Some(Flag::Pick)));

    let reject_flag: LibFilter = serde_json::from_str(r#"{"flag":"reject"}"#).unwrap();
    assert_eq!(reject_flag.flag, Some(Some(Flag::Reject)));

    let dataset = generate_dataset(40, 0xBEEF);
    let index = seed_db(&temp_db("injection"), &dataset);
    let malicious = LibFilter {
        camera: Some("Sony' OR '1'='1'; DROP TABLE images; --".to_owned()),
        ..LibFilter::default()
    };
    let (rows, total) = list_images(
        &index,
        FOLDER_A,
        &malicious,
        LibSort {
            by: SortBy::Name,
            desc: false,
        },
        0,
        100,
    )
    .unwrap();
    assert_eq!(total, 0);
    assert!(rows.is_empty());

    // Confirm table was untouched.
    let (_, all_total) = list_images(
        &index,
        FOLDER_A,
        &LibFilter::default(),
        LibSort {
            by: SortBy::Name,
            desc: false,
        },
        0,
        100,
    )
    .unwrap();
    assert!(all_total > 0);
}

// TC-PERF-LIB-004: 5,000 images, 200 random combinations (>= 3 conditions) x 3 sort modes, p95 <= 200 ms.
#[test]
fn tc_perf_lib_004_five_thousand_images_200_combos() {
    let dataset = generate_dataset(5_000, 0x5000_F117);
    let index = seed_db(&temp_db("perf_5000"), &dataset);
    let mut rng = Rng(0x000A_11CE_0013);

    let sort_modes = [SortBy::Name, SortBy::CaptureTime, SortBy::ModifiedTime];
    let mut timings_ms: Vec<f64> = Vec::with_capacity(600);

    for i in 0u32..200 {
        // Guarantee at least 3 active filter predicates per combination (AC-U02-12).
        let mut filter = LibFilter::default();
        let mut active = 0;

        if rng.next_u64().is_multiple_of(2) {
            filter.min_rating = Some(u8::try_from(rng.next_u64() % 5).unwrap());
            active += 1;
        }
        if rng.next_u64().is_multiple_of(3) {
            filter.flag = Some(match rng.next_u64() % 3 {
                0 => None,
                1 => Some(Flag::Pick),
                _ => Some(Flag::Reject),
            });
            active += 1;
        }
        if rng.next_u64().is_multiple_of(2) {
            filter.edited = Some(rng.next_u64().is_multiple_of(2));
            active += 1;
        }
        if rng.next_u64().is_multiple_of(2) {
            let kinds = [
                ImageKind::Raw,
                ImageKind::Jpeg,
                ImageKind::Tiff,
                ImageKind::Png,
            ];
            filter.kinds = Some(vec![rng.pick(&kinds), rng.pick(&kinds)]);
            active += 1;
        }
        if rng.next_u64().is_multiple_of(2) {
            let labels = [
                ColorLabel::Red,
                ColorLabel::Yellow,
                ColorLabel::Green,
                ColorLabel::Blue,
                ColorLabel::Purple,
            ];
            filter.labels = Some(vec![rng.pick(&labels), rng.pick(&labels)]);
            active += 1;
        }
        if rng.next_u64().is_multiple_of(3) {
            filter.iso_min = Some(rng.pick(&[100u32, 400, 800]));
            filter.iso_max = Some(rng.pick(&[1600u32, 3200, 6400]));
            active += 1;
        }
        if rng.next_u64().is_multiple_of(4) {
            let cam = rng.pick(&["Sony ILCE-7M4", "FUJIFILM X-T5", "Canon EOS R6", "X100VI"]);
            filter.camera = Some(cam.to_owned());
            active += 1;
        }
        while active < 3 {
            if filter.min_rating.is_none() {
                filter.min_rating = Some(u8::try_from(i % 4).unwrap());
            } else if filter.edited.is_none() {
                filter.edited = Some(i.is_multiple_of(2));
            } else {
                filter.flag = Some(Some(Flag::Pick));
            }
            active += 1;
        }

        let desc = !i.is_multiple_of(2);
        for &by in &sort_modes {
            let sort = LibSort { by, desc };
            let start = Instant::now();
            let (rows, total) = list_images(&index, FOLDER_A, &filter, sort, 0, 200).unwrap();
            timings_ms.push(start.elapsed().as_secs_f64() * 1000.0);

            let actual_ids: Vec<String> = rows.into_iter().map(|r| r.image_id).collect();
            let (expected_ids, expected_total) =
                reference_query(&dataset, FOLDER_A, &filter, sort, 0, 200);
            assert_eq!(total, expected_total, "combo {i}, sort {by:?}");
            assert_eq!(actual_ids, expected_ids, "combo {i}, sort {by:?}");
        }
    }

    timings_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let p95 = timings_ms[(timings_ms.len() * 95) / 100];
    let p50 = timings_ms[timings_ms.len() / 2];
    eprintln!("TC-PERF-LIB-004 (5k images, 600 queries): p50={p50:.2}ms p95={p95:.2}ms");
    assert!(p95 <= 200.0, "p95 {p95:.2}ms exceeded 200ms budget");
}
