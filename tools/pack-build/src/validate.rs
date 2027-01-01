//! Candidate preset validation & forbidden-term scanner (SPEC-L04 REQ-L04-06, 07, 17, 20).

use literaw_io::context::{CONTEXT_IDS, ContextCatalog};
use literaw_preset::{PresetFile, PresetName, ProvenanceSource, load_preset};
use serde_json::Value;

use crate::PackBuildError;

/// Forbidden terms per `SPEC-L04/contracts/i18n-keys.md` §3 (case-insensitive).
/// Note: `"đen trắng"` (monochrome) is explicitly allowed.
pub const FORBIDDEN_TERMS: &[&str] = &[
    "trắng da",
    "làm trắng",
    "trắng sáng",
    "whitening",
    "whiten",
    "美白",
    "douyin",
    "tiktok",
    "抖音",
    "xiaohongshu",
    "小红书",
    "instagram",
    "kodak",
    "portra",
    "fuji",
    "fujifilm",
    "polaroid",
    "王家卫",
    "wong kar",
    "morandi",
    "maillard",
    "纯欲",
];

const ALLOWED_LUT_LICENSES: &[&str] = &["CC0-1.0", "CC0", "MIT", "Apache-2.0", "internal"];

/// Returns every forbidden term present in `text` (case-insensitive).
/// Pure-ASCII brand terms require non-alphabetic boundaries so words like `"portrait"`
/// do not falsely trigger `"portra"`.
#[must_use]
pub fn find_forbidden_terms(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    FORBIDDEN_TERMS
        .iter()
        .copied()
        .filter(|term| matches_term(&lower, term))
        .collect()
}

fn matches_term(haystack: &str, term: &str) -> bool {
    if !term.is_ascii() || term == "whiten" {
        return haystack.contains(term);
    }
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(offset) = haystack[start..].find(term) {
        let idx = start + offset;
        let end = idx + term.len();
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphabetic();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphabetic();
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

/// Validates a candidate preset against L01 `load_preset` and SPEC-L04 REQ-L04-06, 07, 17, 20.
///
/// # Errors
/// Returns [`PackBuildError::Validation`] describing the first violation.
pub fn validate_candidate(preset: &PresetFile) -> Result<(), PackBuildError> {
    let bytes = serde_json::to_vec(preset)?;
    let loaded = load_preset(&bytes)
        .map_err(|e| PackBuildError::Validation(format!("{}: L01 load error: {e}", preset.id)))?;
    if !loaded.report.ignored_paths.is_empty() {
        return Err(PackBuildError::Validation(format!(
            "{}: ignored_paths {:?}",
            preset.id, loaded.report.ignored_paths
        )));
    }
    if !loaded.report.clamped.is_empty() {
        return Err(PackBuildError::Validation(format!(
            "{}: clamped values {:?}",
            preset.id, loaded.report.clamped
        )));
    }

    if !matches!(
        preset.provenance.source,
        ProvenanceSource::Research | ProvenanceSource::Internal
    ) {
        return Err(PackBuildError::Validation(format!(
            "{}: provenance.source must be research or internal",
            preset.id
        )));
    }
    if preset.amount_default > 100 {
        return Err(PackBuildError::Validation(format!(
            "{}: amount_default {} > 100",
            preset.id, preset.amount_default
        )));
    }

    let catalog = ContextCatalog::load_bundled()
        .map_err(|e| PackBuildError::Validation(format!("context catalog error: {e}")))?
        .catalog;

    if preset.context.is_empty() {
        return Err(PackBuildError::Validation(format!(
            "{}: context must not be empty",
            preset.id
        )));
    }
    let mut min_sp: u8 = 40;
    for ctx in &preset.context {
        if !CONTEXT_IDS.contains(&ctx.as_str()) {
            return Err(PackBuildError::Validation(format!(
                "{}: non-canonical context {ctx}",
                preset.id
            )));
        }
        if let Some(prof) = catalog.get(ctx) {
            min_sp = min_sp.max(prof.presets.skin_protect_min);
        }
    }
    for ctx in &preset.avoid_context {
        if !CONTEXT_IDS.contains(&ctx.as_str()) {
            return Err(PackBuildError::Validation(format!(
                "{}: non-canonical avoid_context {ctx}",
                preset.id
            )));
        }
        if preset.context.contains(ctx) {
            return Err(PackBuildError::Validation(format!(
                "{}: {ctx} in both context and avoid_context",
                preset.id
            )));
        }
    }

    let sp = preset.skin_protect.ok_or_else(|| {
        PackBuildError::Validation(format!("{}: skin_protect is required", preset.id))
    })?;
    if sp < min_sp {
        return Err(PackBuildError::Validation(format!(
            "{}: skin_protect {sp} < required min {min_sp}",
            preset.id
        )));
    }

    check_context_rules(preset)?;

    // REQ-L04-17: LUT asset license check.
    if let Some(lut) = &preset.assets.lut
        && !ALLOWED_LUT_LICENSES.contains(&lut.license.as_str())
    {
        return Err(PackBuildError::Validation(format!(
            "{}: disallowed LUT license {}",
            preset.id, lut.license
        )));
    }

    // REQ-L04-17 & REQ-L04-20: vi/en Text name & description, no forbidden terms.
    check_text_field(&preset.id, "name", &preset.name)?;
    let desc = preset.description.as_ref().ok_or_else(|| {
        PackBuildError::Validation(format!("{}: description is required", preset.id))
    })?;
    check_text_field(&preset.id, "description", desc)?;

    Ok(())
}

fn check_context_rules(preset: &PresetFile) -> Result<(), PackBuildError> {
    // REQ-L04-06: retouch_level_default == 0 contexts must not recommend presets with retouch_recipe.
    for zero_ctx in ["street", "food", "product"] {
        if preset.context.iter().any(|c| c == zero_ctx) && preset.retouch_recipe.is_some() {
            return Err(PackBuildError::Validation(format!(
                "{}: context {zero_ctx} forbids retouch_recipe",
                preset.id
            )));
        }
    }

    // REQ-L04-07: corporate forbids LUT, grain > 0, and skin_tone != keep.
    if preset.context.iter().any(|c| c == "corporate") {
        if preset.assets.lut.is_some() || preset.params.pointer("/look/lut_id").is_some() {
            return Err(PackBuildError::Validation(format!(
                "{}: corporate forbids LUT",
                preset.id
            )));
        }
        let grain = preset
            .params
            .pointer("/effects/grain/amount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if grain > 0 {
            return Err(PackBuildError::Validation(format!(
                "{}: corporate forbids grain ({grain})",
                preset.id
            )));
        }
        if preset
            .retouch_recipe
            .as_ref()
            .and_then(|r| r.skin_tone.as_deref())
            .is_some_and(|t| t != "keep")
        {
            return Err(PackBuildError::Validation(format!(
                "{}: corporate forbids skin_tone change",
                preset.id
            )));
        }
    }
    Ok(())
}

fn check_text_field(id: &str, field: &str, text: &PresetName) -> Result<(), PackBuildError> {
    let PresetName::Text { vi, en } = text else {
        return Err(PackBuildError::Validation(format!(
            "{id}: {field} must be PresetName::Text"
        )));
    };
    if vi.trim().is_empty() {
        return Err(PackBuildError::Validation(format!(
            "{id}: {field}.vi is empty"
        )));
    }
    let en = en
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| PackBuildError::Validation(format!("{id}: {field}.en is empty")))?;
    for (lang, val) in [("vi", vi.as_str()), ("en", en)] {
        let hits = find_forbidden_terms(val);
        if !hits.is_empty() {
            return Err(PackBuildError::Validation(format!(
                "{id}: {field}.{lang} contains forbidden terms: {hits:?}"
            )));
        }
    }
    Ok(())
}
