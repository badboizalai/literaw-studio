//! Copy/paste/sync groups of `DevelopParams` paths (contracts/copy-groups.md, DEC-105).

use literaw_preset::{PresetGroup, rule_of};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CopyGroup {
    Tone,
    Color,
    Look,
    Detail,
    Effects,
    Wb,
    Optics,
    CropAspect,
    Crop,
    Masks,
    Retouch,
    Liquify,
}

impl CopyGroup {
    /// Ticked the first time the dialog opens (REQ-U08-02).
    #[must_use]
    pub fn selected_by_default(self) -> bool {
        !matches!(
            self,
            Self::CropAspect | Self::Crop | Self::Masks | Self::Retouch | Self::Liquify
        )
    }
}

/// Group of a params leaf (JSON Pointer); `None` = never copied, or not a params leaf.
///
/// `/retouch/layers` returns [`CopyGroup::Retouch`]; [`CopyGroup::Liquify`] shares that leaf and
/// is split off by layer `type`, not by path.
#[must_use]
pub fn copy_group_of(path: &str) -> Option<CopyGroup> {
    if let Some((_, Some(group))) = rule_of(path) {
        return Some(match group {
            PresetGroup::Tone => CopyGroup::Tone,
            PresetGroup::Color => CopyGroup::Color,
            PresetGroup::Look => CopyGroup::Look,
            PresetGroup::Detail => CopyGroup::Detail,
            PresetGroup::Effects => CopyGroup::Effects,
            PresetGroup::Wb => CopyGroup::Wb,
            PresetGroup::Retouch => CopyGroup::Retouch,
            PresetGroup::Optics => CopyGroup::Optics,
            PresetGroup::CropAspect => CopyGroup::CropAspect,
        });
    }
    // Preset `never` leaves that U08 does copy.
    match path {
        "/geometry/crop/x"
        | "/geometry/crop/y"
        | "/geometry/crop/w"
        | "/geometry/crop/h"
        | "/geometry/crop/angle"
        | "/geometry/rotate"
        | "/geometry/flip_h"
        | "/geometry/perspective/v"
        | "/geometry/perspective/h"
        | "/geometry/perspective/rotate"
        | "/geometry/perspective/scale" => Some(CopyGroup::Crop),
        "/masks" => Some(CopyGroup::Masks),
        "/retouch/layers" => Some(CopyGroup::Retouch),
        _ => None,
    }
}
