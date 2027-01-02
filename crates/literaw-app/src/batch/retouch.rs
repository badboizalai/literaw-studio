//! Batch sync for `CopyGroup::Retouch` (SPEC-U08 REQ-U08-07, REQ-U08-18, CHG-0109).
//!
//! Copies eligible face-linked R01–R04 layers from the source primary face, excludes `lip_color`
//! and manual layers, never copies `blemish` spot coordinates or patch sources, scales strength
//! fields by `retouchScale` (0.0..=1.5), and limits every destination layer through R06
//! `limit(LimitSource::Sync)` using the destination image's context profile.

use std::collections::HashSet;
use std::path::Path;

use literaw_ai::face::FaceSet;
use literaw_retouch::blemish::DarkCircleParams;
use literaw_retouch::features::{DecodedFeatureLayer, decode_layer as decode_feature_layer};
use literaw_retouch::guard::{LimitParams, LimitSource, ProposedLayer, ResolvedContext, limit};
use literaw_retouch::skin::{SkinLayer, decode_layer as decode_skin_layer};
use literaw_retouch::tone::{ToneLayer, decode_layer as decode_tone_layer};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::{PlanError, SkipReason};
use crate::ipc::retouch_faces::format_face_id;

/// Default batch retouch Amount factor (100%).
pub const DEFAULT_RETOUCH_SCALE: f32 = 1.0;
/// Maximum batch retouch Amount factor (150%, REQ-U08-18).
pub const MAX_RETOUCH_SCALE: f32 = 1.5;

/// One eligible face on an image, in M03 analysis coordinates (`[x, y, w, h]` in `0..=1`).
#[derive(Clone, Debug, PartialEq)]
pub struct RetouchFace {
    pub face_id: String,
    pub bbox_norm: [f64; 4],
}

/// Face analysis result for a batch source or target image.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum TargetFaces {
    /// Analysis ran and returned eligible faces; empty means `SkipReason::NoFace`.
    Known(Vec<RetouchFace>),
    /// Analysis could not run (models absent / license gate / no resolver).
    #[default]
    Unavailable,
}

/// Resolves M03 faces for batch retouch without tying `BatchState` to a concrete AI runtime.
pub trait FaceResolver: Send + Sync {
    fn resolve_faces(
        &self,
        image_id: &str,
        image_path: &Path,
        cancel: &CancellationToken,
    ) -> TargetFaces;
}

/// Destination inputs for planning `CopyGroup::Retouch`.
#[derive(Clone, Copy)]
pub struct RetouchTarget<'a> {
    pub faces: &'a TargetFaces,
    pub context: &'a ResolvedContext,
    pub scale: f32,
}

/// Result of applying copied retouch templates onto a destination image.
pub(super) struct RetouchOutcome {
    pub layers: Vec<Value>,
    pub limited: bool,
    pub skipped: Vec<SkipReason>,
}

/// Converts an M03 [`FaceSet`] into eligible batch faces, filtering `too_small` and ordering
/// largest bbox area first.
#[must_use]
pub fn faces_from_set(set: &FaceSet) -> Vec<RetouchFace> {
    let mut eligible: Vec<_> = set
        .faces
        .iter()
        .filter(|face| !face.quality.too_small)
        .map(|face| {
            let b = face.bbox;
            let bbox_norm = [b.x, b.y, b.w, b.h]
                .map(|v| (f64::from(v).clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0);
            RetouchFace {
                face_id: format_face_id(face.face_id),
                bbox_norm,
            }
        })
        .collect();
    eligible.sort_by(|a, b| {
        let area_a = a.bbox_norm[2] * a.bbox_norm[3];
        let area_b = b.bbox_norm[2] * b.bbox_norm[3];
        area_b
            .total_cmp(&area_a)
            .then_with(|| a.face_id.cmp(&b.face_id))
    });
    eligible
}

/// Validates `retouchScale` (0.0..=1.5, default 1.0).
///
/// # Errors
/// Returns [`PlanError::InvalidRetouchScale`] when non-finite or outside `0.0..=1.5`.
pub fn validate_retouch_scale(scale: Option<f32>) -> Result<f32, PlanError> {
    let scale = scale.unwrap_or(DEFAULT_RETOUCH_SCALE);
    if !scale.is_finite() || !(0.0..=MAX_RETOUCH_SCALE).contains(&scale) {
        return Err(PlanError::InvalidRetouchScale);
    }
    Ok(scale)
}

/// Resolves a stored sidecar `meta.context_id` against the bundled L04 catalog and R06 rules.
#[must_use]
pub fn resolve_context(context_id: Option<&str>) -> ResolvedContext {
    let profile = crate::context::catalog().ok().and_then(|catalog| {
        let id = catalog.resolve_stored_id(context_id)?;
        catalog.get(id.as_str())
    });
    match profile {
        Some(profile) => {
            literaw_retouch::guard::resolve(profile.id.as_str(), profile.retouch_value(), None)
                .context
        }
        None => literaw_retouch::guard::resolve("none", None, None).context,
    }
}

fn face_id_of(layer: &Value) -> Option<&str> {
    layer.get("face_ref")?.get("faceId")?.as_str()
}

fn bbox_area_of(layer: &Value) -> f64 {
    let Some(arr) = layer
        .get("face_ref")
        .and_then(|f| f.get("bboxNorm"))
        .and_then(Value::as_array)
    else {
        return 0.0;
    };
    if arr.len() != 4 {
        return 0.0;
    }
    let w = arr[2].as_f64().unwrap_or(0.0).max(0.0);
    let h = arr[3].as_f64().unwrap_or(0.0).max(0.0);
    w * h
}

/// Returns true when a source layer is eligible for `CopyGroup::Retouch` (includes `blemish`
/// so the clipboard records that blemish sync was requested, without copying any spot coordinates).
fn is_eligible_source_layer(layer: &Value) -> bool {
    if layer.get("enabled") == Some(&Value::Bool(false)) {
        return false;
    }
    if layer.get("mask").is_some_and(|m| !m.is_null()) || face_id_of(layer).is_none() {
        return false;
    }
    match layer.get("type").and_then(Value::as_str) {
        Some("skin_smooth") => {
            matches!(decode_skin_layer(layer), Ok(SkinLayer::SkinSmooth(Some(_))))
        }
        Some("blemish") => layer.get("params").is_some_and(Value::is_object),
        Some("dark_circle") => DarkCircleParams::deserialize(&layer["params"])
            .ok()
            .is_some_and(|p| p.validate().is_ok()),
        Some("skin_even" | "skin_redness" | "skin_tone") => {
            matches!(decode_tone_layer(layer), Ok(Some(_)))
        }
        Some("eye_enhance" | "teeth_whiten") => matches!(
            decode_feature_layer(layer),
            Ok(Some(
                DecodedFeatureLayer::EyeEnhance(_) | DecodedFeatureLayer::TeethWhiten(_)
            ))
        ),
        _ => false,
    }
}

fn strip_maskset_hash(layer: &mut Value) {
    if let Some(ai) = layer.get_mut("ai").and_then(Value::as_object_mut) {
        ai.remove("maskset_hash");
    }
}

fn sanitize_blemish_template(mut layer: Value) -> Value {
    strip_maskset_hash(&mut layer);
    // CHG-0109: never copy spot coordinates or patch sources from the source image.
    let params = layer.get("params").and_then(Value::as_object);
    let mut clean = Map::new();
    for key in ["amount", "sensitivity", "keep_moles", "keep_freckles"] {
        if let Some(value) = params.and_then(|p| p.get(key)) {
            clean.insert(key.to_owned(), value.clone());
        }
    }
    clean.insert("spots".to_owned(), Value::Array(Vec::new()));
    if let Some(obj) = layer.as_object_mut() {
        obj.insert("params".to_owned(), Value::Object(clean));
    }
    layer
}

fn pick_primary_face_id<'a>(
    layers: &'a [Value],
    source_faces: Option<&'a [RetouchFace]>,
) -> Option<&'a str> {
    if let Some(faces) = source_faces {
        return faces
            .iter()
            .max_by(|a, b| {
                let area_a = a.bbox_norm[2] * a.bbox_norm[3];
                let area_b = b.bbox_norm[2] * b.bbox_norm[3];
                area_a
                    .total_cmp(&area_b)
                    .then_with(|| b.face_id.cmp(&a.face_id))
            })
            .map(|f| f.face_id.as_str());
    }
    let mut best: Option<(&str, f64)> = None;
    for layer in layers.iter().filter(|l| is_eligible_source_layer(l)) {
        let Some(face_id) = face_id_of(layer) else {
            continue;
        };
        let area = bbox_area_of(layer);
        if best.is_none_or(|(_, best_area)| area > best_area) {
            best = Some((face_id, area));
        }
    }
    best.map(|(id, _)| id)
}

/// Captures sanitized primary-face retouch templates from `layers` (CHG-0109).
pub(super) fn copy_layers(layers: &[Value], source_faces: Option<&[RetouchFace]>) -> Vec<Value> {
    let Some(primary_id) = pick_primary_face_id(layers, source_faces) else {
        return Vec::new();
    };
    let mut selected: Vec<(&str, Value)> = Vec::new();
    for layer in layers {
        if !is_eligible_source_layer(layer) || face_id_of(layer) != Some(primary_id) {
            continue;
        }
        let Some(kind) = layer.get("type").and_then(Value::as_str) else {
            continue;
        };
        let mut clean = if kind == "blemish" {
            sanitize_blemish_template(layer.clone())
        } else {
            let mut cloned = layer.clone();
            strip_maskset_hash(&mut cloned);
            cloned
        };
        if let Some(obj) = clean.as_object_mut() {
            obj.remove("mask");
        }
        if let Some(existing) = selected.iter().position(|(k, _)| *k == kind) {
            selected.remove(existing);
        }
        selected.push((kind, clean));
    }
    selected.into_iter().map(|(_, layer)| layer).collect()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0.0..=100.0
fn scale_u8(value: u8, scale: f32) -> u8 {
    (f32::from(value) * scale).round().clamp(0.0, 100.0) as u8
}

fn parse_and_scale(template: &Value, scale: f32) -> Option<LimitParams> {
    match template.get("type").and_then(Value::as_str)? {
        "skin_smooth" => {
            let Ok(SkinLayer::SkinSmooth(Some(mut p))) = decode_skin_layer(template) else {
                return None;
            };
            p.amount = scale_u8(p.amount, scale);
            p.dnb = scale_u8(p.dnb, scale);
            Some(LimitParams::SkinSmooth(p))
        }
        "dark_circle" => {
            let mut p: DarkCircleParams =
                DarkCircleParams::deserialize(&template["params"]).ok()?;
            p.validate().ok()?;
            p.amount = scale_u8(p.amount, scale);
            Some(LimitParams::DarkCircle(p))
        }
        "skin_even" | "skin_redness" | "skin_tone" => {
            let Ok(Some(mut tone)) = decode_tone_layer(template) else {
                return None;
            };
            match &mut tone {
                ToneLayer::Even(p) => {
                    p.amount = scale_u8(p.amount, scale);
                    p.body_match = scale_u8(p.body_match, scale);
                }
                ToneLayer::Redness(p) => {
                    p.amount = scale_u8(p.amount, scale);
                }
                ToneLayer::Tone(p) => {
                    p.amount = scale_u8(p.amount, scale);
                }
            }
            Some(LimitParams::Tone(tone))
        }
        "eye_enhance" => {
            let Ok(Some(DecodedFeatureLayer::EyeEnhance(mut p))) = decode_feature_layer(template)
            else {
                return None;
            };
            p.brighten = scale_u8(p.brighten, scale);
            p.vessel = scale_u8(p.vessel, scale);
            p.detail = scale_u8(p.detail, scale);
            Some(LimitParams::EyeEnhance(p))
        }
        "teeth_whiten" => {
            let Ok(Some(DecodedFeatureLayer::TeethWhiten(mut p))) = decode_feature_layer(template)
            else {
                return None;
            };
            p.amount = scale_u8(p.amount, scale);
            Some(LimitParams::TeethWhiten(p))
        }
        _ => None,
    }
}

fn params_to_value(params: &LimitParams) -> Result<Value, PlanError> {
    let value = match params {
        LimitParams::SkinSmooth(p) => serde_json::to_value(p)?,
        LimitParams::DarkCircle(p) => serde_json::to_value(p)?,
        LimitParams::Tone(ToneLayer::Even(p)) => serde_json::to_value(p)?,
        LimitParams::Tone(ToneLayer::Redness(p)) => serde_json::to_value(p)?,
        LimitParams::Tone(ToneLayer::Tone(p)) => serde_json::to_value(p)?,
        LimitParams::EyeEnhance(p) => serde_json::to_value(p)?,
        LimitParams::TeethWhiten(p) => serde_json::to_value(p)?,
        LimitParams::Blemish(_) | LimitParams::LiquifyFace(_) => {
            return Err(PlanError::InvalidGroups);
        }
    };
    Ok(value)
}

fn deterministic_layer_id(kind: &str, face_id: &str, used: &mut HashSet<String>) -> String {
    for salt in 0u32..=u32::MAX {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"batch-retouch:");
        hasher.update(kind.as_bytes());
        hasher.update(b":");
        hasher.update(face_id.as_bytes());
        if salt > 0 {
            hasher.update(&salt.to_le_bytes());
        }
        let candidate = format!("r{}", &hasher.finalize().to_hex()[..12]);
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    format!("r{face_id}")
}

/// Applies copied retouch templates to every eligible face of the destination image, scaling by
/// `target.scale` and clamping via R06 `limit(LimitSource::Sync)`.
pub(super) fn apply_layers(
    target_layers: &[Value],
    source_templates: &[Value],
    target: RetouchTarget<'_>,
) -> Result<RetouchOutcome, PlanError> {
    let scale = validate_retouch_scale(Some(target.scale))?;
    let mut skipped = Vec::new();
    if source_templates
        .iter()
        .any(|layer| layer.get("type").and_then(Value::as_str) == Some("blemish"))
    {
        skipped.push(SkipReason::BlemishUnsupported);
    }
    let faces = match target.faces {
        TargetFaces::Unavailable => {
            skipped.insert(0, SkipReason::FaceAnalysisUnavailable);
            return Ok(RetouchOutcome {
                layers: target_layers.to_vec(),
                limited: false,
                skipped,
            });
        }
        TargetFaces::Known(faces) if faces.is_empty() => {
            return Ok(RetouchOutcome {
                layers: target_layers.to_vec(),
                limited: false,
                skipped: vec![SkipReason::NoFace],
            });
        }
        TargetFaces::Known(faces) => faces,
    };

    let templates: Vec<_> = source_templates
        .iter()
        .filter_map(|layer| {
            let kind = layer.get("type")?.as_str()?;
            Some((kind, layer, parse_and_scale(layer, scale)?))
        })
        .collect();
    let replaced: HashSet<_> = faces
        .iter()
        .flat_map(|face| {
            templates
                .iter()
                .map(|(kind, _, _)| (*kind, face.face_id.as_str()))
        })
        .collect();
    let mut out: Vec<Value> = target_layers
        .iter()
        .filter(|layer| {
            let key = layer
                .get("type")
                .and_then(Value::as_str)
                .zip(face_id_of(layer));
            layer.get("mask").is_some_and(|mask| !mask.is_null())
                || !key.is_some_and(|key| replaced.contains(&key))
        })
        .cloned()
        .collect();
    let mut used_ids: HashSet<String> = out
        .iter()
        .filter_map(|l| l.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();

    let base_index = out.len();
    let mut entries = Vec::new();
    let mut proposed: Vec<ProposedLayer> = Vec::new();
    for face in faces {
        for (kind, template, params) in &templates {
            let index = base_index + proposed.len();
            proposed.push(ProposedLayer {
                index,
                face_id: Some(face.face_id.clone()),
                params: params.clone(),
            });
            entries.push((*kind, *template, face));
        }
    }

    let (clamped, limit_report) = limit(LimitSource::Sync, proposed, target.context, None)
        .map_err(|_| PlanError::InvalidGroups)?;
    let limited = !limit_report.items.is_empty();

    for ((kind, template, face), limited_layer) in entries.into_iter().zip(clamped) {
        let mut layer = template.clone();
        strip_maskset_hash(&mut layer);
        let params_val = params_to_value(&limited_layer.params)?;
        if let Some(obj) = layer.as_object_mut() {
            obj.remove("mask");
            obj.insert(
                "id".to_owned(),
                Value::String(deterministic_layer_id(kind, &face.face_id, &mut used_ids)),
            );
            obj.insert(
                "face_ref".to_owned(),
                json!({ "faceId": face.face_id, "bboxNorm": face.bbox_norm }),
            );
            obj.insert("params".to_owned(), params_val);
        }
        out.push(layer);
    }

    Ok(RetouchOutcome {
        layers: out,
        limited,
        skipped,
    })
}
