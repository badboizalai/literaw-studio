#![allow(clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use literaw_preset::xmp::{
    CRS_NS, XMP_MAX_BYTES, XMP_MAX_DEPTH, XMP_MAX_NODES, XMP_REASONS, XmpDoc, XmpValue, parse_xmp,
    parse_xmp_bool, parse_xmp_number, parse_xmp_with_hint,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn encode_utf16_le(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn encode_utf16_be(s: &str) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFF];
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

// TC-UNIT-PRESET-013: 4+ equivalent XMP representations (attributes, elements, renamed prefixes,
// with/without x:xmpmeta, multiple rdf:Description blocks, UTF-8/UTF-16 BOM) parse identically.
#[test]
fn xmp_equivalent_representations_parse_identically() {
    let d1 = parse_xmp(FORM_ATTRS.as_bytes()).expect("attr form");
    let d2 = parse_xmp(FORM_ELEMENTS.as_bytes()).expect("element form");
    let d3 = parse_xmp(FORM_RENAMED_PREFIX.as_bytes()).expect("renamed prefix form");
    let d4 = parse_xmp(FORM_NO_XMPMETA_MULTI_DESC.as_bytes()).expect("no xmpmeta multi-desc form");

    assert_eq!(d1.normalized(), d2.normalized());
    assert_eq!(d1.normalized(), d3.normalized());
    assert_eq!(d1.normalized(), d4.normalized());

    // UTF-8 BOM, UTF-16LE BOM, UTF-16BE BOM produce the exact same XmpDoc.
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(FORM_ATTRS.as_bytes());
    let doc_utf8_bom = parse_xmp(&utf8_bom).expect("utf-8 bom");
    assert_eq!(d1, doc_utf8_bom);

    let utf16_src =
        format!(r#"<?xml version="1.0" encoding="UTF-16"?>{FORM_NO_XMPMETA_MULTI_DESC}"#);
    let doc_little = parse_xmp(&encode_utf16_le(&utf16_src)).expect("utf-16le bom");
    let doc_big = parse_xmp(&encode_utf16_be(&utf16_src)).expect("utf-16be bom");
    assert_eq!(d4, doc_little);
    assert_eq!(d4, doc_big);

    // Verify parsed value types directly.
    let norm = d1.normalized();
    assert_eq!(
        norm.get("Exposure2012"),
        Some(&&XmpValue::Text("+0.50".into()))
    );
    assert_eq!(
        norm.get("Name"),
        Some(&&XmpValue::Alt(vec![
            (Some("x-default".into()), "Film Kem".into()),
            (Some("vi".into()), "Phim Kem Sữa".into()),
        ]))
    );
    assert_eq!(
        norm.get("ToneCurvePV2012"),
        Some(&&XmpValue::Seq(vec![
            "0, 0".into(),
            "64, 50".into(),
            "255, 255".into(),
        ]))
    );
}

const FORM_ATTRS: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="LiteRAW Test">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
      crs:ProcessVersion="15.4"
      crs:Exposure2012="+0.50"
      crs:Contrast2012="20"
      crs:WhiteBalance="Custom"
      crs:Temperature="5200"
      crs:Tint="+12">
      <crs:Name>
        <rdf:Alt>
          <rdf:li xml:lang="x-default">Film Kem</rdf:li>
          <rdf:li xml:lang="vi">Phim Kem Sữa</rdf:li>
        </rdf:Alt>
      </crs:Name>
      <crs:ToneCurvePV2012>
        <rdf:Seq>
          <rdf:li>0, 0</rdf:li>
          <rdf:li>64, 50</rdf:li>
          <rdf:li>255, 255</rdf:li>
        </rdf:Seq>
      </crs:ToneCurvePV2012>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

const FORM_ELEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
      <crs:ProcessVersion>15.4</crs:ProcessVersion>
      <crs:Exposure2012>
        +0.50
      </crs:Exposure2012>
      <crs:Contrast2012>20</crs:Contrast2012>
      <crs:WhiteBalance>Custom</crs:WhiteBalance>
      <crs:Temperature>5200</crs:Temperature>
      <crs:Tint>+12</crs:Tint>
      <crs:Name>
        <rdf:Alt>
          <rdf:li xml:lang="x-default">Film Kem</rdf:li>
          <rdf:li xml:lang="vi">Phim Kem Sữa</rdf:li>
        </rdf:Alt>
      </crs:Name>
      <crs:ToneCurvePV2012>
        <rdf:Seq>
          <rdf:li>0, 0</rdf:li>
          <rdf:li>64, 50</rdf:li>
          <rdf:li>255, 255</rdf:li>
        </rdf:Seq>
      </crs:ToneCurvePV2012>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;

const FORM_RENAMED_PREFIX: &str = r#"<m:xmpmeta xmlns:m="adobe:ns:meta/">
  <r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
         xmlns:crs1="http://ns.adobe.com/camera-raw-settings/1.0/">
    <r:Description
      crs1:Tint="+12"
      crs1:Temperature="5200"
      crs1:WhiteBalance="Custom"
      crs1:Contrast2012="20"
      crs1:Exposure2012="+0.50"
      crs1:ProcessVersion="15.4">
      <crs1:ToneCurvePV2012>
        <r:Seq>
          <r:li>0, 0</r:li>
          <r:li>64, 50</r:li>
          <r:li>255, 255</r:li>
        </r:Seq>
      </crs1:ToneCurvePV2012>
      <crs1:Name>
        <r:Alt>
          <r:li xml:lang="x-default">Film Kem</r:li>
          <r:li xml:lang="vi">Phim Kem Sữa</r:li>
        </r:Alt>
      </crs1:Name>
    </r:Description>
  </r:RDF>
</m:xmpmeta>"#;

const FORM_NO_XMPMETA_MULTI_DESC: &str = r#"<rdf:RDF
  xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
  xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
  <rdf:Description crs:ProcessVersion="15.4" crs:Exposure2012="+0.50" crs:Contrast2012="20"/>
  <rdf:Description crs:WhiteBalance="Custom" crs:Temperature="5200">
    <crs:Tint>+12</crs:Tint>
    <crs:Name>
      <rdf:Alt>
        <rdf:li xml:lang="x-default">Film Kem</rdf:li>
        <rdf:li xml:lang="vi">Phim Kem Sữa</rdf:li>
      </rdf:Alt>
    </crs:Name>
    <crs:ToneCurvePV2012>
      <rdf:Seq>
        <rdf:li>0, 0</rdf:li>
        <rdf:li>64, 50</rdf:li>
        <rdf:li>255, 255</rdf:li>
      </rdf:Seq>
    </crs:ToneCurvePV2012>
  </rdf:Description>
</rdf:RDF>"#;

// TC-UNIT-PRESET-013: Struct forms (crs:Look), rdf:Bag, entities, CDATA, duplicate properties,
// other namespaces, and XMP number/bool literals.
#[test]
fn xmp_structs_bags_entities_and_literals() {
    let look_resource = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
        xmlns:xmp="http://ns.adobe.com/xap/1.0/">
      <rdf:Description xmp:Rating="4" crs:Exposure2012="+0.25">
        <crs:Look rdf:parseType="Resource">
          <crs:Name>Film &amp; Warm</crs:Name>
          <crs:Amount>1</crs:Amount>
          <crs:Parameters rdf:parseType="Resource">
            <crs:Exposure2012>+9.99</crs:Exposure2012>
          </crs:Parameters>
        </crs:Look>
        <crs:Tags>
          <rdf:Bag>
            <rdf:li>portrait</rdf:li>
            <rdf:li><![CDATA[warm & soft]]></rdf:li>
          </rdf:Bag>
        </crs:Tags>
      </rdf:Description>
      <rdf:Description crs:Exposure2012="+0.75"/>
    </rdf:RDF>"#;

    let look_nested_desc = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
      <rdf:Description crs:Exposure2012="+0.75">
        <crs:Look>
          <rdf:Description crs:Name="Film &amp; Warm" crs:Amount="1">
            <crs:Parameters>
              <rdf:Description crs:Exposure2012="+9.99"/>
            </crs:Parameters>
          </rdf:Description>
        </crs:Look>
      </rdf:Description>
    </rdf:RDF>"#;

    let d1 = parse_xmp(look_resource.as_bytes()).expect("resource look");
    let d2 = parse_xmp(look_nested_desc.as_bytes()).expect("nested description look");

    assert_eq!(d1.other_ns_count, 1);
    // Duplicate Exposure2012 across two rdf:Description blocks keeps appearance order; last wins.
    let exp_entries: Vec<&XmpValue> = d1
        .crs
        .iter()
        .filter(|(k, _)| k == "Exposure2012")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(
        exp_entries,
        vec![
            &XmpValue::Text("+0.25".into()),
            &XmpValue::Text("+0.75".into()),
        ]
    );
    assert_eq!(
        d1.normalized().get("Exposure2012"),
        Some(&&XmpValue::Text("+0.75".into()))
    );
    // Nested crs:Parameters/crs:Exposure2012 must NOT leak into top-level crs!
    assert_eq!(d1.normalized().get("Look"), d2.normalized().get("Look"));
    assert_eq!(
        d1.normalized().get("Tags"),
        Some(&&XmpValue::Seq(vec![
            "portrait".into(),
            "warm & soft".into(),
        ]))
    );

    // MaskGroupBasedCorrections with nested rdf:Description inside rdf:Seq/rdf:li parses cleanly.
    let with_mask = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
      <rdf:Description crs:Exposure2012="0.10">
        <crs:MaskGroupBasedCorrections>
          <rdf:Seq>
            <rdf:li>
              <rdf:Description crs:What="Correction" crs:CorrectionAmount="1"/>
            </rdf:li>
          </rdf:Seq>
        </crs:MaskGroupBasedCorrections>
      </rdf:Description>
    </rdf:RDF>"#;
    let dm = parse_xmp(with_mask.as_bytes()).expect("mask seq struct must parse");
    assert!(dm.normalized().contains_key("MaskGroupBasedCorrections"));

    // XMP number & bool literals (plan §2.3).
    assert_eq!(parse_xmp_number("+0.50"), Some(0.5));
    assert_eq!(parse_xmp_number("-15"), Some(-15.0));
    assert_eq!(parse_xmp_number("0"), Some(0.0));
    assert_eq!(parse_xmp_number("5200"), Some(5200.0));
    assert_eq!(parse_xmp_number(".5"), None);
    assert_eq!(parse_xmp_number("1."), None);
    assert_eq!(parse_xmp_number("1,5"), None);
    assert_eq!(parse_xmp_number("1e5"), None);
    assert_eq!(parse_xmp_number("NaN"), None);
    assert_eq!(parse_xmp_number("inf"), None);
    assert_eq!(parse_xmp_number(""), None);

    assert_eq!(parse_xmp_bool("True"), Some(true));
    assert_eq!(parse_xmp_bool("False"), Some(false));
    assert_eq!(parse_xmp_bool("1"), Some(true));
    assert_eq!(parse_xmp_bool("0"), Some(false));
    assert_eq!(parse_xmp_bool("true"), None);
    assert_eq!(parse_xmp_bool("yes"), None);
    assert_eq!(parse_xmp_bool("2"), None);
}

// TC-UNIT-PRESET-014: All 25 hostile fixtures in testdata/xmp/hostile/ are rejected with
// their exact XMP_REASONS code, without panic or external file access.
#[test]
fn hostile_fixtures_are_all_rejected_with_expected_reasons() {
    let expected: BTreeMap<&str, &str> = BTreeMap::from([
        ("bare-ampersand.xmp", "xmp_malformed"),
        ("billion-laughs.xmp", "xmp_doctype"),
        ("depth-100.xmp", "xmp_too_deep"),
        ("depth-65.xmp", "xmp_too_deep"),
        ("depth-66.xmp", "xmp_too_deep"),
        ("doctype-after-declaration.xmp", "xmp_doctype"),
        ("doctype-internal-subset.xmp", "xmp_doctype"),
        ("duplicate-attribute.xmp", "xmp_malformed"),
        ("invalid-utf8.xmp", "xmp_encoding"),
        ("literal-null.xmp", "xmp_malformed"),
        ("mismatched-close.xmp", "xmp_malformed"),
        ("multiple-roots.xmp", "xmp_malformed"),
        ("size-1048577.xmp", "xmp_too_large"),
        ("size-5242880.xmp", "xmp_too_large"),
        ("too-many-elements.xmp", "xmp_too_many_nodes"),
        ("truncated-attribute.xmp", "xmp_malformed"),
        ("unbound-prefix.xmp", "xmp_malformed"),
        ("unclosed-cdata.xmp", "xmp_malformed"),
        ("unclosed-comment.xmp", "xmp_malformed"),
        ("unclosed-root.xmp", "xmp_malformed"),
        ("unquoted-attribute.xmp", "xmp_malformed"),
        ("utf16le-no-bom.xmp", "xmp_encoding"),
        ("utf32be-bom.xmp", "xmp_encoding"),
        ("utf32le-bom.xmp", "xmp_encoding"),
        ("xxe-file.xmp", "xmp_doctype"),
    ]);

    let hostile_dir = repo_root().join("testdata/xmp/hostile");
    let mut actual_files: Vec<String> = fs::read_dir(&hostile_dir)
        .expect("read hostile dir")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    actual_files.sort();

    let expected_files: Vec<String> = expected.keys().map(|s| (*s).to_owned()).collect();
    assert_eq!(actual_files.len(), 25, "expected 25 hostile fixtures");
    assert_eq!(actual_files, expected_files, "fixture set mismatch");

    for (file_name, expected_reason) in &expected {
        let bytes = fs::read(hostile_dir.join(file_name)).expect("read hostile fixture");
        let err = parse_xmp_with_hint(&bytes, Some(file_name))
            .expect_err(&format!("{file_name} must be rejected"));
        assert!(
            XMP_REASONS.contains(&err.reason),
            "{file_name}: unexpected reason {:?}",
            err.reason
        );
        assert_eq!(
            err.reason, *expected_reason,
            "{file_name}: expected {expected_reason}, got {} (pointer={:?})",
            err.reason, err.pointer
        );
    }
}

// TC-UNIT-PRESET-014: Exact limits (1 MiB, depth 64, 10 000 nodes), custom entities,
// NUL char refs, same-URI duplicate attributes, and encoding edge cases.
#[test]
fn xmp_limits_and_security_boundaries() {
    // 1. Exact XMP_MAX_BYTES succeeds; XMP_MAX_BYTES + 1 fails with xmp_too_large.
    let prefix = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Exposure2012="+0.50"/><!--"#
    );
    let suffix = "-->\n</rdf:RDF>";
    let pad_len = XMP_MAX_BYTES - prefix.len() - suffix.len();
    let mut exact_max = String::with_capacity(XMP_MAX_BYTES);
    exact_max.push_str(&prefix);
    exact_max.extend(std::iter::repeat_n('a', pad_len));
    exact_max.push_str(suffix);
    assert_eq!(exact_max.len(), XMP_MAX_BYTES);
    let doc = parse_xmp(exact_max.as_bytes()).expect("exact 1 MiB must succeed");
    assert_eq!(doc.crs.len(), 1);

    let mut over_max = exact_max.into_bytes();
    over_max.push(b'\n');
    let err = parse_xmp(&over_max).expect_err("1 MiB + 1 must fail");
    assert_eq!(err.reason, "xmp_too_large");

    // 2. Exact XMP_MAX_DEPTH (64, root = 1) succeeds; depth 65 fails with xmp_too_deep.
    let make_nested = |depth: usize| -> String {
        let mut s = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Exposure2012="0">"#
        );
        for _ in 2..depth {
            s.push_str("<crs:Look>");
        }
        for _ in 2..depth {
            s.push_str("</crs:Look>");
        }
        s.push_str("</rdf:Description></rdf:RDF>");
        s
    };
    assert!(parse_xmp(make_nested(XMP_MAX_DEPTH).as_bytes()).is_ok());
    let err = parse_xmp(make_nested(XMP_MAX_DEPTH + 1).as_bytes()).expect_err("depth 65");
    assert_eq!(err.reason, "xmp_too_deep");

    // 3. Exact XMP_MAX_NODES (10 000 including root) succeeds; 10 001 fails.
    let make_nodes = |total: usize| -> String {
        let mut s = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}">"#
        );
        for _ in 1..total {
            s.push_str(r#"<rdf:Description crs:Exposure2012="0"/>"#);
        }
        s.push_str("</rdf:RDF>");
        s
    };
    assert!(parse_xmp(make_nodes(XMP_MAX_NODES).as_bytes()).is_ok());
    let err = parse_xmp(make_nodes(XMP_MAX_NODES + 1).as_bytes()).expect_err("10001 nodes");
    assert_eq!(err.reason, "xmp_too_many_nodes");
}

// TC-UNIT-PRESET-014: Custom entities, NUL char refs, same-URI duplicate attributes,
// encoding edge cases, and namespace shadowing.
#[test]
fn xmp_entity_encoding_and_namespace_security() {
    // 4. Custom entity in attribute or element text without DOCTYPE -> xmp_malformed.
    let custom_attr = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Name="&custom;"/></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(custom_attr.as_bytes())
            .expect_err("custom entity attr")
            .reason,
        "xmp_malformed"
    );
    let custom_text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description><crs:Name>&custom;</crs:Name></rdf:Description></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(custom_text.as_bytes())
            .expect_err("custom entity text")
            .reason,
        "xmp_malformed"
    );

    // 5. Forbidden XML 1.0 numeric character references (NUL, VT) -> xmp_malformed.
    let nul_ref = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Name="&#0;"/></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(nul_ref.as_bytes())
            .expect_err("nul char ref")
            .reason,
        "xmp_malformed"
    );

    // 6. Same expanded attribute name via two prefixes bound to CRS_NS -> xmp_malformed.
    let dup_ns_attr = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:a="{CRS_NS}" xmlns:b="{CRS_NS}"><rdf:Description a:Exposure2012="1" b:Exposure2012="2"/></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(dup_ns_attr.as_bytes())
            .expect_err("dup expanded attr")
            .reason,
        "xmp_malformed"
    );

    // 7. Unsupported XML encoding declaration & broken UTF-16 BOM -> xmp_encoding.
    let latin1_decl = format!(
        r#"<?xml version="1.0" encoding="ISO-8859-1"?><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Exposure2012="0"/></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(latin1_decl.as_bytes())
            .expect_err("iso-8859-1")
            .reason,
        "xmp_encoding"
    );
    let odd_utf16 = vec![0xFF, 0xFE, b'<', 0x00, b'a'];
    assert_eq!(
        parse_xmp(&odd_utf16).expect_err("odd utf16").reason,
        "xmp_encoding"
    );
    let bad_surrogate = vec![0xFF, 0xFE, 0x00, 0xD8];
    assert_eq!(
        parse_xmp(&bad_surrogate)
            .expect_err("unpaired surrogate")
            .reason,
        "xmp_encoding"
    );

    // 8. Bare '&' / ']]>' in element text and '<' in attribute -> xmp_malformed.
    let bare_amp_text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description><crs:Name>A & B</crs:Name></rdf:Description></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(bare_amp_text.as_bytes())
            .expect_err("bare amp text")
            .reason,
        "xmp_malformed"
    );
    let cdata_close_text = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description><crs:Name>a]]>b</crs:Name></rdf:Description></rdf:RDF>"#
    );
    assert_eq!(
        parse_xmp(cdata_close_text.as_bytes())
            .expect_err("cdata close in text")
            .reason,
        "xmp_malformed"
    );

    // 9. Namespace scope shadowing & default namespace resolution by URI.
    let shadowed = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}">
          <rdf:Description xmlns:crs="http://example.invalid/shadow/" crs:Exposure2012="99"/>
          <rdf:Description><Exposure2012 xmlns="{CRS_NS}">+0.40</Exposure2012></rdf:Description>
        </rdf:RDF>"#
    );
    let shadowed_doc = parse_xmp(shadowed.as_bytes()).expect("shadowed ns");
    assert_eq!(
        shadowed_doc.crs,
        vec![("Exposure2012".into(), XmpValue::Text("+0.40".into()))]
    );
    assert_eq!(shadowed_doc.other_ns_count, 1);
}

// TC-UNIT-XMP-001: Early detection of .lrtemplate, .dcp/.dcpx, XMP without crs:* settings,
// wrong CRS namespace URI, and fuzz-style truncation resilience.
#[test]
fn unsupported_formats_and_fuzz_resilience() {
    // 1. .lrtemplate by extension and by Lua content.
    let lrtemplate = br#"s = {
  id = "1234",
  internalName = "Warm Film",
  title = "Warm Film",
  type = "Develop",
  value = {
    settings = {
      Exposure2012 = 0.5,
    },
  },
  version = 0,
}"#;
    assert_eq!(
        parse_xmp_with_hint(lrtemplate, Some("Warm Film.lrtemplate"))
            .expect_err("lrtemplate ext")
            .reason,
        "xmp_lrtemplate"
    );
    assert_eq!(
        parse_xmp(lrtemplate)
            .expect_err("lrtemplate content")
            .reason,
        "xmp_lrtemplate"
    );

    // 2. .dcp / .dcpx by extension and by binary magic (IIRC / MMCR).
    let dcp_little = b"IIRC\x08\x00\x00\x00\x00\x00";
    let dcp_big = b"MMCR\x00\x00\x00\x08\x00\x00";
    assert_eq!(
        parse_xmp_with_hint(b"anything", Some("Camera Standard.dcp"))
            .expect_err("dcp ext")
            .reason,
        "xmp_dcp"
    );
    assert_eq!(
        parse_xmp_with_hint(b"anything", Some("Camera Standard.DCPX"))
            .expect_err("dcpx ext")
            .reason,
        "xmp_dcp"
    );
    assert_eq!(
        parse_xmp(dcp_little).expect_err("dcp LE magic").reason,
        "xmp_dcp"
    );
    assert_eq!(
        parse_xmp(dcp_big).expect_err("dcp BE magic").reason,
        "xmp_dcp"
    );

    // 3. Valid XMP with only xmp/dc metadata (no crs:*) -> xmp_no_settings.
    let metadata_only = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
      <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
               xmlns:xmp="http://ns.adobe.com/xap/1.0/">
        <rdf:Description xmp:Rating="5" xmp:Label="Red"/>
      </rdf:RDF>
    </x:xmpmeta>"#;
    assert_eq!(
        parse_xmp(metadata_only.as_bytes())
            .expect_err("metadata only xmp")
            .reason,
        "xmp_no_settings"
    );

    // 4. Prefix named `crs` bound to a WRONG URI must NOT be treated as CRS_NS -> xmp_no_settings.
    let wrong_uri = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
        xmlns:crs="http://example.invalid/not-camera-raw/">
      <rdf:Description crs:Exposure2012="+0.50"/>
    </rdf:RDF>"#;
    assert_eq!(
        parse_xmp(wrong_uri.as_bytes())
            .expect_err("wrong crs uri")
            .reason,
        "xmp_no_settings"
    );

    // 5. Truncated prefixes of a valid XMP never panic and always yield valid XMP_REASONS.
    let sample = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="{CRS_NS}"><rdf:Description crs:Exposure2012="+0.50"><crs:Name><rdf:Alt><rdf:li xml:lang="x-default">A &amp; B</rdf:li></rdf:Alt></crs:Name></rdf:Description></rdf:RDF></x:xmpmeta>"#
    );
    let raw = sample.as_bytes();
    for cut in 0..raw.len() {
        let res: Result<XmpDoc, _> = parse_xmp(&raw[..cut]);
        let err = res.expect_err(&format!("truncated at {cut} must fail"));
        assert!(
            XMP_REASONS.contains(&err.reason),
            "cut {cut}: unknown reason {:?}",
            err.reason
        );
    }
}
