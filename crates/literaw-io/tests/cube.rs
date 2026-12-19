//! SPEC-P08 T-P08-02: parser + writer `.cube`. CUBE-SET được sinh tại chỗ (không tải LUT ngoài).

// So sánh float chính xác là chủ ý: round-trip phải bit-identical.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use std::fmt::Write as _;

use literaw_color::lut::{CubeFile, Lut1d, Lut3d, LutError, LutErrorReason, LutLimits};
use literaw_io::lut::cube::{parse, write};
use proptest::prelude::*;

use LutErrorReason::*;

/// Giá trị mẫu tại chỉ số `i` (khác nhau giữa các kênh để bắt sai thứ tự).
fn v(i: usize) -> [f32; 3] {
    let x = i as f32;
    [x / 7.0, -x / 3.0, x * 1.5 + 0.1]
}

fn rows(n: usize) -> String {
    let mut out = String::new();
    for i in 0..n {
        let [r, g, b] = v(i);
        let _ = writeln!(out, "{r} {g} {b}");
    }
    out
}

fn samples(n: usize) -> Vec<[f32; 3]> {
    (0..n).map(v).collect()
}

// TC-UNIT-PRESET-016
#[test]
fn valid_cube_set_1d_3d_shaper() {
    let mut count = 0;
    for n in [2u32, 17, 33, 65, 129] {
        let len3 = (n * n * n) as usize;
        // (header, min, max)
        let headers = [
            (String::new(), [0.0; 3], [1.0; 3]),
            (
                "DOMAIN_MIN -0.5 0 0.25\nDOMAIN_MAX 1 2 4\n".to_owned(),
                [-0.5, 0.0, 0.25],
                [1.0, 2.0, 4.0],
            ),
        ];
        for (dom, min, max) in headers {
            let f = parse(format!("LUT_3D_SIZE {n}\n{dom}{}", rows(len3)).as_bytes()).unwrap();
            let l = f.lut3d.unwrap();
            assert_eq!((l.size, l.domain_min, l.domain_max), (n, min, max));
            assert_eq!(l.data, samples(len3));
            assert!(f.shaper.is_none());

            let text = format!("LUT_1D_SIZE {n}\n{dom}{}", rows(n as usize));
            let f = parse(text.as_bytes()).unwrap();
            let l = f.shaper.unwrap();
            assert_eq!((l.size, l.domain_min, l.domain_max), (n, min, max));
            assert_eq!(l.data, samples(n as usize));
            assert!(f.lut3d.is_none());
            count += 2;
        }

        // BOM + CRLF + chú thích + dòng trống + TITLE + INPUT_RANGE
        let text = format!(
            "\u{feff}# c\nTITLE \"Teal \"2\"\"\n\n  # c2\nLUT_3D_SIZE {n}\nLUT_3D_INPUT_RANGE -1 2\n{}\n# end\n",
            rows(len3)
        )
        .replace('\n', "\r\n");
        let f = parse(text.as_bytes()).unwrap();
        assert_eq!(f.title.as_deref(), Some("Teal \"2\""));
        let l = f.lut3d.unwrap();
        assert_eq!((l.domain_min, l.domain_max), ([-1.0; 3], [2.0; 3]));
        assert_eq!(l.data, samples(len3));

        // 1D (shaper) + 3D: dữ liệu 1D trước
        let data = rows(3) + &rows(len3);
        let text = format!("LUT_1D_SIZE 3\nLUT_1D_INPUT_RANGE 0 8\nLUT_3D_SIZE {n}\n{data}");
        let f = parse(text.as_bytes()).unwrap();
        let (s, l) = (f.shaper.unwrap(), f.lut3d.unwrap());
        assert_eq!(
            (s.size, s.domain_min, s.domain_max),
            (3, [0.0; 3], [8.0; 3])
        );
        assert_eq!(s.data, samples(3));
        assert_eq!((l.domain_min, l.domain_max), ([0.0; 3], [1.0; 3]));
        assert_eq!(l.data, samples(len3));

        // 1D + 3D với DOMAIN_*: áp cho tầng đầu (shaper)
        let text = format!("LUT_3D_SIZE {n}\nLUT_1D_SIZE 3\nDOMAIN_MAX 4 4 4\n{data}");
        let f = parse(text.as_bytes()).unwrap();
        assert_eq!(f.shaper.unwrap().domain_max, [4.0; 3]);
        assert_eq!(f.lut3d.unwrap().domain_max, [1.0; 3]);
        count += 3;
    }
    assert!(count >= 30, "{count}");
}

// TC-UNIT-PRESET-017
// TC-UNIT-PRF-001
#[test]
fn broken_cube_set_reports_reason_and_line() {
    let ok = rows(8); // LUT_3D_SIZE 2 ở dòng 1 ⇒ dữ liệu dòng 2..=9
    let h = "LUT_3D_SIZE 2\n";
    let long = "x".repeat(LutLimits::MAX_LINE_BYTES + 1);
    #[rustfmt::skip]
    let cases: Vec<(String, LutErrorReason, Option<u32>)> = vec![
        (String::new(), MissingSize, None),
        ("# only\n\n".into(), MissingSize, None),
        ("TITLE \"x\"\n".into(), MissingSize, None),
        (ok.clone(), MissingSize, Some(1)),
        (format!("LUT_1D_INPUT_RANGE 0 1\n{h}{ok}"), MissingSize, None),
        (format!("LUT_1D_SIZE 8\nLUT_3D_INPUT_RANGE 0 1\n{ok}"), MissingSize, None),
        (format!("FOO 1\n{h}{ok}"), UnknownKeyword, Some(1)),
        (format!("lut_3d_size 2\n{ok}"), UnknownKeyword, Some(1)),
        (format!("{h}Title \"a\"\n{ok}"), UnknownKeyword, Some(2)),
        (format!("{h}LUT_3D_SIZE 2\n{ok}"), DuplicateKeyword, Some(2)),
        (format!("LUT_1D_SIZE 2\nLUT_1D_SIZE 2\n{ok}"), DuplicateKeyword, Some(2)),
        (format!("TITLE \"a\"\nTITLE \"b\"\n{h}{ok}"), DuplicateKeyword, Some(2)),
        (format!("{h}DOMAIN_MIN 0 0 0\nDOMAIN_MIN 0 0 0\n{ok}"), DuplicateKeyword, Some(3)),
        ("LUT_3D_SIZE 1\n".into(), SizeOutOfRange, Some(1)),
        ("LUT_3D_SIZE 130\n".into(), SizeOutOfRange, Some(1)),
        ("LUT_1D_SIZE 1\n".into(), SizeOutOfRange, Some(1)),
        ("LUT_1D_SIZE 65537\n".into(), SizeOutOfRange, Some(1)),
        (format!("{h}{}", rows(7)), CountMismatch, None),
        (format!("{h}{}", rows(9)), CountMismatch, Some(10)),
        ("LUT_1D_SIZE 4\n0 0 0\n".into(), CountMismatch, None),
        (format!("LUT_1D_SIZE 2\n{h}{}", rows(9)), CountMismatch, None),
        (format!("{h}nan 0 0\n"), NonFinite, Some(2)),
        (format!("{h}0 inf 0\n"), NonFinite, Some(2)),
        (format!("{h}0 0 -inf\n"), NonFinite, Some(2)),
        (format!("{h}0 0 0\n1e39 0 0\n"), NonFinite, Some(3)),
        (format!("{h}DOMAIN_MAX 1 NaN 1\n{ok}"), NonFinite, Some(2)),
        (format!("{h}0 0\n"), BadNumber, Some(2)),
        (format!("{h}0 0 0 0\n"), BadNumber, Some(2)),
        (format!("{h}0 a 0\n"), BadNumber, Some(2)),
        (format!("{h}0,5 0 0\n"), BadNumber, Some(2)),
        (format!("{h}0 0 0 # c\n"), BadNumber, Some(2)),
        (format!("{h}0 0 0\nDOMAIN_MIN 0 0 0\n"), BadNumber, Some(3)),
        ("LUT_3D_SIZE two\n".into(), BadNumber, Some(1)),
        ("LUT_3D_SIZE\n".into(), BadNumber, Some(1)),
        (format!("{h}DOMAIN_MIN 0 0\n{ok}"), BadNumber, Some(2)),
        (format!("{h}LUT_3D_INPUT_RANGE 0\n{ok}"), BadNumber, Some(2)),
        (format!("{h}DOMAIN_MIN 1 0 0\n{ok}"), BadDomain, Some(2)),
        (format!("{h}DOMAIN_MAX 1 -1 1\n{ok}"), BadDomain, Some(2)),
        (format!("{h}LUT_3D_INPUT_RANGE 2 1\n{ok}"), BadDomain, Some(2)),
        (format!("{h}DOMAIN_MIN 0 0 0\nLUT_3D_INPUT_RANGE 0 1\n{ok}"), ConflictingDomain, Some(3)),
        (format!("{h}LUT_3D_INPUT_RANGE 0 1\nDOMAIN_MAX 1 1 1\n{ok}"), ConflictingDomain, Some(3)),
        (format!("{h}# {long}\n{ok}"), LineTooLong, Some(2)),
        (format!("{h}{long}"), LineTooLong, Some(2)),
    ];
    assert!(cases.len() >= 40);
    for (text, reason, line) in cases {
        let head: String = text.chars().take(80).collect();
        assert_eq!(
            parse(text.as_bytes()),
            Err(LutError::Invalid { reason, line }),
            "{head:?}"
        );
    }
}

// TC-UNIT-PRF-001
#[test]
fn size_and_line_limits_are_exact() {
    let big = vec![b'\n'; usize::try_from(LutLimits::MAX_FILE_BYTES).unwrap() + 1];
    assert_eq!(
        parse(&big),
        Err(LutError::Invalid {
            reason: TooLarge,
            line: None
        })
    );
    // đúng 1024 byte (không tính CRLF) vẫn hợp lệ
    let comment = "#".repeat(LutLimits::MAX_LINE_BYTES);
    let text = format!("{comment}\r\nLUT_1D_SIZE 2\n{}", rows(2));
    assert!(parse(text.as_bytes()).is_ok());
}

fn finite() -> impl Strategy<Value = f32> {
    any::<u32>()
        .prop_map(f32::from_bits)
        .prop_filter("finite", |x| x.is_finite())
}

fn table(len: usize) -> impl Strategy<Value = Vec<[f32; 3]>> {
    proptest::collection::vec([finite(), finite(), finite()], len)
}

/// Miền đồng nhất 3 kênh: biểu diễn được bằng cả DOMAIN_* lẫn INPUT_RANGE.
fn domain() -> impl Strategy<Value = ([f32; 3], [f32; 3])> {
    prop_oneof![
        Just(([0.0; 3], [1.0; 3])),
        (-8.0f32..0.0, 0.5f32..16.0).prop_map(|(a, b)| ([a; 3], [b; 3])),
    ]
}

fn cube_file() -> impl Strategy<Value = CubeFile> {
    let shaper = (2u32..12).prop_flat_map(|n| {
        (table(n as usize), domain()).prop_map(move |(data, (domain_min, domain_max))| Lut1d {
            size: n,
            domain_min,
            domain_max,
            data,
        })
    });
    let lut3d = (2u32..5).prop_flat_map(|n| {
        (table((n * n * n) as usize), domain()).prop_map(move |(data, (domain_min, domain_max))| {
            Lut3d {
                size: n,
                domain_min,
                domain_max,
                data,
            }
        })
    });
    let tables = prop_oneof![
        shaper.clone().prop_map(|s| (Some(s), None)),
        lut3d.clone().prop_map(|l| (None, Some(l))),
        (shaper, lut3d).prop_map(|(s, l)| (Some(s), Some(l))),
    ];
    let title = proptest::option::of("[a-zA-Z0-9 \"#ế]{0,20}");
    (title, tables).prop_map(|(title, (shaper, lut3d))| CubeFile {
        title,
        shaper,
        lut3d,
    })
}

/// So bit (phân biệt cả -0.0).
fn bits(f: &CubeFile) -> (Option<String>, Vec<u32>) {
    let mut out = Vec::new();
    let mut push = |n: u32, a: &[f32; 3], b: &[f32; 3], d: &[[f32; 3]]| {
        out.push(n);
        let all = a.iter().chain(b).chain(d.iter().flatten());
        out.extend(all.map(|x| x.to_bits()));
    };
    if let Some(l) = &f.shaper {
        push(l.size, &l.domain_min, &l.domain_max, &l.data);
    }
    if let Some(l) = &f.lut3d {
        push(l.size, &l.domain_min, &l.domain_max, &l.data);
    }
    (f.title.clone(), out)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    // TC-UNIT-PRF-001 (REQ-P08-14: parse(write(L)) = L bit-identical)
    #[test]
    fn write_then_parse_is_bit_identical(f in cube_file()) {
        let text = write(&f);
        prop_assert!(!text.contains('\r'));
        prop_assert_eq!(bits(&parse(text.as_bytes()).unwrap()), bits(&f));
    }

    #[test]
    fn parse_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..2000)) {
        let _ = parse(&bytes);
    }
}

#[test]
fn non_uniform_domain_round_trips() {
    let f = CubeFile {
        title: None,
        shaper: None,
        lut3d: Some(Lut3d {
            size: 2,
            domain_min: [-1.0, 0.0, 0.5],
            domain_max: [1.0, 2.0, 3.0],
            data: samples(8),
        }),
    };
    assert_eq!(parse(write(&f).as_bytes()), Ok(f));
}
