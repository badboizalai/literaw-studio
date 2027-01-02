//! Safe XMP RDF/XML parser (SPEC-L02 REQ-L02-01, REQ-L02-02, REQ-L02-21).
//!
//! Streaming `quick-xml` reader with:
//! - hard limits on input bytes (`XMP_MAX_BYTES`), element depth (`XMP_MAX_DEPTH`),
//!   and element count (`XMP_MAX_NODES`),
//! - UTF-8 (optional BOM) and UTF-16LE/BE (BOM required) decoding,
//! - strict rejection of `<!DOCTYPE>`, custom entities, forbidden XML 1.0 characters,
//!   unbound namespace prefixes, duplicate attributes, and malformed XML,
//! - namespace matching strictly by URI (`CRS_NS`, `RDF_NS`, `XML_NS`),
//! - attribute/element unification and early rejection of `.lrtemplate` / `.dcp` / `.dcpx`.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::PresetError;
use crate::xmp::{CRS_NS, XMP_MAX_BYTES, XMP_MAX_DEPTH, XMP_MAX_NODES, XmpDoc, XmpValue};

const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetectedEncoding {
    Utf8,
    Utf16,
}

impl XmpDoc {
    /// Returns the last value per `crs` local name in deterministic sorted key order.
    #[must_use]
    pub fn normalized(&self) -> BTreeMap<&str, &XmpValue> {
        let mut out = BTreeMap::new();
        for (k, v) in &self.crs {
            out.insert(k.as_str(), v);
        }
        out
    }
}

/// Parses an XMP preset document from raw bytes without a filename hint.
///
/// # Errors
/// Returns [`PresetError`] with one of [`crate::xmp::XMP_REASONS`].
pub fn parse_xmp(bytes: &[u8]) -> Result<XmpDoc, PresetError> {
    parse_xmp_with_hint(bytes, None)
}

/// Parses an XMP preset document from raw bytes with an optional filename hint for
/// early detection of unsupported formats (`.lrtemplate`, `.dcp`, `.dcpx`).
///
/// # Errors
/// Returns [`PresetError`] with one of [`crate::xmp::XMP_REASONS`].
pub fn parse_xmp_with_hint(bytes: &[u8], file_name: Option<&str>) -> Result<XmpDoc, PresetError> {
    if let Some(name) = file_name
        && let Some(reason) = detect_unsupported_extension(name)
    {
        return Err(err(reason, ""));
    }

    if bytes.len() > XMP_MAX_BYTES {
        return Err(err("xmp_too_large", ""));
    }

    if is_dcp_magic(bytes) {
        return Err(err("xmp_dcp", ""));
    }

    let (text, encoding) = decode_text(bytes)?;
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return Err(err("xmp_malformed", ""));
    }
    if !trimmed.starts_with('<') && is_lrtemplate_content(trimmed) {
        return Err(err("xmp_lrtemplate", ""));
    }

    validate_xml_chars(&text)?;
    parse_xml_stream(&text, encoding)
}

/// Parses an XMP Real/Integer literal (`^[+-]?\d+(\.\d+)?$`, locale-independent).
#[must_use]
pub fn parse_xmp_number(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    let rest = match bytes.first() {
        Some(b'+' | b'-') => &bytes[1..],
        _ => bytes,
    };
    if rest.is_empty() {
        return None;
    }
    let mut i = 0;
    while i < rest.len() && rest[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    if i < rest.len() {
        if rest[i] != b'.' {
            return None;
        }
        i += 1;
        let frac_start = i;
        while i < rest.len() && rest[i].is_ascii_digit() {
            i += 1;
        }
        if i == frac_start || i != rest.len() {
            return None;
        }
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Parses an XMP Boolean literal (`"True"` / `"False"` / `"1"` / `"0"`).
#[must_use]
pub fn parse_xmp_bool(s: &str) -> Option<bool> {
    match s {
        "True" | "1" => Some(true),
        "False" | "0" => Some(false),
        _ => None,
    }
}

fn err(reason: &'static str, pointer: impl Into<String>) -> PresetError {
    PresetError {
        reason,
        pointer: pointer.into(),
    }
}

fn detect_unsupported_extension(file_name: &str) -> Option<&'static str> {
    let ext = Path::new(file_name).extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("lrtemplate") {
        Some("xmp_lrtemplate")
    } else if ext.eq_ignore_ascii_case("dcp") || ext.eq_ignore_ascii_case("dcpx") {
        Some("xmp_dcp")
    } else {
        None
    }
}

fn is_dcp_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"IIRC") || bytes.starts_with(b"MMCR")
}

fn is_lrtemplate_content(trimmed: &str) -> bool {
    if let Some(after_s) = trimmed.strip_prefix('s') {
        let after_s = after_s.trim_start();
        if let Some(after_eq) = after_s.strip_prefix('=') {
            return after_eq.trim_start().starts_with('{');
        }
    }
    false
}

fn decode_text(bytes: &[u8]) -> Result<(Cow<'_, str>, DetectedEncoding), PresetError> {
    // Check 4-byte UTF-32 BOMs before 2-byte UTF-16 BOMs (UTF-32LE shares 0xFF 0xFE prefix).
    if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
        || bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00])
        || bytes.starts_with(&[0x00, 0x00, 0x00, b'<'])
        || bytes.starts_with(&[b'<', 0x00, 0x00, 0x00])
    {
        return Err(err("xmp_encoding", ""));
    }

    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let decoded = decode_utf16(rest, true)?;
        return Ok((Cow::Owned(decoded), DetectedEncoding::Utf16));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let decoded = decode_utf16(rest, false)?;
        return Ok((Cow::Owned(decoded), DetectedEncoding::Utf16));
    }

    // Reject UTF-16 without BOM (ASCII '<' or whitespace paired with NUL).
    if bytes.len() >= 2 && looks_like_utf16_no_bom(bytes[0], bytes[1]) {
        return Err(err("xmp_encoding", ""));
    }

    let utf8_bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(utf8_bytes).map_err(|_| err("xmp_encoding", ""))?;
    Ok((Cow::Borrowed(text), DetectedEncoding::Utf8))
}

fn looks_like_utf16_no_bom(b0: u8, b1: u8) -> bool {
    let is_xml_start = |b: u8| matches!(b, b'<' | b' ' | b'\t' | b'\r' | b'\n');
    (is_xml_start(b0) && b1 == 0x00) || (b0 == 0x00 && is_xml_start(b1))
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String, PresetError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(err("xmp_encoding", ""));
    }
    let units = bytes.chunks_exact(2).map(|pair| {
        if little_endian {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        }
    });
    let mut out = String::with_capacity(bytes.len() / 2);
    for ch in char::decode_utf16(units) {
        let c = ch.map_err(|_| err("xmp_encoding", ""))?;
        out.push(c);
    }
    Ok(out)
}

fn is_valid_xml_char(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\r' | '\u{0020}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
    )
}

fn validate_xml_chars(text: &str) -> Result<(), PresetError> {
    if let Some((idx, _)) = text.char_indices().find(|&(_, c)| !is_valid_xml_char(c)) {
        return Err(err("xmp_malformed", format!("byte:{idx}")));
    }
    Ok(())
}

fn resolve_entity_into(entity: &str, out: &mut String) -> Option<()> {
    if let Some(num) = entity.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix('x') {
            if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u32::from_str_radix(hex, 16).ok()?
        } else {
            if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            num.parse::<u32>().ok()?
        };
        let c = char::from_u32(code)?;
        if !is_valid_xml_char(c) {
            return None;
        }
        out.push(c);
        Some(())
    } else {
        let resolved = quick_xml::escape::resolve_predefined_entity(entity)?;
        out.push_str(resolved);
        Some(())
    }
}

fn unescape_xml_attr(raw: &str) -> Option<String> {
    if raw.contains('<') {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        let semi = after_amp.find(';')?;
        resolve_entity_into(&after_amp[..semi], &mut out)?;
        rest = &after_amp[semi + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn split_qname(qname: &str) -> Option<(Option<&str>, &str)> {
    if qname.is_empty() {
        return None;
    }
    if let Some((prefix, local)) = qname.split_once(':') {
        if prefix.is_empty() || local.is_empty() || local.contains(':') {
            return None;
        }
        Some((Some(prefix), local))
    } else {
        Some((None, qname))
    }
}

struct Frame {
    bound_prefixes: Vec<String>,
    kind: FrameKind,
}

#[derive(Default)]
struct NsScope {
    stacks: HashMap<String, Vec<String>>,
}

impl NsScope {
    fn push(&mut self, prefix: String, uri: String) {
        self.stacks.entry(prefix).or_default().push(uri);
    }

    fn pop_all(&mut self, prefixes: &[String]) {
        for prefix in prefixes {
            if let Some(stack) = self.stacks.get_mut(prefix) {
                stack.pop();
            }
        }
    }

    fn resolve_prefix(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some(XML_NS);
        }
        self.stacks
            .get(prefix)
            .and_then(|s| s.last())
            .filter(|u| !u.is_empty())
            .map(String::as_str)
    }

    fn resolve_default(&self) -> &str {
        self.stacks
            .get("")
            .and_then(|s| s.last())
            .map_or("", String::as_str)
    }
}

enum FrameKind {
    Container,
    RdfRoot,
    Description,
    CrsProp {
        local_name: String,
        fields: Vec<(String, XmpValue)>,
        text: String,
        child_value: Option<XmpValue>,
        is_resource: bool,
    },
    RdfSeq {
        items: Vec<String>,
    },
    RdfAlt {
        items: Vec<(Option<String>, String)>,
    },
    RdfLi {
        lang: Option<String>,
        text: String,
    },
    NestedDescription {
        fields: Vec<(String, XmpValue)>,
    },
    Skip,
}

struct ResolvedAttr {
    ns: String,
    local: String,
    value: String,
}

fn parse_element_header(
    e: &BytesStart<'_>,
    ns_scope: &mut NsScope,
    pos: u64,
) -> Result<(String, String, Vec<String>, Vec<ResolvedAttr>), PresetError> {
    let pointer = || format!("byte:{pos}");
    let mut raw_attrs = Vec::new();
    let mut bound_prefixes = Vec::new();

    for attr_res in e.attributes().with_checks(true) {
        let attr = attr_res.map_err(|_| err("xmp_malformed", pointer()))?;
        let key = attr.key.into_inner();
        let value =
            unescape_xml_attr(&attr.value).ok_or_else(|| err("xmp_malformed", pointer()))?;
        if key == "xmlns" {
            if value == XML_NS || value == XMLNS_NS {
                ns_scope.pop_all(&bound_prefixes);
                return Err(err("xmp_malformed", pointer()));
            }
            ns_scope.push(String::new(), value);
            bound_prefixes.push(String::new());
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            if prefix.is_empty()
                || prefix.contains(':')
                || prefix == "xmlns"
                || (prefix == "xml" && value != XML_NS)
                || (prefix != "xml" && (value == XML_NS || value == XMLNS_NS || value.is_empty()))
            {
                ns_scope.pop_all(&bound_prefixes);
                return Err(err("xmp_malformed", pointer()));
            }
            ns_scope.push(prefix.to_owned(), value);
            bound_prefixes.push(prefix.to_owned());
        } else {
            raw_attrs.push((key, value));
        }
    }

    let qname = e.name().into_inner();
    let Some((el_prefix, el_local)) = split_qname(qname) else {
        ns_scope.pop_all(&bound_prefixes);
        return Err(err("xmp_malformed", pointer()));
    };
    let el_ns = match el_prefix {
        Some(prefix) => {
            let Some(uri) = ns_scope.resolve_prefix(prefix) else {
                ns_scope.pop_all(&bound_prefixes);
                return Err(err("xmp_malformed", pointer()));
            };
            uri.to_owned()
        }
        None => ns_scope.resolve_default().to_owned(),
    };

    let mut seen_expanded: BTreeSet<(String, String)> = BTreeSet::new();
    let mut resolved_attrs = Vec::with_capacity(raw_attrs.len());
    for (key, value) in raw_attrs {
        let Some((a_prefix, a_local)) = split_qname(key) else {
            ns_scope.pop_all(&bound_prefixes);
            return Err(err("xmp_malformed", pointer()));
        };
        let a_ns = match a_prefix {
            Some(prefix) => {
                let Some(uri) = ns_scope.resolve_prefix(prefix) else {
                    ns_scope.pop_all(&bound_prefixes);
                    return Err(err("xmp_malformed", pointer()));
                };
                uri.to_owned()
            }
            None => String::new(),
        };
        if !seen_expanded.insert((a_ns.clone(), a_local.to_owned())) {
            ns_scope.pop_all(&bound_prefixes);
            return Err(err("xmp_malformed", pointer()));
        }
        resolved_attrs.push(ResolvedAttr {
            ns: a_ns,
            local: a_local.to_owned(),
            value,
        });
    }

    Ok((el_ns, el_local.to_owned(), bound_prefixes, resolved_attrs))
}

fn build_frame_kind(
    parent: Option<&FrameKind>,
    el_ns: &str,
    el_local: &str,
    attrs: &[ResolvedAttr],
    doc: &mut XmpDoc,
) -> FrameKind {
    match parent {
        None | Some(FrameKind::Container) => {
            if el_ns == RDF_NS && el_local == "RDF" {
                FrameKind::RdfRoot
            } else {
                FrameKind::Container
            }
        }
        Some(FrameKind::RdfRoot) => {
            if el_ns == RDF_NS && el_local == "Description" {
                for a in attrs {
                    if a.ns == CRS_NS {
                        doc.crs
                            .push((a.local.clone(), XmpValue::Text(a.value.trim().to_owned())));
                    } else if !a.ns.is_empty() && a.ns != RDF_NS && a.ns != XML_NS {
                        doc.other_ns_count = doc.other_ns_count.saturating_add(1);
                    }
                }
                FrameKind::Description
            } else {
                FrameKind::Skip
            }
        }
        Some(FrameKind::Description) => {
            if el_ns == CRS_NS {
                start_crs_prop(el_local, attrs)
            } else {
                if !el_ns.is_empty() && el_ns != RDF_NS && el_ns != XML_NS {
                    doc.other_ns_count = doc.other_ns_count.saturating_add(1);
                }
                FrameKind::Skip
            }
        }
        Some(FrameKind::CrsProp { .. }) => {
            if el_ns == RDF_NS {
                match el_local {
                    "Seq" | "Bag" => FrameKind::RdfSeq { items: Vec::new() },
                    "Alt" => FrameKind::RdfAlt { items: Vec::new() },
                    "Description" => {
                        let fields = collect_crs_attrs(attrs);
                        FrameKind::NestedDescription { fields }
                    }
                    _ => FrameKind::Skip,
                }
            } else if el_ns == CRS_NS {
                start_crs_prop(el_local, attrs)
            } else {
                FrameKind::Skip
            }
        }
        Some(FrameKind::NestedDescription { .. }) => {
            if el_ns == CRS_NS {
                start_crs_prop(el_local, attrs)
            } else {
                FrameKind::Skip
            }
        }
        Some(FrameKind::RdfSeq { .. } | FrameKind::RdfAlt { .. }) => {
            if el_ns == RDF_NS && el_local == "li" {
                let lang = attrs
                    .iter()
                    .find(|a| a.ns == XML_NS && a.local == "lang")
                    .map(|a| a.value.clone());
                FrameKind::RdfLi {
                    lang,
                    text: String::new(),
                }
            } else {
                FrameKind::Skip
            }
        }
        Some(FrameKind::RdfLi { .. } | FrameKind::Skip) => FrameKind::Skip,
    }
}

fn collect_crs_attrs(attrs: &[ResolvedAttr]) -> Vec<(String, XmpValue)> {
    attrs
        .iter()
        .filter(|a| a.ns == CRS_NS)
        .map(|a| (a.local.clone(), XmpValue::Text(a.value.trim().to_owned())))
        .collect()
}

fn start_crs_prop(local_name: &str, attrs: &[ResolvedAttr]) -> FrameKind {
    let is_resource = attrs
        .iter()
        .any(|a| a.ns == RDF_NS && a.local == "parseType" && a.value == "Resource");
    let fields = collect_crs_attrs(attrs);
    FrameKind::CrsProp {
        local_name: local_name.to_owned(),
        fields,
        text: String::new(),
        child_value: None,
        is_resource,
    }
}

fn finish_frame(frame: Frame, parent: Option<&mut Frame>, doc: &mut XmpDoc) {
    match frame.kind {
        FrameKind::CrsProp {
            local_name,
            fields,
            text,
            child_value,
            is_resource,
        } => {
            let value = if let Some(v) = child_value {
                v
            } else if is_resource || !fields.is_empty() {
                XmpValue::Struct(fields)
            } else {
                XmpValue::Text(text.trim().to_owned())
            };
            if let Some(p) = parent {
                match &mut p.kind {
                    FrameKind::Description => doc.crs.push((local_name, value)),
                    FrameKind::CrsProp { fields, .. } | FrameKind::NestedDescription { fields } => {
                        fields.push((local_name, value));
                    }
                    _ => {}
                }
            }
        }
        FrameKind::RdfSeq { items } => {
            if let Some(p) = parent
                && let FrameKind::CrsProp { child_value, .. } = &mut p.kind
            {
                *child_value = Some(XmpValue::Seq(items));
            }
        }
        FrameKind::RdfAlt { items } => {
            if let Some(p) = parent
                && let FrameKind::CrsProp { child_value, .. } = &mut p.kind
            {
                *child_value = Some(XmpValue::Alt(items));
            }
        }
        FrameKind::RdfLi { lang, text } => {
            let trimmed = text.trim().to_owned();
            if let Some(p) = parent {
                match &mut p.kind {
                    FrameKind::RdfSeq { items } => items.push(trimmed),
                    FrameKind::RdfAlt { items } => items.push((lang, trimmed)),
                    _ => {}
                }
            }
        }
        FrameKind::NestedDescription { fields } => {
            if let Some(p) = parent
                && let FrameKind::CrsProp {
                    fields: p_fields,
                    is_resource,
                    ..
                } = &mut p.kind
            {
                p_fields.extend(fields);
                *is_resource = true;
            }
        }
        FrameKind::Container | FrameKind::RdfRoot | FrameKind::Description | FrameKind::Skip => {}
    }
}

fn check_xml_decl_encoding(
    enc: Option<&str>,
    detected: DetectedEncoding,
    pos: u64,
) -> Result<(), PresetError> {
    let Some(enc) = enc else {
        return Ok(());
    };
    let ok = match detected {
        DetectedEncoding::Utf8 => enc.eq_ignore_ascii_case("utf-8"),
        DetectedEncoding::Utf16 => {
            enc.eq_ignore_ascii_case("utf-16")
                || enc.eq_ignore_ascii_case("utf-16le")
                || enc.eq_ignore_ascii_case("utf-16be")
        }
    };
    if ok {
        Ok(())
    } else {
        Err(err("xmp_encoding", format!("byte:{pos}")))
    }
}

struct StreamState {
    doc: XmpDoc,
    frames: Vec<Frame>,
    ns_scope: NsScope,
    node_count: usize,
    saw_root: bool,
    saw_decl: bool,
    saw_prolog_misc: bool,
}

impl StreamState {
    fn open_element(
        &mut self,
        e: &BytesStart<'_>,
        pos: u64,
        is_empty: bool,
    ) -> Result<(), PresetError> {
        self.node_count += 1;
        if self.node_count > XMP_MAX_NODES {
            return Err(err("xmp_too_many_nodes", format!("byte:{pos}")));
        }
        if self.frames.is_empty() {
            if self.saw_root {
                return Err(err("xmp_malformed", format!("byte:{pos}")));
            }
            self.saw_root = true;
        }
        if self.frames.len() + 1 > XMP_MAX_DEPTH {
            return Err(err("xmp_too_deep", format!("byte:{pos}")));
        }
        let (el_ns, el_local, bound_prefixes, attrs) =
            parse_element_header(e, &mut self.ns_scope, pos)?;
        let kind = build_frame_kind(
            self.frames.last().map(|f| &f.kind),
            &el_ns,
            &el_local,
            &attrs,
            &mut self.doc,
        );
        let frame = Frame {
            bound_prefixes,
            kind,
        };
        if is_empty {
            self.ns_scope.pop_all(&frame.bound_prefixes);
            finish_frame(frame, self.frames.last_mut(), &mut self.doc);
        } else {
            self.frames.push(frame);
        }
        Ok(())
    }

    fn append_text(&mut self, s: &str) {
        if let Some(top) = self.frames.last_mut() {
            match &mut top.kind {
                FrameKind::CrsProp { text, .. } | FrameKind::RdfLi { text, .. } => {
                    text.push_str(s);
                }
                _ => {}
            }
        }
    }
}

fn validate_decl(
    d: &quick_xml::events::BytesDecl<'_>,
    state: &mut StreamState,
    detected: DetectedEncoding,
    pos: u64,
) -> Result<(), PresetError> {
    if state.saw_decl || state.saw_root || state.saw_prolog_misc || !state.frames.is_empty() {
        return Err(err("xmp_malformed", format!("byte:{pos}")));
    }
    let ver = d
        .version()
        .map_err(|_| err("xmp_malformed", format!("byte:{pos}")))?;
    if &*ver != "1.0" && &*ver != "1.1" {
        return Err(err("xmp_malformed", format!("byte:{pos}")));
    }
    if let Some(enc_res) = d.encoding() {
        let enc = enc_res.map_err(|_| err("xmp_malformed", format!("byte:{pos}")))?;
        check_xml_decl_encoding(Some(&enc), detected, pos)?;
    }
    if let Some(st_res) = d.standalone() {
        let st = st_res.map_err(|_| err("xmp_malformed", format!("byte:{pos}")))?;
        if &*st != "yes" && &*st != "no" {
            return Err(err("xmp_malformed", format!("byte:{pos}")));
        }
    }
    state.saw_decl = true;
    Ok(())
}

fn parse_xml_stream(text: &str, detected: DetectedEncoding) -> Result<XmpDoc, PresetError> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    reader.config_mut().check_comments = true;
    reader.config_mut().expand_empty_elements = false;
    reader.config_mut().allow_unmatched_ends = false;

    let mut state = StreamState {
        doc: XmpDoc::default(),
        frames: Vec::new(),
        ns_scope: NsScope::default(),
        node_count: 0,
        saw_root: false,
        saw_decl: false,
        saw_prolog_misc: false,
    };

    loop {
        let pos = reader.buffer_position();
        let event = reader
            .read_event()
            .map_err(|_| err("xmp_malformed", format!("byte:{pos}")))?;
        match event {
            Event::DocType(_) => return Err(err("xmp_doctype", format!("byte:{pos}"))),
            Event::Decl(d) => validate_decl(&d, &mut state, detected, pos)?,
            Event::PI(pi) => {
                let target = pi.split([' ', '\t', '\r', '\n']).next().unwrap_or("");
                if target.is_empty() || target.eq_ignore_ascii_case("xml") {
                    return Err(err("xmp_malformed", format!("byte:{pos}")));
                }
                state.saw_prolog_misc = true;
            }
            Event::Comment(_) => state.saw_prolog_misc = true,
            Event::Start(e) => state.open_element(&e, pos, false)?,
            Event::Empty(e) => state.open_element(&e, pos, true)?,
            Event::End(_) => {
                let Some(frame) = state.frames.pop() else {
                    return Err(err("xmp_malformed", format!("byte:{pos}")));
                };
                state.ns_scope.pop_all(&frame.bound_prefixes);
                finish_frame(frame, state.frames.last_mut(), &mut state.doc);
            }
            Event::Text(t) => {
                if t.contains('&') || t.contains("]]>") {
                    return Err(err("xmp_malformed", format!("byte:{pos}")));
                }
                if state.frames.is_empty() {
                    if !t.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
                        return Err(err("xmp_malformed", format!("byte:{pos}")));
                    }
                } else {
                    state.append_text(&t);
                }
            }
            Event::CData(c) => {
                if state.frames.is_empty() {
                    return Err(err("xmp_malformed", format!("byte:{pos}")));
                }
                state.append_text(&c);
            }
            Event::GeneralRef(r) => {
                if state.frames.is_empty() {
                    return Err(err("xmp_malformed", format!("byte:{pos}")));
                }
                let mut resolved = String::new();
                resolve_entity_into(&r, &mut resolved)
                    .ok_or_else(|| err("xmp_malformed", format!("byte:{pos}")))?;
                state.append_text(&resolved);
            }
            Event::Eof => break,
        }
    }

    if !state.saw_root || !state.frames.is_empty() {
        return Err(err("xmp_malformed", ""));
    }
    if state.doc.crs.is_empty() {
        return Err(err("xmp_no_settings", ""));
    }
    Ok(state.doc)
}
