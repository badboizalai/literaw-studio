//! Parser XMP nhúng: rating, label, subject, location (REQ-P01-06).
//!
//! An toàn: không tải DTD, không mở rộng entity. Gặp `DOCTYPE`, entity không
//! chuẩn hoặc XML hỏng → bỏ qua toàn bộ XMP (trả mặc định), không lỗi decode.
//! Khớp phần tử/thuộc tính theo tên cục bộ, bỏ qua tiền tố namespace.

use icu_normalizer::ComposingNormalizerBorrowed;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Kích thước XMP tối đa được đọc.
const MAX_XMP_BYTES: usize = 256 * 1024;
/// Byte tối đa mỗi giá trị; dài hơn bị bỏ qua.
const MAX_FIELD_BYTES: usize = 2000;
/// Số subject tối đa (khớp IPTC keywords).
const MAX_SUBJECTS: usize = 256;

/// Trường XMP đọc được; trường đơn lấy giá trị xuất hiện đầu tiên.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmpFields {
    /// -1 (reject) hoặc 0..=5; giá trị khác bị loại.
    pub rating: Option<i8>,
    pub label: Option<String>,
    pub subject: Vec<String>,
    pub location: Option<String>,
}

#[derive(Clone, Copy)]
enum Field {
    Rating,
    Label,
    Location,
    Subject,
}

impl Field {
    /// Tên cục bộ của phần tử mang giá trị; `li` chỉ có nghĩa trong `subject`.
    fn from_tag(name: &str, in_subject: bool) -> Option<Self> {
        match name {
            "Rating" => Some(Self::Rating),
            "Label" => Some(Self::Label),
            "Location" => Some(Self::Location),
            "li" if in_subject => Some(Self::Subject),
            _ => None,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Rating => "Rating",
            Self::Label => "Label",
            Self::Location => "Location",
            Self::Subject => "li",
        }
    }
}

/// Parse XMP nhúng (UTF-8). Không bao giờ trả lỗi.
#[must_use]
pub fn parse_xmp(data: &[u8]) -> XmpFields {
    scan(&data[..data.len().min(MAX_XMP_BYTES)]).unwrap_or_default()
}

/// `None` = bỏ qua toàn bộ XMP (DTD, entity lạ, XML hỏng, không phải UTF-8).
fn scan(data: &[u8]) -> Option<XmpFields> {
    let mut reader = Reader::from_str(std::str::from_utf8(data).ok()?);
    let mut out = XmpFields::default();
    let mut in_subject = false;
    let mut target: Option<Field> = None;
    let mut buf = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => {
                let name = local(e.name().into_inner());
                if name == "subject" {
                    in_subject = true;
                }
                take_attrs(&e, &mut out)?;
                if target.is_none()
                    && let Some(f) = Field::from_tag(name, in_subject)
                {
                    target = Some(f);
                    buf.clear();
                }
            }
            Event::Empty(e) => take_attrs(&e, &mut out)?,
            Event::End(e) => {
                let name = local(e.name().into_inner());
                if name == "subject" {
                    in_subject = false;
                }
                if target.is_some_and(|f| f.tag() == name) {
                    if let Some(f) = target.take() {
                        put(&mut out, f, &buf);
                    }
                    buf.clear();
                }
            }
            Event::Text(t) => {
                if target.is_some() {
                    buf.push_str(&t);
                }
            }
            Event::CData(t) => {
                if target.is_some() {
                    buf.push_str(&t);
                }
            }
            // entity tách khỏi text: ký tự số hoặc 5 entity chuẩn, còn lại là lạ
            Event::GeneralRef(r) => {
                if target.is_some() {
                    match r.resolve_char_ref().ok()? {
                        Some(c) => buf.push(c),
                        None => buf.push_str(quick_xml::escape::resolve_predefined_entity(&r)?),
                    }
                }
            }
            // DOCTYPE (kể cả DTD nội tuyến): bỏ qua cả XMP, không tải gì
            Event::DocType(_) => return None,
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
        }
    }
    Some(out)
}

/// Bỏ tiền tố namespace: `xmp:Rating` → `Rating`.
fn local(qname: &str) -> &str {
    qname.rsplit(':').next().unwrap_or(qname)
}

/// Thuộc tính `xmp:Rating`/`xmp:Label`/`Location` (dạng ngắn của RDF).
fn take_attrs(e: &BytesStart<'_>, out: &mut XmpFields) -> Option<()> {
    for a in e.attributes() {
        let a = a.ok()?;
        let key = local(a.key.into_inner());
        if let Some(f) = Field::from_tag(key, false) {
            let value = quick_xml::escape::unescape(&a.value).ok()?;
            put(out, f, &value);
        }
    }
    Some(())
}

fn put(out: &mut XmpFields, field: Field, raw: &str) {
    let v = raw.trim();
    if v.is_empty() || v.len() > MAX_FIELD_BYTES {
        return;
    }
    let text = || {
        ComposingNormalizerBorrowed::new_nfc()
            .normalize(v)
            .into_owned()
    };
    match field {
        Field::Rating => {
            if out.rating.is_none() {
                out.rating = v.parse::<i8>().ok().filter(|r| (-1..=5).contains(r));
            }
        }
        Field::Label => {
            if out.label.is_none() {
                out.label = Some(text());
            }
        }
        Field::Location => {
            if out.location.is_none() {
                out.location = Some(text());
            }
        }
        Field::Subject => {
            if out.subject.len() < MAX_SUBJECTS {
                out.subject.push(text());
            }
        }
    }
}
