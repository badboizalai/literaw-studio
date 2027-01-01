//! SPEC-M04 T-M04-09 — A03 cache dispatch and A04 export tile seams.
#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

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
    analysis::parsing::{PersonParsingOutput, PersonParsingPipeline, run_person_parsing},
    graph::{AiCachePort, CacheKey, NodeId, analysis_key, default_registry},
    mask::{
        coord::{CoordMap, RenderRegion},
        stroke::GuideSource,
    },
    params::{DevelopParams, mask::MaskError, params_hash},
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
                        "A03" => 0,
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

struct InlineImage;

impl AnalysisSource for InlineImage {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        panic!("the A01 image is already available")
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        panic!("the fixture fits at mask resolution")
    }
}

#[derive(Default)]
struct CountingSegmenter(AtomicUsize);

impl PersonSegmenter for CountingSegmenter {
    fn model_id(&self) -> &'static str {
        "segmenter"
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
            0.8;
            (SEGMENTER_INPUT_SIZE * SEGMENTER_INPUT_SIZE) as usize
        ])
    }
}

// TC-INT-PARSE-003
#[test]
fn a03_dispatches_only_when_analysis_changes() {
    let count = || node_spans().0[0].load(Ordering::Relaxed);
    assert_eq!(count(), 0);
    let dir = std::env::temp_dir().join(format!("literaw-t-m04-09-{}", std::process::id()));
    let cache = AiResultCache::open(dir.join("cache"), dir.join("index.db"), 1_000_000).unwrap();
    let segmenter = Arc::new(CountingSegmenter::default());
    let pipeline =
        PersonParsingPipeline::new(None, Some((segmenter.clone(), "segmenter@1".into())));
    let space = AnalysisSpace {
        width_px_full: 4,
        height_px_full: 4,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let image = AnalysisImage {
        w: 4,
        h: 4,
        rgb8: vec![128; 48],
        space,
        exposure_gain: 1.0,
        ctx_hash: [8; 32],
    };
    let mut faces = FaceSet {
        faces: Vec::new(),
        space,
        rejected_count: 0,
        models: Vec::new(),
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    };
    let cancel = CancellationToken::new();
    let run = |faces: &FaceSet, params: &DevelopParams| {
        run_person_parsing(
            &InlineImage,
            &image,
            faces,
            &pipeline,
            params,
            &cache,
            &cancel,
        )
        .unwrap()
    };
    let mut params = DevelopParams::default();
    let a03 = default_registry().get(NodeId("A03")).unwrap();
    let disk_key = analysis_key(
        a03,
        &params_hash(&params, a03.sections),
        &image.ctx_hash,
        &["segmenter@1"],
    );
    let first = run(&faces, &params);
    assert_eq!(first.key, disk_key);
    assert_eq!(first.masks.capability, Capability::Reduced);
    let cached = cache.get(&disk_key).unwrap();
    assert_eq!(&cached[..6], b"LRMK\x01\x00");
    assert_eq!(cached, first.masks.to_bytes());
    assert_eq!(count(), 1, "cold A03 dispatch");
    for step in 1_i16..=50 {
        params.exposure.ev = f32::from(step) / 10.0;
        params.hsl.red.h = step;
        params.look.lut_id = Some(format!("lut_{step}"));
        let warm = run(&faces, &params);
        assert_eq!(warm.key, first.key);
        assert!(warm.masks == first.masks);
    }
    assert_eq!(count(), 1, "zero warm A03 dispatches in 50 edits");
    assert_eq!(segmenter.0.load(Ordering::Relaxed), 1);
    // A different A02 result invalidates the LRMK payload at the same canonical key.
    faces.rejected_count += 1;
    let changed = run(&faces, &params);
    assert_eq!(changed.key, first.key);
    assert_ne!(changed.masks.faceset_hash, first.masks.faceset_hash);
    assert_eq!(cache.get(&disk_key).unwrap(), changed.masks.to_bytes());
    assert!(run(&faces, &params).masks == changed.masks);
    let feature_key = |output: PersonParsingOutput| {
        let grid = Arc::new(ExportFixture([4, 4]));
        output
            .into_feature_analysis([4, 4], grid.clone(), grid, Vec::new())
            .key
    };
    assert_ne!(feature_key(first), feature_key(changed));
    assert_eq!(count(), 2);
    assert_eq!(segmenter.0.load(Ordering::Relaxed), 2);
    eprintln!("TC-INT-PARSE-003: 0 A03 spans for 50 edits, 1 for a changed FaceSet");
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
                        [0.5, 0.1, 0.0]
                    } else {
                        [0.8, 0.0, 0.0]
                    }
                })
            })
            .collect())
    }
}

// TC-INT-PARSE-002
#[test]
fn export_tiles_match_the_full_61_mp_mask_after_mock_r01() {
    let (w, h) = (4096, 2729);
    let plane = MaskPlane::new(
        w,
        h,
        Affine2 {
            m: [[1.0 / w as f32, 0.0, 0.0], [0.0, 1.0 / h as f32, 0.0]],
        },
        (0..h)
            .flat_map(|y| (0..w).map(move |x| if (x + y / 3) % 29 < 14 { 224 } else { 32 }))
            .collect(),
        1.0,
        MaskSource::Multiclass,
    );
    let masks = MaskSet {
        capability: Capability::Full,
        faceset_hash: [0; 32],
        mask_w: w,
        mask_h: h,
        global: [(MaskClass::FaceSkin, plane)].into(),
        faces: Vec::new(),
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    };
    let cancel = CancellationToken::new();
    let grid = Arc::new(ExportFixture([WIDTH, HEIGHT]));
    let analysis = PersonParsingOutput {
        key: CacheKey([1; 32]),
        masks,
    }
    .into_feature_analysis([WIDTH, HEIGHT], grid.clone(), grid, Vec::new());
    let render = |x, y, w, h| {
        analysis
            .mask_at(
                MaskClass::FaceSkin,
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
    let count = || node_spans().0[1].load(Ordering::Relaxed);
    assert_eq!(count(), 0);
    let (tile_key, probe) = render(0, 0, 2, 2);
    assert_eq!(probe.len(), 4);
    assert_eq!(count(), 1, "A04 dispatch");
    assert_eq!(tile_key, render(0, 0, 2, 2).0);
    assert_ne!(tile_key, render(1, 0, 2, 2).0);
    let (_, full) = render(0, 0, WIDTH, HEIGHT);
    assert!(full.iter().any(|&a| a > 200) && full.iter().any(|&a| a < 60));
    let lab = |a| [65.0 * (1.0 - 0.1 * f64::from(a) / 255.0), 13.0, 18.0];
    let mut max_de = 0.0_f64;
    let mut compare = |x, y, w, h| {
        let (_, tile) = render(x, y, w, h);
        for (dy, row) in tile.chunks_exact(w as usize).enumerate() {
            let offset = (y as usize + dy) * WIDTH as usize + x as usize;
            for (&got, &expected) in row.iter().zip(&full[offset..offset + row.len()]) {
                if got != expected {
                    max_de = max_de.max(delta_e_2000(lab(got), lab(expected)));
                }
            }
        }
    };
    for y in (0..HEIGHT).step_by(TILE as usize) {
        for x in (0..WIDTH).step_by(TILE as usize) {
            compare(x, y, TILE.min(WIDTH - x), TILE.min(HEIGHT - y));
        }
    }
    // Strips put each 1024-pixel boundary inside a reference region, beyond its halo.
    for x in (TILE..WIDTH).step_by(TILE as usize) {
        compare(x - 8, 0, 16, HEIGHT);
    }
    for y in (TILE..HEIGHT).step_by(TILE as usize) {
        compare(0, y - 8, WIDTH, 16);
    }
    eprintln!(
        "TC-INT-PARSE-002: {} px, 1024² tiles, max ΔE00 {max_de:.6}",
        WIDTH * HEIGHT
    );
    assert!(max_de <= 0.1);
}
