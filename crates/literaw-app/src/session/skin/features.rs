//! R04 layer eligibility and writes within the shared retouch transaction.

use literaw_ai::face::FaceId;
use literaw_ai::parsing::{Capability, MaskClass, MaskPlane, MaskSet};
use literaw_retouch::features::{
    EyeEnhanceParams, FeatureLayer, FeatureNotice, FeatureSkip, LipColorParams, TeethWhitenParams,
    level_defaults, validate_layer,
};
use literaw_retouch::guard::{LimitParams, LimitSource, ProposedLayer, ResolvedContext, limit};

use super::{
    EditSession, Face, LayerInput, LayerUpserted, Value, bad, bbox_norm, check_face_ref,
    check_fields, format_face_id, json, new_layer_id, not_found, parse_face_id,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_skin::FeatureNoticeDto;

pub(crate) fn feature_kind(kind: &str) -> Option<FeatureLayer> {
    match kind {
        "eye_enhance" => Some(FeatureLayer::EyeEnhance),
        "teeth_whiten" => Some(FeatureLayer::TeethWhiten),
        "lip_color" => Some(FeatureLayer::LipColor),
        _ => None,
    }
}

fn layer_rank(kind: &str) -> u8 {
    match kind {
        "blemish" => 0,
        "wrinkle" => 1,
        "dark_circle" => 2,
        "skin_redness" => 3,
        "skin_even" => 4,
        "dnb_manual" => 6,
        "skin_tone" => 7,
        "eye_enhance" => 8,
        "teeth_whiten" => 9,
        "lip_color" => 10,
        "liquify_face" => 11,
        "liquify_manual" => 12,
        _ => 5, // skin_smooth and legacy layers
    }
}

pub(super) fn insert_layer(layers: &mut Vec<Value>, layer: Value, kind: &str) {
    let at = layers
        .iter()
        .position(|l| layer_rank(l["type"].as_str().unwrap_or_default()) > layer_rank(kind))
        .unwrap_or(layers.len());
    layers.insert(at, layer);
}

#[derive(Clone, Copy)]
enum Availability {
    Ready,
    LowConfidence,
    Missing(FeatureSkip),
}

impl Availability {
    fn notice(self, face: &Face, layer: FeatureLayer) -> Option<FeatureNotice> {
        let reason = match self {
            Self::Ready => return None,
            Self::LowConfidence => FeatureSkip::AiLowConfidence,
            Self::Missing(reason) => reason,
        };
        Some(FeatureNotice {
            face_id: format_face_id(face.face_id),
            layer,
            reason,
        })
    }
}

// Compare alpha support in analysis coordinates even when plane scales differ.
#[allow(clippy::cast_precision_loss)]
fn area(plane: &MaskPlane) -> f64 {
    let [[a, b, _], [c, d, _]] = plane.to_analysis.m.map(|row| row.map(f64::from));
    let support = plane.data.iter().filter(|&&alpha| alpha >= 128).count();
    (a * d - b * c).abs() * support as f64
}

fn availability(masks: Option<&MaskSet>, face: &Face, layer: FeatureLayer) -> Availability {
    let unavailable = Availability::Missing(FeatureSkip::AiLowConfidence);
    let Some(masks) = masks.filter(|set| set.capability != Capability::None) else {
        return unavailable;
    };
    let plane = |class| masks.plane(class, Some(&face.face_id));
    let classes: &[MaskClass] = match layer {
        FeatureLayer::EyeEnhance => &[
            MaskClass::EyeL,
            MaskClass::EyeR,
            MaskClass::ScleraL,
            MaskClass::ScleraR,
            MaskClass::IrisL,
            MaskClass::IrisR,
        ],
        FeatureLayer::LipColor => &[MaskClass::LipUpper, MaskClass::LipLower],
        FeatureLayer::TeethWhiten => {
            let (Some(teeth), Some(mouth)) =
                (plane(MaskClass::Teeth), plane(MaskClass::MouthInner))
            else {
                return unavailable;
            };
            let (teeth_area, mouth_area) = (area(&teeth), area(&mouth));
            return if teeth_area <= 0.0 || mouth_area <= 0.0 || teeth_area < 0.05 * mouth_area {
                Availability::Missing(FeatureSkip::TeethNotVisible)
            } else if teeth.low_confidence || mouth.low_confidence {
                unavailable
            } else {
                Availability::Ready
            };
        }
    };
    let mut planes = classes.iter().filter_map(|&class| plane(class));
    let Some(first) = planes.find(|plane| area(plane) > 0.0) else {
        return unavailable;
    };
    if first.low_confidence || planes.any(|plane| plane.low_confidence && area(&plane) > 0.0) {
        Availability::LowConfidence
    } else {
        Availability::Ready
    }
}

pub(super) fn auto_features<'a>(
    faces: &[&'a Face],
    masks: Option<&MaskSet>,
    level: u8,
) -> (Vec<(&'a Face, LimitParams)>, Vec<FeatureNotice>) {
    let Some((eye, teeth)) = level_defaults(level) else {
        return (Vec::new(), Vec::new());
    };
    let mut targets = Vec::new();
    let mut notices = Vec::new();
    for &face in faces {
        for (kind, params) in [
            (FeatureLayer::EyeEnhance, LimitParams::EyeEnhance(eye)),
            (FeatureLayer::TeethWhiten, LimitParams::TeethWhiten(teeth)),
        ] {
            let available = if face.quality.profile {
                Availability::Missing(FeatureSkip::FaceProfile)
            } else if face.quality.too_small {
                Availability::Missing(FeatureSkip::FaceTooSmall)
            } else {
                availability(masks, face, kind)
            };
            if let Some(notice) = available.notice(face, kind) {
                notices.push(notice);
            } else {
                targets.push((face, params));
            }
        }
    }
    (targets, notices)
}

pub(super) fn write_auto_features(
    session: &EditSession,
    layers: &mut Vec<Value>,
    targets: Vec<(&Face, LimitParams)>,
    context: &ResolvedContext,
    ids: &mut Vec<String>,
) -> Result<(), IpcError> {
    let mut writes = Vec::new();
    for (face, params) in targets {
        let kind = match params {
            LimitParams::EyeEnhance(_) => "eye_enhance",
            LimitParams::TeethWhiten(_) => "teeth_whiten",
            _ => return Err(IpcError::new(ErrorCode::Unknown)),
        };
        let face_id = format_face_id(face.face_id);
        let at = layers.iter().position(|l| {
            l["type"] == kind && l["auto"] == true && l["face_ref"]["faceId"] == face_id
        });
        let mut layer = at
            .and_then(|i| layers[i].as_object().cloned())
            .unwrap_or_default();
        let id = layer.get("id").and_then(Value::as_str).map_or_else(
            || new_layer_id(session.id(), session.next_mask_op(), layers),
            str::to_owned,
        );
        for key in ["ai", "mask", "algo"] {
            layer.remove(key);
        }
        layer.extend([
            ("id".into(), json!(id)),
            ("type".into(), json!(kind)),
            ("auto".into(), json!(true)),
            ("enabled".into(), json!(true)),
            (
                "face_ref".into(),
                json!({"faceId": face_id, "bboxNorm": bbox_norm(face)}),
            ),
        ]);
        if let Some(at) = at {
            layers[at] = Value::Object(layer);
        } else {
            insert_layer(layers, Value::Object(layer), kind);
        }
        writes.push((id.clone(), face_id, params));
        ids.push(id);
    }
    let proposed = writes
        .into_iter()
        .map(|(id, face_id, params)| {
            let index = layers
                .iter()
                .position(|l| l["id"] == id)
                .ok_or_else(not_found)?;
            Ok(ProposedLayer {
                index,
                face_id: Some(face_id),
                params,
            })
        })
        .collect::<Result<Vec<_>, IpcError>>()?;
    let (limited, _) = limit(LimitSource::Auto, proposed, context, None)
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    for layer in limited {
        let params = match layer.params {
            LimitParams::EyeEnhance(params) => serde_json::to_value(params),
            LimitParams::TeethWhiten(params) => serde_json::to_value(params),
            _ => return Err(IpcError::new(ErrorCode::Unknown)),
        };
        layers[layer.index]["params"] = params.map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    }
    Ok(())
}

fn validate_input(input: &LayerInput) -> Result<FaceId, IpcError> {
    let params = input
        .params
        .0
        .as_object()
        .ok_or_else(|| bad("/layer/params"))?;
    match input.kind.as_str() {
        "eye_enhance" => check_fields(params, &EyeEnhanceParams::default(), |p| {
            p.validate().is_ok()
        })?,
        "teeth_whiten" => check_fields(params, &TeethWhitenParams::default(), |p| {
            p.validate().is_ok()
        })?,
        "lip_color" => check_fields(params, &LipColorParams::default(), |p| p.validate().is_ok())?,
        _ => return Err(bad("/layer/type")),
    }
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
    if input.opacity.is_some_and(|opacity| opacity > 100) {
        return Err(bad("/layer/opacity"));
    }
    if input.mask_ref.is_some() {
        return Err(bad("/layer/maskRef"));
    }
    if input.ai.is_some() {
        return Err(bad("/layer/ai"));
    }
    validate_layer(&json!({"type": input.kind, "face_ref": face_ref, "params": input.params.0}))
        .map_err(|_| bad("/layer/params"))?;
    Ok(face_id)
}

impl EditSession {
    /// Upserts an R04 layer against the current M03 faces.
    ///
    /// # Errors
    /// Invalid layer or face reference, unknown id, or the session is not writable.
    pub fn feature_layer_upsert(
        &self,
        input: &LayerInput,
        faces: &[Face],
    ) -> Result<LayerUpserted, IpcError> {
        let kind = feature_kind(&input.kind).ok_or_else(|| bad("/layer/type"))?;
        let face_id = validate_input(input)?;
        let face = faces
            .iter()
            .find(|face| face.face_id == face_id)
            .ok_or_else(|| bad("/layer/faceRef"))?;
        let masks = self
            .skin
            .backend
            .get()
            .and_then(|(backend, _)| backend.feature_masks());
        let available = availability(masks.as_deref(), face, kind);
        let feature_notices = available
            .notice(face, kind)
            .iter()
            .map(FeatureNoticeDto::new)
            .collect();
        let (layer_id, params_version) = self.skin_commit(|layers, _| {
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
            // A saved layer stays editable (to turn it off) even without its mask.
            if input.id.is_none() && matches!(available, Availability::Missing(_)) {
                return Ok(input.id.clone().unwrap_or_default());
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
            layer.extend([
                ("id".into(), json!(id)),
                ("type".into(), json!(input.kind)),
                ("auto".into(), json!(false)),
                ("params".into(), input.params.0.clone()),
                (
                    "face_ref".into(),
                    json!({"faceId": format_face_id(face.face_id), "bboxNorm": bbox_norm(face)}),
                ),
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
                insert_layer(layers, Value::Object(layer), &input.kind);
            }
            Ok(id)
        })?;
        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback: false,
            feature_notices,
            liquify_notices: Vec::new(),
            tone_notices: Vec::new(),
        })
    }
}
