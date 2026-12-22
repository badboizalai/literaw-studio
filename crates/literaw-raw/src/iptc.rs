//! Parser IPTC IIM tối thiểu (record 2): charset, giới hạn, NFC (REQ-P01-07).
//!
//! Không trả lỗi: dữ liệu hỏng → dừng và giữ phần đã đọc.

use icu_normalizer::ComposingNormalizerBorrowed;

/// Tổng dữ liệu IIM tối đa được đọc (plan: 64 KB).
const MAX_IIM_BYTES: usize = 64 * 1024;
/// Byte tối đa mỗi trường; trường dài hơn bị bỏ qua.
const MAX_FIELD_BYTES: usize = 2000;
/// Số keyword tối đa (contract `raw-meta.schema.json`: maxItems 256).
const MAX_KEYWORDS: usize = 256;

/// Trường IPTC đọc được; trường đơn lấy giá trị xuất hiện đầu tiên.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IptcFields {
    pub caption: Option<String>,
    pub keywords: Vec<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub creator: Option<String>,
}

/// Parse dữ liệu IIM thô (tag TIFF 33723 hoặc IRB 0x0404 đã tách sẵn).
#[must_use]
pub fn parse_iim(data: &[u8]) -> IptcFields {
    let data = &data[..data.len().min(MAX_IIM_BYTES)];
    let mut utf8_charset = false;
    let mut record2: Vec<(u8, &[u8])> = Vec::new();
    let mut pos = 0;
    while pos + 5 <= data.len() && data[pos] == 0x1C {
        let (record, dataset) = (data[pos + 1], data[pos + 2]);
        let len16 = u16::from_be_bytes([data[pos + 3], data[pos + 4]]);
        if len16 & 0x8000 != 0 {
            break; // độ dài mở rộng: không hỗ trợ
        }
        let start = pos + 5;
        let end = start + usize::from(len16);
        if end > data.len() {
            break;
        }
        let value = &data[start..end];
        match (record, dataset) {
            (1, 90) => utf8_charset = value == [0x1B, b'%', b'G'],
            (2, ds) => record2.push((ds, value)),
            _ => {}
        }
        pos = end;
    }

    let mut out = IptcFields::default();
    for (dataset, value) in record2 {
        if value.len() > MAX_FIELD_BYTES {
            continue;
        }
        let text = decode(value, utf8_charset);
        let slot = match dataset {
            25 => {
                if out.keywords.len() < MAX_KEYWORDS {
                    out.keywords.push(text);
                }
                continue;
            }
            80 => &mut out.creator,
            90 => &mut out.city,
            101 => &mut out.country,
            120 => &mut out.caption,
            _ => continue,
        };
        if slot.is_none() {
            *slot = Some(text);
        }
    }
    out
}

/// `ESC % G` → UTF-8; ngược lại thử UTF-8 rồi Latin-1. Kết quả NFC.
pub(crate) fn decode(value: &[u8], utf8_charset: bool) -> String {
    let s = if utf8_charset {
        String::from_utf8_lossy(value).into_owned()
    } else {
        match std::str::from_utf8(value) {
            Ok(s) => s.to_owned(),
            Err(_) => value.iter().map(|&b| char::from(b)).collect(),
        }
    };
    ComposingNormalizerBorrowed::new_nfc()
        .normalize(&s)
        .into_owned()
}
