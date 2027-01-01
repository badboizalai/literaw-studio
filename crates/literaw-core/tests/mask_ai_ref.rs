//! SPEC-M01 T-M01-07 — Thành phần `ai` qua `MaskSource` + trạng thái pending/unavailable
//! (REQ-M01-13, AC-M01-10, TC-INT-MASK-003).

use std::sync::{Arc, Mutex, PoisonError};

use literaw_ai::face::{Affine2, FaceId};
use literaw_ai::parsing::{
    Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource as PlaneOrigin,
};
use literaw_core::analysis::parsing::PersonParsingOutput;
use literaw_core::graph::{CacheKey, Quality};
use literaw_core::mask::ai_ref::{
    AI_MASK_JOB_KIND, AiMaskState, AiMaskTracker, FeatureAnalysisMaskSource, MaskSource,
    eval_ai_component, eval_ai_mask,
};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::nodes::local::{LocalPlan, LocalSources};
use literaw_core::params::mask::{
    AiRef, CombineOp, Component, LocalAdjust, Mask, MaskError, Refine, Shape, UvO,
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct MockState {
    plane: Option<Vec<u8>>,
    absent_state: AiMaskState,
    calls: usize,
}

struct MockMaskSource {
    inner: Mutex<MockState>,
}

impl MockMaskSource {
    fn unavailable() -> Self {
        Self {
            inner: Mutex::new(MockState {
                plane: None,
                absent_state: AiMaskState::Unavailable,
                calls: 0,
            }),
        }
    }

    fn pending() -> Self {
        Self {
            inner: Mutex::new(MockState {
                plane: None,
                absent_state: AiMaskState::Pending,
                calls: 0,
            }),
        }
    }

    fn set_plane(&self, plane: Option<Vec<u8>>) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .plane = plane;
    }

    fn calls(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .calls
    }
}

impl MaskSource for MockMaskSource {
    fn mask_at(
        &self,
        _ai: &AiRef,
        _face_ref: Option<&serde_json::Value>,
        _region: RenderRegion,
    ) -> Result<Option<Vec<u8>>, MaskError> {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.calls += 1;
        Ok(guard.plane.clone())
    }

    fn absent_state(&self, _ai: &AiRef, _face_ref: Option<&serde_json::Value>) -> AiMaskState {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .absent_state
    }
}

struct IdentityGrid([u32; 2]);

impl CoordMap for IdentityGrid {
    #[allow(clippy::cast_precision_loss)]
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO {
        let scale = f32::from(1u16 << level);
        [
            (px[0] * scale / self.0[0] as f32).clamp(0.0, 1.0),
            (px[1] * scale / self.0[1] as f32).clamp(0.0, 1.0),
        ]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.0
    }
}

impl GuideSource for IdentityGrid {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok(vec![[0.5, 0.0, 0.0]; region.w as usize * region.h as usize])
    }
}

fn sky_mask(invert: bool) -> Mask {
    Mask {
        id: "m1".into(),
        name: None,
        name_key: Some("edit.mask.sky.label".into()),
        base: Shape::Ai {
            ai: AiRef {
                task: "sky".into(),
                classes: vec!["sky".into()],
                model: "sky-seg@1.0.0".into(),
                capability: None,
                maskset_hash: None,
            },
            face_ref: None,
        },
        components: Vec::new(),
        refine: Refine::default(),
        feather: 0,
        invert,
        opacity: 100,
        enabled: true,
        adjust: LocalAdjust {
            exposure: -1.5,
            ..LocalAdjust::default()
        },
    }
}

// TC-INT-MASK-003
#[test]
fn missing_plane_is_zero_flagged_unavailable_and_applies_after_job_done() {
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: 8,
        h: 4,
    };
    let n = (region.w * region.h) as usize;
    let map = IdentityGrid([region.w, region.h]);
    let source = MockMaskSource::unavailable();
    let mut tracker = AiMaskTracker::new();
    let mask = sky_mask(false);

    // Phase 1: model not downloaded -> non-blocking α = 0, state = Unavailable, image untouched.
    let out = eval_ai_mask(&mask, region, &map, &[], &source).unwrap();
    assert_eq!(out.state, AiMaskState::Unavailable);
    assert_eq!(out.state.as_wire_str(), "ai_unavailable");
    assert!(!out.state.is_ready());
    assert!(out.alpha.iter().all(|&a| a == 0.0));
    assert_eq!(
        tracker.record_state(&mask.id, out.state),
        Some(AiMaskState::Unavailable)
    );
    assert_eq!(tracker.state(&mask.id), AiMaskState::Unavailable);

    let input = vec![[0.25_f32, 0.25, 0.25]; n];
    let cancel = CancellationToken::new();
    let plan = LocalPlan::new(
        std::slice::from_ref(&mask),
        region.w,
        region.w,
        0,
        Quality::Export,
    )
    .unwrap();
    let rendered = plan
        .render_cpu(
            &input,
            [region.w, region.h],
            &[out.alpha.as_slice()],
            LocalSources::default(),
            &cancel,
        )
        .unwrap();
    assert_eq!(
        rendered, input,
        "missing AI plane must leave rendered pixels bit-identical to no mask"
    );

    // Even when inverted, a missing AI plane must NOT invert 0 -> 1 across the whole image.
    let inverted_mask = sky_mask(true);
    let inv_out = eval_ai_mask(&inverted_mask, region, &map, &[], &source).unwrap();
    assert_eq!(inv_out.state, AiMaskState::Unavailable);
    assert!(inv_out.alpha.iter().all(|&a| a == 0.0));

    // Unrelated job://done events must not trigger an AI mask redraw.
    assert!(!tracker.on_job_done("export"));
    assert!(!tracker.on_job_done("ai.face"));
    assert!(!tracker.on_job_done_for_masks(AI_MASK_JOB_KIND, &[]));
    assert_eq!(tracker.revision(), 0);

    // Phase 2: plane arrives and job://done{kind:"ai.mask"} (DEC-068) triggers redraw.
    let mut plane = vec![0u8; n];
    for px in &mut plane[..n / 2] {
        *px = 255;
    }
    source.set_plane(Some(plane));
    assert!(tracker.on_job_done_for_masks(AI_MASK_JOB_KIND, std::slice::from_ref(&mask)));
    assert_eq!(tracker.revision(), 1);

    let ready = eval_ai_mask(&mask, region, &map, &[], &source).unwrap();
    assert_eq!(ready.state, AiMaskState::Ok);
    assert_eq!(ready.state.as_wire_str(), "ok");
    assert!(ready.state.is_ready());
    assert_eq!(
        tracker.record_state(&mask.id, ready.state),
        Some(AiMaskState::Ok)
    );
    assert!(ready.alpha[..n / 2].iter().all(|&a| (a - 1.0).abs() < 1e-6));
    assert!(ready.alpha[n / 2..].iter().all(|&a| a == 0.0));

    let applied = plan
        .render_cpu(
            &input,
            [region.w, region.h],
            &[ready.alpha.as_slice()],
            LocalSources::default(),
            &cancel,
        )
        .unwrap();
    assert!(
        applied[0][0] < input[0][0],
        "top half should darken with -1.5 EV"
    );
    assert_eq!(
        applied[n - 1].map(f32::to_bits),
        input[n - 1].map(f32::to_bits),
        "bottom half outside AI mask must remain bit-identical"
    );

    // Once ready, invert works normally.
    let inv_ready = eval_ai_mask(&inverted_mask, region, &map, &[], &source).unwrap();
    assert_eq!(inv_ready.state, AiMaskState::Ok);
    assert!(inv_ready.alpha[..n / 2].iter().all(|&a| a == 0.0));
    assert!(
        inv_ready.alpha[n / 2..]
            .iter()
            .all(|&a| (a - 1.0).abs() < 1e-6)
    );
    assert!(source.calls() >= 4);
}

// TC-INT-MASK-003
#[test]
fn pending_state_transitions_to_ok_when_plane_arrives() {
    let region = RenderRegion {
        level: 1,
        x: 0,
        y: 0,
        w: 4,
        h: 4,
    };
    let source = MockMaskSource::pending();
    let ai = AiRef {
        task: "subject".into(),
        classes: vec!["subject".into()],
        model: "subject-seg@1.0.0".into(),
        capability: None,
        maskset_hash: None,
    };

    let pending = eval_ai_component(&source, &ai, None, region).unwrap();
    assert_eq!(pending.state, AiMaskState::Pending);
    assert_eq!(pending.state.as_wire_str(), "ai_pending");
    assert_eq!(pending.alpha, vec![0.0; 16]);

    let bytes: Vec<u8> = (0..16).map(|i| i * 17).collect();
    source.set_plane(Some(bytes.clone()));
    let ready = eval_ai_component(&source, &ai, None, region).unwrap();
    assert_eq!(ready.state, AiMaskState::Ok);
    for (got, raw) in ready.alpha.iter().zip(bytes) {
        assert!((*got - f32::from(raw) / 255.0).abs() <= 1e-6);
    }
}

// TC-INT-MASK-003
#[test]
fn combined_analytic_and_ai_components_respect_flags_and_algebra() {
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: 8,
        h: 2,
    };
    let map = IdentityGrid([region.w, region.h]);
    let source = MockMaskSource::pending();
    let ai_shape = Shape::Ai {
        ai: AiRef {
            task: "sky".into(),
            classes: vec!["sky".into()],
            model: "sky@1.0.0".into(),
            capability: None,
            maskset_hash: None,
        },
        face_ref: None,
    };
    let linear_base = Shape::Linear {
        p0: [0.0, 0.5],
        p1: [1.0, 0.5],
    };

    let baseline = Mask {
        id: "m0".into(),
        name: None,
        name_key: None,
        base: linear_base.clone(),
        components: Vec::new(),
        refine: Refine::default(),
        feather: 0,
        invert: false,
        opacity: 100,
        enabled: true,
        adjust: LocalAdjust::default(),
    };
    let expected_linear = eval_ai_mask(&baseline, region, &map, &[], &source)
        .unwrap()
        .alpha;

    // Subtract missing AI (even with invert=true on the component) keeps linear base intact.
    let mut sub_mask = baseline.clone();
    sub_mask.components.push(Component {
        cid: "c1".into(),
        op: CombineOp::Subtract,
        shape: ai_shape.clone(),
        invert: true,
        opacity: 100,
    });
    let sub_pending = eval_ai_mask(&sub_mask, region, &map, &[], &source).unwrap();
    assert_eq!(sub_pending.state, AiMaskState::Pending);
    assert_eq!(sub_pending.alpha, expected_linear);

    // Intersect with missing AI zeroes alpha and flags Pending.
    let mut inter_mask = baseline.clone();
    inter_mask.components.push(Component {
        cid: "c2".into(),
        op: CombineOp::Intersect,
        shape: ai_shape,
        invert: false,
        opacity: 100,
    });
    let inter_pending = eval_ai_mask(&inter_mask, region, &map, &[], &source).unwrap();
    assert_eq!(inter_pending.state, AiMaskState::Pending);
    assert!(inter_pending.alpha.iter().all(|&a| a == 0.0));

    // When plane arrives with uniform 50% (128/255), Intersect scales linear alpha by 128/255.
    source.set_plane(Some(vec![128; 16]));
    let inter_ready = eval_ai_mask(&inter_mask, region, &map, &[], &source).unwrap();
    assert_eq!(inter_ready.state, AiMaskState::Ok);
    let scale = 128.0 / 255.0;
    for (got, base) in inter_ready.alpha.iter().zip(&expected_linear) {
        assert!((*got - base * scale).abs() <= 1e-6);
    }
}

// TC-INT-MASK-003
#[test]
fn feature_analysis_adapter_wraps_m04_mask_at_and_handles_missing_classes() {
    let (w, h) = (16_u32, 8_u32);
    let affine = Affine2 {
        m: [
            [1.0 / f32::from(16_u16), 0.0, 0.0],
            [0.0, 1.0 / f32::from(8_u16), 0.0],
        ],
    };
    let face_id = FaceId(0x9f2c_4e1a_0b7d_6c5e);
    let face_skin = MaskPlane::new(
        w,
        h,
        affine,
        (0..h)
            .flat_map(|_| (0..w).map(|x| if x < 8 { 220 } else { 0 }))
            .collect(),
        1.0,
        PlaneOrigin::Polygon,
    );
    let hair = MaskPlane::new(
        w,
        h,
        affine,
        (0..h)
            .flat_map(|_| (0..w).map(|x| if x >= 8 { 180 } else { 0 }))
            .collect(),
        1.0,
        PlaneOrigin::Polygon,
    );
    let masks = MaskSet {
        capability: Capability::Full,
        faceset_hash: [0; 32],
        mask_w: w,
        mask_h: h,
        global: [(MaskClass::Hair, hair)].into(),
        faces: vec![FaceMasks {
            face_id,
            planes: [(MaskClass::FaceSkin, face_skin)].into(),
        }],
        face_owner: None,
        models: vec!["test@1.0.0".into()],
        impl_version: 1,
    };
    let grid = Arc::new(IdentityGrid([w, h]));
    let analysis = PersonParsingOutput {
        key: CacheKey([7; 32]),
        masks,
    }
    .into_feature_analysis([w, h], grid.clone(), grid, Vec::new());
    let cancel = CancellationToken::new();
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w,
        h,
    };

    let source = FeatureAnalysisMaskSource::ready(&analysis, &cancel);

    // Per-face class via face_ref matches FeatureAnalysis::mask_at directly.
    let face_ai = AiRef {
        task: "face_parts".into(),
        classes: vec!["face_skin".into()],
        model: "test@1.0.0".into(),
        capability: None,
        maskset_hash: None,
    };
    let face_ref = json!({ "faceId": "9f2c4e1a0b7d6c5e" });
    let (_, direct) = analysis
        .mask_at(MaskClass::FaceSkin, Some(&face_id), region, &cancel)
        .unwrap();
    let wrapped = source
        .mask_at(&face_ai, Some(&face_ref), region)
        .unwrap()
        .expect("face_skin plane should be present");
    assert_eq!(wrapped, direct);

    // Union of face_skin + hair takes pixelwise max.
    let union_ai = AiRef {
        task: "face_parts".into(),
        classes: vec!["face_skin".into(), "hair".into()],
        model: "test@1.0.0".into(),
        capability: None,
        maskset_hash: None,
    };
    let union = source
        .mask_at(&union_ai, Some(&face_ref), region)
        .unwrap()
        .expect("union plane should be present");
    assert!(union[0] > 180);
    assert!(union[12] > 140);

    // Unsupported M05 task ("sky") or absent class ("clothes") returns None -> Unavailable.
    let sky_ai = AiRef {
        task: "sky".into(),
        classes: vec!["sky".into()],
        model: "sky@1.0.0".into(),
        capability: None,
        maskset_hash: None,
    };
    assert!(source.mask_at(&sky_ai, None, region).unwrap().is_none());

    let absent_source = FeatureAnalysisMaskSource::absent(AiMaskState::Pending, &cancel);
    let out = eval_ai_component(&absent_source, &face_ai, Some(&face_ref), region).unwrap();
    assert_eq!(out.state, AiMaskState::Pending);
    assert!(out.alpha.iter().all(|&a| a == 0.0));
}

// TC-INT-MASK-003
#[test]
fn mismatched_plane_length_returns_invalid_arg_error() {
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: 4,
        h: 4,
    };
    let source = MockMaskSource::unavailable();
    source.set_plane(Some(vec![255; 5]));
    let ai = AiRef {
        task: "sky".into(),
        classes: vec!["sky".into()],
        model: "sky@1.0.0".into(),
        capability: None,
        maskset_hash: None,
    };

    let err = eval_ai_component(&source, &ai, None, region).unwrap_err();
    assert!(matches!(err, MaskError::InvalidArg { .. }));
}
