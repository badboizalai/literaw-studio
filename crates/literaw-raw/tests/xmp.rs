//! XMP nhúng: rating/label/subject/location, không DTD (T-P01-12, REQ-P01-06).

#![allow(clippy::unwrap_used)]

use literaw_raw::xmp::{XmpFields, parse_xmp};
use proptest::prelude::*;

const BILLION_LAUGHS: &str = r#"<?xml version="1.0"?>
<!DOCTYPE x [
  <!ENTITY a "aaaaaaaaaa">
  <!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">
]>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmp:Rating="&b;"/>
 </rdf:RDF>
</x:xmpmeta>"#;

// T-P01-12: payload XXE (SYSTEM file://) → bỏ qua XMP, không lỗi decode.
#[test]
fn xxe_external_entity_is_ignored() {
    let xml = r#"<?xml version="1.0"?>
<!DOCTYPE x [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>
<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmp:Rating="3" xmp:Label="&xxe;"/>
 </rdf:RDF>
</x:xmpmeta>"#;
    assert_eq!(parse_xmp(xml.as_bytes()), XmpFields::default());
}

// T-P01-12: entity lồng (billion laughs) → bỏ qua XMP, không cấp phát bùng nổ.
#[test]
fn nested_entities_are_ignored() {
    assert_eq!(parse_xmp(BILLION_LAUGHS.as_bytes()), XmpFields::default());
}

// T-P01-12: entity không khai báo (không có DTD) → bỏ qua toàn bộ XMP.
#[test]
fn undeclared_entity_drops_whole_xmp() {
    let xml = r#"<x:xmpmeta xmlns:xmp="http://ns.adobe.com/xap/1.0/">
 <rdf:Description xmp:Rating="4"><xmp:Label>&custom;</xmp:Label></rdf:Description>
</x:xmpmeta>"#;
    assert_eq!(parse_xmp(xml.as_bytes()), XmpFields::default());
}

// T-P01-12: đọc rating/label (thuộc tính), subject (rdf:Bag), location (phần tử).
#[test]
fn reads_rating_label_subject_location() {
    let xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmp:Rating="5" xmp:Label="Đỏ &amp; Xanh">
   <dc:subject><rdf:Bag><rdf:li>cưới</rdf:li><rdf:li>Huế</rdf:li></rdf:Bag></dc:subject>
   <Iptc4xmpCore:Location>Vườn hoa &amp; hồ</Iptc4xmpCore:Location>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;
    let f = parse_xmp(xml.as_bytes());
    assert_eq!(f.rating, Some(5));
    assert_eq!(f.label.as_deref(), Some("Đỏ & Xanh"));
    assert_eq!(f.subject, vec!["cưới".to_owned(), "Huế".to_owned()]);
    assert_eq!(f.location.as_deref(), Some("Vườn hoa & hồ"));
}

// T-P01-12: rating ngoài -1..=5 bị loại; -1 (rejected) hợp lệ.
#[test]
fn rating_out_of_range_is_none() {
    let make = |r: &str| {
        format!(
            r#"<x:xmpmeta xmlns:xmp="http://ns.adobe.com/xap/1.0/"><rdf:Description xmp:Rating="{r}"/></x:xmpmeta>"#
        )
    };
    assert_eq!(parse_xmp(make("9").as_bytes()).rating, None);
    assert_eq!(parse_xmp(make("-2").as_bytes()).rating, None);
    assert_eq!(parse_xmp(make("-1").as_bytes()).rating, Some(-1));
}

// T-P01-12: chuỗi NFC được chuẩn hóa (REQ-P01-07).
#[test]
fn location_is_nfc() {
    let xml = "<x:xmpmeta><Iptc4xmpCore:Location>Hue\u{0302}</Iptc4xmpCore:Location></x:xmpmeta>";
    assert_eq!(parse_xmp(xml.as_bytes()).location.as_deref(), Some("Huê"));
}

proptest! {
    // T-P01-12: dữ liệu bất kỳ không panic.
    #[test]
    fn arbitrary_bytes_never_panic(data in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse_xmp(&data);
    }
}
