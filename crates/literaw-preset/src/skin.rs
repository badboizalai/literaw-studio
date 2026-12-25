//! Root skin protection mapping for preset application and pack authoring (REQ-L01-10/11).

use crate::{PresetFile, PresetGroup};
use literaw_core::params::SkinProtectScope;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const STRENGTH: &str = "/look/skin_protect";
const SCOPE: &str = "/look/skin_protect_scope";
const PRESENCE: &str = "/presence/skin_protect";

/// Map the root field into an overlay target B before taking the matching snapshot of A.
///
/// Remove these paths from the flattened overlay and report any that were supplied in
/// `params`, even when their groups are unselected or the root field is absent.
pub fn apply_skin_protect(
    preset: &PresetFile,
    groups: &[PresetGroup],
    b: &mut BTreeMap<String, Value>,
    ignored_paths: &mut Vec<String>,
) {
    for path in [STRENGTH, SCOPE, PRESENCE] {
        b.remove(path);
        if preset.params.pointer(path).is_some()
            && !ignored_paths.iter().any(|ignored| ignored == path)
        {
            ignored_paths.push(path.to_owned());
        }
    }

    let color = groups.contains(&PresetGroup::Color);
    if let Some(strength) = preset.skin_protect
        && (color || groups.contains(&PresetGroup::Look))
    {
        b.insert(STRENGTH.to_owned(), strength.into());
        if color && strength > 0 {
            b.insert(PRESENCE.to_owned(), true.into());
            b.insert(SCOPE.to_owned(), json!(SkinProtectScope::ColorStack));
        }
    }
}

/// Whether a preset should carry the missing-skin-protection warning when saved into a pack.
#[must_use]
pub fn needs_pack_skin_protect_warning(preset: &PresetFile) -> bool {
    preset.skin_protect.unwrap_or_default() == 0
        && preset
            .groups
            .iter()
            .any(|group| matches!(group, PresetGroup::Color | PresetGroup::Look))
}
