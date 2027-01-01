//! `mask_*` commands (SPEC-M01 `contracts/ipc-mask.md`, T-M01-10): every command validates the
//! mask it touches and commits the new `masks` array as one params change, so History, autosave,
//! `dev://params-changed` and the render follow the usual path.
//!
//! `viewPts` are pixels of frame V at L0, as in `dev_color_sample`; they are stored in frame O.
//! Overlay commands are T-M01-13.

use std::collections::BTreeMap;

use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer};
use literaw_core::mask::stroke_codec::{
    MAX_POINTS, RASTER_MAX_EDGE, StrokePoint, decode, encode, encode_raster,
};
use literaw_core::params::mask::{
    MAX_COMPONENTS, MAX_MASKS, Mask, MaskError, PressureMap, RasterData, STROKE_BUDGET_MAX,
    STROKE_BUDGET_WARN, Stroke, UvO,
};
use literaw_core::params::{ChangeSource, DevelopParams};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tauri::{AppHandle, State};
use tokio_util::sync::CancellationToken;

use super::error::{ErrorCode, IpcError, ParamValue};
use super::events::{DevMaskState, MaskAiState, ParamsVersion, emit_checked};
use super::guard::{ipc_guard, ipc_guard_with_request};
use super::version::SessionRegistry;
use crate::session::commands::ParamsJson;
use crate::session::edit_session::EditSession;

/// Points of one `mask_stroke_append` call.
const MAX_APPEND: usize = 256;
/// Strokes a session keeps open; the oldest is dropped past this.
const MAX_OPEN_STROKES: usize = 8;

const LABEL_ADD: &str = "common.history.mask_add";
const LABEL_EDIT: &str = "common.history.mask_edit";
const LABEL_DELETE: &str = "common.history.mask_delete";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MaskCreated {
    pub mask_id: String,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ComponentAdded {
    pub cid: String,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StrokeStarted {
    pub stroke_id: String,
}

/// `brush` of `mask_stroke_begin`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Brush {
    r: f32,
    feather: f32,
    flow: f32,
    density: f32,
    #[serde(default)]
    erase: bool,
    #[serde(default, alias = "auto_mask")]
    auto_mask: bool,
    #[serde(default)]
    pressure: PressureMap,
}

impl Brush {
    fn stroke(&self, pts: String) -> Stroke {
        Stroke {
            r: self.r,
            feather: self.feather,
            flow: self.flow,
            density: self.density,
            erase: self.erase,
            auto_mask: self.auto_mask,
            pressure: self.pressure,
            pts,
        }
    }
}

/// A stroke between `mask_stroke_begin` and `_end`; never written to the sidecar.
#[derive(Debug, Clone)]
pub(crate) struct ActiveStroke {
    mask_id: String,
    cid: Option<String>,
    brush: Brush,
    points: Vec<StrokePoint>,
    /// Ticket of the preview that shows it.
    ticket: u64,
}

fn bad(path: &str, reason: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", path)
        .with_param("reason", reason)
}

fn over(path: &str, reason: &str, max: usize) -> IpcError {
    let max = f64::from(u32::try_from(max).unwrap_or(u32::MAX));
    bad(path, reason).with_param("max", ParamValue::Num(max))
}

fn not_found() -> IpcError {
    IpcError::new(ErrorCode::NotFound)
}

fn mask_error(e: MaskError, at: &str) -> IpcError {
    match e {
        MaskError::InvalidArg { path, reason, max } => {
            let path = format!("{at}{path}");
            match max {
                Some(max) => over(&path, &reason, usize::try_from(max).unwrap_or(usize::MAX)),
                None => bad(&path, &reason),
            }
        }
        MaskError::NotFound(_) => not_found(),
        MaskError::StrokeDecode(_) => bad(at, "stroke_decode"),
        MaskError::Oom => IpcError::new(ErrorCode::Unknown),
    }
}

fn check_mask(mask: &Value, index: usize) -> Result<(), IpcError> {
    let at = format!("/masks/{index}");
    Mask::deserialize(mask)
        .map_err(|_| bad(&at, "invalid"))?
        .validate()
        .map_err(|e| mask_error(e, &at))
}

fn find(masks: &[Value], id: &str) -> Result<usize, IpcError> {
    masks
        .iter()
        .position(|m| m["id"] == id)
        .ok_or_else(not_found)
}

fn components(mask: &mut Value) -> Result<&mut Vec<Value>, IpcError> {
    let object = mask.as_object_mut().ok_or_else(not_found)?;
    object
        .entry("components")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| bad("/components", "invalid"))
}

fn find_component(list: &[Value], cid: &str) -> Result<usize, IpcError> {
    list.iter()
        .position(|c| c["cid"] == cid)
        .ok_or_else(not_found)
}

/// The mask itself, or its component `cid`; either must be a brush.
fn brush_target<'a>(mask: &'a mut Value, cid: Option<&str>) -> Result<&'a mut Value, IpcError> {
    let target = match cid {
        None => mask,
        Some(cid) => {
            let list = components(mask)?;
            let at = find_component(list, cid)?;
            &mut list[at]
        }
    };
    if target["type"] != "brush" {
        return Err(bad("/type", "not_brush"));
    }
    Ok(target)
}

/// `<prefix><n>` above every `key` in `list`.
fn next_id(list: &[Value], key: &str, prefix: char) -> String {
    let max = list
        .iter()
        .filter_map(|v| v[key].as_str()?.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", max.saturating_add(1))
}

fn geometry_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "linear" => &["p0", "p1"],
        "radial" => &["c", "rx", "ry", "angle_deg", "edge"],
        "luminance" => &["lo", "hi", "smooth"],
        "color" => &["samples", "range", "smooth"],
        _ => &[],
    }
}

fn object<'a>(
    value: &'a Value,
    path: &str,
) -> Result<&'a serde_json::Map<String, Value>, IpcError> {
    value.as_object().ok_or_else(|| bad(path, "invalid"))
}

/// Every key of `value` must be a geometry field of `kind` or one of `extra`.
fn allow(value: &Value, kind: &str, extra: &[&str], path: &str) -> Result<(), IpcError> {
    for key in object(value, path)?.keys() {
        if !geometry_fields(kind).contains(&key.as_str()) && !extra.contains(&key.as_str()) {
            return Err(bad(&format!("{path}/{key}"), "unknown field"));
        }
    }
    Ok(())
}

/// A new shape from `MaskInit` / `ComponentInit`.
fn init(value: &Value, extra: &[&str]) -> Result<Value, IpcError> {
    let kind = value["type"].as_str().unwrap_or_default();
    if !["brush", "linear", "radial", "luminance", "color"].contains(&kind) {
        return Err(bad("/type", "unknown type"));
    }
    allow(value, kind, &[extra, &["type"]].concat(), "")?;
    Ok(value.clone())
}

/// RFC 7396.
fn merge(target: &mut Value, patch: &Value) {
    let Some(patch) = patch.as_object() else {
        target.clone_from(patch);
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    if let Some(target) = target.as_object_mut() {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// Encoded stroke bytes (`pts`) under `value` (REQ-M01-18, masks and M06 regions).
fn pts_bytes(value: &Value) -> usize {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, v)| match v {
                Value::String(s) if key == "pts" => s.len(),
                v => pts_bytes(v),
            })
            .sum(),
        Value::Array(list) => list.iter().map(pts_bytes).sum(),
        _ => 0,
    }
}

/// Stroke bytes of the whole image, with `masks` in place of those of `params`.
fn stroke_bytes(masks: &[Value], params: &DevelopParams) -> usize {
    masks.iter().map(pts_bytes).sum::<usize>()
        + pts_bytes(&serde_json::to_value(&params.heal).unwrap_or_default())
        + pts_bytes(&serde_json::to_value(&params.retouch).unwrap_or_default())
}

fn budget_error() -> IpcError {
    bad("/strokes", "stroke_budget")
}

/// Listener state of `dev://mask-state`.
pub(crate) struct MaskWatch {
    emit: Box<dyn Fn(DevMaskState) + Send + Sync>,
    seen: std::sync::Mutex<Vec<Value>>,
}

impl MaskWatch {
    /// Sends the state of every mask that differs from the last call.
    pub(crate) fn publish(&self, session_id: &str, version: u32, params: &DevelopParams) {
        let masks = params.masks.as_slice();
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if seen.as_slice() == masks {
            return;
        }
        let by_id = |list: &[Value]| -> BTreeMap<String, Value> {
            list.iter()
                .filter_map(|m| Some((m["id"].as_str()?.to_owned(), m.clone())))
                .collect()
        };
        let (old, new) = (by_id(&seen), by_id(masks));
        let bytes = stroke_bytes(masks, params);
        let changed = new
            .iter()
            .filter(|(id, m)| old.get(*id) != Some(m))
            .map(|(id, _)| id)
            .chain(old.keys().filter(|id| !new.contains_key(*id)));
        for id in changed {
            (self.emit)(DevMaskState {
                session_id: session_id.to_owned(),
                version,
                mask_id: id.clone(),
                // shortcut: no AI mask job runs behind a session yet; report `ai_pending` /
                // `ai_unavailable` once M04/M05 generation is wired.
                state: MaskAiState::Ok,
                stroke_bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
                budget_warn: bytes > STROKE_BUDGET_WARN,
            });
        }
        *seen = masks.to_vec();
    }
}

/// The O frame on the grid of a merged raster.
struct OFrame {
    o: [u32; 2],
    grid: [u32; 2],
}

impl CoordMap for OFrame {
    #[allow(clippy::cast_precision_loss)] // grid ≤ 2048
    fn s_to_o(&self, _level: u8, px: [f32; 2]) -> UvO {
        [px[0] / self.grid[0] as f32, px[1] / self.grid[1] as f32]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.o
    }
}

/// Bakes `strokes` (over the raster already there) into the `raster` of `target`.
fn bake(target: &mut Value, o: [u32; 2]) -> Result<(), IpcError> {
    let invalid = |_| bad("/strokes", "invalid");
    let strokes: Vec<Stroke> =
        serde_json::from_value(target["strokes"].clone()).map_err(invalid)?;
    let base: Option<RasterData> =
        serde_json::from_value(target["raster"].clone()).map_err(invalid)?;
    // shortcut: Auto Mask needs the neutral guide on the O grid; resample it here once the app has
    // the real pipeline (T-P11-15).
    if strokes.iter().any(|s| s.auto_mask) {
        return Err(bad("/strokes", "auto_mask"));
    }
    let mut level = 0u8;
    while o[0].max(o[1]).div_ceil(1 << level) > RASTER_MAX_EDGE {
        level += 1;
    }
    let grid = o.map(|n| n.div_ceil(1 << level));
    let region = RenderRegion {
        level,
        x: 0,
        y: 0,
        w: grid[0],
        h: grid[1],
    };
    let alpha = CpuStrokes {
        base: base.as_ref(),
    }
    .rasterize(&strokes, region, &OFrame { o, grid }, None)
    .map_err(|e| mask_error(e, ""))?;
    let r8: Vec<u8> = alpha
        .iter()
        // 65535 = 255 · 257
        .map(|&a| u8::try_from((u32::from(a) + 128) / 257).unwrap_or(u8::MAX))
        .collect();
    let data = encode_raster(grid[0], grid[1], &r8).map_err(|_| bad("/raster", "invalid"))?;
    target["raster"] = json!({"w": grid[0], "h": grid[1], "fmt": "r8", "data": data});
    target["strokes"] = json!([]);
    Ok(())
}

impl EditSession {
    /// Installs the `dev://mask-state` listener; the first one stays. It runs under the store lock.
    pub fn watch_masks(&self, emit: impl Fn(DevMaskState) + Send + Sync + 'static) {
        self.mask_watch.get_or_init(|| MaskWatch {
            emit: Box::new(emit),
            seen: std::sync::Mutex::new(self.store().get().masks.clone()),
        });
    }

    /// Commits what `edit` makes of the masks as one History entry, or nothing. Commands with the
    /// same `coalesce` within 800 ms share the entry; `None` never shares.
    fn edit_masks<T>(
        &self,
        label: &str,
        coalesce: Option<String>,
        edit: impl FnOnce(&mut Vec<Value>, &DevelopParams) -> Result<T, IpcError>,
    ) -> Result<(T, u32), IpcError> {
        let key = coalesce.unwrap_or_else(|| format!("mask:op:{}", self.next_mask_op()));
        let mut out = None;
        let version = self.change(|store| {
            let params = store.get();
            let mut masks = params.masks.clone();
            out = Some(edit(&mut masks, params)?);
            store
                .apply_merge_patch(
                    &json!({ "masks": masks }),
                    Some(label.to_owned()),
                    Some(key),
                    ChangeSource::Ui,
                )
                .map_err(IpcError::from)
        })?;
        let out = out.ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
        Ok((out, version.params_version))
    }

    /// Edits the mask `id` and validates the result.
    fn edit_mask<T>(
        &self,
        id: &str,
        label: &str,
        coalesce: Option<String>,
        edit: impl FnOnce(&mut Value) -> Result<T, IpcError>,
    ) -> Result<(T, u32), IpcError> {
        self.edit_masks(label, coalesce, |masks, _| {
            let at = find(masks, id)?;
            let out = edit(&mut masks[at])?;
            check_mask(&masks[at], at)?;
            Ok(out)
        })
    }

    /// # Errors
    /// `E_INVALID_ARG` for a bad `init` or a 33rd mask.
    pub fn mask_create(&self, value: &Value) -> Result<MaskCreated, IpcError> {
        self.mask_insert(None, || init(value, &[]))
    }

    /// Shared insertion for user-created shapes and completed AI jobs.
    pub(super) fn mask_insert(
        &self,
        cancel: Option<&CancellationToken>,
        build: impl FnOnce() -> Result<Value, IpcError>,
    ) -> Result<MaskCreated, IpcError> {
        let (mask_id, params_version) = self.edit_masks(LABEL_ADD, None, |masks, _| {
            if cancel.is_some_and(CancellationToken::is_cancelled) || self.closed.is_cancelled() {
                return Err(IpcError::new(ErrorCode::Cancelled));
            }
            if masks.len() >= MAX_MASKS {
                return Err(over("/masks", "too many items", MAX_MASKS));
            }
            let mut mask = build()?;
            let id = next_id(masks, "id", 'm');
            mask["id"] = json!(id);
            check_mask(&mask, masks.len())?;
            masks.push(mask);
            Ok(id)
        })?;
        Ok(MaskCreated {
            mask_id,
            params_version,
        })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a field this mask does not have or a bad value.
    pub fn mask_update(&self, id: &str, patch: &Value) -> Result<ParamsVersion, IpcError> {
        const FIELDS: [&str; 7] = [
            "name", "name_key", "enabled", "invert", "opacity", "feather", "refine",
        ];
        let keys: Vec<&str> = object(patch, "/patch")?
            .keys()
            .map(String::as_str)
            .collect();
        let coalesce = if keys.iter().all(|k| !FIELDS.contains(k)) {
            Some(format!("mask:{id}:geom"))
        } else {
            match keys[..] {
                [key] => Some(format!("mask:{id}:{key}")),
                _ => None,
            }
        };
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, coalesce, |mask| {
            let kind = mask["type"].as_str().unwrap_or_default().to_owned();
            allow(patch, &kind, &FIELDS, "/patch")?;
            merge(mask, patch);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// As [`Self::mask_update`].
    pub fn mask_set_adjust(&self, id: &str, adjust: &Value) -> Result<ParamsVersion, IpcError> {
        let keys: Vec<&str> = object(adjust, "/adjust")?
            .keys()
            .map(String::as_str)
            .collect();
        let coalesce = Some(format!("mask:{id}:adjust/{}", keys.join(",")));
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, coalesce, |mask| {
            let object = mask.as_object_mut().ok_or_else(not_found)?;
            merge(object.entry("adjust").or_insert_with(|| json!({})), adjust);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a bad component or a 16th one.
    pub fn mask_component_add(
        &self,
        id: &str,
        component: &Value,
    ) -> Result<ComponentAdded, IpcError> {
        let (cid, params_version) = self.edit_mask(id, LABEL_EDIT, None, |mask| {
            let list = components(mask)?;
            if list.len() >= MAX_COMPONENTS {
                return Err(over("/components", "too many items", MAX_COMPONENTS));
            }
            let mut new = init(component, &["op", "invert", "opacity"])?;
            let cid = next_id(list, "cid", 'c');
            new["cid"] = json!(cid);
            list.push(new);
            Ok(cid)
        })?;
        Ok(ComponentAdded {
            cid,
            params_version,
        })
    }

    /// # Errors
    /// As [`Self::mask_update`].
    pub fn mask_component_update(
        &self,
        id: &str,
        cid: &str,
        patch: &Value,
    ) -> Result<ParamsVersion, IpcError> {
        let keys: Vec<&str> = object(patch, "/patch")?
            .keys()
            .map(String::as_str)
            .collect();
        let coalesce = Some(format!("mask:{id}:{cid}:{}", keys.join(",")));
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, coalesce, |mask| {
            let list = components(mask)?;
            let at = find_component(list, cid)?;
            let kind = list[at]["type"].as_str().unwrap_or_default().to_owned();
            allow(patch, &kind, &["op", "invert", "opacity"], "/patch")?;
            merge(&mut list[at], patch);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`.
    pub fn mask_component_delete(&self, id: &str, cid: &str) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, None, |mask| {
            let list = components(mask)?;
            let at = find_component(list, cid)?;
            list.remove(at);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG{path:"toIndex"}`.
    pub fn mask_component_reorder(
        &self,
        id: &str,
        cid: &str,
        to: u32,
    ) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, None, |mask| {
            let list = components(mask)?;
            let at = find_component(list, cid)?;
            move_to(list, at, to)
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`.
    pub fn mask_delete(&self, id: &str) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_masks(LABEL_DELETE, None, |masks, _| {
            let at = find(masks, id)?;
            masks.remove(at);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// Copies the mask `id` right after itself.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a 33rd mask or past the stroke budget.
    pub fn mask_duplicate(&self, id: &str) -> Result<MaskCreated, IpcError> {
        let (mask_id, params_version) = self.edit_masks(LABEL_ADD, None, |masks, params| {
            let at = find(masks, id)?;
            if masks.len() >= MAX_MASKS {
                return Err(over("/masks", "too many items", MAX_MASKS));
            }
            let mut copy = masks[at].clone();
            let used = stroke_bytes(masks, params);
            let added = pts_bytes(&copy);
            if added > 0 && used + added > STROKE_BUDGET_MAX {
                return Err(budget_error());
            }
            let new = next_id(masks, "id", 'm');
            copy["id"] = json!(new);
            masks.insert(at + 1, copy);
            Ok(new)
        })?;
        Ok(MaskCreated {
            mask_id,
            params_version,
        })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG{path:"toIndex"}`.
    pub fn mask_reorder(&self, id: &str, to: u32) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_masks(LABEL_EDIT, None, |masks, _| {
            let at = find(masks, id)?;
            move_to(masks, at, to)
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a name over 64 characters.
    pub fn mask_rename(&self, id: &str, name: &str) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, None, |mask| {
            mask["name"] = json!(name);
            Ok(())
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a bad brush, a target that is no brush, or
    /// `reason:"stroke_budget"`; the read-only code of the session.
    pub fn mask_stroke_begin(
        &self,
        id: &str,
        cid: Option<&str>,
        brush: &Value,
    ) -> Result<StrokeStarted, IpcError> {
        self.writable()?;
        let brush = Brush::deserialize(brush).map_err(|_| bad("/brush", "invalid"))?;
        {
            let store = self.store();
            let params = store.get();
            let used = stroke_bytes(&params.masks, params);
            if used >= STROKE_BUDGET_MAX {
                return Err(budget_error());
            }
            let at = find(&params.masks, id)?;
            brush_target(&mut params.masks[at].clone(), cid)?;
            // Range check of the brush itself.
            let probe = brush.stroke("lrs1:".to_owned());
            check_mask(&json!({"id":"m0","type":"brush","strokes":[probe]}), at)?;
        }
        let n = self.next_mask_op();
        let mut strokes = self.mask_strokes();
        strokes.insert(
            n,
            ActiveStroke {
                mask_id: id.to_owned(),
                cid: cid.map(str::to_owned),
                brush,
                points: Vec::new(),
                ticket: 0,
            },
        );
        while strokes.len() > MAX_OPEN_STROKES {
            strokes.pop_first();
        }
        Ok(StrokeStarted {
            stroke_id: format!("{}/{n}", self.id()),
        })
    }

    /// Adds `[x, y, pressure, tMs]` points and shows the stroke without committing it.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` past 256 points a call or 4096 a
    /// stroke, or for a non-finite value; `E_INVALID_STATE` before the image is decoded.
    pub fn mask_stroke_append(&self, stroke_id: &str, view: &[[f32; 4]]) -> Result<(), IpcError> {
        let number = stroke_number(stroke_id)?;
        if view.len() > MAX_APPEND {
            return Err(over("/viewPts", "too many items", MAX_APPEND));
        }
        if view.iter().flatten().any(|v| !v.is_finite()) {
            return Err(bad("/viewPts", "non-finite"));
        }
        let params = self.store().get().clone();
        let map = self
            .preset_map(&params)
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let (width, height) = map.out_size;
        #[allow(clippy::cast_possible_truncation)] // `UvO` is f32
        let points = view.iter().filter_map(|&[x, y, pressure, _]| {
            let v = [
                f64::from(x).clamp(0.0, f64::from(width)),
                f64::from(y).clamp(0.0, f64::from(height)),
            ];
            let o = map.source_to_oriented(map.view_to_source(v)?)?;
            Some(StrokePoint {
                u: o.map(|c| c as f32),
                pressure: pressure.clamp(0.0, 1.0),
            })
        });
        let ticket = self.preview_ticket();
        let shown = {
            let mut strokes = self.mask_strokes();
            let stroke = strokes.get_mut(&number).ok_or_else(not_found)?;
            if stroke.points.len() + view.len() > MAX_POINTS {
                return Err(over("/viewPts", "too many points", MAX_POINTS));
            }
            stroke.points.extend(points);
            stroke.ticket = ticket;
            stroke.clone()
        };
        if shown.points.is_empty() {
            return Ok(());
        }
        let pts = encode_points(&shown, map.o_pixel_size())?;
        // shortcut: the preview re-renders at L3 (`EditSession::preview`); render the dirty rect of
        // the new dabs at view level once the node pipeline is wired (T-P11-15).
        self.preview(ticket, |store| {
            let mut params = store.get().clone();
            let at = find(&params.masks, &shown.mask_id)?;
            let target = brush_target(&mut params.masks[at], shown.cid.as_deref())?;
            push_stroke(target, &shown.brush.stroke(pts));
            Ok(params)
        })?;
        Ok(())
    }

    /// Commits the stroke as one History entry.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; else as [`Self::mask_brush_stroke`].
    pub fn mask_stroke_end(&self, stroke_id: &str) -> Result<ParamsVersion, IpcError> {
        let stroke = self.take_stroke(stroke_id)?;
        let params = self.store().get().clone();
        let out = self
            .preset_map(&params)
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))
            .and_then(|map| encode_points(&stroke, map.o_pixel_size()))
            .and_then(|pts| {
                self.commit_stroke(
                    &stroke.mask_id,
                    stroke.cid.as_deref(),
                    &stroke.brush.stroke(pts),
                )
            });
        if out.is_err() {
            self.end_preview(stroke.ticket);
        }
        out
    }

    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke.
    pub fn mask_stroke_cancel(&self, stroke_id: &str) -> Result<(), IpcError> {
        let stroke = self.take_stroke(stroke_id)?;
        self.end_preview(stroke.ticket);
        Ok(())
    }

    /// A whole stroke in one call (tests and automation).
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` for a bad stroke (`reason:"stroke_decode"`), a full
    /// component or `reason:"stroke_budget"`.
    pub fn mask_brush_stroke(
        &self,
        id: &str,
        cid: Option<&str>,
        stroke: &Value,
    ) -> Result<ParamsVersion, IpcError> {
        let stroke = Stroke::deserialize(stroke).map_err(|_| bad("/stroke", "invalid"))?;
        decode(&stroke.pts).map_err(|_| bad("/stroke/pts", "stroke_decode"))?;
        self.commit_stroke(id, cid, &stroke)
    }

    fn commit_stroke(
        &self,
        id: &str,
        cid: Option<&str>,
        stroke: &Stroke,
    ) -> Result<ParamsVersion, IpcError> {
        let ((), params_version) = self.edit_masks(LABEL_EDIT, None, |masks, params| {
            let at = find(masks, id)?;
            let used = stroke_bytes(masks, params);
            if used + stroke.pts.len() > STROKE_BUDGET_MAX {
                return Err(budget_error());
            }
            push_stroke(brush_target(&mut masks[at], cid)?, stroke);
            check_mask(&masks[at], at)
        })?;
        Ok(ParamsVersion { params_version })
    }

    /// "Gộp nét" (REQ-M01-18): the strokes of one brush component become its `raster`.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_ARG` if the target is no brush or has Auto Mask strokes;
    /// `E_INVALID_STATE` before the image is decoded.
    pub fn mask_merge_strokes(
        &self,
        id: &str,
        cid: Option<&str>,
    ) -> Result<ParamsVersion, IpcError> {
        let params = self.store().get().clone();
        let o = self
            .preset_map(&params)
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .o_pixel_size();
        // shortcut: rasterizes under the store lock; move out of it if merging shows as a stall.
        let ((), params_version) = self.edit_mask(id, LABEL_EDIT, None, |mask| {
            let target = brush_target(mask, cid)?;
            if target["strokes"].as_array().is_none_or(Vec::is_empty) {
                return Ok(());
            }
            bake(target, o)
        })?;
        Ok(ParamsVersion { params_version })
    }

    fn take_stroke(&self, stroke_id: &str) -> Result<ActiveStroke, IpcError> {
        let number = stroke_number(stroke_id)?;
        self.mask_strokes().remove(&number).ok_or_else(not_found)
    }
}

fn move_to(list: &mut Vec<Value>, from: usize, to: u32) -> Result<(), IpcError> {
    let to = usize::try_from(to)
        .ok()
        .filter(|&to| to < list.len())
        .ok_or_else(|| bad("toIndex", "out of range"))?;
    let item = list.remove(from);
    list.insert(to, item);
    Ok(())
}

fn push_stroke(target: &mut Value, stroke: &Stroke) {
    let value = serde_json::to_value(stroke).unwrap_or_default();
    match target["strokes"].as_array_mut() {
        Some(list) => list.push(value),
        None => target["strokes"] = json!([value]),
    }
}

fn encode_points(stroke: &ActiveStroke, o: [u32; 2]) -> Result<String, IpcError> {
    #[allow(clippy::cast_precision_loss)] // image edges < 2^23
    let l0 = (o[0] as f32, o[1] as f32);
    encode(
        &stroke.points,
        stroke.brush.pressure != PressureMap::None,
        l0,
    )
    .map_err(|_| bad("/viewPts", "empty"))
}

/// `strokeId` is `<sessionId>/<n>`.
fn stroke_number(stroke_id: &str) -> Result<u32, IpcError> {
    stroke_id
        .rsplit_once('/')
        .and_then(|(_, n)| n.parse().ok())
        .ok_or_else(not_found)
}

/// The open session `session_id`, sending `dev://mask-state` from now on.
pub(super) fn session(
    app: &AppHandle,
    sessions: &SessionRegistry,
    session_id: &str,
) -> Result<std::sync::Arc<EditSession>, IpcError> {
    let session = sessions.get(session_id)?;
    let app = app.clone();
    session.watch_masks(move |event| {
        if let Err(e) = emit_checked(&app, &event) {
            tracing::warn!(error = %e, "dev://mask-state not sent");
        }
    });
    Ok(session)
}

fn of_stroke(
    app: &AppHandle,
    sessions: &SessionRegistry,
    stroke_id: &str,
) -> Result<std::sync::Arc<EditSession>, IpcError> {
    let (id, _) = stroke_id.rsplit_once('/').ok_or_else(not_found)?;
    session(app, sessions, id)
}

/// # Errors
/// See [`EditSession::mask_create`].
#[tauri::command]
pub async fn mask_create(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask: ParamsJson,
) -> Result<MaskCreated, IpcError> {
    ipc_guard_with_request("mask_create", &mask, || async {
        session(&app, &sessions, &session_id)?.mask_create(&mask.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_update`].
#[tauri::command]
pub async fn mask_update(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    patch: ParamsJson,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("mask_update", &patch, || async {
        session(&app, &sessions, &session_id)?.mask_update(&mask_id, &patch.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_set_adjust`].
#[tauri::command]
pub async fn mask_set_adjust(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    adjust: ParamsJson,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("mask_set_adjust", &adjust, || async {
        session(&app, &sessions, &session_id)?.mask_set_adjust(&mask_id, &adjust.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_component_add`].
#[tauri::command]
pub async fn mask_component_add(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    component: ParamsJson,
) -> Result<ComponentAdded, IpcError> {
    ipc_guard_with_request("mask_component_add", &component, || async {
        session(&app, &sessions, &session_id)?.mask_component_add(&mask_id, &component.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_component_update`].
#[tauri::command]
pub async fn mask_component_update(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: String,
    patch: ParamsJson,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("mask_component_update", &patch, || async {
        session(&app, &sessions, &session_id)?.mask_component_update(&mask_id, &cid, &patch.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_component_delete`].
#[tauri::command]
pub async fn mask_component_delete(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_component_delete", || async {
        session(&app, &sessions, &session_id)?.mask_component_delete(&mask_id, &cid)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_component_reorder`].
#[tauri::command]
pub async fn mask_component_reorder(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: String,
    to_index: u32,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_component_reorder", || async {
        session(&app, &sessions, &session_id)?.mask_component_reorder(&mask_id, &cid, to_index)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_delete`].
#[tauri::command]
pub async fn mask_delete(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_delete", || async {
        session(&app, &sessions, &session_id)?.mask_delete(&mask_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_duplicate`].
#[tauri::command]
pub async fn mask_duplicate(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
) -> Result<MaskCreated, IpcError> {
    ipc_guard("mask_duplicate", || async {
        session(&app, &sessions, &session_id)?.mask_duplicate(&mask_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_reorder`].
#[tauri::command]
pub async fn mask_reorder(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    to_index: u32,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_reorder", || async {
        session(&app, &sessions, &session_id)?.mask_reorder(&mask_id, to_index)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_rename`].
#[tauri::command]
pub async fn mask_rename(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    name: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_rename", || async {
        session(&app, &sessions, &session_id)?.mask_rename(&mask_id, &name)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_stroke_begin`].
#[tauri::command]
pub async fn mask_stroke_begin(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: Option<String>,
    brush: ParamsJson,
) -> Result<StrokeStarted, IpcError> {
    ipc_guard_with_request("mask_stroke_begin", &brush, || async {
        session(&app, &sessions, &session_id)?.mask_stroke_begin(&mask_id, cid.as_deref(), &brush.0)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_stroke_append`].
#[tauri::command]
pub async fn mask_stroke_append(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
    view_pts: Vec<[f32; 4]>,
) -> Result<(), IpcError> {
    ipc_guard("mask_stroke_append", || async {
        of_stroke(&app, &sessions, &stroke_id)?.mask_stroke_append(&stroke_id, &view_pts)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_stroke_end`].
#[tauri::command]
pub async fn mask_stroke_end(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_stroke_end", || async {
        of_stroke(&app, &sessions, &stroke_id)?.mask_stroke_end(&stroke_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_stroke_cancel`].
#[tauri::command]
pub async fn mask_stroke_cancel(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<(), IpcError> {
    ipc_guard("mask_stroke_cancel", || async {
        of_stroke(&app, &sessions, &stroke_id)?.mask_stroke_cancel(&stroke_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_brush_stroke`].
#[tauri::command]
pub async fn mask_brush_stroke(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: Option<String>,
    stroke: ParamsJson,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("mask_brush_stroke", &stroke, || async {
        session(&app, &sessions, &session_id)?.mask_brush_stroke(
            &mask_id,
            cid.as_deref(),
            &stroke.0,
        )
    })
    .await
}

/// # Errors
/// See [`EditSession::mask_merge_strokes`].
#[tauri::command]
pub async fn mask_merge_strokes(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mask_id: String,
    cid: Option<String>,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("mask_merge_strokes", || async {
        session(&app, &sessions, &session_id)?.mask_merge_strokes(&mask_id, cid.as_deref())
    })
    .await
}
