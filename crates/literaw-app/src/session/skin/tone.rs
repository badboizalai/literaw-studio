//! R03 (`skin_even`, `skin_redness`, `skin_tone`) transactions, preset gate, L01 recipe mapping,
//! and fallback notices (`contracts/ipc-retouch-tone.md`, T-R03-09).

use literaw_ai::face::Face;
use literaw_preset::RetouchRecipe;
use literaw_retouch::guard::{LimitParams, LimitSource, ResolvedContext};
use literaw_retouch::tone::{
    ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneLayer, TonePreset,
    decode_layer, level_defaults,
};
use serde_json::{Map, Value, json};

use super::features::insert_layer;
use super::{
    EditSession, LayerInput, LayerUpserted, SkinBackend, bad, check_ai, check_face_ref,
    check_fields, format_face_id, new_layer_id, not_found, parse_face_id,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_skin::{
    ApplyAutoResult, SkinLevel, SkinToneWire, ToneNoticeDto, ToneNoticeReasonDto,
};

pub(crate) fn tone_kind(kind: &str) -> bool {
    matches!(kind, "skin_even" | "skin_redness" | "skin_tone")
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn scale_u8(value: u8, scale: f32) -> u8 {
    ((f32::from(value) * scale.clamp(0.0, 1.0)).round() as u8).min(100)
}

enum ToneAutoAction {
    KeepExisting,
    RemoveAuto,
    Upsert(SkinToneParams),
}

pub(super) struct ToneAutoFace {
    face_id: String,
    bbox: [f64; 4],
    ai: Value,
    redness: Option<SkinRednessParams>,
    even: Option<SkinEvenParams>,
    tone: ToneAutoAction,
}

pub(super) struct ToneAutoPlan {
    targets: Vec<ToneAutoFace>,
    pub(super) notices: Vec<ToneNoticeDto>,
}

/// Plans the R03 share of `ret_apply_auto` (and L01 recipe apply) before taking the params lock.
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_auto_tone(
    backend: &dyn SkinBackend,
    all_faces_count: usize,
    eligible: &[(&Face, String, [f64; 4], Value)],
    level: SkinLevel,
    context: &ResolvedContext,
    skin_tone: Option<SkinToneWire>,
    tone_amount_override: Option<u8>,
    scale: f32,
) -> Result<ToneAutoPlan, IpcError> {
    if let Some(wire) = skin_tone {
        let preset = wire.to_preset();
        if preset != TonePreset::Keep && !backend.tone_preset_allowed(preset) {
            return Err(bad("/skinTone"));
        }
    }

    let requested_preset = skin_tone.map(SkinToneWire::to_preset);
    let defaults = level_defaults(level.number(), Some(&context.id), requested_preset);
    let ctx_blocks_tone = requested_preset.is_some_and(|p| p != TonePreset::Keep)
        && level.number() >= 2
        && matches!(context.id.as_str(), "corporate" | "newborn");

    let mut targets = Vec::with_capacity(eligible.len());
    let mut notices = Vec::new();
    for (face, face_id, bbox, ai) in eligible {
        if ctx_blocks_tone {
            notices.push(ToneNoticeDto {
                face_id: face_id.clone(),
                reason: ToneNoticeReasonDto::CtxBlocked,
            });
        }
        let redness = defaults.redness.clone().map(|mut p| {
            p.amount = scale_u8(p.amount, scale);
            p
        });
        let even = defaults.even.clone().map(|mut p| {
            p.amount = scale_u8(p.amount, scale);
            p
        });
        let tone = match skin_tone {
            None => ToneAutoAction::KeepExisting,
            Some(SkinToneWire::Keep) => ToneAutoAction::RemoveAuto,
            Some(_) => match defaults.tone.clone() {
                None => ToneAutoAction::KeepExisting,
                Some(mut p) => {
                    if let Some(amount) = tone_amount_override {
                        p.amount = amount.min(100);
                    }
                    p.amount = scale_u8(p.amount, scale);
                    if p.amount > 0
                        && p.apply_to == ApplyTo::AllSkin
                        && (all_faces_count != 1 || !backend.body_skin_available(face, false))
                    {
                        notices.push(ToneNoticeDto {
                            face_id: face_id.clone(),
                            reason: ToneNoticeReasonDto::BodyMaskUnavailable,
                        });
                    }
                    ToneAutoAction::Upsert(p)
                }
            },
        };
        targets.push(ToneAutoFace {
            face_id: face_id.clone(),
            bbox: *bbox,
            ai: ai.clone(),
            redness,
            even,
            tone,
        });
    }
    Ok(ToneAutoPlan { targets, notices })
}

/// The R03 values asked for before any context cap, for the limit report.
pub(super) fn tone_requested(
    level: SkinLevel,
    skin_tone: Option<SkinToneWire>,
    tone_amount_override: Option<u8>,
    scale: f32,
) -> Vec<(&'static str, LimitParams)> {
    let defaults = level_defaults(level.number(), None, skin_tone.map(SkinToneWire::to_preset));
    let mut out = Vec::new();
    if let Some(mut p) = defaults.redness {
        p.amount = scale_u8(p.amount, scale);
        out.push(("skin_redness", LimitParams::Tone(ToneLayer::Redness(p))));
    }
    if let Some(mut p) = defaults.even {
        p.amount = scale_u8(p.amount, scale);
        out.push(("skin_even", LimitParams::Tone(ToneLayer::Even(p))));
    }
    if let Some(mut p) = defaults.tone {
        if let Some(amount) = tone_amount_override {
            p.amount = amount.min(100);
        }
        p.amount = scale_u8(p.amount, scale);
        out.push(("skin_tone", LimitParams::Tone(ToneLayer::Tone(p))));
    }
    out
}

pub(super) fn upsert_auto_layer(
    session: &EditSession,
    layers: &mut Vec<Value>,
    kind: &str,
    face_id: &str,
    bbox: [f64; 4],
    ai: &Value,
    params: Value,
) -> String {
    let at = layers
        .iter()
        .position(|l| l["type"] == kind && l["auto"] == true && l["face_ref"]["faceId"] == face_id);
    let id = at
        .and_then(|i| layers[i]["id"].as_str().map(str::to_owned))
        .unwrap_or_else(|| new_layer_id(session.id(), session.next_mask_op(), layers));
    let mut layer = at
        .and_then(|i| layers[i].as_object().cloned())
        .unwrap_or_default();
    layer.remove("algo");
    layer.remove("mask");
    for (key, value) in [
        ("id", json!(id)),
        ("type", json!(kind)),
        ("auto", json!(true)),
        ("enabled", json!(true)),
        ("face_ref", json!({"faceId": face_id, "bboxNorm": bbox})),
        ("ai", ai.clone()),
        ("params", params),
    ] {
        layer.insert(key.to_owned(), value);
    }
    match at {
        Some(i) => layers[i] = Value::Object(layer),
        None => insert_layer(layers, Value::Object(layer), kind),
    }
    id
}

fn remove_auto_layer(layers: &mut Vec<Value>, kind: &str, face_id: &str) {
    layers.retain(|l| {
        !(l["type"] == kind && l["auto"] == true && l["face_ref"]["faceId"] == face_id)
    });
}

/// Applies the planned R03 auto layers inside the shared retouch commit.
pub(super) fn write_auto_tone(
    session: &EditSession,
    layers: &mut Vec<Value>,
    plan: ToneAutoPlan,
    ids: &mut Vec<String>,
) -> Result<(), IpcError> {
    for face in plan.targets {
        match face.redness {
            Some(p) => {
                let params =
                    serde_json::to_value(p).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
                ids.push(upsert_auto_layer(
                    session,
                    layers,
                    "skin_redness",
                    &face.face_id,
                    face.bbox,
                    &face.ai,
                    params,
                ));
            }
            None => remove_auto_layer(layers, "skin_redness", &face.face_id),
        }
        match face.even {
            Some(p) => {
                let params =
                    serde_json::to_value(p).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
                ids.push(upsert_auto_layer(
                    session,
                    layers,
                    "skin_even",
                    &face.face_id,
                    face.bbox,
                    &face.ai,
                    params,
                ));
            }
            None => remove_auto_layer(layers, "skin_even", &face.face_id),
        }
        match face.tone {
            ToneAutoAction::KeepExisting => {}
            ToneAutoAction::RemoveAuto => remove_auto_layer(layers, "skin_tone", &face.face_id),
            ToneAutoAction::Upsert(p) => {
                let params =
                    serde_json::to_value(p).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
                ids.push(upsert_auto_layer(
                    session,
                    layers,
                    "skin_tone",
                    &face.face_id,
                    face.bbox,
                    &face.ai,
                    params,
                ));
            }
        }
    }
    Ok(())
}

fn check_tone_params(kind: &str, params: &Value) -> Result<ToneLayer, IpcError> {
    let obj = params.as_object().ok_or_else(|| bad("/layer/params"))?;
    let required: &[&str] = match kind {
        "skin_even" | "skin_redness" => &["amount"],
        "skin_tone" => &["preset", "amount"],
        _ => return Err(bad("/layer/type")),
    };
    if let Some(name) = required.iter().find(|k| !obj.contains_key(**k)) {
        return Err(bad(&format!("/layer/params/{name}")));
    }
    match kind {
        "skin_even" => {
            let defaults = SkinEvenParams {
                amount: 0,
                keep_flush: 40,
                body_match: 0,
            };
            check_fields(obj, &defaults, |p| {
                p.amount <= 100 && p.keep_flush <= 100 && p.body_match <= 100
            })?;
            let parsed: SkinEvenParams =
                serde_json::from_value(params.clone()).map_err(|_| bad("/layer/params"))?;
            Ok(ToneLayer::Even(parsed))
        }
        "skin_redness" => {
            let defaults = SkinRednessParams {
                amount: 0,
                keep_flush: 40,
            };
            check_fields(obj, &defaults, |p| p.amount <= 100 && p.keep_flush <= 100)?;
            let parsed: SkinRednessParams =
                serde_json::from_value(params.clone()).map_err(|_| bad("/layer/params"))?;
            Ok(ToneLayer::Redness(parsed))
        }
        "skin_tone" => {
            let defaults = SkinToneParams {
                preset: TonePreset::Keep,
                amount: 0,
                apply_to: ApplyTo::AllSkin,
            };
            check_fields(obj, &defaults, |p| p.amount <= 100)?;
            let parsed: SkinToneParams =
                serde_json::from_value(params.clone()).map_err(|_| bad("/layer/params"))?;
            Ok(ToneLayer::Tone(parsed))
        }
        _ => Err(bad("/layer/type")),
    }
}

fn saved_preset(layer: &Value) -> Option<TonePreset> {
    match decode_layer(layer).ok().flatten()? {
        ToneLayer::Tone(p) => Some(p.preset),
        _ => None,
    }
}

fn tone_face<'a>(
    input: &'a LayerInput,
    faces: &'a [Face],
) -> Result<(&'a Face, &'a Value), IpcError> {
    let face_ref = input
        .face_ref
        .as_ref()
        .map(|f| &f.0)
        .ok_or_else(|| bad("/layer/faceRef"))?;
    check_face_ref(face_ref)?;
    let face_id = face_ref["faceId"]
        .as_str()
        .and_then(parse_face_id)
        .ok_or_else(|| bad("/layer/faceRef"))?;
    let face = faces
        .iter()
        .find(|f| f.face_id == face_id)
        .ok_or_else(|| bad("/layer/faceRef"))?;
    Ok((face, face_ref))
}

fn upsert_notices(
    layer: &ToneLayer,
    backend: &dyn SkinBackend,
    face: &Face,
    low_confidence: bool,
    faces_count: usize,
) -> Vec<ToneNoticeDto> {
    let needs_neck = match layer {
        ToneLayer::Tone(p)
            if p.preset != TonePreset::Keep && p.amount > 0 && p.apply_to == ApplyTo::AllSkin =>
        {
            Some(false)
        }
        ToneLayer::Even(p) if p.body_match > 0 => Some(true),
        _ => None,
    };
    let body_unavailable = needs_neck.is_some_and(|needs_neck| {
        faces_count != 1 || !backend.body_skin_available(face, needs_neck)
    });
    [
        low_confidence.then_some(ToneNoticeReasonDto::AiLowConfidence),
        body_unavailable.then_some(ToneNoticeReasonDto::BodyMaskUnavailable),
    ]
    .into_iter()
    .flatten()
    .map(|reason| ToneNoticeDto {
        face_id: format_face_id(face.face_id),
        reason,
    })
    .collect()
}

impl EditSession {
    /// Applies an L01 `retouch_recipe` using the shared `ret_apply_auto` transaction:
    /// level 0 creates no layers; levels 1–3 map to `light`/`natural`/`studio`; `skin_tone`
    /// stored id maps to wire; `skin_tone_amount` and R03 amounts scale by `min(t, 1.0)`.
    ///
    /// # Errors
    /// `E_INVALID_ARG` for an invalid recipe level/tone or ungated tone; `E_INVALID_STATE` before
    /// the skin backend is ready.
    pub fn retouch_apply_recipe(
        &self,
        faces: &[Face],
        recipe: &RetouchRecipe,
        scale: f32,
        face_ids: Option<&[String]>,
        context: &ResolvedContext,
    ) -> Result<ApplyAutoResult, IpcError> {
        let level = match recipe.level {
            0 => {
                let version = self.version();
                return Ok(ApplyAutoResult {
                    layer_ids: Vec::new(),
                    params_version: version,
                    metrics: self.skin_metrics_of(version),
                    skipped: Vec::new(),
                    feature_notices: Vec::new(),
                    tone_notices: Vec::new(),
                });
            }
            1 => SkinLevel::Light,
            2 => SkinLevel::Natural,
            3 => SkinLevel::Studio,
            _ => return Err(bad("/level")),
        };
        let skin_tone = match recipe.skin_tone.as_deref() {
            None => None,
            Some(id) => Some(SkinToneWire::from_recipe_id(id).ok_or_else(|| bad("/skinTone"))?),
        };
        let amount = recipe.skin_tone_amount.map(|a| a.min(100));
        self.retouch_apply_auto_scaled(
            faces,
            level,
            face_ids,
            None,
            context,
            skin_tone,
            amount,
            scale.clamp(0.0, 1.0),
            LimitSource::Preset,
        )
    }

    /// Upserts an R03 layer (`skin_even`, `skin_redness`, `skin_tone`) against the current M03
    /// faces (`contracts/ipc-retouch-tone.md` §2).
    ///
    /// # Errors
    /// `E_INVALID_ARG` with a JSON Pointer `path`; `E_NOT_FOUND` for an unknown layer id.
    pub fn tone_layer_upsert(
        &self,
        input: &LayerInput,
        faces: &[Face],
    ) -> Result<LayerUpserted, IpcError> {
        if !tone_kind(&input.kind) {
            return Err(bad("/layer/type"));
        }
        let parsed = check_tone_params(&input.kind, &input.params.0)?;
        if input.opacity.is_some_and(|o| o > 100) {
            return Err(bad("/layer/opacity"));
        }
        if input.mask_ref.is_some() {
            return Err(bad("/layer/maskRef"));
        }
        let (face, face_ref) = tone_face(input, faces)?;
        if let Some(ai) = &input.ai {
            check_ai(&ai.0)?;
        }

        let unavailable = || IpcError::new(ErrorCode::InvalidState);
        let backend = self.skin_backend().ok_or_else(unavailable)?;
        let plane = backend.face_skin(face).ok_or_else(unavailable)?;
        let ((layer_id, active), params_version) = self.skin_commit(|layers, _| {
            let at = input
                .id
                .as_ref()
                .map(|id| {
                    let index = layers
                        .iter()
                        .position(|l| l["id"] == id.as_str())
                        .ok_or_else(not_found)?;
                    if layers[index]["type"] != input.kind {
                        return Err(bad("/layer/type"));
                    }
                    Ok(index)
                })
                .transpose()?;
            let old = at.map(|i| &layers[i]);

            if let ToneLayer::Tone(ref p) = parsed {
                let prev = old
                    .filter(|layer| layer["face_ref"]["faceId"] == face_ref["faceId"])
                    .and_then(saved_preset);
                if p.preset != TonePreset::Keep
                    && prev != Some(p.preset)
                    && !backend.tone_preset_allowed(p.preset)
                {
                    return Err(bad("/layer/params/preset"));
                }
            }

            let id = input
                .id
                .clone()
                .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
            let mut layer: Map<String, Value> =
                old.and_then(Value::as_object).cloned().unwrap_or_default();
            for key in ["mask", "algo"] {
                layer.remove(key);
            }
            layer.insert("id".into(), json!(id));
            layer.insert("type".into(), json!(input.kind));
            layer.insert("params".into(), input.params.0.clone());
            layer.insert("face_ref".into(), face_ref.clone());
            layer.insert("ai".into(), plane.ai);
            if let Some(opacity) = input.opacity {
                layer.insert("opacity".into(), opacity.into());
            }
            if let Some(enabled) = input.enabled {
                layer.insert("enabled".into(), enabled.into());
            }
            let active = layer.get("enabled").and_then(Value::as_bool) != Some(false)
                && layer.get("opacity").and_then(Value::as_u64) != Some(0);
            match at {
                Some(i) => layers[i] = Value::Object(layer),
                None => insert_layer(layers, Value::Object(layer), &input.kind),
            }
            Ok((id, active))
        })?;

        let tone_notices = if active {
            upsert_notices(
                &parsed,
                backend.as_ref(),
                face,
                plane.low_confidence,
                faces.len(),
            )
        } else {
            Vec::new()
        };

        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback: false,
            feature_notices: Vec::new(),
            liquify_notices: Vec::new(),
            tone_notices,
        })
    }
}
