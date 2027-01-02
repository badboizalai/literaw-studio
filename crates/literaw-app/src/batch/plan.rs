//! Pure copy and sync planning (DEC-105). Sidecar patches are relative to sparse target defaults.

use literaw_core::params::{DevelopParams, SourceKind, WbMode};
use literaw_io::sidecar::{ParamChangeLite, PatchOp, ops_from_change};
use serde_json::{Map, Value};

use super::CopyGroup::{Crop, CropAspect, Liquify, Masks, Retouch};
use super::{
    CopyGroup, CopyResult, ImageId, RetouchFace, RetouchTarget, SettingsClipboard, SkipItem,
    SkipReason, copy_group_of, masks, retouch,
};

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("empty or unavailable copy groups")]
    InvalidGroups,
    #[error("retouch scale must be between 0.0 and 1.5")]
    InvalidRetouchScale,
    #[error(transparent)]
    Params(#[from] serde_json::Error),
}

fn check_copy_groups(groups: &[CopyGroup]) -> Result<(), PlanError> {
    if groups.is_empty() {
        return Err(PlanError::InvalidGroups);
    }
    Ok(())
}

fn check_apply_groups(groups: &[CopyGroup], liquify_confirmed: bool) -> Result<(), PlanError> {
    if groups.is_empty() || (groups.contains(&Liquify) && !liquify_confirmed) {
        return Err(PlanError::InvalidGroups);
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub struct SyncTarget<'a> {
    pub image_id: &'a str,
    pub params: &'a DevelopParams,
    pub kind: SourceKind,
    /// Whether the oriented source and target are both landscape or both portrait.
    pub same_orientation: bool,
}

fn selected(group: CopyGroup, groups: &[CopyGroup]) -> bool {
    groups.contains(&group) || (group == CropAspect && groups.contains(&Crop))
}

fn collect(values: &mut Map<String, Value>, groups: &[CopyGroup], path: String, value: Value) {
    if let Value::Object(fields) = value {
        for (key, child) in fields {
            collect(values, groups, format!("{path}/{key}"), child);
        }
    } else if (path == "/retouch/layers"
        && (groups.contains(&Retouch) || groups.contains(&Liquify)))
        || copy_group_of(&path).is_some_and(|g| selected(g, groups))
    {
        values.insert(path, value);
    }
}

/// Result of planning one target image, including whether R06 clamped any retouch layer.
pub(crate) struct SyncPlan {
    pub patch: Vec<PatchOp>,
    pub skipped: Vec<SkipItem>,
    pub limited: bool,
}

impl SettingsClipboard {
    /// Snapshot selected leaves, including defaults that may differ on another image.
    ///
    /// # Errors
    /// Rejects empty or unavailable groups and values that cannot be serialized.
    pub fn copy(
        source_image: ImageId,
        params: &DevelopParams,
        groups: &[CopyGroup],
    ) -> Result<(Self, CopyResult), PlanError> {
        Self::copy_with_faces(source_image, params, groups, None)
    }

    /// Snapshot selected leaves using optional M03 faces to identify the source primary face.
    ///
    /// # Errors
    /// Rejects empty or unavailable groups and values that cannot be serialized.
    pub(crate) fn copy_with_faces(
        source_image: ImageId,
        params: &DevelopParams,
        groups: &[CopyGroup],
        source_faces: Option<&[RetouchFace]>,
    ) -> Result<(Self, CopyResult), PlanError> {
        check_copy_groups(groups)?;
        let mut values = Map::new();
        let source = serde_json::to_value(params)?;
        collect(&mut values, groups, String::new(), source);
        if matches!(params.wb.mode, WbMode::Auto | WbMode::AsShot) {
            values.remove("/wb/temp_k");
            values.remove("/wb/tint");
        }
        let mut skipped_masks = 0;
        if let Some(slot) = values.get_mut("/masks") {
            let copied = masks::copy(&params.masks);
            skipped_masks = u32::try_from(params.masks.len() - copied.len()).unwrap_or(u32::MAX);
            *slot = Value::Array(copied);
        }
        if let Some(slot) = values.get_mut("/retouch/layers") {
            let mut copied = Vec::new();
            if groups.contains(&Retouch) {
                copied.extend(retouch::copy_layers(&params.retouch.layers, source_faces));
            }
            if groups.contains(&Liquify) {
                copied.extend(retouch::copy_liquify_layers(&params.retouch.layers));
            }
            *slot = Value::Array(copied);
        }
        let result = CopyResult {
            groups: groups.to_vec(),
            paths: u32::try_from(values.len()).unwrap_or(u32::MAX),
            skipped_masks,
        };
        let clipboard = Self {
            source_image,
            groups: groups.to_vec(),
            values,
        };
        Ok((clipboard, result))
    }
}

/// Plan one paste, optionally restricted to a subset of the copied groups.
///
/// # Errors
/// Rejects empty or unavailable groups and invalid parameter values.
pub fn plan_sync(
    source: &SettingsClipboard,
    groups: &[CopyGroup],
    target: SyncTarget<'_>,
) -> Result<(Vec<PatchOp>, Vec<SkipItem>), PlanError> {
    let plan = plan_sync_with_retouch(source, groups, target, None, false)?;
    Ok((plan.patch, plan.skipped))
}

/// Plan one paste with optional retouch faces, destination context, Amount factor, and liquify
/// confirmation state.
///
/// # Errors
/// Rejects empty or unconfirmed liquify groups, out-of-range retouch scale, and invalid parameter
/// values.
pub(crate) fn plan_sync_with_retouch(
    source: &SettingsClipboard,
    groups: &[CopyGroup],
    target: SyncTarget<'_>,
    retouch_target: Option<RetouchTarget<'_>>,
    liquify_confirmed: bool,
) -> Result<SyncPlan, PlanError> {
    check_apply_groups(groups, liquify_confirmed)?;
    if let Some(rt) = retouch_target {
        retouch::validate_retouch_scale(Some(rt.scale))?;
    }
    let mut next = serde_json::to_value(target.params)?;
    let mut changed_paths = Vec::new();
    let mut skipped = Vec::new();
    let mut limited = false;
    let skip = |group, reason| SkipItem {
        image_id: target.image_id.into(),
        group: Some(group),
        reason,
    };
    let mut groups = groups.to_vec();
    if !target.same_orientation && groups.contains(&Crop) && source.groups.contains(&Crop) {
        skipped.push(skip(Crop, SkipReason::OrientationMismatch));
        groups.retain(|g| *g != Crop);
    }
    for (path, value) in &source.values {
        let Some(slot) = next.pointer_mut(path) else {
            continue;
        };
        if let ("/retouch/layers", Value::Array(copied)) = (path.as_str(), value) {
            let mut layers = target.params.retouch.layers.clone();
            for group in [Retouch, Liquify]
                .into_iter()
                .filter(|group| groups.contains(group) && source.groups.contains(group))
            {
                let Some(rt) = retouch_target else {
                    skipped.push(skip(group, SkipReason::FaceAnalysisUnavailable));
                    continue;
                };
                let outcome = if group == Retouch {
                    retouch::apply_layers(&layers, copied, rt)?
                } else {
                    retouch::apply_liquify_layers(&layers, copied, rt)?
                };
                limited |= outcome.limited;
                skipped.extend(
                    outcome
                        .skipped
                        .into_iter()
                        .map(|reason| skip(group, reason)),
                );
                layers = outcome.layers;
            }
            if layers == target.params.retouch.layers {
                continue;
            }
            *slot = Value::Array(layers);
            changed_paths.push(path.clone());
            continue;
        }
        let Some(group) = copy_group_of(path).filter(|g| selected(*g, &groups)) else {
            continue;
        };
        if let (Masks, Value::Array(copied)) = (group, value) {
            match masks::merge(&target.params.masks, copied) {
                Ok(merged) => *slot = Value::Array(merged),
                Err(reason) => {
                    skipped.push(skip(group, reason));
                    continue;
                }
            }
        } else if slot == value {
            continue;
        } else {
            slot.clone_from(value);
        }
        changed_paths.push(path.clone());
    }
    if changed_paths.is_empty() {
        return Ok(SyncPlan {
            patch: Vec::new(),
            skipped,
            limited,
        });
    }
    let after: DevelopParams = serde_json::from_value(next)?;
    let patch = ops_from_change(&ParamChangeLite {
        changed_paths,
        before: target.params.to_sparse_json(target.kind),
        after: after.to_sparse_json(target.kind),
        label: None,
        coalesce_key: None,
        source: "batch",
    });
    Ok(SyncPlan {
        patch,
        skipped,
        limited,
    })
}
