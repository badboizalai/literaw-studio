//! Data-driven `crs:*` -> LiteRAW parameter mapping table (`resources/xmp/xmp_map.toml`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use literaw_core::params::params_schema;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rules::{PresetClass, rule_of};
use crate::xmp::CRS_NS;

/// Embedded v1 mapping table (`resources/xmp/xmp_map.toml`).
pub const XMP_MAP_TOML: &str = include_str!("../../../../resources/xmp/xmp_map.toml");

/// Clean-room source codes permitted by `contracts/clean-room-sources.md` §2.
pub const ALLOWED_SOURCES: &[&str] = &["S1", "S2", "S3", "R1", "R2"];

/// Relative WB targets owned by SPEC-L01 (`WbOverlay::Relative`), outside `params_schema()`.
pub const L01_RELATIVE_WB_TARGETS: &[&str] =
    &["wb.relative.temp_mired_delta", "wb.relative.tint_delta"];

const ALLOWED_GROUPS: &[&str] = &[
    "tone",
    "color",
    "look",
    "detail",
    "effects",
    "wb",
    "retouch",
    "optics",
    "crop_aspect",
];

const NOTE_KEY_PREFIX: &str = "common.xmp_import.note.";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MapKind {
    Exact,
    Approx,
    Unsupported,
    Metadata,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Transform {
    Id,
    Const {
        when: Option<String>,
        value: f64,
    },
    Scale {
        k: f64,
    },
    Affine {
        a: f64,
        b: f64,
    },
    /// Odd-symmetric piecewise linear interpolation over non-negative `[in, out]` anchors.
    PiecewiseLinear {
        points: Vec<[f64; 2]>,
    },
    Div100,
    Points255,
    Enum {
        map: BTreeMap<String, String>,
    },
    Bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MapEntry {
    pub crs: Option<String>,
    pub crs_prefix: Option<String>,
    pub kind: MapKind,
    pub target: Option<String>,
    pub transform: Option<Transform>,
    #[serde(default)]
    pub invertible: bool,
    pub group: Option<String>,
    pub note_key: Option<String>,
    #[serde(default)]
    pub source: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct XmpMap {
    pub version: u32,
    pub namespace: String,
    pub common_set: Vec<String>,
    pub entry: Vec<MapEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line:?} (entry {entry_index}, {key}): {message}")]
pub struct MapValidationError {
    pub entry_index: usize,
    pub key: String,
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum XmpMapError {
    #[error("failed to parse xmp_map.toml: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("xmp_map.toml validation failed with {} error(s)", .0.len())]
    Validation(Vec<MapValidationError>),
}

/// Parses a TOML mapping table without running schema validation.
///
/// # Errors
/// Returns [`XmpMapError::Parse`] if the TOML syntax or schema does not match [`XmpMap`].
pub fn parse_xmp_map(src: &str) -> Result<XmpMap, XmpMapError> {
    Ok(toml::from_str(src)?)
}

/// Parses and validates a TOML mapping table, attaching 1-based line numbers to errors.
///
/// # Errors
/// Returns [`XmpMapError::Parse`] on invalid TOML or [`XmpMapError::Validation`] if any
/// entry violates schema, preset-class, transform, or clean-room source rules.
pub fn validate_xmp_map_toml(src: &str) -> Result<XmpMap, XmpMapError> {
    let map = parse_xmp_map(src)?;
    if let Err(errors) = map.validate_with_source(Some(src)) {
        return Err(XmpMapError::Validation(errors));
    }
    Ok(map)
}

/// Returns the embedded v1 mapping table, parsed and validated once per process.
///
/// # Errors
/// Returns a reference to [`XmpMapError`] if the embedded TOML fails to parse or validate.
pub fn default_xmp_map() -> Result<&'static XmpMap, &'static XmpMapError> {
    static MAP: OnceLock<Result<XmpMap, XmpMapError>> = OnceLock::new();
    MAP.get_or_init(|| validate_xmp_map_toml(XMP_MAP_TOML))
        .as_ref()
}

fn schema_leaves() -> &'static BTreeSet<String> {
    static LEAVES: OnceLock<BTreeSet<String>> = OnceLock::new();
    LEAVES.get_or_init(|| {
        let root = params_schema();
        let mut out = BTreeSet::new();
        collect_leaves(&root, &root, "", &mut out);
        out
    })
}

fn collect_leaves(root: &Value, node: &Value, path: &str, out: &mut BTreeSet<String>) {
    let target = node["$ref"]
        .as_str()
        .and_then(|r| root.pointer(r.trim_start_matches('#')))
        .unwrap_or(node);
    match target["properties"].as_object() {
        Some(props) => {
            for (key, child) in props {
                collect_leaves(root, child, &format!("{path}/{key}"), out);
            }
        }
        None => {
            out.insert(path.to_owned());
        }
    }
}

fn entry_line_spans(src: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = src.lines().collect();
    let mut starts = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if line.trim() == "[[entry]]" {
            starts.push(idx + 1);
        }
    }
    let total = lines.len();
    starts
        .iter()
        .enumerate()
        .map(|(i, &start)| {
            let end = starts
                .get(i + 1)
                .map_or(total, |&next_start| next_start.saturating_sub(1));
            (start, end)
        })
        .collect()
}

fn find_field_line(
    src: Option<&str>,
    spans: &[(usize, usize)],
    idx: usize,
    field: &str,
) -> Option<usize> {
    let src = src?;
    let &(start, end) = spans.get(idx)?;
    for (offset, line) in src.lines().enumerate().skip(start.saturating_sub(1)) {
        let line_no = offset + 1;
        if line_no > end {
            break;
        }
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(field)
            && rest.trim_start().starts_with('=')
        {
            return Some(line_no);
        }
    }
    Some(start)
}

impl XmpMap {
    /// Looks up a `crs` local name by exact match first, then longest `crs_prefix`.
    #[must_use]
    pub fn lookup(&self, crs_name: &str) -> Option<&MapEntry> {
        if let Some(exact) = self
            .entry
            .iter()
            .find(|e| e.crs.as_deref() == Some(crs_name))
        {
            return Some(exact);
        }
        self.entry
            .iter()
            .filter_map(|e| {
                let prefix = e.crs_prefix.as_deref()?;
                crs_name.starts_with(prefix).then_some((prefix.len(), e))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, e)| e)
    }

    /// Validates all structural, schema, preset-class, transform, and clean-room source invariants.
    ///
    /// # Errors
    /// Returns every validation violation found across the mapping table.
    pub fn validate(&self) -> Result<(), Vec<MapValidationError>> {
        self.validate_with_source(None)
    }

    fn validate_with_source(&self, src: Option<&str>) -> Result<(), Vec<MapValidationError>> {
        let mut errors = Vec::new();
        let spans = src.map_or_else(Vec::new, entry_line_spans);
        let leaves = schema_leaves();

        if self.version != 1 {
            errors.push(MapValidationError {
                entry_index: 0,
                key: "<header>".into(),
                line: src.and_then(|s| find_header_line(s, "version")),
                message: format!("unsupported xmp_map version {}; expected 1", self.version),
            });
        }
        if self.namespace != CRS_NS {
            errors.push(MapValidationError {
                entry_index: 0,
                key: "<header>".into(),
                line: src.and_then(|s| find_header_line(s, "namespace")),
                message: format!(
                    "unexpected namespace {:?}; expected {CRS_NS:?}",
                    self.namespace
                ),
            });
        }

        let mut seen_crs = BTreeSet::new();
        let mut seen_prefix = BTreeSet::new();

        for (idx, entry) in self.entry.iter().enumerate() {
            let key = entry_key(entry);
            self.validate_entry(
                idx,
                &key,
                entry,
                src,
                &spans,
                leaves,
                &mut seen_crs,
                &mut seen_prefix,
                &mut errors,
            );
        }

        let mut seen_common = BTreeSet::new();
        for field in &self.common_set {
            if !seen_common.insert(field.as_str()) {
                errors.push(MapValidationError {
                    entry_index: 0,
                    key: field.clone(),
                    line: src.and_then(|s| find_header_line(s, "common_set")),
                    message: format!("duplicate field {field:?} in common_set"),
                });
            } else if self.lookup(field).is_none() {
                errors.push(MapValidationError {
                    entry_index: 0,
                    key: field.clone(),
                    line: src.and_then(|s| find_header_line(s, "common_set")),
                    message: format!("common_set field {field:?} is not matched by any entry"),
                });
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    #[allow(clippy::too_many_arguments, clippy::unused_self)]
    fn validate_entry(
        &self,
        idx: usize,
        key: &str,
        entry: &MapEntry,
        src: Option<&str>,
        spans: &[(usize, usize)],
        leaves: &BTreeSet<String>,
        seen_crs: &mut BTreeSet<String>,
        seen_prefix: &mut BTreeSet<String>,
        errors: &mut Vec<MapValidationError>,
    ) {
        match (&entry.crs, &entry.crs_prefix) {
            (Some(c), None) if !c.is_empty() => {
                if !seen_crs.insert(c.clone()) {
                    errors.push(MapValidationError {
                        entry_index: idx,
                        key: key.to_owned(),
                        line: find_field_line(src, spans, idx, "crs"),
                        message: format!("duplicate crs entry {c:?}"),
                    });
                }
            }
            (None, Some(p)) if !p.is_empty() => {
                if !seen_prefix.insert(p.clone()) {
                    errors.push(MapValidationError {
                        entry_index: idx,
                        key: key.to_owned(),
                        line: find_field_line(src, spans, idx, "crs_prefix"),
                        message: format!("duplicate crs_prefix entry {p:?}"),
                    });
                }
            }
            _ => {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line: spans.get(idx).map(|(s, _)| *s),
                    message: "entry must specify exactly one non-empty `crs` or `crs_prefix`"
                        .into(),
                });
            }
        }

        validate_target(idx, key, entry, src, spans, leaves, errors);
        validate_transform(idx, key, entry, src, spans, errors);
        validate_metadata_fields(idx, key, entry, src, spans, errors);
    }
}

fn entry_key(entry: &MapEntry) -> String {
    if let Some(c) = &entry.crs {
        c.clone()
    } else if let Some(p) = &entry.crs_prefix {
        format!("{p}*")
    } else {
        "<unnamed>".into()
    }
}

fn find_header_line(src: &str, field: &str) -> Option<usize> {
    for (offset, line) in src.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed == "[[entry]]" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix(field)
            && rest.trim_start().starts_with('=')
        {
            return Some(offset + 1);
        }
    }
    None
}

fn validate_target(
    idx: usize,
    key: &str,
    entry: &MapEntry,
    src: Option<&str>,
    spans: &[(usize, usize)],
    leaves: &BTreeSet<String>,
    errors: &mut Vec<MapValidationError>,
) {
    let line = find_field_line(src, spans, idx, "target");
    match (&entry.target, entry.kind) {
        (Some(target), MapKind::Metadata) => {
            if !target.starts_with('@') {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: format!("metadata target {target:?} must start with '@'"),
                });
            }
        }
        (Some(target), MapKind::Unsupported) => {
            errors.push(MapValidationError {
                entry_index: idx,
                key: key.to_owned(),
                line,
                message: format!("unsupported entry must not have target {target:?}"),
            });
        }
        (Some(target), MapKind::Exact | MapKind::Approx) => {
            if target.starts_with('@') {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: format!("non-metadata entry must not use '@' target {target:?}"),
                });
                return;
            }
            if L01_RELATIVE_WB_TARGETS.contains(&target.as_str()) {
                return;
            }
            let pointer = format!("/{}", target.replace('.', "/"));
            if !leaves.contains(&pointer) {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: format!(
                        "target {target:?} (pointer {pointer:?}) does not exist in params_schema()"
                    ),
                });
                return;
            }
            match rule_of(&pointer) {
                Some((PresetClass::Never, _)) | None => {
                    errors.push(MapValidationError {
                        entry_index: idx,
                        key: key.to_owned(),
                        line,
                        message: format!(
                            "target {target:?} (pointer {pointer:?}) has forbidden preset class (Never/unclassified)"
                        ),
                    });
                }
                Some((PresetClass::Yes | PresetClass::OptIn, Some(_))) => {}
                Some((PresetClass::Yes | PresetClass::OptIn, None)) => {
                    errors.push(MapValidationError {
                        entry_index: idx,
                        key: key.to_owned(),
                        line,
                        message: format!("target {target:?} has no PresetGroup"),
                    });
                }
            }
        }
        (None, MapKind::Exact) => {
            errors.push(MapValidationError {
                entry_index: idx,
                key: key.to_owned(),
                line,
                message: "exact entry must specify a target".into(),
            });
        }
        (None, MapKind::Approx) => {
            if entry.note_key.is_none() {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "target-less approx entry must specify a note_key".into(),
                });
            }
        }
        (None, MapKind::Unsupported | MapKind::Metadata) => {}
    }
}

fn validate_transform(
    idx: usize,
    key: &str,
    entry: &MapEntry,
    src: Option<&str>,
    spans: &[(usize, usize)],
    errors: &mut Vec<MapValidationError>,
) {
    let line = find_field_line(src, spans, idx, "transform");
    let Some(transform) = &entry.transform else {
        return;
    };
    match transform {
        Transform::Id | Transform::Div100 | Transform::Points255 | Transform::Bool => {}
        Transform::Const { value, .. } => {
            if !value.is_finite() {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "const transform value must be finite".into(),
                });
            }
        }
        Transform::Scale { k } => {
            if !k.is_finite() {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "scale transform factor k must be finite".into(),
                });
            }
        }
        Transform::Affine { a, b } => {
            if !a.is_finite() || !b.is_finite() {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "affine transform coefficients must be finite".into(),
                });
            }
        }
        Transform::PiecewiseLinear { points } => {
            let valid_len = points.len() >= 2;
            let valid_origin = points
                .first()
                .is_some_and(|p| p[0].is_finite() && p[0] == 0.0);
            let valid_monotonic = points
                .iter()
                .all(|p| p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0)
                && points.windows(2).all(|w| w[0][0] < w[1][0]);
            if !valid_len || !valid_origin || !valid_monotonic {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "piecewise_linear points must have >= 2 finite anchors starting at x=0 with strictly increasing x".into(),
                });
            }
        }
        Transform::Enum { map } => {
            if map.is_empty() {
                errors.push(MapValidationError {
                    entry_index: idx,
                    key: key.to_owned(),
                    line,
                    message: "enum transform map must not be empty".into(),
                });
            }
        }
    }
}

fn validate_metadata_fields(
    idx: usize,
    key: &str,
    entry: &MapEntry,
    src: Option<&str>,
    spans: &[(usize, usize)],
    errors: &mut Vec<MapValidationError>,
) {
    if let Some(note_key) = &entry.note_key
        && !note_key.starts_with(NOTE_KEY_PREFIX)
    {
        errors.push(MapValidationError {
            entry_index: idx,
            key: key.to_owned(),
            line: find_field_line(src, spans, idx, "note_key"),
            message: format!("note_key {note_key:?} must start with {NOTE_KEY_PREFIX:?}"),
        });
    }

    if let Some(group) = &entry.group
        && !ALLOWED_GROUPS.contains(&group.as_str())
    {
        errors.push(MapValidationError {
            entry_index: idx,
            key: key.to_owned(),
            line: find_field_line(src, spans, idx, "group"),
            message: format!("unknown preset group {group:?}"),
        });
    }

    let source_line = find_field_line(src, spans, idx, "source");
    if matches!(entry.kind, MapKind::Exact | MapKind::Approx) && entry.source.is_empty() {
        errors.push(MapValidationError {
            entry_index: idx,
            key: key.to_owned(),
            line: source_line,
            message: "exact/approx entry must list at least one clean-room source".into(),
        });
    }
    for s in &entry.source {
        if !ALLOWED_SOURCES.contains(&s.as_str()) {
            errors.push(MapValidationError {
                entry_index: idx,
                key: key.to_owned(),
                line: source_line,
                message: format!(
                    "unknown clean-room source code {s:?}; allowed: {ALLOWED_SOURCES:?}"
                ),
            });
        }
    }
}
