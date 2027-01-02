//! Last check on outbound diagnostic payloads (SPEC-D06 REQ-D06-08, -09, -13).

use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use crate::bundle::{has_pii, is_version_value};

#[derive(Default)]
pub struct RuntimeSensitive {
    pub home: Option<String>,
    pub username: Option<String>,
    pub computer_name: Option<String>,
    pub recent_file_stems: Vec<String>,
    pub license_lid: Option<String>,
    pub machine_hash: Option<String>,
}

/// `Blocked` names the group only, never the matching value.
pub enum GuardVerdict {
    Clean,
    Blocked { category: &'static str },
}

pub struct PiiGuard {
    /// `(category, ASCII-lowercased value)`, values of at least 3 characters.
    sensitive: Vec<(&'static str, String)>,
}

/// Outbound-only patterns, on top of the F06 scan shared with the diagnostics bundle.
const OUTBOUND: [(&str, &str); 5] = [
    (
        "ip",
        r"(?ix)
            \b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b
            | \b(?:[0-9a-f]{1,4}:){1,7}:[0-9a-f]{0,4}
            | (?:^|[^\w:])::(?:[0-9a-f]{1,4}\b|$|[^\w:])
        ",
    ),
    ("mac", r"(?i)\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b"),
    ("machine_guid", r"(?i)machine_?guid"),
    ("license_token", r"LR[LT]1\."),
    // `<h:0>` is the only hash that may leave the machine.
    ("path_hash", r"<h:[0-9a-f]{8}>"),
];

fn outbound_match(s: &str) -> Option<&'static str> {
    static RX: OnceLock<[Option<Regex>; OUTBOUND.len()]> = OnceLock::new();
    let rx = RX.get_or_init(|| OUTBOUND.map(|(_, pattern)| Regex::new(pattern).ok()));
    OUTBOUND.iter().zip(rx).find_map(|(&(category, _), rx)| {
        // Fail closed if a pattern ever stops compiling.
        rx.as_ref()
            .is_none_or(|rx| rx.is_match(s))
            .then_some(category)
    })
}

impl PiiGuard {
    #[must_use]
    pub fn new(rt: RuntimeSensitive) -> Self {
        let named = [
            ("home", rt.home),
            ("username", rt.username),
            ("computer_name", rt.computer_name),
            ("license_lid", rt.license_lid),
            ("machine_hash", rt.machine_hash),
        ];
        let stems = rt
            .recent_file_stems
            .into_iter()
            .map(|stem| ("file_name", Some(stem)));
        Self {
            sensitive: named
                .into_iter()
                .chain(stems)
                .filter_map(|(category, value)| Some((category, value?)))
                .filter(|(_, value)| value.chars().count() >= 3)
                .map(|(category, value)| (category, value.to_ascii_lowercase()))
                .collect(),
        }
    }

    /// Scans every string value (not object keys) and logs the group of the first hit.
    #[must_use]
    pub fn check(&self, value: &Value) -> GuardVerdict {
        match self.scan("", value) {
            None => GuardVerdict::Clean,
            Some(category) => {
                tracing::warn!(category, "outbound payload blocked by PII guard");
                GuardVerdict::Blocked { category }
            }
        }
    }

    fn scan(&self, key: &str, value: &Value) -> Option<&'static str> {
        match value {
            Value::String(s) => self.scan_str(key, s),
            Value::Array(a) => a.iter().find_map(|v| self.scan(key, v)),
            Value::Object(map) => map.iter().find_map(|(k, v)| self.scan(k, v)),
            _ => None,
        }
    }

    fn scan_str(&self, key: &str, s: &str) -> Option<&'static str> {
        let lower = s.to_ascii_lowercase();
        if let Some((category, _)) = self.sensitive.iter().find(|(_, v)| lower.contains(v)) {
            return Some(category);
        }
        if is_version_value(key, s) {
            return None;
        }
        if has_pii(s) {
            return Some("f06_pattern");
        }
        outbound_match(s)
    }

    /// Overwrites, in place, every UTF-8 and UTF-16LE occurrence (ASCII case-insensitive) of a
    /// runtime value. Run it on a copy of the minidump.
    pub fn scrub_minidump(&self, bytes: &mut [u8]) {
        // Patterns bucketed by first byte, so the dump is walked once.
        let mut by_first: [Vec<(Vec<u8>, bool)>; 256] = std::array::from_fn(|_| Vec::new());
        for (_, value) in &self.sensitive {
            let utf16 = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
            for (pattern, is_utf16) in [(value.as_bytes().to_vec(), false), (utf16, true)] {
                by_first[usize::from(pattern[0].to_ascii_lowercase())].push((pattern, is_utf16));
            }
        }
        // Bytes before `end` belong to a match. Filling trails the search, so an overlapping
        // value still matches the original bytes.
        let mut end = 0;
        for i in 0..bytes.len() {
            for (pattern, is_utf16) in &by_first[usize::from(bytes[i].to_ascii_lowercase())] {
                let Some(candidate) = bytes.get(i..i + pattern.len()) else {
                    continue;
                };
                let matches = if *is_utf16 {
                    candidate
                        .chunks_exact(2)
                        .zip(pattern.chunks_exact(2))
                        .all(|(a, b)| {
                            a == b || (a[1] == 0 && b[1] == 0 && a[0].eq_ignore_ascii_case(&b[0]))
                        })
                } else {
                    candidate.eq_ignore_ascii_case(pattern)
                };
                if matches {
                    end = end.max(i + pattern.len());
                }
            }
            if i < end {
                bytes[i] = b'*';
            }
        }
    }
}
