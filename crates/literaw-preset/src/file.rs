//! `.literaw-preset.json` types (REQ-L01-01) and the generated JSON Schema (DEC-012).

use crate::{LoadReport, PresetClass, PresetError, PresetGroup, ReportItem, rule_of};
use literaw_core::params::{
    DevelopParams, PARAMS_SCHEMA_VERSION, ParamError, SourceKind, param_catalog,
};
use literaw_io::sidecar::MigrateFn;
use schemars::{JsonSchema, generate::SchemaSettings};
use serde::de::{DeserializeOwned, DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Limits of REQ-L01-14.
pub const MAX_PRESET_BYTES: usize = 1 << 20;
/// Nested objects and arrays, counting the root object.
pub const MAX_DEPTH: usize = 32;
/// Scalars plus empty objects/arrays.
pub const MAX_LEAVES: usize = 4096;
/// `PARAMS_SCHEMA_VERSION` of release 1.0.
pub const MIN_PARAMS_SCHEMA_VERSION: u32 = 2;
/// `(from, step)` on `params`, shared with the sidecar's `migrate_params_vN`; empty in release 1.0.
const PARAMS_MIGRATIONS: &[(u32, MigrateFn)] = &[];

pub const PRESET_SCHEMA_VERSION: u32 = 1;
pub const PRESET_SCHEMA_URL: &str = "https://literaw.app/schema/preset/1.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PresetFile {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("const" = PRESET_SCHEMA_URL))]
    pub schema_url: Option<String>,
    #[schemars(extend("const" = PRESET_SCHEMA_VERSION))]
    pub schema_version: u32,
    /// system: `vn_kem_01`; user: `u_` + 16 hex; xmp: `x_` + 16 hex.
    #[schemars(regex(pattern = r"^[a-z0-9_]{1,64}$"))]
    pub id: String,
    /// semver
    #[schemars(regex(pattern = r"^\d+\.\d+\.\d+$"))]
    pub version: String,
    pub name: PresetName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "PresetName")]
    pub description: Option<PresetName>,
    #[serde(default)]
    pub category: Category,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub tags: Vec<String>,
    /// Context Profile ids (SPEC-L04).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 15), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub context: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 15), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub avoid_context: Vec<String>,
    #[serde(default)]
    pub provenance: Provenance,
    #[schemars(range(min = 0, max = 100))]
    pub amount_default: u8,
    #[schemars(length(min = 1), extend("uniqueItems" = true))]
    pub groups: Vec<PresetGroup>,
    /// `PARAMS_SCHEMA_VERSION` (SPEC-P02) at save time.
    #[schemars(range(min = 2))]
    pub params_schema_version: u32,
    /// Sparse overlay of `DevelopParams`: an absent path is not touched (REQ-L01-02).
    #[schemars(extend("type" = "object"))]
    pub params: Value,
    /// Absent = not touched (DEC-091, REQ-L01-10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u8", range(min = 0, max = 100))]
    pub skin_protect: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "RetouchRecipe")]
    pub retouch_recipe: Option<RetouchRecipe>,
    #[serde(default, skip_serializing_if = "PresetAssets::is_empty")]
    pub assets: PresetAssets,
    /// Path relative to the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", regex(pattern = r"^[A-Za-z0-9_./-]{1,128}$"))]
    pub thumbnail: Option<String>,
    /// Unknown root fields, written back unchanged.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// System presets use `Key` (`preset.builtin.<id>`); user/pack presets use `Text` (REQ-L01-23).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(untagged, deny_unknown_fields)]
pub enum PresetName {
    Key {
        #[schemars(regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$"))]
        key: String,
    },
    Text {
        #[schemars(length(min = 1, max = 80))]
        vi: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "String", length(max = 80))]
        en: Option<String>,
    },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    #[default]
    General,
    Portrait,
    Wedding,
    Graduation,
    Travel,
    Street,
    Film,
    Bw,
    Food,
    Product,
    Night,
    Traditional,
}

/// WB inside the overlay (REQ-L01-13). `Relative` comes first: `untagged` tries variants in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum WbOverlay {
    Relative {
        relative: WbRelative,
    },
    Absolute {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        temp_k: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint: Option<i16>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WbRelative {
    /// −200..=200
    pub temp_mired_delta: f32,
    /// −150..=150
    pub tint_delta: i16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RetouchRecipe {
    #[schemars(range(min = 0, max = 3))]
    pub level: u8,
    /// SPEC-R03
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["keep", "cool_white", "warm_white", "cream", "honey"]))]
    pub skin_tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "u8", range(min = 0, max = 100))]
    pub skin_tone_amount: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresetAssets {
    /// `.cube` only in v1 (SPEC-P08).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "AssetRef")]
    pub lut: Option<AssetRef>,
}

impl PresetAssets {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lut.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetRef {
    #[schemars(regex(pattern = r"^[A-Za-z0-9_./-]{1,128}$"))]
    pub file: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["display_srgb", "display_rec709_g24", "scene_log_literaw"]))]
    pub input_space: Option<String>,
    #[schemars(length(min = 2, max = 64))]
    pub license: String,
}

/// Where a preset comes from (Concept §4.4 (1), BR-036).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    #[serde(default)]
    pub source: ProvenanceSource,
    #[serde(default)]
    #[schemars(length(max = 16), inner(url))]
    pub urls: Vec<String>,
    /// ISO date
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub collected: Option<String>,
    /// Id in `presets_vn.json` / `presets_cn.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub derived_from: Option<String>,
    #[serde(default)]
    pub verified_from_source: bool,
    #[serde(default)]
    pub unsourced_fields: Vec<String>,
    #[serde(default)]
    pub dropped_fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", extend("enum" = ["high", "medium", "low"]))]
    pub confidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub curator: Option<String>,
    /// Short BAP report id (SPEC-L04).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", length(max = 64))]
    pub bap_report: Option<String>,
    /// Shows the "Experimental" label (BR-036).
    #[serde(default)]
    pub experimental: bool,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceSource {
    #[default]
    User,
    Internal,
    Research,
    ImportXmp,
    Pack,
}

const SCHEMA_EXAMPLE: &str = r#"{
  "$schema": "https://literaw.app/schema/preset/1.json",
  "schema_version": 1, "id": "vn_kem_01", "version": "1.0.0",
  "name": { "key": "preset.builtin.vn_kem_01" },
  "category": "portrait", "tags": ["warm", "cream"],
  "context": ["wedding", "prewedding", "graduation"], "avoid_context": ["food"],
  "provenance": { "source": "research", "derived_from": "vn-kem-01", "verified_from_source": false, "confidence": "medium", "experimental": true },
  "amount_default": 80, "groups": ["tone", "color", "effects", "wb"], "params_schema_version": 2,
  "params": {
    "wb": { "relative": { "temp_mired_delta": -24, "tint_delta": 5 } },
    "exposure": { "ev": 0.2 },
    "tone": { "contrast": -20, "highlights": -40, "shadows": 25, "whites": -10, "blacks": 20 },
    "curve": { "rgb": [[0, 0.0588], [0.251, 0.2745], [0.7529, 0.7843], [1, 0.9804]] },
    "hsl": { "orange": { "h": 0, "s": -15, "l": 15 }, "yellow": { "s": -20 } },
    "grading": { "shadows": { "h": 30, "s": 10 }, "highlights": { "h": 50, "s": 12 }, "balance": 0 },
    "presence": { "clarity": -10 },
    "effects": { "grain": { "amount": 10 } }
  },
  "skin_protect": 60
}"#;

/// Pretty-printed, deterministic JSON Schema 2020-12 of [`PresetFile`], with trailing newline.
#[must_use]
pub fn preset_schema_json() -> String {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut schema = serde_json::to_value(generator.into_root_schema_for::<PresetFile>())
        .unwrap_or_else(|_| json!({}));
    if let Some(obj) = schema.as_object_mut() {
        obj.insert("$id".into(), json!(PRESET_SCHEMA_URL));
        obj.insert("title".into(), json!("LiteRAW preset v1 (SPEC-L01)"));
        obj.insert(
            "examples".into(),
            json!([serde_json::from_str::<Value>(SCHEMA_EXAMPLE).unwrap_or_default()]),
        );
    }
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}

/// A usable preset: `file.params` holds only known, in-range paths of class `yes`/`opt_in`.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedPreset {
    pub file: PresetFile,
    pub report: LoadReport,
}

/// Parses untrusted preset bytes (REQ-L01-14, REQ-L01-15). When reading from disk, stop after
/// `MAX_PRESET_BYTES + 1` bytes.
///
/// # Errors
/// [`PresetError`] naming the first problem that makes the file unusable.
pub fn load_preset(bytes: &[u8]) -> Result<LoadedPreset, PresetError> {
    load_preset_with_chain(bytes, PARAMS_SCHEMA_VERSION, PARAMS_MIGRATIONS)
}

/// [`load_preset`] with an explicit target `params_schema_version` and migration chain.
///
/// # Errors
/// Same as [`load_preset`], and `migration_failed` if a step is missing or fails.
pub fn load_preset_with_chain(
    bytes: &[u8],
    target: u32,
    chain: &[(u32, MigrateFn)],
) -> Result<LoadedPreset, PresetError> {
    if bytes.len() > MAX_PRESET_BYTES {
        return Err(invalid("max_bytes_exceeded", ""));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("invalid_utf8", ""))?;
    check_limits(text)?;
    let Ok(Value::Object(mut root)) = serde_json::from_str(text) else {
        return Err(invalid("invalid_type", ""));
    };
    check_root(&root)?;

    let version = root["params_schema_version"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or_default();
    let mut params = root.remove("params").unwrap_or_default();
    for from in version..target {
        let (_, step) = chain
            .iter()
            .find(|(v, _)| *v == from)
            .ok_or_else(|| invalid("migration_failed", "/params_schema_version"))?;
        params =
            step(params).map_err(|e| invalid("migration_failed", format!("/params{}", e.path)))?;
    }
    let mut report = LoadReport {
        readonly_newer: version > target,
        ..LoadReport::default()
    };
    if version < target {
        report.migrated_from = Some(version);
        root.insert("params_schema_version".into(), target.into());
    }

    let Value::Object(params) = params else {
        return Err(invalid("invalid_type", "/params"));
    };
    let params = clean_params(params, "", &mut report)?;
    root.insert("params".into(), Value::Object(params));
    let file =
        serde_json::from_value(Value::Object(root)).map_err(|_| invalid("invalid_type", ""))?;
    Ok(LoadedPreset { file, report })
}

type Checked<T = ()> = Result<T, PresetError>;

fn invalid(reason: &'static str, pointer: impl Into<String>) -> PresetError {
    PresetError {
        reason,
        pointer: pointer.into(),
    }
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Checks syntax, depth and leaf count on the token stream, before any [`Value`] is built.
fn check_limits(text: &str) -> Checked {
    let mut state = ScanState::default();
    let mut de = serde_json::Deserializer::from_str(text);
    let scan = Scan {
        state: &mut state,
        depth: 0,
        in_array: false,
    };
    let result = scan.deserialize(&mut de).and_then(|()| de.end());
    match (state.exceeded, result) {
        (Some(e), _) => Err(e),
        (None, Err(_)) => Err(invalid("invalid_json", "")),
        (None, Ok(())) => Ok(()),
    }
}

#[derive(Default)]
struct ScanState {
    /// Pointer to the current value, or to the outermost array around it.
    path: String,
    leaves: usize,
    exceeded: Option<PresetError>,
}

struct Scan<'s> {
    state: &'s mut ScanState,
    depth: usize,
    in_array: bool,
}

impl Scan<'_> {
    /// Points at the outermost array around the value, else at its root field.
    fn exceed<E: Error>(&mut self, reason: &'static str) -> E {
        let path = &self.state.path;
        let root_field = path.match_indices('/').nth(1).map_or(path.len(), |m| m.0);
        let end = if self.in_array {
            path.len()
        } else {
            root_field
        };
        self.state.exceeded = Some(invalid(reason, &path[..end]));
        E::custom(reason)
    }

    fn leaf<E: Error>(&mut self) -> Result<(), E> {
        self.state.leaves += 1;
        if self.state.leaves > MAX_LEAVES {
            return Err(self.exceed("max_leaves_exceeded"));
        }
        Ok(())
    }

    fn enter<E: Error>(&mut self) -> Result<(), E> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.exceed("max_depth_exceeded"));
        }
        Ok(())
    }

    fn child(&mut self) -> Scan<'_> {
        Scan {
            state: self.state,
            depth: self.depth,
            in_array: self.in_array,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Scan<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, de: D) -> Result<(), D::Error> {
        de.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Scan<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E: Error>(mut self, _: bool) -> Result<(), E> {
        self.leaf()
    }
    fn visit_i64<E: Error>(mut self, _: i64) -> Result<(), E> {
        self.leaf()
    }
    fn visit_u64<E: Error>(mut self, _: u64) -> Result<(), E> {
        self.leaf()
    }
    fn visit_f64<E: Error>(mut self, _: f64) -> Result<(), E> {
        self.leaf()
    }
    fn visit_str<E: Error>(mut self, _: &str) -> Result<(), E> {
        self.leaf()
    }
    fn visit_unit<E: Error>(mut self) -> Result<(), E> {
        self.leaf()
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
        self.in_array = true;
        self.enter()?;
        let mut empty = true;
        while seq.next_element_seed(self.child())?.is_some() {
            empty = false;
        }
        if empty { self.leaf() } else { Ok(()) }
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<(), A::Error> {
        self.enter()?;
        let len = self.state.path.len();
        let mut empty = true;
        while let Some(key) = map.next_key::<String>()? {
            empty = false;
            if !self.in_array {
                self.state.path.push('/');
                self.state.path.push_str(&escape(&key));
            }
            map.next_value_seed(self.child())?;
            self.state.path.truncate(len);
        }
        if empty { self.leaf() } else { Ok(()) }
    }
}

const REQUIRED: [&str; 8] = [
    "schema_version",
    "id",
    "version",
    "name",
    "params_schema_version",
    "params",
    "groups",
    "amount_default",
];

/// Validates every root field except the content of `params`, like `preset.schema.json`.
fn check_root(root: &Map<String, Value>) -> Checked {
    // First: another preset format may differ in every other field.
    if let Some(v) = root.get("schema_version") {
        let only = i64::from(PRESET_SCHEMA_VERSION);
        int_in(
            v,
            "/schema_version",
            only,
            only,
            "unsupported_schema_version",
        )?;
    }
    let missing: Vec<&str> = REQUIRED
        .into_iter()
        .filter(|k| !root.contains_key(*k))
        .collect();
    match missing[..] {
        [] => {}
        [one] => return Err(invalid("missing_field", format!("/{one}"))),
        _ => return Err(invalid("missing_field", "")),
    }

    for (key, v) in root {
        let at = format!("/{key}");
        match key.as_str() {
            "$schema" => ensure(v == PRESET_SCHEMA_URL, "invalid_schema_url", &at)?,
            "id" => text(v, &at, "invalid_id", is_id)?,
            "version" => text(v, &at, "invalid_version", is_semver)?,
            "name" | "description" => check_name(v, &at)?,
            "category" => ensure(is_variant::<Category>(v), "invalid_enum", &at)?,
            "tags" => check_tags(v, &at, 16)?,
            "context" | "avoid_context" => check_tags(v, &at, 15)?,
            "provenance" => check_provenance(v)?,
            "amount_default" | "skin_protect" => int_in(v, &at, 0, 100, "out_of_range")?,
            "groups" => check_groups(v)?,
            "params_schema_version" => int_in(
                v,
                &at,
                i64::from(MIN_PARAMS_SCHEMA_VERSION),
                i64::from(u32::MAX),
                "unsupported_params_schema_version",
            )?,
            "params" => ensure(v.is_object(), "invalid_type", &at)?,
            "retouch_recipe" => check_retouch(v)?,
            "assets" => check_assets(v)?,
            "thumbnail" => text(v, &at, "invalid_path", is_path)?,
            _ => {}
        }
    }
    Ok(())
}

fn ensure(ok: bool, reason: &'static str, at: &str) -> Checked {
    if ok { Ok(()) } else { Err(invalid(reason, at)) }
}

fn int_in(v: &Value, at: &str, min: i64, max: i64, reason: &'static str) -> Checked {
    ensure(v.is_i64() || v.is_u64(), "invalid_type", at)?;
    let ok = v.as_i64().is_some_and(|n| (min..=max).contains(&n));
    ensure(ok, reason, at)
}

fn text(v: &Value, at: &str, reason: &'static str, ok: impl Fn(&str) -> bool) -> Checked {
    let s = v.as_str().ok_or_else(|| invalid("invalid_type", at))?;
    ensure(ok(s), reason, at)
}

/// serde also reads a unit variant from `{"variant": null}`; the schema allows only the string.
fn is_variant<T: DeserializeOwned>(v: &Value) -> bool {
    v.is_string() && T::deserialize(v).is_ok()
}

/// serde also reads a struct from an array and an `Option` from null; the schema allows neither.
fn section<T: DeserializeOwned>(v: &Value, at: &str) -> Checked<T> {
    let map = v.as_object().ok_or_else(|| invalid("invalid_type", at))?;
    ensure(!map.values().any(Value::is_null), "invalid_type", at)?;
    T::deserialize(v).map_err(|_| invalid("invalid_type", at))
}

fn made_of(s: &str, max: usize, ok: impl Fn(u8) -> bool) -> bool {
    (1..=max).contains(&s.len()) && s.bytes().all(ok)
}

fn is_word(c: u8) -> bool {
    matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_')
}

fn is_hex(c: u8) -> bool {
    matches!(c, b'a'..=b'f' | b'0'..=b'9')
}

fn is_id(s: &str) -> bool {
    made_of(s, 64, is_word)
}

fn is_semver(s: &str) -> bool {
    s.split('.').count() == 3
        && s.split('.')
            .all(|n| made_of(n, usize::MAX, |c| c.is_ascii_digit()))
}

fn is_path(s: &str) -> bool {
    made_of(s, 128, |c| {
        c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'/' | b'-')
    })
}

fn starts_lowercase(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
}

fn is_i18n_key(s: &str) -> bool {
    starts_lowercase(s) && s.contains('.') && s.split('.').all(|p| made_of(p, usize::MAX, is_word))
}

fn check_name(v: &Value, at: &str) -> Checked {
    const BAD: &str = "invalid_name";
    let map = v.as_object().ok_or_else(|| invalid(BAD, at))?;
    ensure(PresetName::deserialize(v).is_ok(), BAD, at)?;
    for (key, part) in map {
        let min = usize::from(key == "vi");
        let ok = part.as_str().is_some_and(|s| match key.as_str() {
            "key" => is_i18n_key(s),
            _ => (min..=80).contains(&s.chars().count()),
        });
        ensure(ok, BAD, &format!("{at}/{key}"))?;
    }
    Ok(())
}

fn check_tags(v: &Value, at: &str, max: usize) -> Checked {
    let tags = v.as_array().ok_or_else(|| invalid("invalid_type", at))?;
    ensure(tags.len() <= max, "too_many_items", at)?;
    for (i, tag) in tags.iter().enumerate() {
        text(tag, &format!("{at}/{i}"), "invalid_tag", |s| {
            made_of(s, 32, is_word) && starts_lowercase(s)
        })?;
    }
    Ok(())
}

fn check_groups(v: &Value) -> Checked {
    let groups = v
        .as_array()
        .filter(|g| !g.is_empty())
        .ok_or_else(|| invalid("invalid_groups", "/groups"))?;
    for (i, group) in groups.iter().enumerate() {
        let known = is_variant::<PresetGroup>(group);
        ensure(known, "invalid_groups", &format!("/groups/{i}"))?;
        ensure(!groups[..i].contains(group), "duplicate_groups", "/groups")?;
    }
    Ok(())
}

fn check_provenance(v: &Value) -> Checked {
    let p: Provenance = section(v, "/provenance")?;
    ensure(p.urls.len() <= 16, "too_many_items", "/provenance/urls")?;
    for (key, value) in [
        ("derived_from", &p.derived_from),
        ("curator", &p.curator),
        ("bap_report", &p.bap_report),
    ] {
        let fits = value.as_ref().is_none_or(|s| s.chars().count() <= 64);
        ensure(fits, "too_long", &format!("/provenance/{key}"))?;
    }
    one_of(
        p.confidence.as_deref(),
        &["high", "medium", "low"],
        "/provenance/confidence",
    )
}

fn one_of(value: Option<&str>, allowed: &[&str], at: &str) -> Checked {
    let ok = value.is_none_or(|s| allowed.contains(&s));
    ensure(ok, "invalid_enum", at)
}

fn check_retouch(v: &Value) -> Checked {
    let r: RetouchRecipe = section(v, "/retouch_recipe")?;
    ensure(r.level <= 3, "out_of_range", "/retouch_recipe/level")?;
    ensure(
        r.skin_tone_amount.is_none_or(|a| a <= 100),
        "out_of_range",
        "/retouch_recipe/skin_tone_amount",
    )?;
    one_of(
        r.skin_tone.as_deref(),
        &["keep", "cool_white", "warm_white", "cream", "honey"],
        "/retouch_recipe/skin_tone",
    )
}

fn check_assets(v: &Value) -> Checked {
    section::<PresetAssets>(v, "/assets")?;
    let Some(lut) = v.get("lut") else {
        return Ok(());
    };
    let lut: AssetRef = section(lut, "/assets/lut")?;
    ensure(is_path(&lut.file), "invalid_path", "/assets/lut/file")?;
    ensure(
        lut.sha256.len() == 64 && lut.sha256.bytes().all(is_hex),
        "invalid_sha256",
        "/assets/lut/sha256",
    )?;
    ensure(
        (2..=64).contains(&lut.license.chars().count()),
        "invalid_license",
        "/assets/lut/license",
    )?;
    one_of(
        lut.input_space.as_deref(),
        &["display_srgb", "display_rec709_g24", "scene_log_literaw"],
        "/assets/lut/input_space",
    )
}

/// Full default params: the shape of every known path.
fn defaults() -> &'static Value {
    static DEFAULTS: OnceLock<Value> = OnceLock::new();
    DEFAULTS.get_or_init(|| serde_json::to_value(DevelopParams::default()).unwrap_or_default())
}

/// Schema `[min, max]` of every numeric leaf.
fn ranges() -> &'static BTreeMap<String, (f64, f64)> {
    static RANGES: OnceLock<BTreeMap<String, (f64, f64)>> = OnceLock::new();
    RANGES.get_or_init(|| {
        param_catalog(SourceKind::Raw)
            .into_iter()
            .filter_map(|m| Some((m.path, (m.min?, m.max?))))
            .collect()
    })
}

/// Keeps the known `yes`/`opt_in` paths, clamped into range; everything else goes to `report`.
/// A bad value is an error, except in a newer file, where it may be valid there: it is ignored.
fn clean_params(
    params: Map<String, Value>,
    prefix: &str,
    report: &mut LoadReport,
) -> Checked<Map<String, Value>> {
    let mut out = Map::new();
    for (key, mut v) in params {
        let path = format!("{prefix}/{}", escape(&key));
        let checked = match (defaults().pointer(&path), &mut v) {
            (Some(_), v) if path == "/wb" => check_wb(v),
            (Some(Value::Object(_)), Value::Object(section)) => {
                let section = clean_params(std::mem::take(section), &path, report)?;
                if !section.is_empty() {
                    out.insert(key, Value::Object(section));
                }
                continue;
            }
            (Some(Value::Object(_)), _) => {
                Err(invalid("invalid_param_type", format!("/params{path}")))
            }
            (Some(default), v)
                if matches!(
                    rule_of(&path),
                    Some((PresetClass::Yes | PresetClass::OptIn, _))
                ) =>
            {
                check_leaf(&path, default, v)
            }
            _ => {
                report.ignored_paths.push(path);
                continue;
            }
        };
        match checked {
            Ok(clamped) => {
                report.clamped.extend(clamped);
                out.insert(key, v);
            }
            Err(_) if report.readonly_newer => report.ignored_paths.push(path),
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

fn clamped_item(path: &str, original: Value) -> ReportItem {
    ReportItem {
        path: path.to_owned(),
        reason_key: "common.preset.report.clamped".to_owned(),
        value: Some(original),
    }
}

/// Clamps a number, keeping integers integral unless the bound is fractional (truncating it would
/// leave the value out of range for ever); returns the old value if it changed.
#[allow(clippy::cast_possible_truncation)] // the bounds of integer leaves are small integers
fn clamp_number(v: &mut Value, min: f64, max: f64) -> Option<Value> {
    let old = v.as_f64()?;
    if (min..=max).contains(&old) {
        return None;
    }
    let new = old.clamp(min, max);
    let new = if v.is_f64() || new.fract() != 0.0 {
        Value::from(new)
    } else {
        Value::from(new as i64)
    };
    Some(std::mem::replace(v, new))
}

fn check_leaf(path: &str, default: &Value, v: &mut Value) -> Checked<Vec<ReportItem>> {
    let at = format!("/params{path}");
    let original = v.clone();
    if default.is_number() {
        let fits = v.is_number() && (default.is_f64() || !v.is_f64());
        ensure(fits, "invalid_param_type", &at)?;
        if let Some((min, max)) = ranges().get(path) {
            clamp_number(v, *min, *max);
        }
    } else {
        // Same trap as in `is_variant`.
        let fits = !default.is_string() || v.is_string();
        ensure(fits, "invalid_param_type", &at)?;
        let mut trial = defaults().clone();
        // Each round clamps one array item, so this ends.
        loop {
            if let Some(slot) = trial.pointer_mut(path) {
                slot.clone_from(v);
            }
            let params = DevelopParams::deserialize(&trial)
                .map_err(|_| invalid("invalid_param_type", &at))?;
            let Err(e) = params.validate() else { break };
            let ParamError::Range {
                path: bad,
                min,
                max,
            } = e
            else {
                return Err(invalid("invalid_param_value", at));
            };
            bad.strip_prefix(path)
                .and_then(|item| v.pointer_mut(item))
                .and_then(|item| clamp_number(item, min, max))
                .ok_or_else(|| invalid("invalid_param_value", &at))?;
        }
        // Patterns of params.schema.json, which `validate` does not check.
        let ok = v.as_str().is_none_or(|s| match path {
            "/look/film_sim" => is_id(s),
            "/look/lut_id" => match s.split_once('@') {
                Some((id, version)) => is_id(id) && is_semver(version),
                None => is_id(s),
            },
            "/profile/id" => is_profile_id(s),
            _ => true,
        });
        ensure(ok, "invalid_param_value", &at)?;
    }
    if *v == original {
        return Ok(Vec::new());
    }
    Ok(vec![clamped_item(path, original)])
}

fn is_profile_id(s: &str) -> bool {
    s == "vn_neutral"
        || s.strip_prefix("camera_")
            .is_some_and(|name| made_of(name, usize::MAX, is_word))
        || s.strip_prefix("dcp:")
            .is_some_and(|hash| hash.len() >= 16 && made_of(hash, 64, is_hex))
}

/// `wb` is absolute or relative (REQ-L01-13), unlike `DevelopParams.wb`.
fn check_wb(v: &mut Value) -> Checked<Vec<ReportItem>> {
    let bad = || invalid("invalid_wb_overlay", "/params/wb");
    let map = v.as_object_mut().ok_or_else(bad)?;
    let mut clamped = Vec::new();
    if let Some(relative) = map.get_mut("relative").and_then(Value::as_object_mut) {
        for (key, limit) in [("temp_mired_delta", 200.0), ("tint_delta", 150.0)] {
            if let Some(old) = relative
                .get_mut(key)
                .and_then(|n| clamp_number(n, -limit, limit))
            {
                clamped.push(clamped_item(&format!("/wb/relative/{key}"), old));
            }
        }
    } else {
        for (key, leaf) in map {
            let path = format!("/wb/{key}");
            let default = defaults().pointer(&path).ok_or_else(bad)?;
            clamped.extend(check_leaf(&path, default, leaf)?);
        }
    }
    WbOverlay::deserialize(&*v).map_err(|_| bad())?;
    Ok(clamped)
}
