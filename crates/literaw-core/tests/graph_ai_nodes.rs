//! SPEC-M03 T-M03-08 — A01/A02 execution and rebinding after geometry changes.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use literaw_ai::cache::AiResultCache;
use literaw_ai::face::{
    DetTile, Detection, FACE_IMPL_VERSION, Face, FaceDetector, FaceError, FaceId, FacePipeline,
    FaceQuality, FaceSet, FaceTimings, Keypoints6, LandmarkModel, Landmarks478, PipelineMeta,
    PointN, Pose, RectN, match_faces,
};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_core::analysis::{PyramidSource, run_face_analysis};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{AiCachePort, NodeId, analysis_key, default_registry};
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::{DevelopParams, params_hash};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

const MODEL: &str = "marker@1";

struct MarkerDetector;

impl FaceDetector for MarkerDetector {
    fn model_id(&self) -> &'static str {
        "marker"
    }

    fn input_size(&self) -> u32 {
        128
    }

    fn detect(
        &self,
        tiles: &[DetTile<'_>],
        _: &CancellationToken,
    ) -> Result<Vec<Detection>, FaceError> {
        let _span = tracing::debug_span!("test_detector").entered();
        // Use the full-frame pass. The fixture spans multiple tiles in P2.
        let [tile] = tiles else { return Ok(vec![]) };
        let mut left = 128u16;
        let mut top = 128u16;
        let mut right = 0u16;
        let mut bottom = 0u16;
        for (y, row) in (0u16..).zip(tile.rgb8.chunks_exact(128 * 3)) {
            for (x, rgb) in (0u16..).zip(row.chunks_exact(3)) {
                if rgb[0] > 200 {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        assert!(right > left && bottom > top);
        let tl = tile.to_analysis.apply(PointN {
            x: left.into(),
            y: top.into(),
        });
        let br = tile.to_analysis.apply(PointN {
            x: right.into(),
            y: bottom.into(),
        });
        Ok(vec![Detection {
            bbox: RectN {
                x: tl.x,
                y: tl.y,
                w: br.x - tl.x,
                h: br.y - tl.y,
            },
            score: 0.9,
            keypoints: Keypoints6([tl; 6]), // zero IOD exercises the box-only path
        }])
    }
}

struct NoLandmarks;

impl LandmarkModel for NoLandmarks {
    fn model_id(&self) -> &'static str {
        "unused"
    }

    fn input_size(&self) -> u32 {
        256
    }

    fn landmarks(&self, _: &[u8], _: &CancellationToken) -> Result<(Landmarks478, f32), FaceError> {
        panic!("fixture has zero IOD");
    }
}

#[derive(Clone, Default)]
struct DetectorSpans(Arc<AtomicUsize>);

impl<S: tracing::Subscriber> Layer<S> for DetectorSpans {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::Id,
        _: Context<'_, S>,
    ) {
        if attrs.metadata().name() == "test_detector" {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn iou(a: RectN, b: RectN) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    let overlap = w.max(0.0) * h.max(0.0);
    overlap / (a.w * a.h + b.w * b.h - overlap)
}

fn marker_pyramid() -> (SourceFrame, PreviewPyramid) {
    let source = SourceFrame {
        size: (6000, 4000),
        exif: 1,
        focal_35mm: None,
    };
    let (w, h) = (3000, 2000);
    let l1 = LinearImage {
        w,
        h,
        data: (0..h)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    let v = if (540..1460).contains(&x) && (630..1380).contains(&y) {
                        0.8
                    } else {
                        0.18
                    };
                    [v, v, v, 1.0]
                })
            })
            .collect(),
    };
    let mut pyramid = PreviewPyramid::new(source.size.0, source.size.1);
    pyramid.build_from(1, &l1).unwrap();
    (source, pyramid)
}

// TC-INT-FACE-002: creative edits keep A02 cached; rotation triggers a fresh detector pass.
#[test]
fn face_analysis_is_lazy_and_uses_the_graph_cache_key() {
    let spans = DetectorSpans::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(spans.clone()))
        .unwrap();
    let dispatches = || spans.0.load(Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-t-m03-08-{}", std::process::id()));
    let cache =
        Arc::new(AiResultCache::open(dir.join("cache"), dir.join("index.db"), 1_000_000).unwrap());
    let pipeline = FacePipeline::new(
        Arc::new(MarkerDetector),
        Arc::new(NoLandmarks),
        PipelineMeta {
            models: vec![MODEL.into()],
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: FACE_IMPL_VERSION,
        },
        Some(cache.clone()),
    );

    let (source, pyramid) = marker_pyramid();
    let cancel = CancellationToken::new();
    let run = |params: &DevelopParams, lens, hash| {
        let map = GeomMap::of_image(&params.geometry, &source, lens);
        let src = PyramidSource::new(&pyramid, None, &map, "b3:marker", hash).unwrap();
        run_face_analysis(&src, &pipeline, params, &cancel).unwrap()
    };
    let mut params = DevelopParams::default();
    let (base, hit) = run(&params, None, [0; 32]);
    assert!(!hit);
    assert_eq!(base.faces.len(), 1);
    let first_count = dispatches();
    assert!(first_count > 0);

    let registry = default_registry();
    let a01 = registry.get(NodeId("A01")).unwrap();
    let a02 = registry.get(NodeId("A02")).unwrap();
    let ctx = literaw_core::graph::analysis_ctx_hash(a01, "b3:marker", 1, &[0; 32]);
    let key = analysis_key(a02, &params_hash(&params, a02.sections), &ctx, &[MODEL]);
    assert!(AiCachePort::get(cache.as_ref(), &key).is_some());

    params.look.lut_id = Some("test_lut".into());
    for n in 1i16..=50 {
        params.exposure.ev = f32::from(n) / 10.0;
        params.hsl.red.h = n;
        params.look.amount = n;
        let (mut cached, hit) = run(&params, None, [0; 32]);
        assert!(hit);
        cached.timings_ms = base.timings_ms;
        assert_eq!(cached, base);
    }
    assert_eq!(dispatches(), first_count);

    params.geometry.rotate = 90;
    assert_eq!(dispatches(), first_count);
    let (rotated, hit) = run(&params, None, [0; 32]);
    assert!(!hit);
    assert!(dispatches() > first_count);
    assert_eq!(rotated.space.orientation, 6);
    let old = base.faces[0].bbox;
    let expected = RectN {
        x: 1.0 - old.y - old.h,
        y: old.x,
        w: old.h,
        h: old.w,
    };
    assert!(iou(rotated.faces[0].bbox, expected) >= 0.95);

    // TC-INT-FACE-008: a different lens profile invalidates A02 on the next query.
    let lens = LensResolved {
        distortion: DistortionModel::Poly3 { k1: -0.18 },
        tca: TcaModel::None,
        vignette: None,
        r_norm_px: 3000.0,
        r_norm_vig_px: 3000.0,
        s_dist: 1.0,
        v_vig: 0.0,
        s_auto: 1.0,
    };
    let rotated_count = dispatches();
    let (corrected, hit) = run(&params, Some(lens.clone()), [1; 32]);
    assert!(!hit);
    assert!(dispatches() > rotated_count);
    assert_eq!(corrected.space.lens_profile_hash, [1; 32]);
    let face = &rotated.faces[0];
    assert_eq!(
        match_faces(&[(face.face_id, face.bbox)], &corrected, 0.5),
        vec![(face.face_id, Some(corrected.faces[0].face_id))]
    );

    params.ai.face.group_mode = true;
    assert!(!run(&params, Some(lens), [1; 32]).1);

    drop(pipeline);
    drop(cache);
    std::fs::remove_dir_all(dir).unwrap();
}

// TC-INT-FACE-008: exact IDs reserve their targets before IoU fallback; confidence breaks ties.
#[test]
fn match_faces_preserves_exact_ids_and_leaves_unmatched_refs_unbound() {
    let bbox = RectN {
        x: 0.125,
        y: 0.25,
        w: 0.5,
        h: 0.25,
    };
    let half = RectN { w: 0.25, ..bbox };
    let below_threshold = RectN { w: 0.125, ..bbox };
    let exact_elsewhere = RectN {
        x: 0.875,
        w: 0.125,
        ..bbox
    };
    let face = |id, bbox, score| Face {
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
    };
    let set = FaceSet {
        faces: vec![
            face(2, bbox, 0.6),
            face(3, half, 0.7),
            face(4, half, 0.8),
            face(8, below_threshold, 0.99),
        ],
        space: literaw_ai::face::AnalysisSpace {
            width_px_full: 800,
            height_px_full: 640,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec![],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: FACE_IMPL_VERSION,
        timings_ms: FaceTimings::default(),
    };
    assert_eq!(
        match_faces(&[(FaceId(1), bbox)], &set, 0.5),
        vec![(FaceId(1), Some(FaceId(2)))]
    );
    let old = [
        (FaceId(1), bbox),
        (FaceId(2), exact_elsewhere),
        (FaceId(5), bbox),
        (FaceId(6), bbox),
        (FaceId(7), exact_elsewhere),
    ];
    assert_eq!(
        match_faces(&old, &set, 0.5),
        vec![
            (FaceId(1), Some(FaceId(4))),
            (FaceId(2), Some(FaceId(2))),
            (FaceId(5), Some(FaceId(3))),
            (FaceId(6), None),
            (FaceId(7), None),
        ]
    );
}
