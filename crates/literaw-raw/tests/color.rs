//! `ColorData` tests (SPEC-P01 T-P01-05, REQ-P01-02).
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod common;

use common::{Entry, dng_tagged};
use literaw_raw::handle::LibRawHandle;
use literaw_raw::{Cfa, ColorData, DecodeLimits, RawError};
use literaw_raw_sys as sys;
use tokio_util::sync::CancellationToken;

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

/// Color index of `RGGB` as LibRaw reports it: the second green is 3.
fn rggb(r: u32, c: u32) -> i32 {
    [[0, 1], [3, 2]][(r % 2) as usize][(c % 2) as usize]
}

fn raw_color() -> Box<sys::libraw_colordata_t> {
    let mut c = Box::<sys::libraw_colordata_t>::default();
    c.maximum = 16383;
    c.cam_mul = [2048.0, 1024.0, 1536.0, 1024.0];
    c
}

fn convert(c: &sys::libraw_colordata_t) -> Result<ColorData, RawError> {
    ColorData::from_libraw(c, false, &RGGB, rggb)
}

// TC-UNIT-RAW-015
#[test]
fn black_adds_global_per_color_and_6x6_pattern() {
    let mut c = raw_color();
    c.black = 100;
    c.cblack[..6].copy_from_slice(&[1, 2, 3, 4, 6, 6]);
    for i in 0..36 {
        c.cblack[6 + i] = 10 * u32::try_from(i).unwrap();
    }
    let xtrans = Cfa::XTrans([[1; 6]; 6]);
    let color = |r: u32, col: u32| i32::try_from((r + col) % 3).unwrap();
    let data = ColorData::from_libraw(&c, false, &xtrans, color).unwrap();
    let expected: Vec<f32> = (0..36u16)
        .map(|i| 100.0 + f32::from((i / 6 + i % 6) % 3 + 1) + 10.0 * f32::from(i))
        .collect();
    assert_eq!(data.black_per_cfa, expected);
}

// TC-UNIT-RAW-015
#[test]
fn black_bayer_uses_all_four_cblack_and_smaller_patterns() {
    let mut c = raw_color();
    c.black = 100;
    c.cblack[..6].copy_from_slice(&[1, 2, 3, 4, 0, 0]);
    assert_eq!(
        convert(&c).unwrap().black_per_cfa,
        [101.0, 102.0, 104.0, 103.0]
    );
    c.cblack[4..8].copy_from_slice(&[1, 2, 10, 20]);
    assert_eq!(
        convert(&c).unwrap().black_per_cfa,
        [111.0, 122.0, 114.0, 123.0]
    );
    // A larger repeat is fine when it still has the CFA period.
    c.cblack[4..10].copy_from_slice(&[1, 4, 10, 20, 10, 20]);
    assert_eq!(
        convert(&c).unwrap().black_per_cfa,
        [111.0, 122.0, 114.0, 123.0]
    );
}

#[test]
fn black_pattern_that_cannot_be_represented_is_an_error() {
    let mut c = raw_color();
    c.cblack[4..10].copy_from_slice(&[1, 4, 0, 0, 7, 7]);
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));
    c.cblack[4..6].copy_from_slice(&[u32::MAX, u32::MAX]);
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));
}

#[test]
fn white_prefers_smallest_positive_linear_max() {
    let mut c = raw_color();
    assert_eq!(convert(&c).unwrap().white, 16383.0);
    c.linear_max = [0, 15000, 15500, 0];
    assert_eq!(convert(&c).unwrap().white, 15000.0);
    c.linear_max = [0; 4];
    c.maximum = 0;
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));
}

// TC-UNIT-RAW-010
#[test]
fn black_at_or_above_white_is_corrupt() {
    let mut c = raw_color();
    c.black = c.maximum;
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));

    let mut c = raw_color();
    c.black = c.maximum + 1;
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));

    let mut c = raw_color();
    c.linear_max = [0, 4095, 0, 0];
    c.black = 4000;
    c.cblack[0] = 95;
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));

    // Rounded to the same f32 despite integer black < white.
    let mut c = raw_color();
    c.maximum = (1 << 24) + 4;
    c.black = (1 << 24) + 3;
    assert!(matches!(convert(&c), Err(RawError::Corrupt { .. })));
}

#[test]
fn wb_is_green_normalized_with_pre_mul_fallback() {
    let mut c = raw_color();
    assert_eq!(convert(&c).unwrap().wb_as_shot, [2.0, 1.0, 1.5]);
    c.cam_mul = [-1.0, 1.0, 1.0, 0.0];
    c.pre_mul = [4.0, 2.0, 3.0, 0.0];
    assert_eq!(convert(&c).unwrap().wb_as_shot, [2.0, 1.0, 1.5]);
    c.pre_mul = [0.0; 4];
    assert_eq!(convert(&c).unwrap().wb_as_shot, [1.0; 3]);
}

/// SRATIONAL (type 10) or RATIONAL (type 5) tag with denominator 1000.
fn rational(tag: u16, ty: u16, values: &[i32]) -> Entry {
    let bytes = values
        .iter()
        .flat_map(|v| [v.to_le_bytes(), 1000i32.to_le_bytes()].concat())
        .collect();
    (tag, ty, u32::try_from(values.len()).unwrap(), bytes)
}

fn shorts(tag: u16, values: &[u16]) -> Entry {
    let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    (tag, 3, u32::try_from(values.len()).unwrap(), bytes)
}

fn matrix(base: i32) -> [i32; 9] {
    std::array::from_fn(|i| base + 10 * i32::try_from(i).unwrap())
}

fn assert_matrix(got: Option<[[f32; 3]; 3]>, base: i32) {
    for (g, want) in got.unwrap().as_flattened().iter().zip(matrix(base)) {
        #[allow(clippy::cast_precision_loss)]
        let want = want as f32 / 1000.0;
        assert!((g - want).abs() < 1e-6, "{g} != {want}");
    }
}

/// Decodes `file` with LibRaw and converts its color data.
fn decode(file: &[u8]) -> ColorData {
    let mut h = LibRawHandle::new(&DecodeLimits::default(), CancellationToken::new()).unwrap();
    h.open_buffer(file).unwrap();
    h.unpack().unwrap();
    let d = h.data();
    let filters = d.idata.filters;
    // LibRaw's `FC` macro.
    let color = |r: u32, c: u32| {
        i32::try_from((filters >> ((((r << 1) & 0x0e) | (c & 1)) << 1)) & 3).unwrap()
    };
    let cfa = Cfa::from_layout(filters, d.idata.colors, color).unwrap();
    ColorData::from_libraw(&d.color, d.idata.dng_version != 0, &cfa, color).unwrap()
}

// TC-UNIT-RAW-015
#[test]
fn dng_fixture_tags_are_read() {
    let data = decode(&dng_tagged(
        1,
        &[],
        vec![
            shorts(50713, &[2, 2]),
            shorts(50714, &[64, 65, 66, 67]),
            shorts(50717, &[4095]),
            rational(50721, 10, &matrix(100)),
            rational(50722, 10, &matrix(200)),
            rational(50728, 5, &[500, 1000, 625]),
            rational(50730, 10, &[-250]),
            shorts(50778, &[17]),
            shorts(50779, &[21]),
            rational(50964, 10, &matrix(300)),
            rational(50965, 10, &matrix(400)),
        ],
    ));
    assert_eq!(data.black_per_cfa, [64.0, 65.0, 66.0, 67.0]);
    assert_eq!(data.white, 4095.0);
    for (got, want) in data.wb_as_shot.iter().zip([2.0, 1.0, 1.6]) {
        assert!((got - want).abs() < 1e-6, "{got} != {want}");
    }
    assert!((data.baseline_exposure_ev + 0.25).abs() < 1e-6);
    let dng = data.dng.unwrap();
    assert_eq!(dng.illuminants, [17, 21]);
    assert_matrix(dng.color_matrix[0], 100);
    assert_matrix(dng.color_matrix[1], 200);
    assert_matrix(dng.forward_matrix[0], 300);
    assert_matrix(dng.forward_matrix[1], 400);
    for (got, want) in dng.as_shot_neutral.unwrap().iter().zip([0.5, 1.0, 0.625]) {
        assert!((got - want).abs() < 1e-6);
    }
}

// TC-UNIT-RAW-015
#[test]
fn dng_without_color_tags_reports_none() {
    let data = decode(&dng_tagged(1, &[], vec![]));
    assert_eq!(data.baseline_exposure_ev, 0.0);
    let dng = data.dng.unwrap();
    assert_eq!(dng.illuminants, [0, 0]);
    assert_eq!(dng.color_matrix, [None, None]);
    assert_eq!(dng.forward_matrix, [None, None]);
    assert_eq!(dng.as_shot_neutral, None);
}
