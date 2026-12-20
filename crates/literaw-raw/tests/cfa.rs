//! TC-UNIT-RAW-005 — CFA chuẩn hóa về gốc vùng active (REQ-P01-02, REQ-P01-03, AC-P01-02).

use literaw_raw::{Cfa, RawError, copy_active};
use proptest::prelude::*;

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
/// Mẫu X-Trans 6×6 tổng hợp (8 R, 8 B, 20 G như sensor X-Trans thật).
const XTRANS: [[u8; 6]; 6] = [
    [1, 1, 0, 1, 1, 2],
    [1, 1, 2, 1, 1, 0],
    [2, 0, 1, 0, 2, 1],
    [1, 1, 2, 1, 1, 0],
    [1, 1, 0, 1, 1, 2],
    [0, 2, 1, 2, 0, 1],
];

fn arb_cfa() -> impl Strategy<Value = Cfa> {
    prop_oneof![
        prop::array::uniform2(prop::array::uniform2(0u8..3)).prop_map(Cfa::Bayer),
        prop::array::uniform6(prop::array::uniform6(0u8..3)).prop_map(Cfa::XTrans),
    ]
}

proptest! {
    // TC-UNIT-RAW-005: color_at tuần hoàn theo chu kỳ 2/6.
    #[test]
    fn color_at_is_periodic(cfa in arb_cfa(), r in 0u32..1_000_000, c in 0u32..1_000_000) {
        let p = u32::try_from(cfa.period()).unwrap_or(1);
        prop_assert_eq!(cfa.color_at(r, c), cfa.color_at(r + p, c));
        prop_assert_eq!(cfa.color_at(r, c), cfa.color_at(r, c + p));
    }

    // TC-UNIT-RAW-005: shifted(a).shifted(b) == shifted(a+b) và khớp color_at.
    #[test]
    fn shift_composes(cfa in arb_cfa(), a in (0u32..10_000, 0u32..10_000), b in (0u32..10_000, 0u32..10_000), r in 0u32..64, c in 0u32..64) {
        prop_assert_eq!(cfa.shifted(a.0, a.1).shifted(b.0, b.1), cfa.shifted(a.0 + b.0, a.1 + b.1));
        prop_assert_eq!(cfa.shifted(a.0, a.1).color_at(r, c), cfa.color_at(r + a.0, c + a.1));
    }

    // TC-UNIT-RAW-005: shifted không tràn với dịch pha cực lớn.
    #[test]
    fn shift_huge_no_overflow(cfa in arb_cfa(), dy in any::<u32>(), dx in any::<u32>()) {
        let _ = cfa.shifted(dy, dx).shifted(dy, dx);
    }
}

// TC-UNIT-RAW-005
#[test]
fn descriptor_bayer_and_xtrans() {
    assert_eq!(RGGB.descriptor(), "RGGB");
    assert_eq!(RGGB.shifted(1, 1).descriptor(), "BGGR");
    assert_eq!(RGGB.shifted(0, 1).descriptor(), "GRBG");
    assert_eq!(RGGB.shifted(1, 0).descriptor(), "GBRG");
    assert_eq!(
        Cfa::XTrans(XTRANS).descriptor(),
        "XTRANS:GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG"
    );
    assert_eq!(Cfa::None.descriptor(), "NONE");
}

/// Màu tại tọa độ raw (gồm margin) cho mảng màu đặc: pha "thật" của sensor bắt đầu ở (0,0) raw.
fn sensor_color(pattern: &Cfa, raw_r: usize, raw_c: usize) -> u8 {
    pattern.color_at(
        u32::try_from(raw_r).unwrap_or(0),
        u32::try_from(raw_c).unwrap_or(0),
    )
}

/// Ảnh mảng màu đặc: giá trị pixel = 1000·(màu+1) + vị trí, để kiểm cả vị trí lẫn màu.
fn color_chart(pattern: &Cfa, raw_w: usize, raw_h: usize, pad: usize) -> (Vec<u16>, usize) {
    let pitch_px = raw_w + pad;
    let mut raw = vec![0u16; pitch_px * raw_h];
    for r in 0..raw_h {
        for c in 0..raw_w {
            raw[r * pitch_px + c] = 1000 * (u16::from(sensor_color(pattern, r, c)) + 1);
        }
    }
    (raw, pitch_px * 2)
}

// TC-UNIT-RAW-005 / AC-P01-02: ảnh mảng màu theo hãng (margin khác nhau), LibRaw COLOR mô phỏng.
#[test]
fn brand_color_charts_active_origin() {
    // (hãng, pattern sensor tại gốc raw, top_margin, left_margin, colors trả G2=3?)
    let cases: [(&str, Cfa, usize, usize, bool); 6] = [
        ("Canon CR2", RGGB, 18, 42, true),
        ("Sony ARW", RGGB, 0, 0, false),
        ("Nikon NEF", Cfa::Bayer([[2, 1], [1, 0]]), 0, 1, false),
        ("Panasonic RW2", Cfa::Bayer([[1, 2], [0, 1]]), 3, 5, true),
        ("Olympus ORF", RGGB, 1, 0, false),
        ("Fujifilm RAF X-Trans", Cfa::XTrans(XTRANS), 5, 7, false),
    ];
    for (brand, sensor, top, left, g2) in cases {
        let (raw_w, raw_h, w, h) = (96, 64, 40u32, 30u32);
        let (raw, pitch) = color_chart(&sensor, raw_w, raw_h, 3);
        let filters = if matches!(sensor, Cfa::XTrans(_)) {
            9
        } else {
            0x9494_9494
        };
        // libraw_COLOR: tọa độ vùng hiển thị (đã cộng margin), có thể trả 3 cho G2.
        let cfa = Cfa::from_layout(filters, 3, |r, c| {
            let col = sensor_color(&sensor, r as usize + top, c as usize + left);
            let second_row_green = g2 && col == 1 && (r as usize + top) % 2 == 1;
            i32::from(if second_row_green { 3 } else { col })
        })
        .unwrap_or_else(|| panic!("{brand}: cfa rejected"));
        let mosaic = copy_active(&raw, pitch, top, left, w as usize, h as usize).expect(brand);
        assert_eq!(mosaic.len(), (w * h) as usize, "{brand}");
        assert_eq!(
            mosaic[0],
            raw[top * (pitch / 2) + left],
            "{brand}: mosaic[0]"
        );
        for r in 0..h {
            for c in 0..w {
                let want = 1000 * (u16::from(cfa.color_at(r, c)) + 1);
                assert_eq!(mosaic[(r * w + c) as usize], want, "{brand} at ({r},{c})");
            }
        }
    }
}

// TC-UNIT-RAW-005 / REQ-P01-03: từ chối CFA không hỗ trợ.
#[test]
fn rejects_unsupported_cfa() {
    let rggb = |r: u32, c: u32| i32::from(RGGB.color_at(r, c));
    assert!(Cfa::from_layout(0x9494_9494, 3, rggb).is_some());
    assert!(Cfa::from_layout(0, 3, rggb).is_none(), "Foveon / không CFA");
    assert!(
        Cfa::from_layout(0x9494_9494, 4, rggb).is_none(),
        "CYGM 4 màu"
    );
    assert!(
        Cfa::from_layout(0x9494_9494, 1, rggb).is_none(),
        "monochrome"
    );
    assert!(Cfa::from_layout(1, 3, rggb).is_none(), "Leaf 16x16");
    assert!(
        Cfa::from_layout(0x9494_9494, 3, |_, _| 5).is_none(),
        "màu ngoài 0..=3"
    );
    // Bayer khai báo nhưng mẫu 8 hàng không tuần hoàn 2×2.
    let odd = |r: u32, c: u32| if r == 4 && c == 0 { 2 } else { rggb(r, c) };
    assert!(Cfa::from_layout(0x9494_9494, 3, odd).is_none());
    // X-Trans phải tuần hoàn 6×6.
    let xt = |r: u32, c: u32| i32::from(XTRANS[(r % 6) as usize][(c % 6) as usize]);
    assert_eq!(Cfa::from_layout(9, 3, xt), Some(Cfa::XTrans(XTRANS)));
}

// TC-UNIT-RAW-005: copy_active kiểm biên, không panic.
#[test]
fn copy_active_rejects_bad_geometry() {
    let raw = vec![0u16; 10 * 10];
    let corrupt = |e: RawError| matches!(e, RawError::Corrupt { .. });
    assert!(copy_active(&raw, 20, 0, 0, 10, 10).is_ok());
    assert!(corrupt(copy_active(&raw, 20, 1, 0, 10, 10).unwrap_err()));
    assert!(corrupt(copy_active(&raw, 20, 0, 1, 10, 10).unwrap_err()));
    assert!(
        corrupt(copy_active(&raw, 21, 0, 0, 10, 10).unwrap_err()),
        "pitch lẻ"
    );
    assert!(
        corrupt(copy_active(&raw, 18, 0, 0, 10, 10).unwrap_err()),
        "pitch < width"
    );
    assert!(corrupt(
        copy_active(&raw, 20, usize::MAX, 0, 1, 1).unwrap_err()
    ));
    assert!(copy_active(&raw, 20, 0, 0, 0, 0).is_ok_and(|v| v.is_empty()));
}
