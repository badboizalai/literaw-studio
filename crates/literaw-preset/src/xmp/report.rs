//! Builds a partial L01 preset and reports the outcome of every XMP setting.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use literaw_core::params::PARAMS_SCHEMA_VERSION;
use serde_json::{Value, json};

use crate::{
    PRESET_SCHEMA_URL, PRESET_SCHEMA_VERSION, PresetError, PresetFile, PresetGroup, PresetName,
    Provenance, ProvenanceSource, load_preset, rule_of,
};

use super::transform::{Converted, SPLIT_FIELDS, SPLITS, convert, ordered_splits};
use super::{
    Accuracy, ImportReport, MapEntry, MapKind, ReportField, XMP_UNKNOWN_VALUE_MAX, XmpDoc, XmpMap,
    XmpMapError, XmpValue, default_xmp_map, parse_xmp_number, parse_xmp_with_hint,
};

const LEGACY_NOTE: &str = "common.xmp_import.note.legacy_process";

#[derive(Debug)]
pub struct XmpImport {
    pub preset: Option<PresetFile>,
    pub report: ImportReport,
}

#[derive(Debug, thiserror::Error)]
pub enum XmpImportError {
    #[error(transparent)]
    Preset(#[from] PresetError),
    #[error(transparent)]
    Map(#[from] &'static XmpMapError),
    #[error(transparent)]
    Serialize(#[from] serde_json::Error),
}

/// Parses and maps an XMP preset. Only the basename of `file_name` is retained.
///
/// # Errors
/// Propagates XMP syntax/limit errors and preset validation failures.
pub fn import_xmp(bytes: &[u8], file_name: &str) -> Result<XmpImport, XmpImportError> {
    let doc = parse_xmp_with_hint(bytes, Some(file_name))?;
    map_xmp(&doc, file_name)
}

/// Maps a parsed XMP document using the embedded v1 mapping table.
///
/// # Errors
/// Returns an error if the embedded table or generated preset fails validation.
pub fn map_xmp(doc: &XmpDoc, file_name: &str) -> Result<XmpImport, XmpImportError> {
    let table = default_xmp_map()?;
    let fields = doc.normalized();
    let mut mapping = Mapping::new(doc, &fields);
    for (&name, &raw) in &fields {
        mapping.field(table, name, raw)?;
    }
    mapping.finish(table, file_name)
}

struct Mapping<'a> {
    fields: &'a BTreeMap<&'a str, &'a XmpValue>,
    metadata: BTreeMap<&'a str, &'a XmpValue>,
    unknown: BTreeMap<&'a str, Value>,
    params: Value,
    groups: BTreeSet<PresetGroup>,
    split_fields: [Option<(ReportField, f64)>; 3],
    report: ImportReport,
    wb_mode: Option<&'a str>,
    absolute_wb: bool,
}

impl<'a> Mapping<'a> {
    fn new(doc: &XmpDoc, fields: &'a BTreeMap<&'a str, &'a XmpValue>) -> Self {
        let wb_mode = fields.get("WhiteBalance").and_then(|raw| scalar(raw));
        let absolute_wb = ["Temperature", "Tint"].into_iter().any(|name| {
            fields
                .get(name)
                .and_then(|raw| scalar(raw))
                .and_then(parse_xmp_number)
                .is_some()
        });
        let mut report = ImportReport::default();
        if fields.len() != doc.crs.len() {
            let mut seen = BTreeSet::new();
            for (name, raw) in &doc.crs {
                if !seen.insert(name) {
                    let mut field = report_field(name, raw, None, None);
                    field.note_key = Some("common.xmp_import.note.duplicate_field".into());
                    report.info.push(field);
                }
            }
        }
        Self {
            fields,
            metadata: BTreeMap::new(),
            unknown: BTreeMap::new(),
            params: json!({}),
            groups: BTreeSet::new(),
            split_fields: [None, None, None],
            report,
            wb_mode,
            absolute_wb,
        }
    }

    fn field(
        &mut self,
        table: &'a XmpMap,
        name: &'a str,
        raw: &'a XmpValue,
    ) -> Result<(), serde_json::Error> {
        let Some(entry) = table.lookup(name) else {
            self.report
                .unknown
                .push(report_field(name, raw, None, None));
            let value = match raw {
                XmpValue::Text(value) => Value::from(value.as_str()),
                _ => serde_json::to_value(raw)?,
            };
            self.unknown.insert(name, value);
            return Ok(());
        };
        let target = entry.target.as_deref();
        if entry.kind == MapKind::Metadata {
            if let Some(target) = target
                && preferred(raw).is_some()
            {
                self.metadata.insert(target, raw);
            }
            return Ok(());
        }
        let group = target.and_then(preset_group);
        let field = report_field(name, raw, Some(entry), group);
        if entry.kind == MapKind::Unsupported {
            self.unsupported(name, raw, field);
        } else if let Some(target) = target {
            self.mapped(raw, target, entry, field);
        } else if name == "PostCropVignetteStyle"
            && scalar(raw).and_then(parse_xmp_number).is_none()
        {
            self.report.invalid.push(field);
        } else {
            self.report.approximated.push(field);
        }
        Ok(())
    }

    fn unsupported(&mut self, name: &str, raw: &XmpValue, mut field: ReportField) {
        if field.note_key.as_deref() == Some(LEGACY_NOTE) {
            if legacy_replacement(name).is_some_and(|modern| self.fields.contains_key(modern)) {
                return;
            }
            self.report.accuracy = Accuracy::Low;
        } else if name == "ToneCurveName2012"
            && (scalar(raw) == Some("Linear")
                || self.fields.get("ToneCurvePV2012").is_some_and(|curve| {
                    convert(curve, Some(&super::Transform::Points255), "curve.rgb").is_ok()
                }))
        {
            return;
        } else if name == "Look"
            && let XmpValue::Struct(fields) = raw
        {
            field.detail = fields
                .iter()
                .find(|(name, _)| name == "Name")
                .and_then(|(_, value)| preferred(value))
                .map(|name| shorten(name, XMP_UNKNOWN_VALUE_MAX));
        }
        self.report.unsupported.push(field);
    }

    fn mapped(&mut self, raw: &XmpValue, target: &str, entry: &MapEntry, mut field: ReportField) {
        if let Some(note) = self.overridden(&field.crs, target) {
            field.note_key = Some(note.into());
            self.report.info.push(field);
            return;
        }
        let converted = if target == "wb.mode" && self.wb_mode != Some("Auto") {
            if self.wb_mode.is_none() {
                self.report.invalid.push(field);
                return;
            }
            if !self.absolute_wb {
                field.note_key = Some("common.xmp_import.note.wb_preset_unsupported".into());
                field.target = None;
                self.report.unsupported.push(field);
                return;
            }
            Ok(Some(Converted {
                value: json!("custom"),
                clamped: false,
            }))
        } else {
            convert(raw, entry.transform.as_ref(), target)
        };
        let Ok(converted) = converted else {
            self.report.invalid.push(field);
            return;
        };
        if let Some(converted) = converted {
            if target == SPLITS
                && let Some(index) = SPLIT_FIELDS.iter().position(|split| *split == field.crs)
                && let Some(value) = converted.value.as_f64()
            {
                self.split_fields[index] = Some((field, value));
                return;
            }
            if converted.clamped {
                self.report
                    .clamped
                    .push(clamp_field(&field, &converted.value));
            }
            if !converted.value.is_null() {
                self.write(target, converted.value);
            }
        }
        match entry.kind {
            MapKind::Exact => self.report.mapped.push(field),
            _ => self.report.approximated.push(field),
        }
    }

    fn overridden(&self, name: &str, target: &str) -> Option<&'static str> {
        if target.starts_with("wb.") {
            if self.wb_mode == Some("As Shot") {
                return Some("common.xmp_import.note.wb_as_shot");
            }
            let auto = self.wb_mode == Some("Auto");
            if (auto && target != "wb.mode")
                || (self.absolute_wb && target.starts_with("wb.relative."))
            {
                return Some("common.xmp_import.note.wb_overridden");
            }
        }
        // Sorted source names give modern grading and grayscale the first write to a shared path.
        if (name.starts_with("SplitToning") || name == "Saturation")
            && self.params.pointer(&pointer(target)).is_some()
        {
            return Some(if name == "Saturation" {
                "common.xmp_import.note.grayscale_desat"
            } else {
                "common.xmp_import.note.split_toning_overridden"
            });
        }
        None
    }

    fn write(&mut self, target: &str, value: Value) {
        let mut leaf = &mut self.params;
        for part in target.split('.') {
            leaf = &mut leaf[part];
        }
        *leaf = value;
        self.groups.extend(preset_group(target));
    }

    #[allow(clippy::float_cmp)] // detects whether a normalized value was changed
    fn finish(mut self, table: &XmpMap, file_name: &str) -> Result<XmpImport, XmpImportError> {
        let split_fields = std::mem::take(&mut self.split_fields);
        if split_fields.iter().any(Option::is_some) {
            let splits = ordered_splits(
                split_fields
                    .each_ref()
                    .map(|field| field.as_ref().map(|(_, value)| *value)),
            );
            for (split, value) in split_fields.into_iter().zip(splits) {
                if let Some((field, original)) = split {
                    if value != original {
                        self.report
                            .clamped
                            .push(clamp_field(&field, &Value::from(value)));
                    }
                    self.report.approximated.push(field);
                }
            }
            self.write(SPLITS, json!(splits));
        }
        if let Some(wb) = self.params.get_mut("wb").and_then(Value::as_object_mut) {
            if let Some(relative) = wb.get_mut("relative").and_then(Value::as_object_mut) {
                relative.entry("temp_mired_delta").or_insert(json!(0.0));
                relative.entry("tint_delta").or_insert(json!(0));
            } else {
                wb.entry("mode").or_insert(json!("custom"));
            }
        }
        self.report.process_version = self
            .metadata
            .get("@process_version")
            .or_else(|| self.metadata.get("@version"))
            .and_then(|raw| preferred(raw))
            .map(str::to_owned);
        self.report.coverage = coverage(
            table,
            self.fields,
            &self.report,
            self.wb_mode == Some("As Shot"),
        );

        let preset = if self.groups.is_empty() {
            None
        } else {
            Some(self.preset(file_name)?)
        };
        Ok(XmpImport {
            preset,
            report: self.report,
        })
    }

    fn preset(&mut self, file_name: &str) -> Result<PresetFile, XmpImportError> {
        let canonical = serde_json::to_vec(self.fields)?;
        let hash = blake3::hash(&canonical).to_hex();
        let id = format!("x_{}", &hash.as_str()[..16]);
        let file_name = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
        let stem = Path::new(file_name).file_stem().and_then(|s| s.to_str());
        let name = localized(self.metadata.get("@name").copied(), stem.or(Some(&id)))
            .unwrap_or_else(|| PresetName::Text {
                vi: id.clone(),
                en: None,
            });
        let mut extra = BTreeMap::from([
            ("xmp_file_name".into(), json!(file_name)),
            ("xmp_accuracy".into(), json!(self.report.accuracy)),
            (
                "xmp_unsupported_count".into(),
                json!(self.report.unsupported.len()),
            ),
        ]);
        if let Some(value) = self
            .metadata
            .get("@copyright")
            .and_then(|raw| preferred(raw))
        {
            extra.insert("xmp_copyright".into(), json!(shorten(value, 200)));
        }
        if let Some(value) = self.metadata.get("@uuid").and_then(|raw| preferred(raw)) {
            extra.insert("xmp_uuid".into(), json!(value));
        }
        if !self.unknown.is_empty() {
            extra.insert("xmp_unknown".into(), serde_json::to_value(&self.unknown)?);
        }
        let preset = PresetFile {
            schema_url: Some(PRESET_SCHEMA_URL.into()),
            schema_version: PRESET_SCHEMA_VERSION,
            id,
            version: "1.0.0".into(),
            name,
            description: localized(self.metadata.get("@description").copied(), None),
            category: crate::Category::General,
            tags: vec![],
            context: vec![],
            avoid_context: vec![],
            provenance: Provenance {
                source: ProvenanceSource::ImportXmp,
                ..Provenance::default()
            },
            amount_default: 100,
            groups: self.groups.iter().copied().collect(),
            params_schema_version: PARAMS_SCHEMA_VERSION,
            params: std::mem::take(&mut self.params),
            skin_protect: None,
            retouch_recipe: None,
            assets: crate::PresetAssets::default(),
            thumbnail: None,
            extra,
        };
        Ok(load_preset(&serde_json::to_vec(&preset)?)?.file)
    }
}

fn legacy_replacement(name: &str) -> Option<&'static str> {
    match name {
        "Exposure" | "Brightness" => Some("Exposure2012"),
        "Contrast" => Some("Contrast2012"),
        "FillLight" => Some("Shadows2012"),
        "HighlightRecovery" => Some("Highlights2012"),
        "Clarity" => Some("Clarity2012"),
        "ToneCurve" => Some("ToneCurvePV2012"),
        "ToneCurveName" => Some("ToneCurveName2012"),
        _ => None,
    }
}

fn pointer(target: &str) -> String {
    format!("/{}", target.replace('.', "/"))
}

fn preset_group(target: &str) -> Option<PresetGroup> {
    if target.starts_with("wb.relative.") {
        Some(PresetGroup::Wb)
    } else {
        rule_of(&pointer(target)).and_then(|(_, group)| group)
    }
}

fn scalar(raw: &XmpValue) -> Option<&str> {
    match raw {
        XmpValue::Text(value) => Some(value),
        _ => None,
    }
}

fn preferred(raw: &XmpValue) -> Option<&str> {
    match raw {
        XmpValue::Alt(values) => ["vi", "x-default"]
            .into_iter()
            .find_map(|lang| {
                values
                    .iter()
                    .find(|(key, value)| key.as_deref() == Some(lang) && !value.is_empty())
                    .map(|(_, value)| value.as_str())
            })
            .or_else(|| {
                values
                    .iter()
                    .find(|(_, value)| !value.is_empty())
                    .map(|(_, value)| value.as_str())
            }),
        _ => scalar(raw).filter(|text| !text.is_empty()),
    }
}

fn localized(raw: Option<&XmpValue>, fallback: Option<&str>) -> Option<PresetName> {
    let vi = shorten(raw.and_then(preferred).or(fallback)?, 80);
    let en = match raw {
        Some(XmpValue::Alt(values)) => values
            .iter()
            .find(|(lang, text)| lang.as_deref() == Some("en") && !text.is_empty())
            .map(|(_, text)| shorten(text, 80))
            .filter(|text| *text != vi),
        _ => None,
    };
    Some(PresetName::Text { vi, en })
}

fn shorten(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn report_field(
    name: &str,
    raw: &XmpValue,
    entry: Option<&MapEntry>,
    group: Option<PresetGroup>,
) -> ReportField {
    let group = entry
        .and_then(|entry| entry.group.as_deref())
        .unwrap_or(match group {
            Some(PresetGroup::Tone) => "tone",
            Some(PresetGroup::Color) => "color",
            Some(PresetGroup::Look) => "look",
            Some(PresetGroup::Detail) => "detail",
            Some(PresetGroup::Effects) => "effects",
            Some(PresetGroup::Wb) => "wb",
            Some(PresetGroup::Retouch) => "retouch",
            Some(PresetGroup::Optics) => "optics",
            Some(PresetGroup::CropAspect) => "crop_aspect",
            None => "other",
        });
    let value = match raw {
        XmpValue::Seq(values) => shorten(&values.join("; "), XMP_UNKNOWN_VALUE_MAX),
        XmpValue::Struct(values) => values
            .iter()
            .flat_map(|(key, _)| key.chars().chain([' ']))
            .take(XMP_UNKNOWN_VALUE_MAX)
            .collect(),
        _ => shorten(preferred(raw).unwrap_or_default(), XMP_UNKNOWN_VALUE_MAX),
    };
    ReportField {
        crs: name.into(),
        value,
        target: entry.and_then(|entry| entry.target.clone()),
        group_key: format!("common.xmp_import.field.{group}"),
        note_key: entry.and_then(|entry| entry.note_key.clone()),
        detail: None,
    }
}

fn clamp_field(field: &ReportField, value: &Value) -> ReportField {
    ReportField {
        detail: Some(shorten(&value.to_string(), XMP_UNKNOWN_VALUE_MAX)),
        ..field.clone()
    }
}

#[allow(clippy::cast_precision_loss)] // COMMON_SET contains only 68 fields
fn coverage(
    table: &XmpMap,
    fields: &BTreeMap<&str, &XmpValue>,
    report: &ImportReport,
    as_shot: bool,
) -> f32 {
    let mapped: BTreeSet<_> = report
        .mapped
        .iter()
        .chain(&report.approximated)
        .map(|field| field.crs.as_str())
        .collect();
    let present = table.common_set.iter().filter(|name| {
        fields.contains_key(name.as_str())
            && !(as_shot && matches!(name.as_str(), "WhiteBalance" | "Temperature" | "Tint"))
    });
    let (mut total, mut covered) = (0, 0);
    for name in present {
        total += 1;
        covered += i32::from(mapped.contains(name.as_str()));
    }
    if total == 0 {
        1.0
    } else {
        covered as f32 / total as f32
    }
}
