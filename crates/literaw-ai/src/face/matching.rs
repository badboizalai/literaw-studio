//! Face reference matching (SPEC-P13 REQ-P13-29).

use std::collections::HashSet;

use super::{FaceId, FaceSet, RectN};

/// Default IoU threshold for rebinding sidecar `face_ref`s (REQ-P13-29).
pub const DEFAULT_FACE_MATCH_MIN_IOU: f32 = 0.5;

impl FaceId {
    /// Formats `FaceId` as 16 lowercase hex characters (REQ-P13-27, `ipc-face.md` §4).
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("{:016x}", self.0)
    }

    /// Parses a 16-character ASCII hex string into `FaceId`.
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(hex, 16).ok().map(Self)
    }
}

/// Rebinds references in input order. Exact IDs take precedence across the batch.
/// Other references claim the remaining face with the greatest IoU at or above
/// `min_iou` (0.5 for sidecars), with detector confidence breaking ties.
/// An unmatched reference returns `None` so the caller can leave it unbound.
/// All boxes must be expressed in the same normalized frame.
#[must_use]
pub fn match_faces(
    old: &[(FaceId, RectN)],
    new: &FaceSet,
    min_iou: f32,
) -> Vec<(FaceId, Option<FaceId>)> {
    let ids: HashSet<_> = new.faces.iter().map(|face| face.face_id).collect();
    let mut taken: HashSet<_> = old
        .iter()
        .filter_map(|(id, _)| ids.contains(id).then_some(*id))
        .collect();
    old.iter()
        .map(|&(id, bbox)| {
            if ids.contains(&id) {
                return (id, Some(id));
            }
            let matched = new
                .faces
                .iter()
                .filter(|face| !taken.contains(&face.face_id))
                .filter_map(|face| {
                    let overlap = iou(bbox, face.bbox);
                    (overlap >= min_iou).then_some((overlap, face))
                })
                .max_by(|(iou_a, a), (iou_b, b)| {
                    iou_a
                        .total_cmp(iou_b)
                        .then_with(|| a.score.total_cmp(&b.score))
                })
                .map(|(_, face)| face.face_id);
            taken.extend(matched);
            (id, matched)
        })
        .collect()
}

fn iou(a: RectN, b: RectN) -> f32 {
    if a.w <= 0.0 || a.h <= 0.0 || b.w <= 0.0 || b.h <= 0.0 {
        return 0.0;
    }
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    let intersection = w.max(0.0) * h.max(0.0);
    let union = a.w * a.h + b.w * b.h - intersection;
    if union <= 0.0 || !union.is_finite() {
        return 0.0;
    }
    intersection / union
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::{
        AnalysisSpace, FACE_IMPL_VERSION, Face, FaceQuality, FaceTimings, Keypoints6, PointN, Pose,
    };
    use crate::runtime::{Precision, ProviderClass};

    fn make_face(id: u64, bbox: RectN, score: f32) -> Face {
        Face {
            face_id: FaceId(id),
            bbox,
            score,
            presence: None,
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: None,
            iod_px: 0.0,
            face_w_px: 0.0,
            face_h_px: 0.0,
            pose: Pose {
                roll_deg: 0.0,
                yaw_deg: 0.0,
                pitch_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 0,
        }
    }

    fn make_set(faces: Vec<Face>) -> FaceSet {
        FaceSet {
            faces,
            space: AnalysisSpace {
                width_px_full: 1000,
                height_px_full: 1000,
                orientation: 1,
                lens_profile_hash: [0; 32],
            },
            rejected_count: 0,
            models: vec![],
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: FACE_IMPL_VERSION,
            timings_ms: FaceTimings::default(),
        }
    }

    // TC-UNIT-SIDE-021: FaceId hex round-trip and malformed rejection.
    #[test]
    fn face_id_hex_roundtrip() {
        let id = FaceId(0x0123_4567_89ab_cdef);
        assert_eq!(id.to_hex(), "0123456789abcdef");
        assert_eq!(FaceId::from_hex("0123456789abcdef"), Some(id));
        assert_eq!(FaceId::from_hex("0123456789ABCDEF"), Some(id));
        assert_eq!(FaceId::from_hex("legacy:0"), None);
        assert_eq!(FaceId::from_hex("0123"), None);
        assert_eq!(FaceId::from_hex("0123456789abcdef00"), None);
    }

    // TC-UNIT-SIDE-021: zero-area boxes never produce NaN and never match.
    #[test]
    fn zero_area_boxes_never_match() {
        let zero = RectN {
            x: 0.1,
            y: 0.1,
            w: 0.0,
            h: 0.0,
        };
        assert!(iou(zero, zero).abs() < f32::EPSILON);
        let set = make_set(vec![make_face(2, zero, 0.9)]);
        assert_eq!(
            match_faces(&[(FaceId(1), zero)], &set, DEFAULT_FACE_MATCH_MIN_IOU),
            vec![(FaceId(1), None)]
        );
    }
}
