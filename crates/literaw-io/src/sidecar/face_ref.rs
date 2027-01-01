//! Sidecar `face_ref` resolution (`faceId` -> IoU >= 0.5 -> `unbound`, plus `legacy:k`)
//! and `maskset_hash` staleness reconciliation (SPEC-P13 REQ-P13-29, REQ-P13-30, REQ-P13-34).

use std::collections::{HashMap, HashSet};

use literaw_ai::face::{DEFAULT_FACE_MATCH_MIN_IOU, Face, FaceId, FaceSet, RectN, match_faces};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{AiMaskRef, FaceRef, SidecarDoc, ai_owner};

/// Binding outcome for a single mask or retouch layer carrying a `face_ref`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaceBindingStatus {
    /// Exact `faceId` matched a face in the current `FaceSet` (REQ-P13-29 (1)).
    Exact { face_id: FaceId },
    /// Rebound via IoU >= `min_iou` (REQ-P13-29 (2)); `face_ref` updated in `doc` for next save.
    ReboundByIou {
        old_face_id: String,
        new_face_id: FaceId,
    },
    /// Migrated `legacy:k` bound to `faces[k]` (REQ-P13-34 (2)); `face_ref` updated for next save.
    ReboundFromLegacy { index: usize, new_face_id: FaceId },
    /// No matching face in `FaceSet` (REQ-P13-29 (3) / REQ-P13-34 (2)); data preserved, not deleted.
    Unbound,
}

impl FaceBindingStatus {
    /// Bound `FaceId` when resolved, or `None` when [`Self::Unbound`].
    #[must_use]
    pub const fn face_id(&self) -> Option<FaceId> {
        match *self {
            Self::Exact { face_id }
            | Self::ReboundByIou {
                new_face_id: face_id,
                ..
            }
            | Self::ReboundFromLegacy {
                new_face_id: face_id,
                ..
            } => Some(face_id),
            Self::Unbound => None,
        }
    }
}

/// Resolution entry for one mask or retouch layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFaceRef {
    /// Document JSON pointer (e.g. `/masks/0`, `/retouch/layers/1`).
    pub path: String,
    /// Optional layer `id` field when present.
    pub owner_id: Option<String>,
    pub status: FaceBindingStatus,
}

/// Aggregate result of resolving all `face_ref` entries in a [`SidecarDoc`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FaceRefResolution {
    pub entries: Vec<ResolvedFaceRef>,
    /// True if any `face_ref` in `doc` was updated (IoU rebind or `legacy:k` upgrade)
    /// and should be persisted on the next save.
    pub dirty: bool,
}

impl FaceRefResolution {
    /// Document JSON pointers of all layers left in `unbound` state.
    pub fn unbound_paths(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|e| e.status == FaceBindingStatus::Unbound)
            .map(|e| e.path.as_str())
    }

    /// Returns whether `path` is currently `unbound`.
    #[must_use]
    pub fn is_unbound(&self, path: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.path == path && e.status == FaceBindingStatus::Unbound)
    }

    /// Returns the bound `FaceId` for `path`, if any.
    #[must_use]
    pub fn bound_face_id(&self, path: &str) -> Option<FaceId> {
        self.entries
            .iter()
            .find(|e| e.path == path)
            .and_then(|e| e.status.face_id())
    }
}

/// Resolves sidecar `face_ref` entries against an M03 [`FaceSet`] (REQ-P13-29, REQ-P13-34).
#[derive(Debug, Clone, Copy)]
pub struct FaceRefResolver {
    min_iou: f32,
}

impl Default for FaceRefResolver {
    fn default() -> Self {
        Self {
            min_iou: DEFAULT_FACE_MATCH_MIN_IOU,
        }
    }
}

impl FaceRefResolver {
    /// Creates a resolver with a custom IoU threshold (default is `0.5`).
    #[must_use]
    pub const fn with_min_iou(min_iou: f32) -> Self {
        Self { min_iou }
    }

    /// Resolves every `face_ref` across `doc.params.masks` and `doc.params.retouch.layers`
    /// against `faces`.
    ///
    /// Order per REQ-P13-29 and REQ-P13-34(2):
    /// 1. `legacy:k` binds to `faces.faces[k]` when `k < faces.faces.len()`, else `Unbound`.
    /// 2. Exact `faceId` match in `faces` (reserved across the batch before IoU matching).
    /// 3. Greatest IoU(`bboxNorm`, face.bbox) >= `min_iou`, excluding already-matched faces,
    ///    with detector confidence breaking ties.
    /// 4. Otherwise `Unbound` (layer data and original `face_ref` preserved untouched).
    ///
    /// Multiple layers sharing the same old `faceId` resolve to the same target face.
    /// When rebound via (1) or (3), `owner["face_ref"]` is updated in-place for the next save
    /// and an `info` log is emitted with the document JSON pointer (never a file path).
    #[must_use]
    pub fn resolve(&self, doc: &mut SidecarDoc, faces: &FaceSet) -> FaceRefResolution {
        let face_by_id: HashMap<FaceId, &Face> =
            faces.faces.iter().map(|f| (f.face_id, f)).collect();
        let existing_ids: HashSet<FaceId> = face_by_id.keys().copied().collect();

        // Collect unique non-legacy face_refs in document order so layers sharing the same
        // old `faceId` (e.g. a mask and a retouch layer for the same person) bind together,
        // while distinct old faces compete and exclude already-claimed targets.
        let mut unique_keys: Vec<(String, FaceId, Option<FaceId>, RectN)> = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();

        for owner in doc
            .params
            .masks
            .iter()
            .chain(doc.params.retouch.layers.iter())
        {
            let Some(face_ref) = parse_face_ref(owner) else {
                continue;
            };
            if parse_legacy_index(&face_ref.face_id).is_some() {
                continue;
            }
            if !seen_keys.insert(face_ref.face_id.clone()) {
                continue;
            }
            let exact_id = FaceId::from_hex(&face_ref.face_id);
            let match_key = exact_id
                .unwrap_or_else(|| synthetic_unmatched_id(&face_ref.face_id, &existing_ids));
            let bbox = rect_from_norm(face_ref.bbox_norm);
            unique_keys.push((face_ref.face_id, match_key, exact_id, bbox));
        }

        let batch: Vec<(FaceId, RectN)> = unique_keys
            .iter()
            .map(|&(_, key, _, bbox)| (key, bbox))
            .collect();
        let matched = match_faces(&batch, faces, self.min_iou);

        let mut resolved_map: HashMap<String, (Option<FaceId>, Option<FaceId>)> =
            HashMap::with_capacity(unique_keys.len());
        for ((raw_id, _, exact_id, _), (_, target)) in unique_keys.into_iter().zip(matched) {
            resolved_map.insert(raw_id, (exact_id, target));
        }

        let mut resolution = FaceRefResolution::default();

        for (idx, owner) in doc.params.masks.iter_mut().enumerate() {
            let path = format!("/masks/{idx}");
            apply_owner_resolution(
                owner,
                path,
                faces,
                &face_by_id,
                &resolved_map,
                &mut resolution,
            );
        }
        for (idx, owner) in doc.params.retouch.layers.iter_mut().enumerate() {
            let path = format!("/retouch/layers/{idx}");
            apply_owner_resolution(
                owner,
                path,
                faces,
                &face_by_id,
                &resolved_map,
                &mut resolution,
            );
        }

        resolution
    }
}

fn parse_face_ref(owner: &Value) -> Option<FaceRef> {
    Option::<FaceRef>::deserialize(&owner["face_ref"])
        .ok()
        .flatten()
}

fn parse_legacy_index(face_id: &str) -> Option<usize> {
    face_id.strip_prefix("legacy:")?.parse::<usize>().ok()
}

fn rect_from_norm(bbox: Option<[f32; 4]>) -> RectN {
    match bbox {
        Some([x, y, w, h]) => RectN { x, y, w, h },
        None => RectN {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        },
    }
}

/// Generates a deterministic placeholder `FaceId` guaranteed not to collide with any face in
/// `existing`, so non-16-char hex IDs (17..=32 hex chars) fall through cleanly to IoU matching.
fn synthetic_unmatched_id(raw: &str, existing: &HashSet<FaceId>) -> FaceId {
    let mut hash = *blake3::hash(raw.as_bytes()).as_bytes();
    loop {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&hash[..8]);
        let candidate = FaceId(u64::from_le_bytes(bytes));
        if !existing.contains(&candidate) {
            return candidate;
        }
        hash = *blake3::hash(&hash).as_bytes();
    }
}

fn face_ref_json(face: &Face) -> Value {
    json!({
        "faceId": face.face_id.to_hex(),
        "bboxNorm": [face.bbox.x, face.bbox.y, face.bbox.w, face.bbox.h],
    })
}

fn apply_owner_resolution(
    owner: &mut Value,
    path: String,
    faces: &FaceSet,
    face_by_id: &HashMap<FaceId, &Face>,
    resolved_map: &HashMap<String, (Option<FaceId>, Option<FaceId>)>,
    out: &mut FaceRefResolution,
) {
    let Some(face_ref) = parse_face_ref(owner) else {
        return;
    };
    let owner_id = owner.get("id").and_then(Value::as_str).map(str::to_owned);

    let status = if let Some(index) = parse_legacy_index(&face_ref.face_id) {
        if let Some(face) = faces.faces.get(index) {
            if let Some(obj) = owner.as_object_mut() {
                obj.insert("face_ref".to_owned(), face_ref_json(face));
            }
            out.dirty = true;
            tracing::info!(path = %path, "rebound legacy face_ref");
            FaceBindingStatus::ReboundFromLegacy {
                index,
                new_face_id: face.face_id,
            }
        } else {
            FaceBindingStatus::Unbound
        }
    } else if let Some(&(exact_id, Some(target_id))) = resolved_map.get(&face_ref.face_id) {
        if exact_id == Some(target_id) {
            FaceBindingStatus::Exact { face_id: target_id }
        } else if let Some(face) = face_by_id.get(&target_id) {
            if let Some(obj) = owner.as_object_mut() {
                obj.insert("face_ref".to_owned(), face_ref_json(face));
            }
            out.dirty = true;
            tracing::info!(path = %path, "rebound face_ref by IoU");
            FaceBindingStatus::ReboundByIou {
                old_face_id: face_ref.face_id,
                new_face_id: target_id,
            }
        } else {
            FaceBindingStatus::Unbound
        }
    } else {
        FaceBindingStatus::Unbound
    };

    out.entries.push(ResolvedFaceRef {
        path,
        owner_id,
        status,
    });
}

/// Reconciliation outcome for an AI mask/layer's `maskset_hash` (REQ-P13-30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaskHashStatus {
    /// Cached entry matched; no recomputation needed.
    CacheHit { maskset_hash: String },
    /// Cache missed or hash differed; recomputed and `ai.maskset_hash` updated for next save.
    Recomputed {
        old_hash: Option<String>,
        new_hash: String,
    },
    /// Skipped because the layer's `face_ref` is `unbound`.
    SkippedUnbound,
}

/// Reconciliation entry for one AI mask/layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskHashEntry {
    pub path: String,
    pub owner_id: Option<String>,
    pub status: MaskHashStatus,
}

/// Aggregate result of reconciling AI `maskset_hash` values in a [`SidecarDoc`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaskHashReconciliation {
    pub entries: Vec<MaskHashEntry>,
    /// Runtime flag indicating at least one AI mask was recomputed (REQ-P13-30).
    pub recomputed: bool,
}

/// Reconciles `ai.maskset_hash` across `doc.params.masks` and `doc.params.retouch.layers`
/// (REQ-P13-30).
///
/// For each AI owner:
/// - If `resolution` marks the path as `unbound`, the owner is skipped (`SkippedUnbound`).
/// - If `ai.maskset_hash` is present and `is_cache_valid` returns `true`, it is a `CacheHit`.
/// - Otherwise `recompute` is called to obtain the new `maskset_hash`, `owner["ai"]["maskset_hash"]`
///   is updated in-place for the next save, `recomputed` is set to `true`, and all user edits on
///   the owner (`adjust`, `invert`, `opacity`, `feather`, brush delta, etc.) are preserved.
///
/// # Errors
/// Propagates any error returned by `recompute`.
pub fn reconcile_maskset_hashes<E>(
    doc: &mut SidecarDoc,
    resolution: Option<&FaceRefResolution>,
    mut is_cache_valid: impl FnMut(&str, &AiMaskRef, Option<&FaceRef>) -> bool,
    mut recompute: impl FnMut(&str, &AiMaskRef, Option<&FaceRef>) -> Result<String, E>,
) -> Result<MaskHashReconciliation, E> {
    let mut out = MaskHashReconciliation::default();

    for (idx, owner) in doc.params.masks.iter_mut().enumerate() {
        let path = format!("/masks/{idx}");
        reconcile_owner(
            owner,
            path,
            resolution,
            &mut is_cache_valid,
            &mut recompute,
            &mut out,
        )?;
    }
    for (idx, owner) in doc.params.retouch.layers.iter_mut().enumerate() {
        let path = format!("/retouch/layers/{idx}");
        reconcile_owner(
            owner,
            path,
            resolution,
            &mut is_cache_valid,
            &mut recompute,
            &mut out,
        )?;
    }

    Ok(out)
}

fn reconcile_owner<E>(
    owner: &mut Value,
    path: String,
    resolution: Option<&FaceRefResolution>,
    is_cache_valid: &mut impl FnMut(&str, &AiMaskRef, Option<&FaceRef>) -> bool,
    recompute: &mut impl FnMut(&str, &AiMaskRef, Option<&FaceRef>) -> Result<String, E>,
    out: &mut MaskHashReconciliation,
) -> Result<(), E> {
    let Ok((face_ref, Some(ai))) = ai_owner(owner) else {
        return Ok(());
    };
    let owner_id = owner.get("id").and_then(Value::as_str).map(str::to_owned);

    if resolution.is_some_and(|r| r.is_unbound(&path)) {
        out.entries.push(MaskHashEntry {
            path,
            owner_id,
            status: MaskHashStatus::SkippedUnbound,
        });
        return Ok(());
    }

    if let Some(hash) = ai.maskset_hash.as_deref()
        && is_cache_valid(&path, &ai, face_ref.as_ref())
    {
        out.entries.push(MaskHashEntry {
            path,
            owner_id,
            status: MaskHashStatus::CacheHit {
                maskset_hash: hash.to_owned(),
            },
        });
        return Ok(());
    }

    let new_hash = recompute(&path, &ai, face_ref.as_ref())?;
    if let Some(ai_obj) = owner.get_mut("ai").and_then(Value::as_object_mut) {
        ai_obj.insert("maskset_hash".to_owned(), Value::String(new_hash.clone()));
    }
    out.recomputed = true;
    tracing::info!(path = %path, "recomputed AI maskset_hash");
    out.entries.push(MaskHashEntry {
        path,
        owner_id,
        status: MaskHashStatus::Recomputed {
            old_hash: ai.maskset_hash,
            new_hash,
        },
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidecar::{SIDECAR_SCHEMA_JSON, migrate_to_current};
    use literaw_ai::face::{
        AnalysisSpace, FACE_IMPL_VERSION, Face, FaceQuality, FaceTimings, Keypoints6, PointN, Pose,
        RectN,
    };
    use literaw_ai::runtime::{Precision, ProviderClass};
    use serde_json::{Value, json};

    const V2_FACES_FIXTURE: &str =
        include_str!("../../tests/fixtures/sidecars/v2/faces.literaw.json");
    const V1_FACE_INDEX_FIXTURE: &str =
        include_str!("../../tests/fixtures/sidecars/v1/face-index.literaw.json");
    const PARAMS_SCHEMA: &str = include_str!(
        "../../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
    );

    fn make_face(id: u64, bbox: [f32; 4], score: f32) -> Face {
        Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: bbox[0],
                y: bbox[1],
                w: bbox[2],
                h: bbox[3],
            },
            score,
            presence: None,
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: None,
            iod_px: 40.0,
            face_w_px: 200.0,
            face_h_px: 300.0,
            pose: Pose {
                roll_deg: 0.0,
                yaw_deg: 0.0,
                pitch_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        }
    }

    fn make_face_set(faces: Vec<Face>) -> FaceSet {
        FaceSet {
            faces,
            space: AnalysisSpace {
                width_px_full: 2000,
                height_px_full: 1500,
                orientation: 1,
                lens_profile_hash: [0; 32],
            },
            rejected_count: 0,
            models: vec!["mediapipe-face-detector-short@1.0.0".to_owned()],
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: FACE_IMPL_VERSION,
            timings_ms: FaceTimings::default(),
        }
    }

    fn load_fixture_doc(json_str: &str) -> SidecarDoc {
        let raw: Value = serde_json::from_str(json_str).expect("valid fixture json");
        let (migrated, _) = migrate_to_current(raw).expect("migrate fixture");
        SidecarDoc::from_value(migrated).expect("valid SidecarDoc")
    }

    fn assert_schema_valid(val: &Value) {
        let params: Value = serde_json::from_str(PARAMS_SCHEMA).expect("params schema json");
        let id = params["$id"].as_str().expect("params $id").to_owned();
        let registry = jsonschema::Registry::new()
            .add(id, params)
            .expect("add params schema")
            .prepare()
            .expect("prepare registry");
        let schema: Value = serde_json::from_str(SIDECAR_SCHEMA_JSON).expect("schema json");
        let validator = jsonschema::options()
            .with_registry(&registry)
            .build(&schema)
            .expect("compile schema");
        let errors: Vec<String> = validator.iter_errors(val).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "schema errors: {errors:?}");
    }

    // TC-UNIT-SIDE-021: AC-P13-23 / REQ-P13-29 — v2-faces fixture with added/removed/shifted faces:
    // exact faceId first, then IoU >= 0.5 (shared across masks & retouch layers of same faceId),
    // unmatched -> unbound with data preserved; saved JSON has no face_index/landmarks/pixels.
    #[test]
    fn resolves_v2_faces_exact_iou_and_unbound() {
        let mut doc = load_fixture_doc(V2_FACES_FIXTURE);
        let id_a = 0xaaaa_aaaa_aaaa_aaaa;
        let id_b_new = 0xdddd_dddd_dddd_dddd;
        let id_extra = 0xeeee_eeee_eeee_eeee;
        let faces = make_face_set(vec![
            // Face A: exact ID match
            make_face(id_a, [0.1, 0.2, 0.2, 0.3], 0.95),
            // Face B: new ID, slightly shifted box (IoU > 0.5 with [0.4, 0.2, 0.2, 0.3])
            make_face(id_b_new, [0.41, 0.2, 0.2, 0.3], 0.88),
            // Face C ([0.7, 0.2, 0.2, 0.3]) removed; new unrelated face added elsewhere
            make_face(id_extra, [0.01, 0.01, 0.08, 0.08], 0.99),
        ]);

        let res = FaceRefResolver::default().resolve(&mut doc, &faces);
        assert!(res.dirty);
        assert_eq!(res.entries.len(), 6);

        // Masks: m1 exact, m2 rebound by IoU, m3 unbound
        assert_eq!(
            res.entries[0].status,
            FaceBindingStatus::Exact {
                face_id: FaceId(id_a)
            }
        );
        assert_eq!(
            res.entries[1].status,
            FaceBindingStatus::ReboundByIou {
                old_face_id: "bbbbbbbbbbbbbbbb".to_owned(),
                new_face_id: FaceId(id_b_new),
            }
        );
        assert_eq!(res.entries[2].status, FaceBindingStatus::Unbound);

        // Retouch layers targeting the same faceIds resolve identically (r2 also gets id_b_new!)
        assert_eq!(
            res.entries[3].status,
            FaceBindingStatus::Exact {
                face_id: FaceId(id_a)
            }
        );
        assert_eq!(
            res.entries[4].status,
            FaceBindingStatus::ReboundByIou {
                old_face_id: "bbbbbbbbbbbbbbbb".to_owned(),
                new_face_id: FaceId(id_b_new),
            }
        );
        assert_eq!(res.entries[5].status, FaceBindingStatus::Unbound);
        assert!(res.is_unbound("/masks/2"));
        assert!(res.is_unbound("/retouch/layers/2"));

        // Updated face_ref written for m2 & r2; unbound m3 & r3 preserved intact (not deleted)
        assert_eq!(doc.params.masks.len(), 3);
        assert_eq!(doc.params.retouch.layers.len(), 3);
        assert_eq!(
            doc.params.masks[1]["face_ref"]["faceId"],
            json!("dddddddddddddddd")
        );
        assert_eq!(
            doc.params.retouch.layers[1]["face_ref"]["faceId"],
            json!("dddddddddddddddd")
        );
        assert_eq!(
            doc.params.masks[2]["face_ref"]["faceId"],
            json!("cccccccccccccccc")
        );
        assert_eq!(doc.params.retouch.layers[2]["params"]["amount"], json!(20));

        // Serialized sidecar is schema-valid and contains no face_index, landmarks, or pixels
        let serialized = doc.to_value().expect("serialize");
        assert_schema_valid(&serialized);
        let text = serde_json::to_string(&serialized).expect("json text");
        assert!(!text.contains("face_index"));
        assert!(!text.contains("landmarks"));
        assert!(!text.contains("pixels"));
    }

    // TC-UNIT-SIDE-021: REQ-P13-29 — IoU tie-breaking by detector confidence and exclusion of taken faces.
    #[test]
    fn iou_tie_breaks_by_confidence_and_excludes_taken_faces() {
        let mut doc = load_fixture_doc(V2_FACES_FIXTURE);
        // Set m1 and m2 to two DIFFERENT old faceIds both pointing to [0.1, 0.2, 0.2, 0.3],
        // and clear retouch layers so only masks compete.
        doc.params.masks.truncate(2);
        doc.params.retouch.layers.clear();
        doc.params.masks[0]["face_ref"] = json!({
            "faceId": "1111111111111111",
            "bboxNorm": [0.1, 0.2, 0.2, 0.3]
        });
        doc.params.masks[1]["face_ref"] = json!({
            "faceId": "2222222222222222",
            "bboxNorm": [0.1, 0.2, 0.2, 0.3]
        });

        let faces = make_face_set(vec![
            // Identical IoU = 1.0, lower confidence
            make_face(0x0000_0000_0000_0010, [0.1, 0.2, 0.2, 0.3], 0.70),
            // Identical IoU = 1.0, higher confidence -> must win for m1
            make_face(0x0000_0000_0000_0020, [0.1, 0.2, 0.2, 0.3], 0.92),
        ]);

        let res = FaceRefResolver::default().resolve(&mut doc, &faces);
        assert_eq!(
            res.bound_face_id("/masks/0"),
            Some(FaceId(0x0000_0000_0000_0020))
        );
        // m2 cannot reuse 0x20, so it gets 0x10
        assert_eq!(
            res.bound_face_id("/masks/1"),
            Some(FaceId(0x0000_0000_0000_0010))
        );

        // If only one face exists, the second distinct old faceId becomes unbound
        let mut doc2 = load_fixture_doc(V2_FACES_FIXTURE);
        doc2.params.masks.truncate(2);
        doc2.params.retouch.layers.clear();
        doc2.params.masks[0]["face_ref"] = json!({
            "faceId": "1111111111111111",
            "bboxNorm": [0.1, 0.2, 0.2, 0.3]
        });
        doc2.params.masks[1]["face_ref"] = json!({
            "faceId": "2222222222222222",
            "bboxNorm": [0.1, 0.2, 0.2, 0.3]
        });
        let one_face = make_face_set(vec![make_face(0x99, [0.1, 0.2, 0.2, 0.3], 0.9)]);
        let res2 = FaceRefResolver::default().resolve(&mut doc2, &one_face);
        assert_eq!(res2.bound_face_id("/masks/0"), Some(FaceId(0x99)));
        assert!(res2.is_unbound("/masks/1"));
    }

    // TC-UNIT-SIDE-021: REQ-P13-34 (2) — migrated `legacy:k` binds by index if k < n_faces, else unbound.
    #[test]
    fn resolves_legacy_k_from_v1_migration() {
        let mut doc = load_fixture_doc(V1_FACE_INDEX_FIXTURE);
        // Fixture has: m1 -> legacy:0, m2 -> legacy:2, m3 -> sky (no face_ref), r1 -> legacy:1
        let f0 = 0x1111_2222_3333_4444;
        let f1 = 0x5555_6666_7777_8888;
        let faces = make_face_set(vec![
            make_face(f0, [0.1, 0.1, 0.2, 0.2], 0.95),
            make_face(f1, [0.6, 0.1, 0.2, 0.2], 0.90),
        ]);

        let res = FaceRefResolver::default().resolve(&mut doc, &faces);
        assert!(res.dirty);
        // Only the 3 face_ref owners appear in resolution (m3 sky is untouched/omitted)
        assert_eq!(res.entries.len(), 3);
        assert_eq!(
            res.entries[0].status,
            FaceBindingStatus::ReboundFromLegacy {
                index: 0,
                new_face_id: FaceId(f0),
            }
        );
        assert_eq!(res.entries[1].status, FaceBindingStatus::Unbound);
        assert_eq!(
            res.entries[2].status,
            FaceBindingStatus::ReboundFromLegacy {
                index: 1,
                new_face_id: FaceId(f1),
            }
        );

        // Bound legacy refs upgraded to real hex faceId + bboxNorm; unbound legacy:2 kept intact
        assert_eq!(
            doc.params.masks[0]["face_ref"]["faceId"],
            json!("1111222233334444")
        );
        assert!(doc.params.masks[0]["face_ref"]["bboxNorm"].is_array());
        assert_eq!(doc.params.masks[1]["face_ref"]["faceId"], json!("legacy:2"));
        assert!(doc.params.masks[1]["face_ref"]["bboxNorm"].is_null());
        assert_eq!(
            doc.params.retouch.layers[0]["face_ref"]["faceId"],
            json!("5555666677778888")
        );

        let serialized = doc.to_value().expect("serialize");
        assert_schema_valid(&serialized);
    }

    // TC-UNIT-SIDE-021: REQ-P13-30 — stale/missing maskset_hash triggers recompute, sets runtime flag,
    // updates maskset_hash for next save, and preserves user mask edits (adjust, invert, opacity, feather, brush).
    #[test]
    fn reconciles_stale_maskset_hash_and_preserves_user_edits() {
        let mut doc = load_fixture_doc(V2_FACES_FIXTURE);
        // Add user edits to m1 and m2
        doc.params.masks[0]["invert"] = json!(true);
        doc.params.masks[0]["opacity"] = json!(75);
        doc.params.masks[0]["feather"] = json!(12);
        doc.params.masks[0]["adjust"] = json!({ "exposure": { "ev": 0.4 } });
        doc.params.masks[0]["brush_delta"] = json!({ "encoding": "rle", "data": "AAEC" });

        // Pretend m1 is a cache miss (stale), m2 is a cache hit, m3 is unbound
        let faces = make_face_set(vec![
            make_face(0xaaaa_aaaa_aaaa_aaaa, [0.1, 0.2, 0.2, 0.3], 0.95),
            make_face(0xbbbb_bbbb_bbbb_bbbb, [0.4, 0.2, 0.2, 0.3], 0.90),
        ]);
        let face_res = FaceRefResolver::default().resolve(&mut doc, &faces);

        let rec = reconcile_maskset_hashes(
            &mut doc,
            Some(&face_res),
            |_path, ai, _face_ref| ai.maskset_hash.as_deref() == Some("blake3:2222bbbb"),
            |path, _ai, _face_ref| Ok::<String, ()>(format!("blake3:recomputed:{path}")),
        )
        .expect("reconcile");

        assert!(rec.recomputed);
        // m1 recomputed
        assert_eq!(
            rec.entries[0].status,
            MaskHashStatus::Recomputed {
                old_hash: Some("blake3:1111aaaa".to_owned()),
                new_hash: "blake3:recomputed:/masks/0".to_owned(),
            }
        );
        // m2 cache hit
        assert_eq!(
            rec.entries[1].status,
            MaskHashStatus::CacheHit {
                maskset_hash: "blake3:2222bbbb".to_owned(),
            }
        );
        // m3 skipped because unbound
        assert_eq!(rec.entries[2].status, MaskHashStatus::SkippedUnbound);

        // Updated maskset_hash persisted on m1, while all user edits stay intact
        assert_eq!(
            doc.params.masks[0]["ai"]["maskset_hash"],
            json!("blake3:recomputed:/masks/0")
        );
        assert_eq!(doc.params.masks[0]["invert"], json!(true));
        assert_eq!(doc.params.masks[0]["opacity"], json!(75));
        assert_eq!(doc.params.masks[0]["feather"], json!(12));
        assert_eq!(
            doc.params.masks[0]["adjust"],
            json!({ "exposure": { "ev": 0.4 } })
        );
        assert_eq!(
            doc.params.masks[0]["brush_delta"],
            json!({ "encoding": "rle", "data": "AAEC" })
        );
    }

    // TC-UNIT-SIDE-021: REQ-P13-29 — exact IDs take precedence over earlier IoU candidates,
    // and 32-char hex faceIds (valid per REQ-P13-27) still fall back to IoU matching.
    #[test]
    fn exact_id_takes_precedence_and_32_char_hex_falls_back_to_iou() {
        let mut doc = load_fixture_doc(V2_FACES_FIXTURE);
        doc.params.masks.truncate(2);
        doc.params.retouch.layers.clear();
        // m1 has a 32-char hex ID overlapping face X (exact target of m2) AND face Y
        doc.params.masks[0]["face_ref"] = json!({
            "faceId": "0123456789abcdef0123456789abcdef",
            "bboxNorm": [0.1, 0.2, 0.2, 0.3]
        });
        // m2 has exact ID 0xaaaa... (even though its old bbox is far away)
        doc.params.masks[1]["face_ref"] = json!({
            "faceId": "aaaaaaaaaaaaaaaa",
            "bboxNorm": [0.8, 0.8, 0.1, 0.1]
        });

        let id_x = 0xaaaa_aaaa_aaaa_aaaa;
        let id_y = 0x1234_5678_9abc_def0;
        let faces = make_face_set(vec![
            // Face X: exact match for m2, also IoU=1.0 with m1
            make_face(id_x, [0.1, 0.2, 0.2, 0.3], 0.99),
            // Face Y: IoU > 0.5 with m1
            make_face(id_y, [0.12, 0.2, 0.2, 0.3], 0.80),
        ]);

        let res = FaceRefResolver::default().resolve(&mut doc, &faces);
        // m2 keeps exact id_x; m1 falls back to id_y via IoU
        assert_eq!(res.bound_face_id("/masks/1"), Some(FaceId(id_x)));
        assert_eq!(res.bound_face_id("/masks/0"), Some(FaceId(id_y)));
        assert_eq!(
            doc.params.masks[0]["face_ref"]["faceId"],
            json!("123456789abcdef0")
        );
    }

    // TC-UNIT-SIDE-021: REQ-P13-29 — IoU below 0.5 becomes unbound; all exact matches keep dirty=false.
    #[test]
    fn below_threshold_is_unbound_and_all_exact_is_not_dirty() {
        let mut doc = load_fixture_doc(V2_FACES_FIXTURE);
        doc.params.masks.truncate(1);
        doc.params.retouch.layers.clear();
        // Exact match -> not dirty
        let exact_faces = make_face_set(vec![make_face(
            0xaaaa_aaaa_aaaa_aaaa,
            [0.1, 0.2, 0.2, 0.3],
            0.95,
        )]);
        let res_exact = FaceRefResolver::default().resolve(&mut doc, &exact_faces);
        assert!(!res_exact.dirty);
        assert_eq!(
            res_exact.entries[0].status,
            FaceBindingStatus::Exact {
                face_id: FaceId(0xaaaa_aaaa_aaaa_aaaa)
            }
        );

        // Shifted so IoU < 0.5 (x shifted by 0.12 on w=0.2 -> intersection 0.08*0.3, union 0.32*0.3 -> IoU = 0.25)
        let low_iou_faces = make_face_set(vec![make_face(
            0x9999_9999_9999_9999,
            [0.22, 0.2, 0.2, 0.3],
            0.99,
        )]);
        let res_low = FaceRefResolver::default().resolve(&mut doc, &low_iou_faces);
        assert!(!res_low.dirty);
        assert!(res_low.is_unbound("/masks/0"));
    }
}
