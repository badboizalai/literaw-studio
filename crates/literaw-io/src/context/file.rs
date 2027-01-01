//! Contract types and generated JSON Schema for Context Profiles v1 (SPEC-L04).
//!
//! Field shapes mirror `specs/features/SPEC-L04-context-profiles-trend-pack/contracts/context_profile_types.rs`
//! and SPEC-R06 `contracts/context-defaults.md` §1.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::ContextLoadError;

pub const CONTEXT_IDS: [&str; 15] = [
    "wedding",
    "prewedding",
    "graduation",
    "corporate",
    "beauty_ad",
    "fashion",
    "street",
    "travel",
    "food",
    "product",
    "newborn",
    "elderly",
    "mens",
    "aodai",
    "night_neon",
];

pub const DEFAULT_ALIASES: [(&str, &str); 3] = [
    ("male", "mens"),
    ("studio", "prewedding"),
    ("co_phuc", "aodai"),
];

/// Estimated mired shift per warmth unit for profile defaults (SPEC-L04 §9 Q4).
pub const WARMTH_TO_MIRED: f32 = -6.0;

pub const SCHEMA_VERSION: u32 = 1;
pub const CONTEXT_SCHEMA_URL: &str = "https://literaw.app/schema/context/1.json";

/// Canonical Context Profile identifier (`CONTEXT_IDS`). IPC uses `Option<ContextId>` for `none`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    specta::Type,
)]
#[schemars(extend("enum" = [
    "wedding",
    "prewedding",
    "graduation",
    "corporate",
    "beauty_ad",
    "fashion",
    "street",
    "travel",
    "food",
    "product",
    "newborn",
    "elderly",
    "mens",
    "aodai",
    "night_neon"
]))]
pub struct ContextId(pub String);

impl ContextId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ContextId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ContextId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextProfilesFile {
    #[schemars(extend("const" = 1))]
    pub schema_version: u32,
    #[schemars(regex(pattern = r"^\d+\.\d+\.\d+$"))]
    pub data_version: String,
    #[schemars(length(min = 15, max = 15), extend("uniqueItems" = true))]
    pub profiles: Vec<ContextProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextProfile {
    pub id: ContextId,
    #[schemars(regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$"))]
    pub name_key: String,
    #[schemars(regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$"))]
    pub goal_key: String,
    #[schemars(
        length(max = 5),
        inner(regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$"))
    )]
    pub avoid: Vec<String>,
    pub retouch: ContextRetouchData,
    pub tone_defaults: ToneDefaults,
    pub presets: PresetRecs,
    pub ui: ProfileUi,
    pub provenance: ProfileProvenance,
}

/// Retouch block owned by SPEC-R06 (`context-defaults.md` §1); passed to R06 for resolution/clamping.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextRetouchData {
    #[schemars(range(min = 0, max = 3))]
    pub retouch_level_default: u8,
    #[schemars(range(min = 0.0, max = 70.0))]
    pub default_smoothing_pct: f32,
    pub liquify_max_pct: LiquifyCaps,
    #[schemars(range(min = 0, max = 3))]
    pub grain_level: u8,
    #[serde(rename = "max_delta_L")]
    #[schemars(range(min = 2.0, max = 12.0))]
    pub max_delta_l: f32,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "pattern": r"^G(?:0[1-9]|1[0-3])$" }))]
    pub guard_rules: BTreeMap<String, bool>,
    #[serde(default)]
    #[schemars(extend("propertyNames" = { "pattern": r"^G(?:0[1-9]|1[0-3])\.[a-z_]+$" }))]
    pub guard_overrides: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiquifyCaps {
    #[schemars(range(min = 0.0, max = 6.0))]
    pub face: f32,
    #[schemars(range(min = 0.0, max = 15.0))]
    pub eye: f32,
    #[schemars(range(min = 0.0, max = 6.0))]
    pub body: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToneDefaults {
    #[schemars(range(min = -20, max = 20))]
    pub contrast_delta: i16,
    #[schemars(range(min = -20, max = 20))]
    pub saturation_delta: i16,
    #[schemars(range(min = -2.0, max = 2.0))]
    pub warmth_delta: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresetRecs {
    #[schemars(
        length(max = 5),
        extend("uniqueItems" = true),
        inner(regex(pattern = r"^[a-z0-9_]{1,64}$"))
    )]
    pub recommended: Vec<String>,
    #[serde(default)]
    #[schemars(length(max = 16), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,31}$")))]
    pub avoid_tags: Vec<String>,
    #[schemars(range(min = 40, max = 100))]
    pub skin_protect_min: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileUi {
    #[schemars(regex(pattern = r"^[a-z0-9_-]{1,32}$"))]
    pub icon: String,
    #[schemars(range(min = 0, max = 999))]
    pub order: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileProvenance {
    #[schemars(extend("enum" = ["research", "internal"]))]
    pub source: String,
    #[schemars(extend("enum" = ["estimate", "low", "medium", "high"]))]
    pub confidence: String,
    #[serde(default)]
    #[schemars(length(max = 16), inner(length(max = 128)))]
    pub refs: Vec<String>,
    #[serde(default)]
    #[schemars(length(max = 16))]
    pub overrides: Vec<ProfileOverride>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileOverride {
    pub field: String,
    pub from: Value,
    pub to: Value,
    #[schemars(length(max = 200))]
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ContextSummary {
    pub id: ContextId,
    pub name_key: String,
    pub goal_key: String,
    pub avoid_keys: Vec<String>,
    pub level: u8,
    pub icon: String,
    pub recommended_preset_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(default, rename_all = "camelCase")]
pub struct ApplyContextOpts {
    pub with_preset: bool,
    pub with_retouch: bool,
}

/// Pretty-printed, deterministic JSON Schema 2020-12 of [`ContextProfilesFile`], with trailing newline.
#[must_use]
pub fn context_profile_schema_json() -> String {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut schema = serde_json::to_value(generator.into_root_schema_for::<ContextProfilesFile>())
        .unwrap_or_else(|_| json!({}));
    if let Some(obj) = schema.as_object_mut() {
        obj.insert("$id".into(), json!(CONTEXT_SCHEMA_URL));
        obj.insert(
            "title".into(),
            json!("LiteRAW Context Profiles v1 (SPEC-L04; phần retouch theo SPEC-R06 context-defaults §1)"),
        );
    }
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}

impl ContextProfilesFile {
    /// Strictly parses and validates a catalog file against SPEC-L04 §3 (REQ-L04-01, REQ-L04-02).
    ///
    /// # Errors
    /// Returns [`ContextLoadError`] if JSON syntax, schema version, `data_version`, profile set,
    /// or any field bound is invalid.
    pub fn from_json_strict(json_str: &str) -> Result<Self, ContextLoadError> {
        let file: Self = serde_json::from_str(json_str)?;
        file.validate()?;
        Ok(file)
    }

    /// Validates all invariants of a parsed [`ContextProfilesFile`].
    ///
    /// # Errors
    /// Returns [`ContextLoadError`] on the first violation.
    pub fn validate(&self) -> Result<(), ContextLoadError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ContextLoadError::UnsupportedSchemaVersion {
                found: Some(self.schema_version),
                expected: SCHEMA_VERSION,
            });
        }
        if !is_semver(&self.data_version) {
            return Err(ContextLoadError::InvalidCatalog("data_version"));
        }
        if self.profiles.len() != CONTEXT_IDS.len() {
            return Err(ContextLoadError::InvalidCatalog("profiles"));
        }
        let mut seen = BTreeSet::new();
        for profile in &self.profiles {
            if !CONTEXT_IDS.contains(&profile.id.as_str()) || !seen.insert(profile.id.as_str()) {
                return Err(ContextLoadError::InvalidCatalog("id"));
            }
            validate_profile(profile)?;
        }
        Ok(())
    }
}

fn validate_profile(p: &ContextProfile) -> Result<(), ContextLoadError> {
    if !is_i18n_key(&p.name_key) {
        return Err(ContextLoadError::InvalidCatalog("name_key"));
    }
    if !is_i18n_key(&p.goal_key) {
        return Err(ContextLoadError::InvalidCatalog("goal_key"));
    }
    if p.avoid.len() > 5 || !p.avoid.iter().all(|k| is_i18n_key(k)) {
        return Err(ContextLoadError::InvalidCatalog("avoid"));
    }
    validate_retouch(&p.retouch)?;
    validate_tone(p.tone_defaults)?;
    validate_presets(&p.presets)?;
    if !is_icon(&p.ui.icon) || p.ui.order > 999 {
        return Err(ContextLoadError::InvalidCatalog("ui"));
    }
    validate_provenance(&p.provenance)?;
    Ok(())
}

fn validate_retouch(r: &ContextRetouchData) -> Result<(), ContextLoadError> {
    if r.retouch_level_default > 3
        || !(0.0..=70.0).contains(&r.default_smoothing_pct)
        || !(0.0..=6.0).contains(&r.liquify_max_pct.face)
        || !(0.0..=15.0).contains(&r.liquify_max_pct.eye)
        || !(0.0..=6.0).contains(&r.liquify_max_pct.body)
        || r.grain_level > 3
        || !(2.0..=12.0).contains(&r.max_delta_l)
    {
        return Err(ContextLoadError::InvalidCatalog("retouch"));
    }
    if !r.guard_rules.keys().all(|k| is_guard_rule_key(k)) {
        return Err(ContextLoadError::InvalidCatalog("retouch.guard_rules"));
    }
    if !r
        .guard_overrides
        .iter()
        .all(|(k, v)| is_guard_override_key(k) && v.is_finite())
    {
        return Err(ContextLoadError::InvalidCatalog("retouch.guard_overrides"));
    }
    Ok(())
}

fn validate_tone(t: ToneDefaults) -> Result<(), ContextLoadError> {
    if !(-20..=20).contains(&t.contrast_delta)
        || !(-20..=20).contains(&t.saturation_delta)
        || !(-2.0..=2.0).contains(&t.warmth_delta)
    {
        return Err(ContextLoadError::InvalidCatalog("tone_defaults"));
    }
    Ok(())
}

fn validate_presets(p: &PresetRecs) -> Result<(), ContextLoadError> {
    if p.recommended.len() > 5 || !(40..=100).contains(&p.skin_protect_min) {
        return Err(ContextLoadError::InvalidCatalog("presets"));
    }
    let mut seen = BTreeSet::new();
    for id in &p.recommended {
        if !is_preset_id(id) || !seen.insert(id.as_str()) {
            return Err(ContextLoadError::InvalidCatalog("presets.recommended"));
        }
    }
    if p.avoid_tags.len() > 16 || !p.avoid_tags.iter().all(|t| is_tag(t)) {
        return Err(ContextLoadError::InvalidCatalog("presets.avoid_tags"));
    }
    Ok(())
}

fn validate_provenance(p: &ProfileProvenance) -> Result<(), ContextLoadError> {
    if !matches!(p.source.as_str(), "research" | "internal")
        || !matches!(
            p.confidence.as_str(),
            "estimate" | "low" | "medium" | "high"
        )
        || p.refs.len() > 16
        || !p.refs.iter().all(|r| r.len() <= 128)
        || p.overrides.len() > 16
        || !p.overrides.iter().all(|o| o.reason.len() <= 200)
    {
        return Err(ContextLoadError::InvalidCatalog("provenance"));
    }
    Ok(())
}

pub(super) fn is_semver(s: &str) -> bool {
    let mut parts = s.split('.');
    let valid_part = |p: Option<&str>| {
        p.is_some_and(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()))
    };
    valid_part(parts.next())
        && valid_part(parts.next())
        && valid_part(parts.next())
        && parts.next().is_none()
}

pub(super) fn is_i18n_key(s: &str) -> bool {
    let mut parts = s.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let first_ok = first.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && first
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !first_ok {
        return false;
    }
    let mut count = 0usize;
    for seg in parts {
        if seg.is_empty()
            || !seg
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return false;
        }
        count += 1;
    }
    count >= 1
}

pub(super) fn is_preset_id(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn is_tag(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn is_icon(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

fn is_guard_rule_key(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 3 || bytes[0] != b'G' {
        return false;
    }
    matches!(
        (bytes[1], bytes[2]),
        (b'0', b'1'..=b'9') | (b'1', b'0'..=b'3')
    )
}

fn is_guard_override_key(s: &str) -> bool {
    let Some((rule, suffix)) = s.split_once('.') else {
        return false;
    };
    is_guard_rule_key(rule)
        && !suffix.is_empty()
        && suffix.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}
