//! IPTC IIM parser: charset, field limits, NFC.

#![allow(clippy::unwrap_used)]

use literaw_raw::iptc::{IptcFields, parse_iim};
use proptest::prelude::*;

/// Encode one IIM dataset: 0x1C, record, dataset, u16 BE length, value.
fn ds(record: u8, dataset: u8, value: &[u8]) -> Vec<u8> {
    let mut v = vec![0x1C, record, dataset];
    v.extend_from_slice(&u16::try_from(value.len()).unwrap().to_be_bytes());
    v.extend_from_slice(value);
    v
}

const ESC_PERCENT_G: &[u8] = &[0x1B, b'%', b'G'];

// TC-UNIT-RAW-003: tiếng Việt UTF-8 (ESC % G) đọc đúng.
#[test]
fn vietnamese_utf8_with_charset_marker() {
    let caption = "Đám cưới Hạnh – Huế".as_bytes();
    let mut data = ds(1, 90, ESC_PERCENT_G);
    data.extend(ds(2, 120, caption));
    data.extend(ds(2, 90, "Huế".as_bytes()));
    let f = parse_iim(&data);
    assert_eq!(f.caption.as_deref(), Some("Đám cưới Hạnh – Huế"));
    assert_eq!(f.city.as_deref(), Some("Huế"));
}

// TC-UNIT-RAW-003: chuỗi tổ hợp (decomposed) được chuẩn hóa NFC.
#[test]
fn decomposed_input_is_nfc() {
    // "Huế" viết dạng tổ hợp: e + U+0302 + U+0301 → NFC U+1EBF
    let decomposed = "Hue\u{0302}\u{0301}";
    let data = ds(2, 90, decomposed.as_bytes());
    let f = parse_iim(&data);
    assert_eq!(f.city.as_deref(), Some("Hu\u{1EBF}"));
}

// TC-UNIT-RAW-003: không có ESC % G → thử UTF-8, sau đó Latin-1.
#[test]
fn latin1_fallback_without_charset_marker() {
    let data = ds(2, 120, &[b'C', b'a', b'f', 0xE9]); // "Café" Latin-1
    let f = parse_iim(&data);
    assert_eq!(f.caption.as_deref(), Some("Café"));
}

// TC-UNIT-RAW-003: keywords lặp nhiều dataset; trường đơn lấy lần đầu.
#[test]
fn repeated_keywords_and_first_wins_for_single_fields() {
    let mut data = ds(2, 25, b"wedding");
    data.extend(ds(2, 25, "cưới".as_bytes()));
    data.extend(ds(2, 120, b"first"));
    data.extend(ds(2, 120, b"second"));
    let f = parse_iim(&data);
    assert_eq!(f.keywords, vec!["wedding".to_string(), "cưới".to_string()]);
    assert_eq!(f.caption.as_deref(), Some("first"));
}

// Giới hạn: trường > 2000 byte bị bỏ qua.
#[test]
fn oversized_field_is_skipped() {
    let big = vec![b'a'; 2001];
    let data = ds(2, 120, &big);
    assert_eq!(parse_iim(&data), IptcFields::default());
}

// Giới hạn: độ dài mở rộng (bit cao) và dataset vượt đệm → dừng, không panic.
#[test]
fn extended_length_and_truncation_stop_parsing() {
    let mut data = ds(2, 90, b"Hue");
    data.extend([0x1C, 2, 120, 0x80, 0x05, b'x']); // extended length
    let f = parse_iim(&data);
    assert_eq!(f.city.as_deref(), Some("Hue"));
    assert_eq!(f.caption, None);

    let truncated = [0x1C, 2, 120, 0x00, 0x10, b'x']; // khai báo 16 byte, chỉ có 1
    assert_eq!(parse_iim(&truncated), IptcFields::default());
}

// TC-UNIT-RAW-013 (phần IPTC): parser không panic với bytes tùy ý.
proptest! {
    #[test]
    fn parse_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let f = parse_iim(&bytes);
        prop_assert!(f.keywords.len() <= 256);
    }
}
