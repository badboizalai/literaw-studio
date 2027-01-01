//! Context Profile catalog loader, alias normalization, and fault-tolerant fallback
//! (SPEC-L04 REQ-L04-01, REQ-L04-02, REQ-L04-10, REQ-L04-23).
//!
//! The `retouch` object of each loaded profile is kept as raw [`serde_json::Value`] so callers
//! pass it straight into `literaw_retouch::guard::resolve`, avoiding any reverse crate dependency.

pub mod file;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::Value;

pub use file::{
    ApplyContextOpts, CONTEXT_IDS, CONTEXT_SCHEMA_URL, ContextId, ContextProfile,
    ContextProfilesFile, ContextRetouchData, ContextSummary, DEFAULT_ALIASES, LiquifyCaps,
    PresetRecs, ProfileOverride, ProfileProvenance, ProfileUi, SCHEMA_VERSION, ToneDefaults,
    WARMTH_TO_MIRED, context_profile_schema_json,
};

/// Bundled v1 catalog (`resources/context/profiles.v1.json`).
pub const BUNDLED_PROFILES_JSON: &str =
    include_str!("../../../../resources/context/profiles.v1.json");

const CONTRAST_MIN: i64 = -20;
const CONTRAST_MAX: i64 = 20;
const WARMTH_MIN: f32 = -2.0;
const WARMTH_MAX: f32 = 2.0;
const SKIN_PROTECT_MIN: i64 = 40;
const SKIN_PROTECT_MAX: i64 = 100;

/// Fatal errors when loading a Context Profiles catalog.
#[derive(Debug, thiserror::Error)]
pub enum ContextLoadError {
    #[error("failed to read context profiles file")]
    Io(#[from] std::io::Error),
    #[error("failed to parse context profiles JSON")]
    Parse(#[from] serde_json::Error),
    #[error("unsupported context profiles schema_version: {found:?} (expected {expected})")]
    UnsupportedSchemaVersion { found: Option<u32>, expected: u32 },
    #[error("invalid context profiles catalog field: {0}")]
    InvalidCatalog(&'static str),
}

/// Normalizes a canonical id or legacy alias (`male -> mens`, `studio -> prewedding`,
/// `co_phuc -> aodai`, DEC-097) to its canonical `&'static str`.
///
/// Returns `None` for `"none"` or any unknown/removed id.
#[must_use]
pub fn canonical_id(raw: &str) -> Option<&'static str> {
    if let Some(&canonical) = CONTEXT_IDS.iter().find(|&&id| id == raw) {
        return Some(canonical);
    }
    DEFAULT_ALIASES
        .iter()
        .find_map(|&(alias, target)| (alias == raw).then_some(target))
}

/// A single Context Profile loaded for runtime use.
#[derive(Debug, Clone)]
pub struct LoadedProfile {
    pub id: ContextId,
    pub name_key: String,
    pub goal_key: String,
    pub avoid: Vec<String>,
    pub tone_defaults: ToneDefaults,
    pub presets: PresetRecs,
    pub ui: ProfileUi,
    pub provenance: ProfileProvenance,
    retouch: Option<Value>,
}

impl LoadedProfile {
    /// Raw `retouch` JSON block for handoff to `literaw_retouch::guard::resolve`.
    #[must_use]
    pub fn retouch_value(&self) -> Option<&Value> {
        self.retouch.as_ref()
    }
}

/// Loaded catalog and count of repaired/skipped faults (REQ-L04-10).
#[derive(Debug, Clone)]
pub struct CatalogLoadResult {
    pub catalog: ContextCatalog,
    pub faults: u32,
}

/// Runtime catalog of Context Profiles ordered by `ui.order`.
#[derive(Debug, Clone)]
pub struct ContextCatalog {
    data_version: String,
    profiles: Vec<LoadedProfile>,
    index: BTreeMap<String, usize>,
}

impl ContextCatalog {
    /// Loads the bundled `resources/context/profiles.v1.json`.
    ///
    /// # Errors
    /// Returns [`ContextLoadError`] if the bundled JSON is malformed or has a wrong schema version.
    pub fn load_bundled() -> Result<CatalogLoadResult, ContextLoadError> {
        Self::load_str(BUNDLED_PROFILES_JSON)
    }

    /// Loads a catalog from a file on disk using fault-tolerant per-record parsing (REQ-L04-10).
    ///
    /// # Errors
    /// Returns [`ContextLoadError`] on I/O failure, invalid JSON, or unsupported `schema_version`.
    pub fn load_file(path: &Path) -> Result<CatalogLoadResult, ContextLoadError> {
        let content = fs::read_to_string(path)?;
        Self::load_str(&content)
    }

    /// Loads a catalog from a JSON string using fault-tolerant per-record parsing (REQ-L04-10).
    ///
    /// Unknown profile ids are skipped; missing/invalid tone and preset fields are defaulted or
    /// clamped; the raw `retouch` value is preserved for R06 resolution. All warnings emit static
    /// `field` and `reason` codes only.
    ///
    /// # Errors
    /// Returns [`ContextLoadError`] on invalid JSON or unsupported `schema_version`.
    pub fn load_str(json: &str) -> Result<CatalogLoadResult, ContextLoadError> {
        let root: Value = serde_json::from_str(json)?;
        let Some(obj) = root.as_object() else {
            return Err(ContextLoadError::InvalidCatalog("root"));
        };

        let found_version = obj
            .get("schema_version")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok());
        if found_version != Some(SCHEMA_VERSION) {
            tracing::warn!(
                field = "schema_version",
                reason = "unsupported",
                "context profiles catalog rejected"
            );
            return Err(ContextLoadError::UnsupportedSchemaVersion {
                found: found_version,
                expected: SCHEMA_VERSION,
            });
        }

        let mut faults = Faults(0);
        let data_version = match obj.get("data_version").and_then(Value::as_str) {
            Some(v) if file::is_semver(v) => v.to_owned(),
            Some(_) => {
                faults.report("data_version", "format");
                "0.0.0".to_owned()
            }
            None => {
                faults.report("data_version", "missing");
                "0.0.0".to_owned()
            }
        };

        let mut profiles = Vec::new();
        let mut seen = BTreeSet::new();

        match obj.get("profiles").and_then(Value::as_array) {
            Some(items) => {
                for item in items {
                    if let Some(profile) = parse_profile_lenient(item, &mut seen, &mut faults) {
                        profiles.push(profile);
                    }
                }
            }
            None => {
                faults.report("profiles", "type");
            }
        }

        profiles.sort_by_key(|p| {
            let canonical_rank = CONTEXT_IDS
                .iter()
                .position(|&id| id == p.id.as_str())
                .unwrap_or(CONTEXT_IDS.len());
            (p.ui.order, canonical_rank)
        });

        let index = profiles
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.as_str().to_owned(), i))
            .collect();

        Ok(CatalogLoadResult {
            catalog: Self {
                data_version,
                profiles,
                index,
            },
            faults: faults.0,
        })
    }

    #[must_use]
    pub fn data_version(&self) -> &str {
        &self.data_version
    }

    #[must_use]
    pub fn profiles(&self) -> &[LoadedProfile] {
        &self.profiles
    }

    /// Looks up a profile by canonical id or alias (`male`, `studio`, `co_phuc`).
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&LoadedProfile> {
        let canonical = canonical_id(id)?;
        let &idx = self.index.get(canonical)?;
        self.profiles.get(idx)
    }

    /// Resolves a stored sidecar `meta.context_id` (REQ-L04-10, `ipc-context.md`).
    ///
    /// - `None` or `Some("none")` -> `None` with no warning.
    /// - Known canonical id or alias present in this catalog -> `Some(ContextId)`.
    /// - Unknown or removed id -> logs static `warn!(field = "context_id", reason = "unknown")`
    ///   and returns `None` (`none` fallback), leaving the sidecar value untouched.
    #[must_use]
    pub fn resolve_stored_id(&self, stored: Option<&str>) -> Option<ContextId> {
        let raw = stored?;
        if raw == "none" {
            return None;
        }
        if let Some(profile) = self.get(raw) {
            return Some(profile.id.clone());
        }
        tracing::warn!(
            field = "context_id",
            reason = "unknown",
            "stored context profile id unresolved"
        );
        None
    }

    /// Picks the first valid canonical profile id from onboarding `suggested_profiles` (REQ-L04-22).
    #[must_use]
    pub fn first_suggested<S: AsRef<str>>(&self, suggested: &[S]) -> Option<ContextId> {
        suggested
            .iter()
            .find_map(|raw| self.get(raw.as_ref()).map(|p| p.id.clone()))
    }
}

struct Faults(u32);

impl Faults {
    fn report(&mut self, field: &'static str, reason: &'static str) {
        self.0 += 1;
        tracing::warn!(field, reason, "context profile data repaired");
    }
}

fn parse_profile_lenient(
    item: &Value,
    seen: &mut BTreeSet<&'static str>,
    faults: &mut Faults,
) -> Option<LoadedProfile> {
    let Some(obj) = item.as_object() else {
        faults.report("profile", "type");
        return None;
    };

    let raw_id = match obj.get("id") {
        Some(Value::String(s)) => s.as_str(),
        Some(_) => {
            faults.report("id", "type");
            return None;
        }
        None => {
            faults.report("id", "missing");
            return None;
        }
    };

    let Some(canonical) = canonical_id(raw_id) else {
        faults.report("id", "unknown");
        return None;
    };

    if !seen.insert(canonical) {
        faults.report("id", "duplicate");
        return None;
    }

    let name_key = parse_i18n_field(
        obj.get("name_key"),
        "name_key",
        || format!("context.profile.{canonical}.label"),
        faults,
    );
    let goal_key = parse_i18n_field(
        obj.get("goal_key"),
        "goal_key",
        || format!("common.context.goal.{canonical}"),
        faults,
    );
    let avoid = parse_avoid(obj.get("avoid"), faults);
    let tone_defaults = parse_tone_defaults(obj.get("tone_defaults"), faults);
    let presets = parse_presets(obj.get("presets"), faults);
    let ui = parse_ui(obj.get("ui"), faults);
    let provenance = parse_provenance(obj.get("provenance"), faults);
    let retouch = obj.get("retouch").cloned();

    Some(LoadedProfile {
        id: ContextId(canonical.to_owned()),
        name_key,
        goal_key,
        avoid,
        tone_defaults,
        presets,
        ui,
        provenance,
        retouch,
    })
}

fn parse_i18n_field(
    val: Option<&Value>,
    field: &'static str,
    fallback: impl FnOnce() -> String,
    faults: &mut Faults,
) -> String {
    match val {
        Some(Value::String(s)) if file::is_i18n_key(s) => s.clone(),
        Some(Value::String(_)) => {
            faults.report(field, "format");
            fallback()
        }
        Some(_) => {
            faults.report(field, "type");
            fallback()
        }
        None => {
            faults.report(field, "missing");
            fallback()
        }
    }
}

fn parse_avoid(val: Option<&Value>, faults: &mut Faults) -> Vec<String> {
    let Some(val) = val else {
        faults.report("avoid", "missing");
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        faults.report("avoid", "type");
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if out.len() >= 5 {
            faults.report("avoid", "range");
            break;
        }
        match item.as_str() {
            Some(s) if file::is_i18n_key(s) => out.push(s.to_owned()),
            Some(_) => faults.report("avoid", "format"),
            None => faults.report("avoid", "type"),
        }
    }
    out
}

fn parse_tone_defaults(val: Option<&Value>, faults: &mut Faults) -> ToneDefaults {
    let Some(val) = val else {
        faults.report("tone_defaults", "missing");
        return ToneDefaults::default();
    };
    let Some(obj) = val.as_object() else {
        faults.report("tone_defaults", "type");
        return ToneDefaults::default();
    };
    ToneDefaults {
        contrast_delta: parse_clamped_i16(
            obj.get("contrast_delta"),
            "tone_defaults.contrast_delta",
            CONTRAST_MIN,
            CONTRAST_MAX,
            0,
            faults,
        ),
        saturation_delta: parse_clamped_i16(
            obj.get("saturation_delta"),
            "tone_defaults.saturation_delta",
            CONTRAST_MIN,
            CONTRAST_MAX,
            0,
            faults,
        ),
        warmth_delta: parse_clamped_f32(
            obj.get("warmth_delta"),
            "tone_defaults.warmth_delta",
            WARMTH_MIN,
            WARMTH_MAX,
            0.0,
            faults,
        ),
    }
}

fn parse_clamped_i16(
    val: Option<&Value>,
    field: &'static str,
    min: i64,
    max: i64,
    default: i16,
    faults: &mut Faults,
) -> i16 {
    let Some(val) = val else {
        faults.report(field, "missing");
        return default;
    };
    let Some(n) = val.as_i64() else {
        faults.report(field, "type");
        return default;
    };
    let clamped = n.clamp(min, max);
    if clamped != n {
        faults.report(field, "range");
    }
    i16::try_from(clamped).unwrap_or(default)
}

fn parse_clamped_f32(
    val: Option<&Value>,
    field: &'static str,
    min: f32,
    max: f32,
    default: f32,
    faults: &mut Faults,
) -> f32 {
    let Some(val) = val else {
        faults.report(field, "missing");
        return default;
    };
    let Some(n) = val.as_f64() else {
        faults.report(field, "type");
        return default;
    };
    #[allow(clippy::cast_possible_truncation)]
    let n = n as f32;
    if !n.is_finite() {
        faults.report(field, "type");
        return default;
    }
    let clamped = n.clamp(min, max);
    #[allow(clippy::float_cmp)]
    if clamped != n {
        faults.report(field, "range");
    }
    clamped
}

fn parse_presets(val: Option<&Value>, faults: &mut Faults) -> PresetRecs {
    let fallback = || PresetRecs {
        recommended: Vec::new(),
        avoid_tags: Vec::new(),
        skin_protect_min: 40,
    };
    let Some(val) = val else {
        faults.report("presets", "missing");
        return fallback();
    };
    let Some(obj) = val.as_object() else {
        faults.report("presets", "type");
        return fallback();
    };

    let mut recommended = Vec::new();
    match obj.get("recommended") {
        Some(Value::Array(arr)) => {
            let mut seen = BTreeSet::new();
            for item in arr {
                if recommended.len() >= 5 {
                    faults.report("presets.recommended", "range");
                    break;
                }
                match item.as_str() {
                    Some(s) if file::is_preset_id(s) => {
                        if seen.insert(s) {
                            recommended.push(s.to_owned());
                        } else {
                            faults.report("presets.recommended", "duplicate");
                        }
                    }
                    Some(_) => faults.report("presets.recommended", "format"),
                    None => faults.report("presets.recommended", "type"),
                }
            }
        }
        Some(_) => faults.report("presets.recommended", "type"),
        None => faults.report("presets.recommended", "missing"),
    }

    let mut avoid_tags = Vec::new();
    if let Some(tags) = obj.get("avoid_tags") {
        match tags.as_array() {
            Some(arr) => {
                for item in arr {
                    if avoid_tags.len() >= 16 {
                        faults.report("presets.avoid_tags", "range");
                        break;
                    }
                    match item.as_str() {
                        Some(s) if file::is_tag(s) => avoid_tags.push(s.to_owned()),
                        Some(_) => faults.report("presets.avoid_tags", "format"),
                        None => faults.report("presets.avoid_tags", "type"),
                    }
                }
            }
            None => faults.report("presets.avoid_tags", "type"),
        }
    }

    let skin_protect_min = if let Some(v) = obj.get("skin_protect_min") {
        if let Some(n) = v.as_i64() {
            let clamped = n.clamp(SKIN_PROTECT_MIN, SKIN_PROTECT_MAX);
            if clamped != n {
                faults.report("presets.skin_protect_min", "range");
            }
            u8::try_from(clamped).unwrap_or(40)
        } else {
            faults.report("presets.skin_protect_min", "type");
            40
        }
    } else {
        faults.report("presets.skin_protect_min", "missing");
        40
    };

    PresetRecs {
        recommended,
        avoid_tags,
        skin_protect_min,
    }
}

fn parse_ui(val: Option<&Value>, faults: &mut Faults) -> ProfileUi {
    let fallback = || ProfileUi {
        icon: "sparkles".to_owned(),
        order: 999,
    };
    let Some(val) = val else {
        faults.report("ui", "missing");
        return fallback();
    };
    let Some(obj) = val.as_object() else {
        faults.report("ui", "type");
        return fallback();
    };

    let icon = match obj.get("icon") {
        Some(Value::String(s)) if file::is_icon(s) => s.clone(),
        Some(Value::String(_)) => {
            faults.report("ui.icon", "format");
            "sparkles".to_owned()
        }
        Some(_) => {
            faults.report("ui.icon", "type");
            "sparkles".to_owned()
        }
        None => {
            faults.report("ui.icon", "missing");
            "sparkles".to_owned()
        }
    };

    let order = if let Some(v) = obj.get("order") {
        if let Some(n) = v.as_i64() {
            let clamped = n.clamp(0, 999);
            if clamped != n {
                faults.report("ui.order", "range");
            }
            u16::try_from(clamped).unwrap_or(999)
        } else {
            faults.report("ui.order", "type");
            999
        }
    } else {
        faults.report("ui.order", "missing");
        999
    };

    ProfileUi { icon, order }
}

fn parse_provenance(val: Option<&Value>, faults: &mut Faults) -> ProfileProvenance {
    let fallback = || ProfileProvenance {
        source: "internal".to_owned(),
        confidence: "estimate".to_owned(),
        refs: Vec::new(),
        overrides: Vec::new(),
    };
    let Some(val) = val else {
        faults.report("provenance", "missing");
        return fallback();
    };
    match serde_json::from_value::<ProfileProvenance>(val.clone()) {
        Ok(p)
            if matches!(p.source.as_str(), "research" | "internal")
                && matches!(
                    p.confidence.as_str(),
                    "estimate" | "low" | "medium" | "high"
                ) =>
        {
            p
        }
        _ => {
            faults.report("provenance", "invalid");
            fallback()
        }
    }
}
