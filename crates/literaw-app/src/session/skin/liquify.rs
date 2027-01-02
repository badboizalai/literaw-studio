//! R05 liquify layer transactions, metrics, manual brush strokes, post-warp overlay, and
//! external/sync confirmation hook (`SPEC-R05` T-R05-08).

use std::sync::Arc;
use std::time::Instant;

use literaw_ai::face::{Face, FaceId};
use literaw_core::params::DevelopParams;
use literaw_retouch::liquify::{
    Caps, DecodedLiquifyLayer, Derived, EmbedConfig, FaceEmbedder, FaceFrame, FieldSpline,
    ImageLiquifyMetrics, LineSet, LiquifyBrushTool, LiquifyDab, LiquifyFaceParams,
    LiquifyManualParams, LiquifyMetrics, MANUAL_WARN_BYTES, ManualContext, ManualGrid,
    ManualGridError, ProtectContext, V2, measure_image_lines, overlay_geometry, scale_to_caps,
    solve_and_measure_face, validate_layer,
};
use serde_json::{Value, json};

use super::features::insert_layer;
use super::{
    EditSession, LayerInput, LayerUpserted, bad, bbox_norm, check_face_ref, check_fields,
    format_face_id, new_layer_id, not_found, parse_face_id,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_liquify::{
    LiquifyBrushAppendResp, LiquifyNoticeDto, LiquifyNoticeReasonDto, LiquifyOverlayDto,
    LiquifyStrokeEnded, LiquifyStrokeStarted,
};

const LABEL_FACE: &str = "common.history.liquify_face";
const LABEL_MANUAL: &str = "common.history.liquify_manual";
const MAX_APPEND_DABS: usize = 256;
const MAX_OPEN_STROKES: usize = 8;
const DEFAULT_IMAGE_SIZE: (u32, u32) = (1024, 1024);

/// Cached background line segments and person-exclusion mask supplied by the analysis backend.
#[derive(Clone)]
pub struct LiquifyLineData {
    pub lines: Arc<LineSet>,
    pub person_excl: Vec<f32>,
    pub w: u32,
    pub h: u32,
}

/// Active manual liquify brush stroke (never written to sidecar until `end`).
pub(super) struct ActiveLiquifyStroke {
    tool: LiquifyBrushTool,
    radius: f32,
    pressure: f32,
    grid: ManualGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiquifyLayerKind {
    Face,
    Manual,
}

pub(crate) fn liquify_kind(kind: &str) -> Option<LiquifyLayerKind> {
    match kind {
        "liquify_face" => Some(LiquifyLayerKind::Face),
        "liquify_manual" => Some(LiquifyLayerKind::Manual),
        _ => None,
    }
}

/// Source of an external liquify write that requires explicit confirmation (`REQ-R05-11`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiquifySource {
    /// Batch/sync across images (`SPEC-U08` REQ-U08-08, DEC-106 one-face rule).
    Sync,
    /// External non-manual source (e.g. future extended preset).
    External,
}

/// Summary shown in the confirmation prompt before applying external liquify (`REQ-R05-11`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiquifyConfirmSummary {
    pub image_id: String,
    pub face_id: String,
    pub face_count: usize,
    pub params: LiquifyFaceParams,
}

/// Outcome of [`EditSession::liquify_apply_external`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiquifySyncDecision {
    Applied {
        layer_id: String,
        params_version: u32,
    },
    RequiresConfirmation(LiquifyConfirmSummary),
    SkippedNoFace,
    SkippedAmbiguousFace,
    SkippedIneligible(LiquifyNoticeReasonDto),
}

/// Checks whether `face` is eligible for `liquify_face` (`REQ-R05-15`).
#[must_use]
pub fn face_ineligible_reason(face: &Face) -> Option<LiquifyNoticeReasonDto> {
    if face.quality.profile {
        Some(LiquifyNoticeReasonDto::FaceProfile)
    } else if face.quality.too_small {
        Some(LiquifyNoticeReasonDto::FaceTooSmall)
    } else if face.quality.cut_by_frame {
        Some(LiquifyNoticeReasonDto::FaceCutByFrame)
    } else if face.landmarks.is_none() {
        Some(LiquifyNoticeReasonDto::NoLandmarks)
    } else {
        None
    }
}

/// Builds pixel landmarks, [`FaceFrame`] and [`Derived`] in analysis pixel space `(w, h)`.
fn face_geometry(face: &Face, img_w: f64, img_h: f64) -> Option<(Vec<V2>, FaceFrame, Derived)> {
    let lm = face.landmarks.as_deref()?;
    let px: Vec<V2> = lm
        .iter()
        .map(|p| V2::new(f64::from(p.x) * img_w, f64::from(p.y) * img_h))
        .collect();
    let frame = FaceFrame::new(&px).ok()?;
    let derived = Derived::new(&frame, &px, lm).ok()?;
    Some((px, frame, derived))
}

fn active_manual_grid(params: &DevelopParams) -> Option<ManualGrid> {
    params.retouch.layers.iter().rev().find_map(|layer| {
        if layer["type"] != "liquify_manual" || layer["enabled"] == false {
            return None;
        }
        match validate_layer(layer).ok()? {
            DecodedLiquifyLayer::Manual(p) => ManualGrid::decode(&p).ok(),
            DecodedLiquifyLayer::Face(_) => None,
        }
    })
}

fn face_layer_params(params: &DevelopParams, face_id: &str) -> Option<LiquifyFaceParams> {
    params.retouch.layers.iter().rev().find_map(|layer| {
        if layer["type"] != "liquify_face"
            || layer["enabled"] == false
            || layer["face_ref"]["faceId"] != face_id
        {
            return None;
        }
        match validate_layer(layer).ok()? {
            DecodedLiquifyLayer::Face(p) => Some(p),
            DecodedLiquifyLayer::Manual(_) => None,
        }
    })
}

/// Measures all faces, image background lines, and notices for `params` (`REQ-R05-09`, `REQ-R05-15`).
pub(super) fn measure_liquify(
    params: &DevelopParams,
    faces: &[Face],
    img_size: (u32, u32),
    lines: Option<&LiquifyLineData>,
    embed: EmbedConfig<'_>,
) -> (
    Vec<LiquifyMetrics>,
    ImageLiquifyMetrics,
    Vec<LiquifyNoticeDto>,
) {
    let start = Instant::now();
    let (img_w, img_h) = (f64::from(img_size.0.max(1)), f64::from(img_size.1.max(1)));
    let long_edge_px = img_w.max(img_h);
    let manual_grid = active_manual_grid(params);
    let manual_ctx = manual_grid
        .as_ref()
        .map(|grid| ManualContext { grid, long_edge_px });
    let protect_ctx = lines.map(|l| ProtectContext {
        lines: l.lines.as_ref(),
        person_excl: &l.person_excl,
        excl_w: l.w,
        excl_h: l.h,
    });

    let mut notices = Vec::new();
    // Report unbound saved `liquify_face` layers without modifying or applying them (REQ-R05-15).
    for layer in &params.retouch.layers {
        if layer["type"] != "liquify_face" {
            continue;
        }
        let Some(ref_id) = layer["face_ref"]["faceId"].as_str() else {
            continue;
        };
        let bound = parse_face_id(ref_id).is_some_and(|id| faces.iter().any(|f| f.face_id == id));
        if !bound {
            notices.push(LiquifyNoticeDto {
                face_id: Some(ref_id.to_owned()),
                reason: LiquifyNoticeReasonDto::Unbound,
            });
        }
    }

    // Deterministic order by ascending face_id (warp-math.md §8).
    let mut ordered: Vec<&Face> = faces.iter().collect();
    ordered.sort_by_key(|f| f.face_id.0);

    let mut face_metrics = Vec::new();
    let mut splines: Vec<FieldSpline> = Vec::new();
    for face in ordered {
        let fid = format_face_id(face.face_id);
        if let Some(reason) = face_ineligible_reason(face) {
            notices.push(LiquifyNoticeDto {
                face_id: Some(fid),
                reason,
            });
            continue;
        }
        let Some((px, frame, derived)) = face_geometry(face, img_w, img_h) else {
            notices.push(LiquifyNoticeDto {
                face_id: Some(fid),
                reason: LiquifyNoticeReasonDto::NoLandmarks,
            });
            continue;
        };
        let face_params = face_layer_params(params, &fid).unwrap_or_default();
        let solved = solve_and_measure_face(
            fid,
            &frame,
            &px,
            &derived,
            &face_params,
            protect_ctx,
            manual_ctx,
            embed,
        );
        splines.push(solved.spline);
        face_metrics.push(solved.metrics);
    }

    let spline_refs: Vec<&FieldSpline> = splines.iter().collect();
    let image_metrics = lines.map_or_else(ImageLiquifyMetrics::default, |l| {
        measure_image_lines(l.lines.as_ref(), &spline_refs, manual_ctx)
    });

    tracing::debug!(
        faces = face_metrics.len(),
        notices = notices.len(),
        ms = start.elapsed().as_secs_f64() * 1000.0,
        "liquify_measure"
    );
    (face_metrics, image_metrics, notices)
}

fn validate_face_input(input: &LayerInput) -> Result<(LiquifyFaceParams, FaceId), IpcError> {
    let params_obj = input
        .params
        .0
        .as_object()
        .ok_or_else(|| bad("/layer/params"))?;
    check_fields(params_obj, &LiquifyFaceParams::default(), |p| {
        p.validate().is_ok()
    })?;
    let face_ref = input
        .face_ref
        .as_ref()
        .map(|f| &f.0)
        .ok_or_else(|| bad("/layer/faceRef"))?;
    check_face_ref(face_ref)?;
    if input.opacity.is_some_and(|o| o > 100) {
        return Err(bad("/layer/opacity"));
    }
    if input.mask_ref.is_some() {
        return Err(bad("/layer/maskRef"));
    }
    if input.ai.is_some() {
        return Err(bad("/layer/ai"));
    }
    let decoded = validate_layer(&json!({
        "type": "liquify_face",
        "face_ref": face_ref,
        "params": input.params.0
    }))
    .map_err(|_| bad("/layer/params"))?;
    let DecodedLiquifyLayer::Face(parsed) = decoded else {
        return Err(bad("/layer/type"));
    };
    let face_id = face_ref["faceId"]
        .as_str()
        .and_then(parse_face_id)
        .ok_or_else(|| bad("/layer/faceRef"))?;
    Ok((parsed, face_id))
}

fn validate_manual_input(input: &LayerInput) -> Result<(LiquifyManualParams, bool), IpcError> {
    if input.face_ref.is_some() {
        return Err(bad("/layer/faceRef"));
    }
    if input.mask_ref.is_some() {
        return Err(bad("/layer/maskRef"));
    }
    if input.ai.is_some() {
        return Err(bad("/layer/ai"));
    }
    if input.opacity.is_some_and(|o| o > 100) {
        return Err(bad("/layer/opacity"));
    }
    let decoded = validate_layer(&json!({
        "type": "liquify_manual",
        "params": input.params.0
    }))
    .map_err(|_| bad("/layer/params"))?;
    let DecodedLiquifyLayer::Manual(parsed) = decoded else {
        return Err(bad("/layer/type"));
    };
    // Verify zstd + base64url + grid dimensions decode cleanly.
    let grid = ManualGrid::decode(&parsed).map_err(|err| match err {
        ManualGridError::TooLarge { .. } | ManualGridError::InvalidBase64 => {
            bad("/layer/params/data")
        }
        ManualGridError::InvalidDimensions { .. } => bad("/layer/params/grid_w"),
        ManualGridError::InvalidCodec(_) => bad("/layer/params/codec"),
        _ => bad("/layer/params"),
    })?;
    let encoded = grid.encode().map_err(|_| bad("/layer/params/data"))?;
    Ok((parsed, encoded.compressed_bytes > MANUAL_WARN_BYTES))
}

fn stroke_number(stroke_id: &str) -> Result<u32, IpcError> {
    stroke_id
        .rsplit_once('/')
        .and_then(|(_, n)| n.parse().ok())
        .ok_or_else(not_found)
}

impl EditSession {
    /// Upserts a `liquify_face` or `liquify_manual` layer (`REQ-R05-01`, `REQ-R05-15`, `REQ-R05-17`).
    ///
    /// # Errors
    /// `E_INVALID_ARG` with JSON pointer `path`, `E_NOT_FOUND` for unknown layer id, or the
    /// read-only code of the session.
    pub fn liquify_layer_upsert(
        &self,
        input: &LayerInput,
        faces: &[Face],
    ) -> Result<LayerUpserted, IpcError> {
        match liquify_kind(&input.kind) {
            Some(LiquifyLayerKind::Face) => self.liquify_face_upsert(input, faces),
            Some(LiquifyLayerKind::Manual) => self.liquify_manual_upsert(input),
            None => Err(bad("/layer/type")),
        }
    }

    fn liquify_face_upsert(
        &self,
        input: &LayerInput,
        faces: &[Face],
    ) -> Result<LayerUpserted, IpcError> {
        let (_parsed, face_id) = validate_face_input(input)?;
        let fid_str = format_face_id(face_id);
        let found = faces.iter().find(|f| f.face_id == face_id);
        let notice = match found {
            None => Some(LiquifyNoticeDto {
                face_id: Some(fid_str.clone()),
                reason: LiquifyNoticeReasonDto::Unbound,
            }),
            Some(face) => face_ineligible_reason(face).map(|reason| LiquifyNoticeDto {
                face_id: Some(fid_str.clone()),
                reason,
            }),
        };

        let (layer_id, params_version) = self.retouch_commit(LABEL_FACE, |layers, _| {
            let at = input
                .id
                .as_ref()
                .map(|id| {
                    let index = layers
                        .iter()
                        .position(|l| l["id"] == id.as_str())
                        .ok_or_else(not_found)?;
                    if layers[index]["type"] != "liquify_face" {
                        return Err(bad("/layer/type"));
                    }
                    Ok(index)
                })
                .transpose()?;

            // Do not create a new layer for an ineligible or unbound face (REQ-R05-15).
            if input.id.is_none() && notice.is_some() {
                return Ok(String::new());
            }

            let id = input
                .id
                .clone()
                .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
            let mut layer = at
                .and_then(|i| layers[i].as_object().cloned())
                .unwrap_or_default();
            for key in ["ai", "mask", "algo"] {
                layer.remove(key);
            }
            let face_ref_val = match found {
                Some(face) => json!({"faceId": fid_str, "bboxNorm": bbox_norm(face)}),
                None => input
                    .face_ref
                    .as_ref()
                    .map_or_else(|| json!({}), |f| f.0.clone()),
            };
            layer.extend([
                ("id".into(), json!(id)),
                ("type".into(), json!("liquify_face")),
                ("auto".into(), json!(false)),
                ("params".into(), input.params.0.clone()),
                ("face_ref".into(), face_ref_val),
            ]);
            if let Some(enabled) = input.enabled {
                layer.insert("enabled".into(), enabled.into());
            }
            if let Some(opacity) = input.opacity {
                layer.insert("opacity".into(), opacity.into());
            }
            if let Some(at) = at {
                layers[at] = Value::Object(layer);
            } else {
                insert_layer(layers, Value::Object(layer), "liquify_face");
            }
            Ok(id)
        })?;

        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback: false,
            feature_notices: Vec::new(),
            liquify_notices: notice.into_iter().collect(),
            tone_notices: Vec::new(),
        })
    }

    fn liquify_manual_upsert(&self, input: &LayerInput) -> Result<LayerUpserted, IpcError> {
        let (_parsed, size_warn) = validate_manual_input(input)?;
        let (layer_id, params_version) = self.retouch_commit(LABEL_MANUAL, |layers, _| {
            let at = input
                .id
                .as_ref()
                .map(|id| {
                    let index = layers
                        .iter()
                        .position(|l| l["id"] == id.as_str())
                        .ok_or_else(not_found)?;
                    if layers[index]["type"] != "liquify_manual" {
                        return Err(bad("/layer/type"));
                    }
                    Ok(index)
                })
                .transpose()?;
            let id = input
                .id
                .clone()
                .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
            let mut layer = at
                .and_then(|i| layers[i].as_object().cloned())
                .unwrap_or_default();
            for key in ["face_ref", "ai", "mask", "algo"] {
                layer.remove(key);
            }
            layer.extend([
                ("id".into(), json!(id)),
                ("type".into(), json!("liquify_manual")),
                ("auto".into(), json!(false)),
                ("params".into(), input.params.0.clone()),
            ]);
            if let Some(enabled) = input.enabled {
                layer.insert("enabled".into(), enabled.into());
            }
            if let Some(opacity) = input.opacity {
                layer.insert("opacity".into(), opacity.into());
            }
            if let Some(at) = at {
                layers[at] = Value::Object(layer);
            } else {
                insert_layer(layers, Value::Object(layer), "liquify_manual");
            }
            Ok(id)
        })?;

        let liquify_notices = size_warn
            .then_some(LiquifyNoticeDto {
                face_id: None,
                reason: LiquifyNoticeReasonDto::ManualSizeWarn,
            })
            .into_iter()
            .collect();

        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback: false,
            feature_notices: Vec::new(),
            liquify_notices,
            tone_notices: Vec::new(),
        })
    }

    /// Confirmation hook for U08 sync and external non-manual sources (`REQ-R05-11`, DEC-106).
    ///
    /// - For [`LiquifySource::Sync`], enforces the v1 one-face rule (0 faces → `SkippedNoFace`,
    ///   ≥ 2 faces → `SkippedAmbiguousFace`).
    /// - When `confirmed == false`, returns `RequiresConfirmation` without modifying params.
    /// - When `confirmed == true` and `caps` is `Some`, enforces hard caps via `scale_to_caps`
    ///   before writing (spec §6.1).
    ///
    /// # Errors
    /// Invalid params or read-only session.
    pub fn liquify_apply_external(
        &self,
        source: LiquifySource,
        params: &LiquifyFaceParams,
        faces: &[Face],
        confirmed: bool,
        caps: Option<&Caps>,
    ) -> Result<LiquifySyncDecision, IpcError> {
        params.validate().map_err(|_| bad("/layer/params"))?;
        if faces.is_empty() {
            return Ok(LiquifySyncDecision::SkippedNoFace);
        }
        if source == LiquifySource::Sync && faces.len() != 1 {
            return Ok(LiquifySyncDecision::SkippedAmbiguousFace);
        }
        let target = &faces[0];
        if let Some(reason) = face_ineligible_reason(target) {
            return Ok(LiquifySyncDecision::SkippedIneligible(reason));
        }
        let fid = format_face_id(target.face_id);
        let img_size = self.liquify_image_size();

        let effective = if let Some(caps) = caps {
            let (img_w, img_h) = (f64::from(img_size.0.max(1)), f64::from(img_size.1.max(1)));
            if let Some((px, frame, derived)) = face_geometry(target, img_w, img_h) {
                scale_to_caps(params, caps, |cand| {
                    solve_and_measure_face(
                        fid.clone(),
                        &frame,
                        &px,
                        &derived,
                        cand,
                        None,
                        None,
                        EmbedConfig::default(),
                    )
                    .metrics
                })
                .map_err(|_| bad("/caps"))?
                .after
            } else {
                *params
            }
        } else {
            *params
        };

        if !confirmed {
            return Ok(LiquifySyncDecision::RequiresConfirmation(
                LiquifyConfirmSummary {
                    image_id: self.image_id().to_owned(),
                    face_id: fid,
                    face_count: faces.len(),
                    params: effective,
                },
            ));
        }

        let input = LayerInput {
            id: None,
            kind: "liquify_face".to_owned(),
            params: crate::session::commands::ParamsJson(
                serde_json::to_value(effective).map_err(|_| IpcError::new(ErrorCode::Unknown))?,
            ),
            face_ref: Some(crate::session::commands::ParamsJson(json!({
                "faceId": fid,
                "bboxNorm": bbox_norm(target),
            }))),
            ai: None,
            mask_ref: None,
            opacity: None,
            enabled: Some(true),
        };
        let upserted = self.liquify_face_upsert(&input, faces)?;
        Ok(LiquifySyncDecision::Applied {
            layer_id: upserted.layer_id,
            params_version: upserted.params_version,
        })
    }

    /// Starts a manual liquify brush stroke (`REQ-R05-16`).
    ///
    /// # Errors
    /// `E_INVALID_ARG` for out-of-range radius/pressure; the read-only code of the session.
    pub fn liquify_brush_begin(
        &self,
        tool: LiquifyBrushTool,
        radius: f32,
        pressure: f32,
    ) -> Result<LiquifyStrokeStarted, IpcError> {
        self.writable()?;
        if !radius.is_finite() || radius <= 0.0 || radius > 1.0 {
            return Err(bad("/radius"));
        }
        if !pressure.is_finite() || !(1.0..=100.0).contains(&pressure) {
            return Err(bad("/pressure"));
        }
        let params = self.store().get().clone();
        let grid = if let Some(existing) = active_manual_grid(&params) {
            existing
        } else {
            let (w, h) = self.liquify_image_size();
            ManualGrid::for_image(w, h).map_err(|_| IpcError::new(ErrorCode::Unknown))?
        };
        let n = self.next_mask_op();
        let mut strokes = self.skin.liquify_strokes();
        strokes.insert(
            n,
            ActiveLiquifyStroke {
                tool,
                radius,
                pressure,
                grid,
            },
        );
        while strokes.len() > MAX_OPEN_STROKES {
            strokes.pop_first();
        }
        Ok(LiquifyStrokeStarted {
            stroke_id: format!("{}/{n}", self.id()),
        })
    }

    /// Appends a batch of dabs to an active manual liquify stroke (`REQ-R05-16`).
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` for too many or non-finite dabs.
    pub fn liquify_brush_append(
        &self,
        stroke_id: &str,
        dabs: &[LiquifyDab],
    ) -> Result<LiquifyBrushAppendResp, IpcError> {
        let number = stroke_number(stroke_id)?;
        if dabs.len() > MAX_APPEND_DABS {
            return Err(bad("/dabs"));
        }
        if dabs
            .iter()
            .any(|d| ![d.x, d.y, d.dx, d.dy].iter().all(|v| v.is_finite()))
        {
            return Err(bad("/dabs"));
        }
        let mut strokes = self.skin.liquify_strokes();
        let stroke = strokes.get_mut(&number).ok_or_else(not_found)?;
        let mut fold_limited = false;
        let mut clamped = false;
        for &dab in dabs {
            let outcome = stroke
                .grid
                .apply_dab(stroke.tool, dab, stroke.radius, stroke.pressure);
            fold_limited |= outcome.fold_limited;
            clamped |= outcome.clamped;
        }
        Ok(LiquifyBrushAppendResp {
            fold_limited,
            clamped,
        })
    }

    /// Commits an active manual liquify stroke as one History entry (`REQ-R05-16`, `REQ-R05-17`).
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` if the compressed grid exceeds 1 MiB.
    pub fn liquify_brush_end(&self, stroke_id: &str) -> Result<LiquifyStrokeEnded, IpcError> {
        let number = stroke_number(stroke_id)?;
        let stroke = self
            .skin
            .liquify_strokes()
            .remove(&number)
            .ok_or_else(not_found)?;
        let encoded = stroke.grid.encode().map_err(|err| match err {
            ManualGridError::TooLarge { .. } => bad("/layer/params/data"),
            _ => IpcError::new(ErrorCode::Unknown),
        })?;
        let params_val =
            serde_json::to_value(&encoded.params).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
        let (layer_id, params_version) = self.retouch_commit(LABEL_MANUAL, |layers, _| {
            let at = layers.iter().position(|l| l["type"] == "liquify_manual");
            let id = at
                .and_then(|i| layers[i]["id"].as_str().map(str::to_owned))
                .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
            let mut layer = at
                .and_then(|i| layers[i].as_object().cloned())
                .unwrap_or_default();
            for key in ["face_ref", "ai", "mask", "algo"] {
                layer.remove(key);
            }
            layer.extend([
                ("id".into(), json!(id)),
                ("type".into(), json!("liquify_manual")),
                ("auto".into(), json!(false)),
                ("enabled".into(), json!(true)),
                ("params".into(), params_val),
            ]);
            if let Some(at) = at {
                layers[at] = Value::Object(layer);
            } else {
                insert_layer(layers, Value::Object(layer), "liquify_manual");
            }
            Ok(id)
        })?;
        Ok(LiquifyStrokeEnded {
            layer_id,
            params_version,
            size_warning: encoded.size_warning,
        })
    }

    /// Cancels an active manual liquify stroke without committing (`REQ-R05-16`).
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown stroke.
    pub fn liquify_brush_cancel(&self, stroke_id: &str) -> Result<(), IpcError> {
        let number = stroke_number(stroke_id)?;
        self.skin
            .liquify_strokes()
            .remove(&number)
            .ok_or_else(not_found)?;
        Ok(())
    }

    /// Computes post-warp overlay geometry for one face without modifying `paramsVersion`
    /// (`REQ-R05-22`).
    ///
    /// # Errors
    /// `E_NOT_FOUND` if `face_id` is not in `faces`; `E_INVALID_STATE` if landmarks are missing.
    pub fn liquify_overlay(
        &self,
        faces: &[Face],
        face_id: &str,
    ) -> Result<LiquifyOverlayDto, IpcError> {
        let want = parse_face_id(face_id).ok_or_else(|| bad("/faceId"))?;
        let face = faces
            .iter()
            .find(|f| f.face_id == want)
            .ok_or_else(not_found)?;
        if face_ineligible_reason(face).is_some() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let (img_w, img_h) = self.liquify_image_size();
        let (w_f, h_f) = (f64::from(img_w.max(1)), f64::from(img_h.max(1)));
        let (px, frame, derived) =
            face_geometry(face, w_f, h_f).ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;

        let params = self.store().get().clone();
        let fid = format_face_id(face.face_id);
        let face_params = face_layer_params(&params, &fid).unwrap_or_default();
        let manual_grid = active_manual_grid(&params);
        let manual_ctx = manual_grid.as_ref().map(|grid| ManualContext {
            grid,
            long_edge_px: w_f.max(h_f),
        });
        let lines = self.skin.backend.get().and_then(|(b, _)| b.liquify_lines());
        let protect_ctx = lines.as_ref().map(|l| ProtectContext {
            lines: l.lines.as_ref(),
            person_excl: &l.person_excl,
            excl_w: l.w,
            excl_h: l.h,
        });
        let solved = solve_and_measure_face(
            fid.clone(),
            &frame,
            &px,
            &derived,
            &face_params,
            protect_ctx,
            manual_ctx,
            EmbedConfig::default(),
        );
        let geom = overlay_geometry(
            &frame,
            &px,
            &derived,
            Some(&solved.spline),
            manual_ctx,
            w_f,
            h_f,
        );
        Ok(LiquifyOverlayDto {
            face_id: fid,
            control_points: geom.control_points,
            ellipse_points: geom.ellipse_points,
        })
    }

    /// Synchronously measures liquify metrics for `faces` against the current params.
    #[must_use]
    pub fn liquify_measure_now(
        &self,
        faces: &[Face],
        lines: Option<&LiquifyLineData>,
        embed: Option<(bool, &dyn FaceEmbedder)>,
    ) -> (
        Vec<LiquifyMetrics>,
        ImageLiquifyMetrics,
        Vec<LiquifyNoticeDto>,
    ) {
        let params = self.store().get().clone();
        let img_size = self.liquify_image_size();
        let embed_cfg = match embed {
            Some((enabled, provider)) => EmbedConfig {
                enabled,
                embedder: Some(provider),
            },
            None => EmbedConfig::default(),
        };
        measure_liquify(&params, faces, img_size, lines, embed_cfg)
    }

    fn liquify_image_size(&self) -> (u32, u32) {
        self.skin
            .backend
            .get()
            .and_then(|(b, _)| b.liquify_image_size())
            .unwrap_or(DEFAULT_IMAGE_SIZE)
    }
}
