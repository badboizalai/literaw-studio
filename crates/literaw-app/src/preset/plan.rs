//! SPEC-L01: turn the validated sparse overlay into one Amount plan. Only the selected
//! leaves are written back, so later edits outside the plan survive a change of Amount.

use std::collections::BTreeMap;

use literaw_color::{cct::cct_duv_from_xy, primaries::D65_XY};
use literaw_core::geom::crop::fit_crop;
use literaw_core::nodes::wb::{TINT_TO_DUV, WbResolved, WbSource};
use literaw_core::params::{ChangeSource, DevelopParams, ParamChange, ParamStore, WbMode};
use literaw_io::sidecar::{EntrySource, History, HistoryEntry, PatchOp};
use literaw_preset::{ApplyPlan, LoadedPreset, PresetGroup, resolve, resolve_wb, rule_of};
use serde::Deserialize;
use serde_json::{Value, json};

use super::commands::{ApplyReport, DetachedReason};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::session::edit_session::EditSession;

const APPLY: &str = "common.history.preset_apply";
const AMOUNT: &str = "common.history.preset_amount";
const ASPECT: &str = "/geometry/crop/aspect";

pub(crate) struct Active {
    plan: ApplyPlan,
    hash: String,
    pub(super) amount: u8,
    // An initial zero or a change coalesced back to A has no History entry.
    pending: bool,
}

pub(crate) struct Preset {
    loaded: LoadedPreset,
    hash: String,
    pub(super) digest: [u8; 32],
    missing_lut: bool,
}

impl Preset {
    /// Run library I/O before taking the session lock.
    pub(crate) fn new(loaded: LoadedPreset) -> Result<Self, IpcError> {
        let file = &loaded.file;
        let hash = ParamChange::preset_hash(&serde_json::to_value(file).map_err(|_| invalid())?);
        let missing_lut = match file.params.pointer("/look/lut_id").and_then(Value::as_str) {
            Some(id) => !lut_available(id),
            None => file.assets.lut.is_some(),
        };
        Ok(Self {
            loaded,
            hash: hash.to_hex().to_string(),
            digest: *hash.as_bytes(),
            missing_lut,
        })
    }

    /// P(amount) over the params of `store`, which stays as it is. Skipped parts are not reported.
    pub(super) fn params(
        &self,
        session: &EditSession,
        store: &ParamStore,
        selected: Option<&[PresetGroup]>,
        amount: u8,
    ) -> Result<DevelopParams, IpcError> {
        let (mut active, _) = self.build(session, store.get(), selected)?;
        let mut store = store.clone();
        active.apply(&mut store, amount)?;
        Ok(store.get().clone())
    }

    /// Applies the default groups at `amount_default` to `store` (REQ-L04-05).
    ///
    /// # Errors
    /// `E_INVALID_STATE` if this build would skip a part of the preset.
    pub(crate) fn apply_default(
        &self,
        session: &EditSession,
        store: &mut ParamStore,
    ) -> Result<(), IpcError> {
        let (mut active, report) = self.build(session, store.get(), None)?;
        if !report.skipped.is_empty() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        active.apply(store, self.loaded.file.amount_default)?;
        Ok(())
    }

    pub(super) fn build(
        &self,
        session: &EditSession,
        before: &DevelopParams,
        selected: Option<&[PresetGroup]>,
    ) -> Result<(Active, ApplyReport), IpcError> {
        use PresetGroup::{Color, Look, Retouch, Wb};
        let file = &self.loaded.file;
        let mut groups = file.groups.clone();
        groups.retain(|g| selected.map_or_else(|| !g.opt_in(), |s| s.contains(g)));
        groups.sort_unstable();
        groups.dedup();
        let mut report = ApplyReport::from(&self.loaded.report);
        let mut b = BTreeMap::new();
        collect(&file.params, "", &groups, &mut b, &mut report);

        if groups.contains(&Look) && self.missing_lut {
            report.skip(if b.remove("/look/lut_id").is_some() {
                "/look/lut_id"
            } else {
                "/assets/lut"
            });
            // Do not turn up an unrelated LUT already on the image.
            b.remove("/look/amount");
        }
        // This build has neither a denoise model nor ret_apply_auto (REQ-L01-22).
        if b.get("/denoise/mode").and_then(Value::as_str) == Some("ai") {
            b.remove("/denoise/mode");
            b.remove("/denoise/ai_strength");
            report.skip("/denoise/mode");
        }
        if groups.contains(&Retouch) && file.retouch_recipe.is_some() {
            report.skip("/retouch_recipe");
        }
        if let Some(p) = file.skin_protect
            && (groups.contains(&Color) || groups.contains(&Look))
        {
            b.insert("/look/skin_protect".into(), json!(p));
            if p > 0 && groups.contains(&Color) {
                b.insert("/presence/skin_protect".into(), json!(true));
                b.insert("/look/skin_protect_scope".into(), json!("color_stack"));
            }
        }
        let mut wb_a = None;
        if groups.contains(&Wb)
            && let Some(wb) = file.params.get("wb")
        {
            // Decoded currently supplies no camera multipliers or Auto WB. Use the same
            // D65 fallback as nodes::wb::resolve_as_shot; only temp/tint enter Amount.
            let (temp_k, duv) = cct_duv_from_xy(D65_XY);
            let shot = WbResolved {
                temp_k,
                tint: duv / TINT_TO_DUV,
                source: WbSource::AsShotFallbackD65,
                mul: [1.0; 3],
            };
            if matches!(before.wb.mode, WbMode::AsShot | WbMode::Auto) {
                wb_a = Some(shot);
            }
            b.extend(resolve_wb(
                &Deserialize::deserialize(wb).map_err(|_| invalid())?,
                &shot,
            ));
        }
        let values = serde_json::to_value(before).map_err(|_| invalid())?;
        if let Some(aspect) = b.get(ASPECT).and_then(Value::as_str) {
            if matches!(aspect, "free" | "custom") {
                report.skip(ASPECT);
                b.remove(ASPECT);
            } else if values.pointer(ASPECT) != b.get(ASPECT) {
                for (key, value) in fit(session, before, aspect)? {
                    b.insert(format!("/geometry/crop/{key}"), json!(value));
                }
            }
        }
        let a = b
            .keys()
            .map(|path| {
                Ok((
                    path.clone(),
                    values.pointer(path).ok_or_else(invalid)?.clone(),
                ))
            })
            .collect::<Result<_, IpcError>>()?;
        let plan = ApplyPlan {
            preset_id: file.id.clone(),
            preset_hash: self.digest,
            groups,
            a,
            b,
            wb_a,
        };
        Ok((
            Active {
                plan,
                hash: self.hash.clone(),
                amount: 0,
                pending: true,
            },
            report,
        ))
    }
}

fn invalid() -> IpcError {
    IpcError::new(ErrorCode::PresetInvalid)
}

fn lut_available(id: &str) -> bool {
    let Ok(dir) = crate::ipc::commands::lut_dir() else {
        return false;
    };
    // The preset parser has validated the id. Avoid opening (and cleaning) the LUT
    // directory on every slider move when the requested asset does not exist.
    dir.join(format!("{id}.lutbin")).is_file()
        && crate::ipc::commands::look_list().is_ok_and(|rows| rows.iter().any(|row| row.id == id))
}

fn collect(
    value: &Value,
    path: &str,
    groups: &[PresetGroup],
    b: &mut BTreeMap<String, Value>,
    report: &mut ApplyReport,
) {
    if path == "/wb" {
        return;
    }
    if let Some(map) = value.as_object() {
        for (k, v) in map {
            collect(v, &format!("{path}/{k}"), groups, b, report);
        }
    } else if matches!(
        path,
        "/presence/skin_protect" | "/look/skin_protect" | "/look/skin_protect_scope"
    ) {
        report.skip(path);
    } else if let Some((_, Some(group))) = rule_of(path)
        && groups.contains(&group)
    {
        b.insert(path.into(), value.clone());
    }
}

fn fit(
    session: &EditSession,
    before: &DevelopParams,
    aspect: &str,
) -> Result<[(&'static str, f64); 4], IpcError> {
    let map = session
        .preset_map(before)
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
    let ratio = if aspect == "original" {
        let (w, h) = map.src_size;
        if map.orient.swaps_axes() {
            f64::from(h) / f64::from(w)
        } else {
            f64::from(w) / f64::from(h)
        }
    } else {
        let (w, h) = aspect.split_once(':').ok_or_else(invalid)?;
        w.parse::<f64>().map_err(|_| invalid())? / h.parse::<f64>().map_err(|_| invalid())?
    };
    let r = fit_crop(&map, ratio);
    Ok([("x", r.x), ("y", r.y), ("w", r.w), ("h", r.h)])
}

impl Active {
    pub(super) fn id(&self) -> &str {
        &self.plan.preset_id
    }
    pub(super) fn groups(&self) -> &[PresetGroup] {
        &self.plan.groups
    }

    pub(super) fn apply(
        &mut self,
        store: &mut ParamStore,
        amount: u8,
    ) -> Result<Option<ParamChange>, IpcError> {
        let patch = resolve(&self.plan, f32::from(amount) / 100.0).map_err(|_| invalid())?;
        let label = if self.pending { APPLY } else { AMOUNT };
        let mut change = store.apply_merge_patch(
            &patch,
            Some(label.into()),
            Some(format!("preset:{}", self.hash)),
            ChangeSource::Preset,
        )?;
        if let Some(c) = &mut change {
            let names: Vec<_> = self
                .groups()
                .iter()
                .map(|g| json!(g).as_str().unwrap_or_default().to_owned())
                .collect();
            c.label_params = Some(
                [
                    ("preset_id".into(), json!(self.id())),
                    ("preset_hash".into(), json!(self.hash)),
                    ("amount".into(), json!(amount)),
                    ("groups".into(), json!(names.join(","))),
                ]
                .into_iter()
                .collect(),
            );
            self.pending = false;
        }
        self.amount = amount;
        Ok(change)
    }

    // With no persisted root (e.g. Amount returned to zero), retain A/B across
    // unrelated changes. Undo and redo always re-evaluate the History prefix.
    pub(crate) fn keep_pending(&self, change: &ParamChange) -> bool {
        self.pending
            && !matches!(change.source, ChangeSource::Undo | ChangeSource::Redo)
            && !change
                .changed_paths
                .iter()
                .any(|p| self.plan.b.contains_key(p))
    }

    pub(crate) fn after_record(&mut self, history: &History) {
        if self.amount == 0 {
            self.pending = !history.entries.back().is_some_and(|e| {
                same_amount(e, &self.hash)
                    && e.label_params
                        .as_ref()
                        .is_some_and(|p| p.get("amount") == Some(&json!(0)))
            });
        }
    }
}

fn root(history: &History) -> Option<usize> {
    history
        .entries
        .range(..history.head())
        .rposition(|e| e.source == EntrySource::Preset && e.label_key == APPLY)
}

pub(super) fn latest_id(session: &EditSession) -> Option<String> {
    let _store = session.store();
    if let Some(active) = session.preset().as_ref() {
        return Some(active.id().to_owned());
    }
    session.with_history(|h| {
        h.entries[root(h)?]
            .label_params
            .as_ref()?
            .get("preset_id")?
            .as_str()
            .map(str::to_owned)
    })
}

fn same_amount(e: &HistoryEntry, hash: &str) -> bool {
    e.source == EntrySource::Preset
        && e.label_key == AMOUNT
        && e.label_params
            .as_ref()
            .and_then(|p| p.get("preset_hash"))
            .is_some_and(|v| v == hash)
}

/// Called under the store lock. No cache is trusted across undo, redo, or a file change.
pub(super) fn current<'a>(
    session: &EditSession,
    store: &ParamStore,
    cached: &'a mut Option<Active>,
    preset: Option<&Preset>,
) -> Result<&'a mut Active, Option<DetachedReason>> {
    use DetachedReason::{PresetChanged, Truncated, Undone};
    if cached.is_none() {
        *cached = Some(session.with_history(|history| {
            let Some(index) = root(history) else {
                return Err(
                    if history
                        .entries
                        .range(history.head()..)
                        .any(|e| e.label_key == APPLY)
                    {
                        Some(Undone)
                    } else if history.truncated_before.is_some()
                        || history
                            .entries
                            .range(..history.head())
                            .any(|e| e.label_key == AMOUNT)
                    {
                        Some(Truncated)
                    } else {
                        None
                    },
                );
            };
            restore(
                session,
                store,
                history,
                index,
                preset.ok_or(Some(PresetChanged))?,
            )
            .map_err(Some)
        })?);
    }
    cached
        .as_mut()
        .filter(|a| preset.is_some_and(|p| p.hash == a.hash))
        .ok_or(Some(PresetChanged))
}

fn restore(
    session: &EditSession,
    store: &ParamStore,
    h: &History,
    index: usize,
    preset: &Preset,
) -> Result<Active, DetachedReason> {
    use DetachedReason::{Edited, PresetChanged, Truncated};
    let entry = &h.entries[index];
    let labels = entry.label_params.as_ref().ok_or(Truncated)?;
    if labels.get("preset_hash") != Some(&json!(preset.hash)) {
        return Err(PresetChanged);
    }
    let groups = labels
        .get("groups")
        .and_then(Value::as_str)
        .ok_or(Truncated)?
        .split(',')
        .map(|name| PresetGroup::deserialize(Value::from(name)).map_err(|_| Truncated))
        .collect::<Result<Vec<_>, _>>()?;
    let chain = h
        .entries
        .range(index..h.head())
        .filter(|e| e.i == entry.i || same_amount(e, &preset.hash));
    let amount = chain
        .clone()
        .next_back()
        .and_then(|e| e.label_params.as_ref()?.get("amount")?.as_u64())
        .filter(|&v| v <= 200)
        .ok_or(Truncated)?;
    let mut before = serde_json::to_value(store.get()).map_err(|_| Truncated)?;
    let defaults =
        serde_json::to_value(DevelopParams::defaults_for(store.kind())).map_err(|_| Truncated)?;
    // Reverse the Amount chain too: a leaf rounded to its starting value at apply may
    // have its first op in a later entry. The original apply's old values win.
    for op in chain.rev().flat_map(|e| e.patch.iter().rev()) {
        let path = op.path().strip_prefix("/params").ok_or(Truncated)?;
        let old = match op {
            PatchOp::Add { .. } => defaults.pointer(path).ok_or(Truncated)?,
            PatchOp::Replace { old, .. } | PatchOp::Remove { old, .. } => old,
        };
        before.pointer_mut(path).ok_or(Truncated)?.clone_from(old);
    }
    let before = DevelopParams::deserialize(before).map_err(|_| Truncated)?;
    before.validate().map_err(|_| Truncated)?;
    let (mut active, _) = preset
        .build(session, &before, Some(&groups))
        .map_err(|_| Edited)?;
    for e in h.entries.range(index + 1..h.head()) {
        if !same_amount(e, &preset.hash)
            && e.patch.iter().any(|op| {
                op.path()
                    .strip_prefix("/params")
                    .is_some_and(|p| active.plan.b.contains_key(p))
            })
        {
            return Err(Edited);
        }
    }
    active.amount = u8::try_from(amount).map_err(|_| Truncated)?;
    active.pending = false;
    Ok(active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use literaw_core::graph::Roi;
    use literaw_core::params::SourceKind;

    // TC-INT-CTX-002: a preset this build can only apply in part is refused before any commit.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn apply_default_refuses_a_preset_with_a_missing_lut() {
        let preset = |params: Value| {
            let file = json!({
                "schema_version": 1, "id": "p", "version": "1.0.0", "name": {"vi": "p"},
                "amount_default": 80, "groups": ["tone", "look"], "params_schema_version": 2,
                "params": params,
            });
            let loaded = literaw_preset::load_preset(&serde_json::to_vec(&file).unwrap());
            Preset::new(loaded.unwrap()).unwrap()
        };
        let mut store = ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        );
        let (history, _changes) = std::sync::mpsc::channel();
        let roi = Roi {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        };
        let session = EditSession::new("s", "i", store.clone(), (roi, 0), history, |_| {});
        let missing = preset(json!({
            "tone": {"contrast": 50}, "look": {"lut_id": "no_such_lut", "amount": 100}
        }));
        let error = missing.apply_default(&session, &mut store).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidState);
        assert_eq!(store.rev(), 0);
        preset(json!({"tone": {"contrast": 50}}))
            .apply_default(&session, &mut store)
            .unwrap();
        assert_eq!(store.get().tone.contrast, 40);
    }
}
