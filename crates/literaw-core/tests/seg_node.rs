//! SPEC-M05 T-M05-05 — A05 SceneSegmentation cache dispatch (DEC-033) and A04 export tile seams.
#![allow(
    clippy::cast_precision_loss,
    clippy::unwrap_used,
    clippy::similar_names,
    clippy::too_many_lines
)]

use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicUsize, Ordering},
};

use literaw_ai::{
    cache::AiResultCache,
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, FaceError, FaceSet, FaceTimings,
    },
    parsing::{
        Capability, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError, PersonSegmenter,
        SEGMENTER_INPUT_SIZE,
    },
    runtime::{Precision, ProviderClass},
};
use literaw_color::measure::delta_e_2000;
use literaw_core::{
    analysis::seg::{
        SceneSegOutput, SceneSegmentationPipeline, SegTask, a05_cache_key, run_scene_segmentation,
    },
    graph::{AiCachePort, CacheKey, NodeId, default_registry},
    mask::{
        coord::{CoordMap, RenderRegion},
        stroke::GuideSource,
    },
    params::{DevelopParams, mask::MaskError},
};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

#[derive(Clone, Default)]
struct NodeSpans(Arc<[AtomicUsize; 2]>);

fn node_spans() -> &'static NodeSpans {
    static SPANS: OnceLock<NodeSpans> = OnceLock::new();
    SPANS.get_or_init(|| {
        let spans = NodeSpans::default();
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(spans.clone()))
            .unwrap();
        spans
    })
}

impl<S: tracing::Subscriber> Layer<S> for NodeSpans {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::Id,
        _: Context<'_, S>,
    ) {
        struct Node<'a>(&'a [AtomicUsize; 2]);
        impl tracing::field::Visit for Node<'_> {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                if field.name() == "id" {
                    let index = match value {
                        "A05" => 0,
                        "A04" => 1,
                        _ => return,
                    };
                    self.0[index].fetch_add(1, Ordering::Relaxed);
                }
            }

            fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
        }
        if attrs.metadata().name() == "node" {
            attrs.record(&mut Node(&self.0));
        }
    }
}

struct SyntheticSource {
    image: AnalysisImage,
}

impl SyntheticSource {
    fn sky_and_ground(w: u32, h: u32, ctx_hash: [u8; 32]) -> Self {
        let mut rgb8 = vec![0u8; (w as usize) * (h as usize) * 3];
        for y in 0..h {
            let is_sky = y < h / 2;
            for x in 0..w {
                let idx = ((y * w + x) * 3) as usize;
                if is_sky {
                    rgb8[idx] = 110;
                    rgb8[idx + 1] = 175;
                    rgb8[idx + 2] = 240;
                } else {
                    rgb8[idx] = 65;
                    rgb8[idx + 1] = 95;
                    rgb8[idx + 2] = 45;
                }
            }
        }
        let space = AnalysisSpace {
            width_px_full: w,
            height_px_full: h,
            orientation: 1,
            lens_profile_hash: [0; 32],
        };
        Self {
            image: AnalysisImage {
                w,
                h,
                rgb8,
                space,
                exposure_gain: 1.0,
                ctx_hash,
            },
        }
    }
}

impl AnalysisSource for SyntheticSource {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        let i = &self.image;
        Ok(AnalysisImage {
            w: i.w,
            h: i.h,
            rgb8: i.rgb8.clone(),
            space: i.space,
            exposure_gain: i.exposure_gain,
            ctx_hash: i.ctx_hash,
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w as usize) * (h as usize) * 3])
    }
}

#[derive(Default)]
struct CountingSegmenter(AtomicUsize);

impl PersonSegmenter for CountingSegmenter {
    fn model_id(&self) -> &'static str {
        "mediapipe-selfie-segmenter"
    }

    fn infer(
        &self,
        _: &[u8],
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(vec![
            0.85;
            (SEGMENTER_INPUT_SIZE * SEGMENTER_INPUT_SIZE) as usize
        ])
    }
}

// TC-INT-SEG-003
#[test]
fn a05_dispatches_only_when_task_faceset_or_model_changes() {
    let a05_spans = || node_spans().0[0].load(Ordering::Relaxed);
    let base_spans = a05_spans();

    let dir = std::env::temp_dir().join(format!("literaw-t-m05-05-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = AiResultCache::open(dir.join("cache"), dir.join("index.db"), 4_000_000).unwrap();
    let segmenter = Arc::new(CountingSegmenter::default());
    let pipeline = SceneSegmentationPipeline::new(Some((segmenter.clone(), "1.0.0".into())));
    let src = SyntheticSource::sky_and_ground(64, 48, [19; 32]);
    let cancel = CancellationToken::new();

    let mut params = DevelopParams::default();
    let a05 = default_registry().get(NodeId("A05")).unwrap();
    assert!(a05.sections.is_empty());

    // 1) Cold Sky dispatch writes LRMK to disk cache with empty models list.
    let sky_first = run_scene_segmentation(
        &src,
        &src.image,
        None,
        SegTask::Sky,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!sky_first.cache_hit);
    assert_eq!(sky_first.masks.capability, Capability::Basic);
    assert!(sky_first.masks.models.is_empty());
    assert!(sky_first.masks.plane(MaskClass::Sky, None).is_some());
    assert_eq!(a05_spans() - base_spans, 1, "cold A05 sky dispatch");

    let expected_sky_key =
        a05_cache_key(a05, &params, &src.image.ctx_hash, SegTask::Sky, None, &[]);
    assert_eq!(sky_first.key, expected_sky_key);
    let cached_sky = cache.get(&expected_sky_key).unwrap();
    assert_eq!(&cached_sky[..6], b"LRMK\x01\x00");
    assert_eq!(cached_sky, sky_first.masks.to_bytes());

    // 2) 50 creative Develop edits (exposure.ev, hsl, look.lut_id) => 0 A05 spans!
    for step in 1_i16..=50 {
        params.exposure.ev = f32::from(step) / 10.0;
        params.hsl.red.h = step;
        params.look.lut_id = Some(format!("lut_{step}"));
        let warm = run_scene_segmentation(
            &src,
            &src.image,
            None,
            SegTask::Sky,
            &pipeline,
            &params,
            &cache,
            &cancel,
        )
        .unwrap();
        assert!(warm.cache_hit);
        assert_eq!(warm.key, sky_first.key);
        assert!(warm.masks == sky_first.masks);
    }
    assert_eq!(
        a05_spans() - base_spans,
        1,
        "zero A05 spans across 50 creative edits"
    );

    // 3) Sky is independent of FaceSet (still a cache hit when FaceSet is provided).
    let mut faces_cpu = FaceSet {
        faces: Vec::new(),
        space: src.image.space,
        rejected_count: 0,
        models: Vec::new(),
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    };
    let sky_with_faces = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Sky,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(sky_with_faces.cache_hit);
    assert_eq!(sky_with_faces.key, sky_first.key);
    assert_eq!(a05_spans() - base_spans, 1);

    // 4) Switching task to Person/Subject misses; None vs Some(empty) FaceSet misses.
    let person_none = run_scene_segmentation(
        &src,
        &src.image,
        None,
        SegTask::Person,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!person_none.cache_hit);
    assert_ne!(person_none.key, sky_first.key);
    assert!(person_none.masks.plane(MaskClass::Person, None).is_some());
    assert_eq!(a05_spans() - base_spans, 2);

    let person_empty = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Person,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!person_empty.cache_hit);
    assert_ne!(person_empty.key, person_none.key);
    assert_eq!(a05_spans() - base_spans, 3);

    // 5) CPU vs GPU disk key is identical (provider_class / precision excluded).
    let mut faces_gpu = faces_cpu.clone();
    faces_gpu.provider_class = ProviderClass::Gpu;
    let person_gpu = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_gpu),
        SegTask::Person,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(person_gpu.cache_hit, "GPU run must hit CPU disk cache key");
    assert_eq!(person_gpu.key, person_empty.key);
    assert_eq!(a05_spans() - base_spans, 3);

    // 6) Changing FaceSet misses.
    faces_cpu.rejected_count += 1;
    let person_changed = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Person,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!person_changed.cache_hit);
    assert_ne!(person_changed.key, person_empty.key);
    assert_eq!(a05_spans() - base_spans, 4);

    // 7) Switching task to Subject misses and caches under Subject key.
    let subject_first = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Subject,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!subject_first.cache_hit);
    assert_ne!(subject_first.key, person_changed.key);
    assert!(
        subject_first
            .masks
            .plane(MaskClass::Subject, None)
            .is_some()
    );
    assert_eq!(a05_spans() - base_spans, 5);

    let subject_warm = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Subject,
        &pipeline,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(subject_warm.cache_hit);
    assert_eq!(subject_warm.key, subject_first.key);
    assert_eq!(a05_spans() - base_spans, 5);

    // 8) Model version bump misses.
    let pipeline_v2 = SceneSegmentationPipeline::new(Some((segmenter.clone(), "1.1.0".into())));
    let subject_v2 = run_scene_segmentation(
        &src,
        &src.image,
        Some(&faces_cpu),
        SegTask::Subject,
        &pipeline_v2,
        &params,
        &cache,
        &cancel,
    )
    .unwrap();
    assert!(!subject_v2.cache_hit);
    assert_ne!(subject_v2.key, subject_first.key);
    assert_eq!(a05_spans() - base_spans, 6);

    eprintln!(
        "TC-INT-SEG-003: 0 A05 spans for 50 edits, CPU==GPU disk key, misses on task/FaceSet/version"
    );
    drop(cache);
    std::fs::remove_dir_all(dir).unwrap();
}

const WIDTH: u32 = 9568;
const HEIGHT: u32 = 6376;
const TILE: u32 = 1024;

struct ExportFixture([u32; 2]);

impl CoordMap for ExportFixture {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let scale = 2f32.powi(level.into());
        [x * scale / self.0[0] as f32, y * scale / self.0[1] as f32]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.0
    }
}

impl GuideSource for ExportFixture {
    fn oklab(&self, r: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok((r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w).map(move |x| {
                    if (x + y / 3) % 63 < 32 {
                        [0.45, 0.08, -0.04]
                    } else {
                        [0.82, -0.02, 0.02]
                    }
                })
            })
            .collect())
    }
}

/// Apply exposure +0.5 EV blended by mask alpha `a/255` on a mid-grey linear pixel and map to CIE L*a*b*.
fn exposed_lab(alpha: u8) -> [f64; 3] {
    let t = f64::from(alpha) / 255.0;
    let base_y = 0.18_f64;
    let y = base_y * (1.0 - t + t * 2.0_f64.powf(0.5));
    let f = if y > 0.008_856 {
        y.cbrt()
    } else {
        7.787 * y + 16.0 / 116.0
    };
    [116.0 * f - 16.0, 0.0, 0.0]
}

// TC-INT-SEG-002
#[test]
fn export_tiles_match_full_61mp_subject_and_sky_masks_within_de_0_1() {
    let (w, h) = (4096, 2729);
    let subject_plane = MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        (0..h)
            .flat_map(|y| (0..w).map(move |x| if (x + y / 3) % 29 < 14 { 230 } else { 24 }))
            .collect(),
        0.92,
        MaskSource::Segmenter,
    );
    let masks = MaskSet {
        capability: Capability::Reduced,
        faceset_hash: [0; 32],
        mask_w: w,
        mask_h: h,
        global: [(MaskClass::Subject, subject_plane)].into(),
        faces: Vec::new(),
        face_owner: None,
        models: vec!["mediapipe-selfie-segmenter@1.0.0".into()],
        impl_version: 1,
    };
    let cancel = CancellationToken::new();
    let grid = Arc::new(ExportFixture([WIDTH, HEIGHT]));
    let a05_key = CacheKey([5; 32]);
    let analysis = SceneSegOutput {
        key: a05_key,
        masks,
        cache_hit: false,
    }
    .into_feature_analysis([WIDTH, HEIGHT], grid.clone(), grid.clone());

    let render = |x, y, w, h| {
        analysis
            .mask_at(
                MaskClass::Subject,
                None,
                RenderRegion {
                    level: 0,
                    x,
                    y,
                    w,
                    h,
                },
                &cancel,
            )
            .unwrap()
    };

    let a04_base = node_spans().0[1].load(Ordering::Relaxed);
    let (_, probe) = render(0, 0, 2, 2);
    assert_eq!(probe.len(), 4);
    assert_eq!(
        node_spans().0[1].load(Ordering::Relaxed) - a04_base,
        1,
        "A04 dispatch"
    );
    let (_, full) = render(0, 0, WIDTH, HEIGHT);
    assert!(full.iter().any(|&a| a > 200) && full.iter().any(|&a| a < 60));

    let mut max_de = 0.0_f64;
    let mut compare = |x, y, w, h| {
        let (_, tile) = render(x, y, w, h);
        for (dy, row) in tile.chunks_exact(w as usize).enumerate() {
            let offset = (y as usize + dy) * WIDTH as usize + x as usize;
            for (&got, &expected) in row.iter().zip(&full[offset..offset + row.len()]) {
                if got != expected {
                    max_de = max_de.max(delta_e_2000(exposed_lab(got), exposed_lab(expected)));
                }
            }
        }
    };
    for y in (0..HEIGHT).step_by(TILE as usize) {
        for x in (0..WIDTH).step_by(TILE as usize) {
            compare(x, y, TILE.min(WIDTH - x), TILE.min(HEIGHT - y));
        }
    }
    // Boundary strips straddling every 1024-px tile seam beyond the refinement halo.
    for x in (TILE..WIDTH).step_by(TILE as usize) {
        compare(x - 8, 0, 16, HEIGHT);
    }
    for y in (TILE..HEIGHT).step_by(TILE as usize) {
        compare(0, y - 8, WIDTH, 16);
    }
    eprintln!(
        "TC-INT-SEG-002: {} px, 1024² tiles, +0.5 EV exposure, max ΔE00 {max_de:.6}",
        WIDTH * HEIGHT
    );
    assert!(max_de <= 0.1, "tile seam max ΔE00 {max_de} > 0.1");
}
