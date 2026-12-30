//! SPEC-M01 T-M01-11 — cache atlas và vùng bẩn.
#![allow(clippy::unwrap_used)] // fixtures and assertions

use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use literaw_color::oklab::OklabWork;
use literaw_core::graph::{
    CacheBudget, CacheEntry, CachePayload, ExecError, MemoryNodeCache, NodeCache, NodeExec, NodeId,
    NodeInput, Quality, Roi,
};
use literaw_core::mask::analytic::eval_analytic;
use literaw_core::mask::cache::{MaskCache, raster_key};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::feather::blur;
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer};
use literaw_core::mask::stroke_codec::{QPoint, encode_quantized};
use literaw_core::nodes::exposure::{BaseEv, ExposureNode};
use literaw_core::nodes::local::{LocalInputs, LocalNode};
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::{
    DevelopParams,
    mask::{Mask, MaskError, Shape, Stroke},
};
use serde_json::json;
use tracing::{
    Id, Subscriber,
    field::{Field, Visit},
    span::Attributes,
};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

const TILE: RenderRegion = RenderRegion {
    level: 0,
    x: 0,
    y: 0,
    w: 64,
    h: 64,
};
const PIXELS: usize = TILE.w as usize * TILE.h as usize;

struct Map;

impl CoordMap for Map {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
        px.map(|v| v * 2f32.powi(i32::from(level)) / 64.0)
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        [64, 64]
    }
}

fn dab(x: u16, y: u16) -> Stroke {
    serde_json::from_value(json!({
        "r": 0.0625, "feather": 0.3, "flow": 0.7, "density": 0.8,
        "pts": encode_quantized(&[QPoint { x, y, p: 255 }], false).unwrap()
    }))
    .unwrap()
}

#[derive(Default)]
struct RasterRect([u32; 4]);

impl Visit for RasterRect {
    fn record_u64(&mut self, field: &Field, value: u64) {
        if let Some(index) = ["x", "y", "w", "h"]
            .iter()
            .position(|&name| name == field.name())
        {
            self.0[index] = u32::try_from(value).unwrap();
        }
    }
    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

type RasterLog = Arc<Mutex<Vec<[u32; 4]>>>;

struct RasterSpans {
    log: RasterLog,
    render_thread: ThreadId,
}

impl<S: Subscriber> Layer<S> for RasterSpans {
    fn on_new_span(&self, attrs: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
        if attrs.metadata().name() == "mask.rasterize"
            && thread::current().id() == self.render_thread
        {
            let mut rect = RasterRect::default();
            attrs.record(&mut rect);
            self.log.lock().unwrap().push(rect.0);
        }
    }
}

fn cache() -> MemoryNodeCache {
    MemoryNodeCache::new(CacheBudget {
        cpu_bytes: 1 << 20,
        gpu_bytes: 0,
    })
}

fn prepare(
    atlas: &MaskCache<'_>,
    masks: &[Mask],
    rgb: &[[f32; 3]],
    region: RenderRegion,
    work: &OklabWork,
) -> Result<LocalInputs, MaskError> {
    let mut alpha = Vec::new();
    for mask in masks {
        let plane = match &mask.base {
            Shape::Brush { strokes, raster } => atlas
                .brush(strokes, raster.as_ref(), region, &Map, None, None)?
                .iter()
                .map(|&v| f32::from(v) / 65535.0)
                .collect(),
            Shape::Ai { ai, .. } => {
                let threshold = if ai.classes == ["a"] { 2 } else { 3 };
                let hash = blake3::hash(&serde_json::to_vec(&mask.base).unwrap());
                atlas
                    .plane([&mask.base], *hash.as_bytes(), region, || {
                        let plane = Plane::from_fn(region.w as usize, region.h as usize, |x, _| {
                            if x > threshold { 0.5 } else { 0.0 }
                        });
                        Ok(Some(blur(&plane, 1.0).data))
                    })?
                    .unwrap()
                    .to_vec()
            }
            other => {
                let digest = blake3::hash(&serde_json::to_vec(other).unwrap());
                atlas
                    .plane([other], *digest.as_bytes(), region, || {
                        Ok(eval_analytic(other, region, &Map, rgb, work))
                    })?
                    .unwrap()
                    .to_vec()
            }
        };
        alpha.push(plane);
    }
    Ok(LocalInputs {
        alpha,
        ..LocalInputs::default()
    })
}

fn params(first: &Stroke, second: &Stroke) -> DevelopParams {
    let mut params = DevelopParams {
        masks: vec![
            json!({"type":"brush","strokes":[first]}),
            json!({"type":"brush","strokes":[second]}),
            json!({"type":"ai","ai":{"task":"subject","classes":["a"],"model":"test@1"}}),
            json!({"type":"ai","ai":{"task":"subject","classes":["b"],"model":"test@1"}}),
            json!({"type":"linear","p0":[0.0,0.0],"p1":[1.0,0.0]}),
            json!({"type":"radial","c":[0.5,0.5],"rx":0.2,"ry":0.2,"angle_deg":0.0,"edge":0.5}),
            json!({"type":"luminance","lo":0.4,"hi":1.0,"smooth":0.0}),
            json!({"type":"color","samples":[{"l":0.75,"a":0.0,"b":0.0}],"range":0.1,"smooth":0.2}),
        ],
        ..DevelopParams::default()
    };
    for (index, mask) in params.masks.iter_mut().enumerate() {
        mask["id"] = json!(format!("m{index}"));
        mask["adjust"] = json!({"exposure": 0.25});
    }
    params
}

// TC-INT-MASK-006
#[test]
fn fifty_exposure_changes_reuse_rasters_and_one_dab_rasterizes_only_its_bbox() {
    let log = RasterLog::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(RasterSpans {
        log: Arc::clone(&log),
        render_thread: thread::current().id(),
    }))
    .unwrap();
    let cache = cache();
    let atlas = MaskCache::new(&cache, "mask-test", [3; 32]);
    let first = dab(16_384, 16_384);
    let second = dab(49_152, 49_152);
    let mut params = params(&first, &second);
    let work = OklabWork::new().unwrap();
    let range_endpoints = Mutex::new(Vec::new());
    let node = LocalNode {
        long_edge_l0: TILE.w,
        o_long_l0: TILE.w,
        prepare: |masks: &[Mask], rgb: &[[f32; 3]], roi: Roi, level| {
            let planes = prepare(
                &atlas,
                masks,
                rgb,
                RenderRegion {
                    level,
                    x: roi.x,
                    y: roi.y,
                    w: roi.w,
                    h: roi.h,
                },
                &work,
            )
            .map_err(|err| ExecError::Other(err.to_string()))?;
            range_endpoints
                .lock()
                .unwrap()
                .push([planes.alpha[6][0], planes.alpha[7][0]]);
            Ok(planes)
        },
    };
    let source = [Arc::new(CacheEntry::new(
        CachePayload::Cpu(vec![0.125; 3 * PIXELS].into()),
        (12 * PIXELS) as u64,
        NodeId("N06"),
        TILE.level,
        "mask-test".into(),
    ))];
    let exposure = ExposureNode(BaseEv::default());
    let cancel = tokio_util::sync::CancellationToken::new();
    let roi = Roi {
        x: TILE.x,
        y: TILE.y,
        w: TILE.w,
        h: TILE.h,
    };
    let mut render = |ev: f32| {
        params.exposure.ev = ev;
        let input = NodeInput {
            inputs: &source,
            roi,
            level: TILE.level,
            quality: Quality::Interactive,
            cancel: &cancel,
        };
        let exposed = [Arc::new(exposure.run_cpu(&params, input).unwrap())];
        node.run_cpu(
            &params,
            NodeInput {
                inputs: &exposed,
                roi,
                level: TILE.level,
                quality: Quality::Interactive,
                cancel: &cancel,
            },
        )
        .unwrap();
    };
    render(-2.0);
    assert_eq!(log.lock().unwrap().len(), 4);
    log.lock().unwrap().clear();
    for step in 1_i16..=50 {
        render(-2.0 + f32::from(step) * 0.08);
    }
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(cache.stats().hits, 200);
    assert_eq!(cache.stats().misses, 4);
    let endpoints = range_endpoints.into_inner().unwrap();
    assert_eq!(endpoints.len(), 51);
    for index in [0, 1] {
        assert!(endpoints.last().unwrap()[index] > endpoints[0][index]);
    }

    assert_brush_updates(&atlas, &log, first);
}

fn assert_brush_updates(atlas: &MaskCache<'_>, log: &RasterLog, first: Stroke) {
    let old = [first];
    let revised = [old[0].clone(), dab(32768, 32768)];
    let actual = atlas
        .brush(&revised, None, TILE, &Map, None, Some(&old))
        .unwrap();
    assert_eq!(log.lock().unwrap().as_slice(), &[[28, 28, 8, 8]]);
    let full = CpuStrokes::default()
        .rasterize(&revised, TILE, &Map, None)
        .unwrap();
    assert_eq!(&*actual, full);
    assert!(Arc::ptr_eq(
        &actual,
        &atlas.brush(&revised, None, TILE, &Map, None, None).unwrap()
    ));

    log.lock().unwrap().clear();
    let mut extended = revised.clone();
    extended[1].pts = encode_quantized(
        &[
            QPoint {
                x: 32768,
                y: 32768,
                p: 255,
            },
            QPoint {
                x: 33792,
                y: 32768,
                p: 255,
            },
        ],
        false,
    )
    .unwrap();
    let patched = atlas
        .brush(&extended, None, TILE, &Map, None, Some(&revised))
        .unwrap();
    let full = CpuStrokes::default()
        .rasterize(&extended, TILE, &Map, None)
        .unwrap();
    assert_eq!(&*patched, full);
    assert_ne!(patched, actual);
    let recorded = log.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    let [x, y, w, h] = recorded[0];
    assert!(x >= 28 && x + w <= 37 && y == 28 && h == 8);
}

#[test]
fn raster_digest_matches_fixed_width_contract() {
    let tile = RenderRegion {
        level: 2,
        x: 256,
        y: 513,
        w: 62,
        h: 1,
    };
    let mut bytes = vec![3; 32];
    bytes.push(tile.level);
    bytes.extend(
        [tile.x, tile.y, tile.w, tile.h]
            .map(u32::to_le_bytes)
            .as_flattened(),
    );
    bytes.extend([5; 32]);
    assert_eq!(
        raster_key([3; 32], tile, [5; 32]).0,
        *blake3::hash(&bytes).as_bytes()
    );
}

#[test]
fn pending_ai_is_retried_and_feathered_range_is_recomputed() {
    let cache = cache();
    let atlas = MaskCache::new(&cache, "mask-test", [0; 32]);
    let ai = serde_json::from_value(json!({"type":"ai", "ai":{
        "task":"subject","classes":["subject"],"model":"test@1"
    }}))
    .unwrap();
    let range = Shape::Luminance {
        lo: 0.1,
        hi: 0.9,
        smooth: 0.0,
    };
    assert!(
        atlas
            .plane([&ai], [0; 32], TILE, || Ok(None))
            .unwrap()
            .is_none()
    );
    let ready = atlas
        .plane([&ai], [0; 32], TILE, || Ok(Some(vec![0.4; PIXELS])))
        .unwrap()
        .unwrap();
    let cached = atlas
        .plane([&ai], [0; 32], TILE, || panic!("unexpected AI miss"))
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&ready, &cached));
    for value in [0.25, 0.75] {
        let mixed = atlas
            .plane([&ai, &range], [0; 32], TILE, || {
                Ok(Some(vec![value; PIXELS]))
            })
            .unwrap()
            .unwrap();
        assert_eq!(&*mixed, &vec![value; PIXELS]);
    }
}
