//! Minimal deterministic XMP packet (mapping §2): fixed property order, no padding, no dates.

use super::table::{
    Row, Rule, XMP_COPYRIGHT, XMP_CREATOR_TOOL, XMP_LOCATION, XMP_RATING_LABEL, col,
};
use super::{SourceXmp, clean_text};
use crate::export::settings::MetadataPolicy;
use std::fmt::Write as _;

const LABELS: [&str; 5] = ["Red", "Yellow", "Green", "Blue", "Purple"];

/// `software` = "LiteRAW Studio <version>". Strings failing [`clean_text`] are dropped.
pub(super) fn packet(x: &SourceXmp, p: MetadataPolicy, software: &str) -> Vec<u8> {
    let on = |r: Row, rule| r.rules[col(p)] == rule;
    let ok = |s: &&String| clean_text(s);
    let mut b = String::from(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
         <rdf:Description rdf:about=\"\"\n \
         xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n \
         xmlns:xmpRights=\"http://ns.adobe.com/xap/1.0/rights/\"\n \
         xmlns:exif=\"http://ns.adobe.com/exif/1.0/\"\n \
         xmlns:Iptc4xmpCore=\"http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/\"\n \
         xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\">\n",
    );
    let mut prop = |name: &str, value: &str| {
        let _ = writeln!(b, " <{name}>{}</{name}>", esc(value));
    };
    if on(XMP_CREATOR_TOOL, Rule::Rewrite) {
        prop("xmp:CreatorTool", software);
    }
    if on(XMP_RATING_LABEL, Rule::Keep) {
        if let Some(r) = x.rating.filter(|r| *r <= 5) {
            prop("xmp:Rating", &r.to_string());
        }
        if let Some(l) = x.label.as_ref().filter(|l| LABELS.contains(&l.as_str())) {
            prop("xmp:Label", l);
        }
    }
    if on(XMP_LOCATION, Rule::Keep) {
        let mut gps: Vec<_> = x
            .gps
            .iter()
            .filter(|(k, v)| {
                k.starts_with("GPS") && k.bytes().all(|c| c.is_ascii_alphanumeric()) && ok(&v)
            })
            .collect();
        gps.sort();
        for (k, v) in gps {
            prop(&format!("exif:{k}"), v);
        }
        for (name, v) in [
            ("Iptc4xmpCore:Location", &x.location),
            ("photoshop:City", &x.city),
            ("photoshop:State", &x.state),
            ("photoshop:Country", &x.country),
        ] {
            if let Some(v) = v.as_ref().filter(ok) {
                prop(name, v);
            }
        }
    }
    if on(XMP_COPYRIGHT, Rule::Keep) {
        let creators: Vec<_> = x.creator.iter().filter(ok).collect();
        if !creators.is_empty() {
            b.push_str(" <dc:creator><rdf:Seq>");
            for c in creators {
                let _ = write!(b, "<rdf:li>{}</rdf:li>", esc(c));
            }
            b.push_str("</rdf:Seq></dc:creator>\n");
        }
        if let Some(r) = x.rights.as_ref().filter(ok) {
            let _ = writeln!(
                b,
                " <dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:rights>",
                esc(r)
            );
        }
        if let Some(m) = x.marked {
            let _ = writeln!(
                b,
                " <xmpRights:Marked>{}</xmpRights:Marked>",
                if m { "True" } else { "False" }
            );
        }
    }
    b.push_str("</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");
    b.into_bytes()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
