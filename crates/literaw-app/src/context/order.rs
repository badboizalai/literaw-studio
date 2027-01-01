//! Ranks the already-filtered L01 list using local metadata (REQ-L04-12, REQ-L04-15).

use literaw_io::context::{LoadedProfile, canonical_id};
use literaw_preset::{PresetLibrary, PresetSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMatch {
    Fit,
    Avoid,
}

fn includes(ids: &[String], canonical: &str) -> bool {
    ids.iter().any(|id| canonical_id(id) == Some(canonical))
}

/// Avoid takes precedence even when the preset declares both matches.
#[must_use]
pub fn match_context(preset: &PresetSummary, context: &str) -> Option<ContextMatch> {
    let canonical = canonical_id(context)?;
    if includes(&preset.avoid_context, canonical) {
        Some(ContextMatch::Avoid)
    } else if includes(&preset.context, canonical) {
        Some(ContextMatch::Fit)
    } else {
        None
    }
}

pub(crate) fn retouch_level(profile: &LoadedProfile) -> u8 {
    literaw_retouch::guard::resolve(profile.id.as_str(), profile.retouch_value(), None)
        .context
        .retouch_level
}

/// Maps only eligible recommendations from the verified release pack to installed ids.
#[must_use]
pub fn recommended(library: &PresetLibrary, profile: &LoadedProfile) -> Vec<String> {
    let context = profile.id.as_str();
    let level = retouch_level(profile);
    profile
        .presets
        .recommended
        .iter()
        .filter_map(|id| {
            let (summary, file) = library.verified_pack_preset(
                "trend_2026_1",
                &format!("presets/{id}.literaw-preset.json"),
            )?;
            if summary.experimental
                || match_context(&summary, context) != Some(ContextMatch::Fit)
                || summary
                    .tags
                    .iter()
                    .any(|tag| profile.presets.avoid_tags.contains(tag))
                || file.skin_protect.unwrap_or_default() < profile.presets.skin_protect_min
                || (level == 0 && file.retouch_recipe.is_some())
            {
                return None;
            }
            if context == "corporate"
                && (file.assets.lut.is_some()
                    || file
                        .params
                        .pointer("/look/lut_id")
                        .is_some_and(|lut| !lut.is_null())
                    || file
                        .params
                        .pointer("/effects/grain/amount")
                        .and_then(serde_json::Value::as_f64)
                        .is_some_and(|n| n > 0.0)
                    || file
                        .retouch_recipe
                        .as_ref()
                        .and_then(|r| r.skin_tone.as_deref())
                        .is_some_and(|tone| tone != "keep"))
            {
                return None;
            }
            Some(summary.id)
        })
        .collect()
}

/// Orders recommended ids first, then matches, then other presets in existing L01 order.
pub fn rank_presets(
    presets: &mut [PresetSummary],
    profile: &LoadedProfile,
    recommended: &[String],
) {
    presets.sort_by_cached_key(|preset| {
        if match_context(preset, profile.id.as_str()) == Some(ContextMatch::Fit) {
            recommended
                .iter()
                .position(|id| id == &preset.id)
                .unwrap_or(recommended.len())
        } else {
            recommended.len() + 1
        }
    });
}
